//! Android 2.26.43.72 08q constructor, A01 and A00. Network acquisition is separate.
use super::{CONFIRMED_KEY, ConfirmedClock, context, resolve};
use crate::{
    Result,
    model::time::Timestamp,
    store::{ProtocolStore, ReadTx, Table},
};
use serde::{Deserialize, Serialize};

const KEY: &[u8] = b"clock-ntp-offset-v1";
#[derive(Serialize, Deserialize)]
struct Sample {
    wall: i64,
    offset: i64,
    epoch: Option<[u8; 16]>,
    base: Option<i64>,
}

impl Sample {
    fn new(wall: i64, offset: i64, epoch: Option<[u8; 16]>, elapsed: Option<i64>) -> Self {
        // 08q.A01 0012..0028 uses NTP minus local, opposite the server offset.
        Self {
            wall,
            offset,
            epoch,
            base: elapsed.map(|e| wall.wrapping_add(offset).wrapping_sub(e)),
        }
    }
    fn now(
        &self,
        opened: (i64, Option<i64>),
        current: (Option<[u8; 16]>, Option<i64>),
    ) -> Option<i64> {
        let (epoch, elapsed) = current;
        let base = if epoch.is_some() && epoch == self.epoch {
            self.base?
        } else {
            // 08q.<init> 0066..0098 tests absolute age once, at construction.
            let (wall, start) = opened;
            if self.wall <= 0 || wall.wrapping_sub(self.wall).wrapping_abs() >= 86_400_000 {
                return None;
            }
            wall.wrapping_add(self.offset).wrapping_sub(start?)
        };
        // 08q.A00 0008..0020 treats a zero baseline as unavailable.
        (base != 0).then_some(base.wrapping_add(elapsed?))
    }
}

/// Save a fresh trusted host NTP measurement in milliseconds (NTP minus local).
/// This does not contact a server or change the confirmed messaging clock.
pub fn record_ntp_offset(store: &ProtocolStore, offset_ms: i64) -> Result<()> {
    store.write(|tx| save(tx, offset_ms))
}
pub(super) fn save(tx: &mut crate::store::WriteTx<'_>, offset_ms: i64) -> Result<()> {
    let wall = Timestamp::now().0;
    let (epoch, elapsed) = context();
    tx.put_json(
        Table::Checkpoints,
        KEY,
        1,
        &Sample::new(wall, offset_ms, epoch, elapsed),
    )
}

pub(super) fn read(tx: &ReadTx<'_>) -> Result<Option<i64>> {
    Ok(tx
        .get_json::<Sample>(Table::Checkpoints, KEY, 1)?
        .and_then(|s| s.now(tx.clock_opened(), context())))
}

/// Status time uses the NTP baseline, then confirmed server time, then local wall time.
pub fn status_now(tx: &ReadTx<'_>, local_ms: i64) -> Result<i64> {
    if let Some(now) = read(tx)? {
        return Ok(now);
    }
    let value = tx.get_json::<ConfirmedClock>(Table::Checkpoints, CONFIRMED_KEY, 1)?;
    let (epoch, elapsed) = context();
    Ok(value.map_or(local_ms, |v| resolve(&v, local_ms, epoch, elapsed).0))
}

#[cfg(any(
    test,
    all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    )
))]
pub(in crate::transport) fn status_now_in_write(
    tx: &crate::store::WriteTx<'_>,
    local_ms: i64,
) -> Result<i64> {
    if let Some(now) = tx
        .get_json::<Sample>(Table::Checkpoints, KEY, 1)?
        .and_then(|s| s.now(tx.clock_opened(), context()))
    {
        return Ok(now);
    }
    super::a04_now_in_write(tx, local_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ntp_cache_age_is_checked_only_at_start() {
        let epoch = Some([1; 16]);
        let next = Some([2; 16]);
        let wall = 200_000_000;
        let s = Sample::new(wall, -400, epoch, Some(90));
        assert_eq!(s.now((0, None), (epoch, Some(190))), Some(wall - 300));
        for delta in [-86_400_000, 86_400_000] {
            assert_eq!(s.now((wall + delta, Some(90)), (next, Some(190))), None);
            let start = wall + delta - delta.signum();
            assert_eq!(
                s.now((start, Some(90)), (next, Some(90_000_090))),
                Some(start - 400 + 90_000_000)
            );
        }
        assert_eq!(
            Sample::new(100, -10, epoch, Some(90)).now((100, Some(90)), (epoch, Some(92))),
            None
        );
        assert_eq!(
            Sample::new(0, 1, epoch, Some(90)).now((100, Some(90)), (next, Some(92))),
            None
        );
        assert_eq!(s.now((wall, Some(90)), (epoch, None)), None);
    }
    #[test]
    fn ntp_status_clock_is_separate_from_confirmed_server_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::tests::open(&dir);
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    CONFIRMED_KEY,
                    1,
                    &ConfirmedClock {
                        source: super::super::ConfirmedSource::ServerPing,
                        client_server_diff_ms: 1000,
                        elapsed_base_ms: None,
                        process_epoch: None,
                    },
                )
            })
            .unwrap();
        assert_eq!(store.read(|tx| status_now(tx, 5000)).unwrap(), 4000);
        record_ntp_offset(&store, 2500).unwrap();
        let active = context().1.is_some();
        assert_eq!(
            super::super::inspect(&store).unwrap().status_ntp_active,
            active
        );
        drop(store);
        let store = super::super::tests::open(&dir);
        assert_eq!(
            store.read(|tx| super::super::server_now(tx, 5000)).unwrap(),
            Some(4000)
        );
        assert_eq!(
            store
                .write(|tx| super::super::a04_now_in_write(tx, 5000))
                .unwrap(),
            4000
        );
        for now in [
            store.read(|tx| status_now(tx, 5000)).unwrap(),
            store.write(|tx| status_now_in_write(tx, 5000)).unwrap(),
        ] {
            if active {
                assert!(now > 1_000_000_000_000)
            } else {
                assert_eq!(now, 4000)
            }
        }
    }
}
