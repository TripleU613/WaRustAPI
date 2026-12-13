//! Android 2.26.43.72 call history clock conversion.
use super::CallHistoryRow;

/// Clock samples in milliseconds. The caller supplies both wall readings
/// because Android reads the clock a second time on the fallback path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CallClock {
    /// System.currentTimeMillis at 08q.A06 entry.
    pub wall_ms: i64,
    /// SystemClock.elapsedRealtime at 08q.A00 entry.
    pub elapsed_ms: i64,
    /// 08q.A03, zero when unavailable.
    pub primary_base_ms: i64,
    /// 08q.A04, zero when unavailable.
    pub secondary_base_ms: i64,
    /// Later System.currentTimeMillis reading in 08q.A00.
    pub fallback_wall_ms: i64,
    /// 08q.A02 subtracted from the fallback wall clock.
    pub wall_offset_ms: i64,
}

impl std::fmt::Debug for CallClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallClock([redacted])")
    }
}

impl CallClock {
    /// Reproduce 08q.A00 with Java signed long arithmetic.
    pub fn reference_ms(self) -> i64 {
        // 0008..0032 checks for zero, so negative bases are valid.
        if self.primary_base_ms != 0 {
            self.primary_base_ms.wrapping_add(self.elapsed_ms)
        } else if self.secondary_base_ms != 0 {
            self.secondary_base_ms.wrapping_add(self.elapsed_ms)
        } else {
            // 0032..0042 samples the wall clock again.
            self.fallback_wall_ms.wrapping_sub(self.wall_offset_ms)
        }
    }
}

/// Redacted timestamp choice passed to CallLogActivityViewModel.A05.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallTimeSource {
    /// A05 00f4 reads the stored timestamp directly.
    SavedLink,
    /// A05 03ac calls 08q.A06.
    Adjusted,
}

impl CallHistoryRow {
    /// Report the selected clock path without disclosing a timestamp.
    pub fn time_source(&self) -> Option<CallTimeSource> {
        self.timestamp_ms?;
        Some(
            if self
                .local
                .as_ref()
                .is_some_and(|details| details.call_link.is_some())
            {
                CallTimeSource::SavedLink
            } else {
                CallTimeSource::Adjusted
            },
        )
    }

    /// Return the timestamp supplied to FCa. Only nonlinks require a clock.
    pub fn display_timestamp_ms(&self, clock: Option<CallClock>) -> Option<i64> {
        let saved = self.timestamp_ms?;
        match self.time_source()? {
            CallTimeSource::SavedLink => Some(saved),
            CallTimeSource::Adjusted => {
                let clock = clock?;
                // 08q.A06 0000..0016 adds the first wall sample then
                // subtracts A00. DEX long operations wrap on overflow.
                Some(
                    saved
                        .wrapping_add(clock.wall_ms)
                        .wrapping_sub(clock.reference_ms()),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey, LocalCallLink};
    use super::*;

    #[test]
    fn call_clock_distinguishes_bases_wall_samples_and_links() {
        let mut row = CallHistoryColumns::default().project(
            CallHistoryKey {
                call_id: "fixture".into(),
                user: "12345@lid".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        );
        row.timestamp_ms = Some(123);
        let mut c = CallClock {
            wall_ms: 1000,
            elapsed_ms: 100,
            primary_base_ms: 800,
            secondary_base_ms: -50,
            fallback_wall_ms: 1003,
            wall_offset_ms: 40,
        };
        assert_eq!(format!("{c:?}"), "CallClock([redacted])");
        assert_eq!(row.time_source(), Some(CallTimeSource::Adjusted));
        assert_eq!(row.display_timestamp_ms(None), None);
        assert_eq!(row.display_timestamp_ms(Some(c)), Some(223));
        c.primary_base_ms = 0;
        assert_eq!(row.display_timestamp_ms(Some(c)), Some(1073));
        c.secondary_base_ms = 0;
        assert_eq!(row.display_timestamp_ms(Some(c)), Some(160));
        c.primary_base_ms = i64::MAX;
        c.elapsed_ms = 1;
        assert_eq!(c.reference_ms(), i64::MIN);
        row.timestamp_ms = Some(i64::MAX);
        assert_eq!(row.display_timestamp_ms(Some(c)), Some(999));
        row.local.as_mut().unwrap().call_link = Some(LocalCallLink {
            row_id: 1,
            creator: None,
        });
        assert_eq!(row.time_source(), Some(CallTimeSource::SavedLink));
        assert_eq!(row.display_timestamp_ms(None), Some(i64::MAX));
        assert_eq!(row.display_timestamp_ms(Some(c)), Some(i64::MAX));
        row.timestamp_ms = None;
        assert_eq!(row.time_source(), None);
        assert_eq!(row.display_timestamp_ms(Some(c)), None);
    }
}
