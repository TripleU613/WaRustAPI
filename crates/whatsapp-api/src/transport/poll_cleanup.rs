//! Daily local pending-poll maintenance for active and disconnected accounts.
use super::{abprops, account_authority};
use crate::{
    Result,
    session::AccountRecord,
    store::{ProtocolStore, Table, WriteTx, poll::PollCheckpoint},
};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

const KEY: &[u8] = b"poll-cleanup-schedule-v1";
const DAY: i64 = 86_400_000;

#[derive(Default)]
pub(super) struct Schedule {
    checked: Option<tokio::time::Instant>,
}

impl Schedule {
    pub(super) fn tick(&mut self, store: &ProtocolStore, expected: &[u8; 32]) {
        // Local coalescing only. The durable admission check lives in the transaction.
        let instant = tokio::time::Instant::now();
        if self
            .checked
            .is_some_and(|last| instant.duration_since(last).as_secs() < 60)
        {
            return;
        }
        self.checked = Some(instant);
        // Status maintenance has its own durable schedule and no poll gate.
        if super::status_cleanup::run(store, expected).is_err() {
            tracing::warn!("pending status cleanup deferred");
        }
        if run(store, expected).is_err() {
            // Djp.A08 02e0..0314 isolates individual job failures.
            tracing::warn!("pending poll cleanup deferred");
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    last: Option<i64>,
    #[serde(default)]
    catchup: Option<i64>,
    alarm: Option<(i64, i64)>,
}

// Djp.A02 0052..009a checks a fixed 24-hour window from local midnight,
// followed by a strictly positive elapsed interval below six hours.
fn skip(last: Option<i64>, midnight: i64, now: i64) -> bool {
    last.is_some_and(|last| {
        (midnight..midnight.saturating_add(DAY)).contains(&last)
            || (1..21_600_000).contains(&now.saturating_sub(last))
    })
}

fn run(store: &ProtocolStore, expected: &[u8; 32]) -> Result<()> {
    let now = Local::now();
    let Some(start) = Local
        .from_local_datetime(&now.date_naive().and_hms_opt(0, 0, 0).expect("midnight"))
        .earliest()
    else {
        return Ok(());
    };
    let (midnight, current) = (start.timestamp_millis(), now.timestamp_millis());
    let needed = store.read(|tx| {
        let state = tx
            .get_json::<State>(Table::Checkpoints, KEY, 1)?
            .unwrap_or_default();
        if skip(state.last, midnight, current)
            || state
                .alarm
                .is_some_and(|(day, due)| day == midnight && current < due)
        {
            return Ok(false);
        }
        Ok(abprops::property_value_in(tx, 0x7d26)?.unwrap_or(0) != 0)
    })?;
    if needed {
        store.write(|tx| dispatch(tx, expected, midnight, current).map(|_| ()))?;
    }
    Ok(())
}

fn dispatch(
    tx: &mut WriteTx<'_>,
    expected: &[u8; 32],
    midnight: i64,
    current: i64,
) -> Result<bool> {
    let account = AccountRecord::load_in_write(tx)?;
    if account.is_none()
        || account_authority::fingerprint(tx.generation(), account.as_ref())? != *expected
        || abprops::property_value_in_write(tx, 0x7d26)?.unwrap_or(0) == 0
    {
        return Ok(false);
    }
    let mut state = tx
        .get_json::<State>(Table::Checkpoints, KEY, 1)?
        .unwrap_or_default();
    if skip(state.last, midnight, current) {
        return Ok(false);
    }
    // Djp.A01 0058..0076, 00c2..00d8 and 2L8.A02: random seconds below 0x1599.
    let due = match state.alarm {
        Some((day, due)) if day == midnight => due,
        _ => {
            let bound = abprops::property_value_in_write(tx, 0x1599)?.unwrap_or(0);
            let seconds = if bound > 0 {
                rand::random_range(0..bound)
            } else {
                0
            };
            let due = midnight.saturating_add(i64::from(seconds) * 1000);
            state.alarm = Some((midnight, due));
            tx.put_json(Table::Checkpoints, KEY, 1, &state)?;
            due
        }
    };
    if current < due {
        return Ok(false);
    }
    PollCheckpoint::cleanup_pending_votes(tx)?;
    // Djp.A08 032e..0348 records wall time after dispatch, independently
    // of the corrected clock used by CeD to compute retention.
    state.last = Some(current);
    state.catchup = None;
    state.alarm = None;
    tx.put_json(Table::Checkpoints, KEY, 1, &state)?;
    Ok(true)
}

#[cfg(feature = "comparison-client")]
pub(crate) mod offline {
    use super::*;
    use tokio::time::{Duration, Instant};

    // Djp.A00 0088..00dc keeps a positive remaining delay below 900000 ms.
    const WINDOW: i64 = 900_000;
    fn delay(saved: Option<i64>, current: i64) -> i64 {
        saved
            .and_then(|t| t.checked_sub(current))
            .filter(|d| (1..WINDOW).contains(d))
            .unwrap_or(WINDOW)
    }

    pub(crate) struct Catchup {
        pub(crate) due: Instant,
        owner: Option<[u8; 32]>,
    }
    impl Catchup {
        pub(crate) fn arm(store: &ProtocolStore) -> Self {
            let (owner, ms) = match prepare(store) {
                Ok(Some((owner, ms))) => (Some(owner), ms),
                Ok(None) => (None, WINDOW),
                Err(_) => {
                    tracing::warn!("pending poll alarm deferred");
                    (None, WINDOW)
                }
            };
            Self {
                due: Instant::now() + Duration::from_millis(ms as u64),
                owner,
            }
        }
        pub(crate) fn fire(self, store: &ProtocolStore) {
            if let Some(expected) = self.owner {
                Schedule::default().tick(store, &expected);
            }
        }
    }

    fn prepare(store: &ProtocolStore) -> Result<Option<([u8; 32], i64)>> {
        let now = Local::now();
        let Some(start) = Local
            .from_local_datetime(&now.date_naive().and_hms_opt(0, 0, 0).expect("midnight"))
            .earliest()
        else {
            return Ok(None);
        };
        let (midnight, current) = (start.timestamp_millis(), now.timestamp_millis());
        let enabled = store.read(|tx| {
            Ok(abprops::property_value_in(tx, 0x7d26)?.unwrap_or(0) != 0
                && !skip(
                    tx.get_json::<State>(Table::Checkpoints, KEY, 1)?
                        .and_then(|s| s.last),
                    midnight,
                    current,
                ))
        })?;
        if !enabled {
            // Keep status maintenance independent of the pending-vote gate.
            // The existing disconnected timer wakes after WINDOW either way.
            return store.read(|tx| {
                let Some(account) = AccountRecord::load(tx)?.filter(AccountRecord::is_registered)
                else {
                    return Ok(None);
                };
                Ok(Some((
                    account_authority::fingerprint(tx.generation(), Some(&account))?,
                    WINDOW,
                )))
            });
        }
        store.write(|tx| {
            let Some(account) =
                AccountRecord::load_in_write(tx)?.filter(AccountRecord::is_registered)
            else {
                return Ok(None);
            };
            let owner = account_authority::fingerprint(tx.generation(), Some(&account))?;
            let mut state = tx
                .get_json::<State>(Table::Checkpoints, KEY, 1)?
                .unwrap_or_default();
            if skip(state.last, midnight, current)
                || abprops::property_value_in_write(tx, 0x7d26)?.unwrap_or(0) == 0
            {
                return Ok(None);
            }
            let ms = delay(state.catchup, current);
            if ms == WINDOW {
                state.catchup = Some(current.saturating_add(ms));
                tx.put_json(Table::Checkpoints, KEY, 1, &state)?;
            }
            Ok(Some((owner, ms)))
        })
    }

    #[test]
    fn catchup_reuses_only_a_near_future_alarm() {
        for (saved, expected) in [
            (None, WINDOW),
            (Some(9), WINDOW),
            (Some(10), WINDOW),
            (Some(11), 1),
            (Some(WINDOW + 9), WINDOW - 1),
            (Some(WINDOW + 10), WINDOW),
            (Some(i64::MAX), WINDOW),
        ] {
            assert_eq!(delay(saved, 10), expected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        binary::Node,
        model::ids::AccountId,
        store::{MasterKey, OpenOptions, StaticKeySource},
        transport::actions,
    };
    #[test]
    fn daily_guard_uses_midnight_and_six_hour_boundary() {
        assert!(!skip(None, DAY, DAY));
        assert!(skip(Some(DAY), DAY, DAY + DAY - 1));
        assert!(skip(Some(DAY + 1), DAY, DAY));
        assert!(skip(Some(DAY - 1), DAY, DAY + 21_599_998));
        assert!(!skip(Some(DAY - 1), DAY, DAY + 21_599_999));
        assert!(!skip(Some(2 * DAY), DAY, DAY));
    }

    #[test]
    fn poll_daily_admission_survives_restart_and_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let open = || {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("daily.redb"),
                account_id: AccountId::new("daily").unwrap(),
                create: true,
                key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                    [20; 32],
                ))),
            })
            .unwrap()
        };
        let store = open();
        let account = AccountRecord::default();
        store.write(|tx| account.save(tx)).unwrap();
        let expected = account_authority::fingerprint(store.generation(), Some(&account)).unwrap();
        assert!(!store.write(|tx| dispatch(tx, &expected, DAY, DAY)).unwrap());
        let id = abprops::queue(&store).unwrap();
        actions::reserve_pending(&store).unwrap();
        let reply = Node::new("iq")
            .attr("id", id)
            .attr("type", "result")
            .children(vec![Node::new("props").attr("hash", "h").children(
                vec![Node::new("prop").attr("config_code","32038").attr("config_value","1")],
            )]);
        assert!(actions::record_reply(&store, &reply).unwrap());
        assert!(!store.write(|tx| dispatch(tx, &[1; 32], DAY, DAY)).unwrap());
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    KEY,
                    1,
                    &State {
                        last: None,
                        catchup: None,
                        alarm: Some((DAY, DAY + 1000)),
                    },
                )
            })
            .unwrap();
        assert!(
            !store
                .write(|tx| dispatch(tx, &expected, DAY, DAY + 999))
                .unwrap()
        );
        let aborted: Result<()> = store.write(|tx| {
            assert!(dispatch(tx, &expected, DAY, DAY + 1000)?);
            Err(crate::Error::Cancelled)
        });
        assert!(aborted.is_err());
        assert!(
            store
                .write(|tx| dispatch(tx, &expected, DAY, DAY + 1000))
                .unwrap()
        );
        drop(store);
        let store = open();
        assert!(
            !store
                .write(|tx| dispatch(tx, &expected, DAY, DAY + 1001))
                .unwrap()
        );
        assert!(
            store
                .write(|tx| dispatch(tx, &expected, 2 * DAY, 2 * DAY))
                .unwrap()
        );
        Schedule::default().tick(&store, &expected);
        let last = store
            .read(|tx| tx.get_json::<State>(Table::Checkpoints, KEY, 1))
            .unwrap()
            .unwrap()
            .last
            .unwrap();
        assert!(last > 2 * DAY);
        Schedule::default().tick(&store, &expected);
        assert_eq!(
            store
                .read(|tx| tx.get_json::<State>(Table::Checkpoints, KEY, 1))
                .unwrap()
                .unwrap()
                .last,
            Some(last)
        );
    }
}
