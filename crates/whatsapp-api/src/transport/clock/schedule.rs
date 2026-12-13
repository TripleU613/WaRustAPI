//! Android 2.26.43.72 Eoc.A05, Djl.A00 and NtpSyncWorker.A0D.
use super::acquire;
use crate::{Result, store::ProtocolStore, transport::abprops};
use tokio::time::{Duration, Instant, Interval, MissedTickBehavior, interval_at};

// Eoc.A05 0098..00d0 passes interval and flex to Km7.A01. The alarm
// branch at 0258..0270 starts one interval after setup.
const PERIOD: Duration = Duration::from_millis(43_200_000);
const FLEX: Duration = Duration::from_millis(21_600_000);

fn timer(work_manager: bool) -> Interval {
    // Choose the beginning of each allowed window in a running listener.
    let first = if work_manager { PERIOD - FLEX } else { PERIOD };
    let mut timer = interval_at(Instant::now() + first, PERIOD);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    timer
}

/// Run the NTP worker for a listener until dropped or account ownership changes.
/// The caller chooses the UDP host. Failures wait for the next scheduled tick.
pub async fn run_ntp_schedule(store: &ProtocolStore, host: &str) -> Result<()> {
    let expected = acquire::owner(store)?;
    // Eoc.A05 003a..004e checks property 0xaa. Missing uses the alarm path.
    let work = store.read(|tx| Ok(abprops::property_value_in(tx, 170)?.unwrap_or(0) != 0))?;
    drive(work, || async {
        if acquire::owner(store)? != expected {
            return Ok(false);
        }
        if acquire::sync_for(store, host, 123, expected).await.is_err() {
            tracing::warn!("NTP sync deferred until next scheduled interval");
        }
        Ok(true)
    })
    .await
}

async fn drive<F: Future<Output = Result<bool>>>(
    work: bool,
    mut attempt: impl FnMut() -> F,
) -> Result<()> {
    let mut ticks = timer(work);
    // Eoc.A05 0274..0286 invokes Djl.A00 after WorkManager setup.
    if work && !attempt().await? {
        return Ok(());
    }
    loop {
        ticks.tick().await;
        if !attempt().await? {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(start_paused = true)]
    async fn ntp_schedule_initial_period_and_cancellation() {
        for work in [false, true] {
            let count = std::cell::Cell::new(0);
            let start = Instant::now();
            let done = drive(work, || {
                count.set(count.get() + 1);
                std::future::ready(Ok(count.get() < 3))
            });
            tokio::pin!(done);
            tokio::select! {
                biased;
                _=&mut done=>panic!("ended early"),
                _=tokio::time::sleep(Duration::from_millis(1))=>{}
            }
            assert_eq!(count.get(), i32::from(work));
            done.await.unwrap();
            assert_eq!(
                Instant::now() - start,
                if work { PERIOD * 2 - FLEX } else { PERIOD * 3 }
            );
        }
        let calls = std::cell::Cell::new(0);
        {
            let task = drive(false, || {
                calls.set(calls.get() + 1);
                std::future::ready(Ok(true))
            });
            tokio::pin!(task);
            tokio::select! {
                _=&mut task=>panic!("ended early"),
                _=tokio::time::sleep(FLEX)=>{}
            }
        }
        tokio::time::advance(PERIOD * 4).await;
        assert_eq!(calls.get(), 0);
    }
    #[tokio::test(start_paused = true)]
    async fn ntp_schedule_skips_missed_intervals() {
        let mut ticks = timer(false);
        tokio::time::advance(PERIOD * 4 + FLEX).await;
        ticks.tick().await;
        let now = Instant::now();
        ticks.tick().await;
        assert_eq!(Instant::now() - now, PERIOD - FLEX);
    }
}
