//! Android 2.26.43.72 Eoc.A05, Km7.A00 and LbA.A00.
use super::acquire;
use crate::{
    Result,
    model::time::Timestamp,
    session::AccountRecord,
    store::{ProtocolStore, Table, WriteTx},
    transport::{abprops, account_authority},
};
use serde::{Deserialize, Serialize};
use tokio::time::Duration;

// Eoc.A05 0098..00d0 passes interval and flex to Km7.A01. The alarm
// branch at 0258..0270 starts one interval after setup.
const PERIOD: i64 = 43_200_000;
const FLEX: i64 = 21_600_000;
const KEY: &[u8] = b"ntp-periodic-work-v1";

#[derive(Serialize, Deserialize)]
struct Schedule {
    owner: [u8; 32],
    work: bool,
    wall_due: i64,
    elapsed_due: Option<([u8; 16], i64)>,
}

#[derive(Clone, Copy)]
struct Now {
    wall: i64,
    elapsed: Option<([u8; 16], i64)>,
}
impl Now {
    fn sample() -> Self {
        let (epoch, elapsed) = super::context();
        Self {
            wall: Timestamp::now().0,
            elapsed: epoch.zip(elapsed),
        }
    }
}

impl Schedule {
    fn remaining(&self, now: Now) -> i64 {
        if let (Some((epoch, due)), Some((current, t))) = (self.elapsed_due, now.elapsed)
            && epoch == current
        {
            return due.saturating_sub(t).min(PERIOD);
        }
        // A restart invalidates the elapsed origin. Bound backwards wall jumps.
        self.wall_due.saturating_sub(now.wall).min(PERIOD)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Step {
    run: bool,
    wait_ms: i64,
}

// A local equivalent of named periodic work. Claim a due interval before UDP
// so duplicate listeners and restarts cannot both dispatch the same interval.
fn claim(tx: &mut WriteTx<'_>, owner: [u8; 32], work: bool, now: Now) -> Result<Option<Step>> {
    if account_authority::fingerprint(tx.generation(), AccountRecord::load_in_write(tx)?.as_ref())?
        != owner
    {
        return Ok(None);
    }
    let previous = tx
        .get_json::<Schedule>(Table::Checkpoints, KEY, 1)?
        .filter(|s| s.owner == owner && s.work == work);
    let step = if let Some(old) = previous {
        let remaining = old.remaining(now);
        if remaining > 0 {
            if old.elapsed_due.map(|v| v.0) == now.elapsed.map(|v| v.0)
                && old.wall_due.saturating_sub(now.wall) <= PERIOD
            {
                return Ok(Some(Step {
                    run: false,
                    wait_ms: remaining,
                }));
            }
            Step {
                run: false,
                wait_ms: remaining,
            }
        } else {
            // LbA.A00 008a..0090 uses the full interval after the first
            // work period. Repeating alarms retain their original phase.
            Step {
                run: true,
                wait_ms: if work {
                    PERIOD
                } else {
                    PERIOD - remaining.saturating_neg().rem_euclid(PERIOD)
                },
            }
        }
    } else {
        // Eoc.A05 0274..0286 starts Djl.A00 immediately on work setup.
        // LbA.A00 006c..0088 adds interval minus flex for period zero.
        Step {
            run: work,
            wait_ms: if work { PERIOD - FLEX } else { PERIOD },
        }
    };
    tx.put_json(
        Table::Checkpoints,
        KEY,
        1,
        &Schedule {
            owner,
            work,
            wall_due: now.wall.saturating_add(step.wait_ms),
            elapsed_due: now
                .elapsed
                .map(|(epoch, t)| (epoch, t.saturating_add(step.wait_ms))),
        },
    )?;
    Ok(Some(step))
}

pub(super) fn inspect(tx: &crate::store::ReadTx<'_>) -> Result<&'static str> {
    let Some(saved) = tx.get_json::<Schedule>(Table::Checkpoints, KEY, 1)? else {
        return Ok("absent");
    };
    if saved.owner
        != account_authority::fingerprint(tx.generation(), AccountRecord::load(tx)?.as_ref())?
    {
        return Ok("absent");
    }
    let work = abprops::property_value_in(tx, 170)?.unwrap_or(0) != 0;
    Ok(if saved.work != work {
        "mode_changed"
    } else if saved.remaining(Now::sample()) <= 0 {
        "due"
    } else {
        "waiting"
    })
}

/// Run opt-in NTP synchronization until dropped or account ownership changes.
/// Reopening resumes the saved schedule. The caller supplies the host each time.
pub async fn run_ntp_schedule(store: &ProtocolStore, host: &str) -> Result<()> {
    let expected = acquire::owner(store)?;
    loop {
        let step = store.write(|tx| {
            // Eoc.A05 003a..004e checks property 0xaa. Missing uses the alarm path.
            let work = abprops::property_value_in_write(tx, 170)?.unwrap_or(0) != 0;
            claim(tx, expected, work, Now::sample())
        })?;
        let Some(step) = step else { return Ok(()) };
        let wake = tokio::time::Instant::now() + Duration::from_millis(step.wait_ms as u64);
        if step.run && acquire::sync_for(store, host, 123, expected).await.is_err() {
            tracing::warn!("NTP sync deferred until next scheduled interval");
        }
        tokio::time::sleep_until(wake).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now(ms: i64) -> Now {
        Now {
            wall: ms,
            elapsed: Some(([1; 16], ms)),
        }
    }
    #[test]
    fn ntp_schedule_reopen_deadlines_and_coalescing() {
        for work in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let store = super::super::tests::open(&dir);
            let owner = acquire::owner(&store).unwrap();
            let step = |store: &ProtocolStore, t| {
                store
                    .write(|tx| claim(tx, owner, work, t))
                    .unwrap()
                    .unwrap()
            };
            let first = if work { PERIOD - FLEX } else { PERIOD };
            assert_eq!(
                step(&store, now(0)),
                Step {
                    run: work,
                    wait_ms: first
                }
            );
            assert_eq!(
                step(&store, now(0)),
                Step {
                    run: false,
                    wait_ms: first
                }
            );
            drop(store);
            let store = super::super::tests::open(&dir);
            let restart = |wall| Now {
                wall,
                elapsed: Some(([2; 16], wall + 100)),
            };
            assert_eq!(
                step(&store, restart(first - 1)),
                Step {
                    run: false,
                    wait_ms: 1
                }
            );
            assert_eq!(
                step(&store, restart(first)),
                Step {
                    run: true,
                    wait_ms: PERIOD
                }
            );
            drop(store);
            let store = super::super::tests::open(&dir);
            let late = first + PERIOD * 4 + FLEX;
            let next = if work { PERIOD } else { PERIOD - FLEX };
            assert_eq!(
                step(&store, restart(late)),
                Step {
                    run: true,
                    wait_ms: next
                }
            );
            assert_eq!(
                step(&store, restart(late)),
                Step {
                    run: false,
                    wait_ms: next
                }
            );
        }
    }
    #[test]
    fn ntp_schedule_ownership_mode_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::tests::open(&dir);
        let owner = acquire::owner(&store).unwrap();
        store
            .write(|tx| {
                assert!(!claim(tx, owner, false, now(0))?.unwrap().run);
                assert!(claim(tx, owner, true, now(1))?.unwrap().run);
                let shifted = Now {
                    wall: PERIOD * 2,
                    ..now(2)
                };
                assert_eq!(claim(tx, owner, true, shifted)?.unwrap().wait_ms, FLEX - 1);
                Ok(())
            })
            .unwrap();
        let rollback: Result<()> = store.write(|tx| {
            assert!(claim(tx, owner, true, now(FLEX + 1))?.unwrap().run);
            Err(crate::Error::invalid("test", "rollback"))
        });
        assert!(rollback.is_err());
        store
            .write(|tx| {
                assert!(claim(tx, owner, true, now(FLEX + 1))?.unwrap().run);
                AccountRecord::default().save(tx)?;
                assert_eq!(claim(tx, owner, true, now(PERIOD * 2))?, None);
                Ok(())
            })
            .unwrap();
    }
    #[tokio::test(start_paused = true)]
    async fn ntp_schedule_cancellation_keeps_alarm_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::tests::open(&dir);
        {
            let task = run_ntp_schedule(&store, "127.0.0.1");
            tokio::pin!(task);
            tokio::select! {
                biased;
                _=&mut task=>panic!("ended early"),
                _=tokio::time::sleep(Duration::from_secs(1))=>{}
            }
        }
        let due = || {
            store
                .read(|tx| tx.get_json::<Schedule>(Table::Checkpoints, KEY, 1))
                .unwrap()
                .unwrap()
                .wall_due
        };
        let before = due();
        assert_eq!(store.read(inspect).unwrap(), "waiting");
        assert_eq!(
            super::super::inspect(&store).unwrap().ntp_schedule,
            "waiting"
        );
        tokio::time::advance(Duration::from_secs(86_400)).await;
        assert_eq!(due(), before);
    }
}
