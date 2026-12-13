//! Android 2.26.43.72 local reminder decisions after event lookup.
use serde::{Deserialize, Serialize};

/// Resolved event reminder fields shared by both checks.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reminder {
    start_ms: i64,
    has_reminder: bool,
    offset_sec: i64,
}

/// First decision reached, without event timestamps or identifiers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Scheduling disabled by Android property 0x559c.
    Disabled,
    /// Event canceled before alarm handling.
    Canceled,
    /// Reminder flag absent or offset not positive.
    Inactive,
    /// Alarm time is at or before the scheduling clock.
    TriggerNotFuture,
    /// Eligible for scheduling at this stage.
    Schedule,
    /// Alarm arrived outside the grace window.
    TooLate,
    /// Event start has passed on the second clock read.
    Started,
    /// Chat notifications suppressed.
    Muted,
    /// Chat archived.
    Archived,
    /// Later notification checks still apply.
    Continue,
}

impl Reminder {
    fn trigger(&self) -> Option<i64> {
        // LX/8Tu.A05 and LX/8bm.run use Java long arithmetic.
        (self.has_reminder && self.offset_sec > 0).then(|| {
            self.start_ms
                .wrapping_sub(self.offset_sec.wrapping_mul(1000))
        })
    }
    pub(super) fn schedule(&self, enabled: bool, now: i64) -> Decision {
        if !enabled {
            return Decision::Disabled;
        }
        match self.trigger() {
            None => Decision::Inactive,
            Some(t) if t <= now => Decision::TriggerNotFuture,
            Some(_) => Decision::Schedule,
        }
    }
    pub(super) fn fire(
        &self,
        canceled: bool,
        now: i64,
        start_check: i64,
        muted: bool,
        archived: bool,
    ) -> Decision {
        // LX/8bm.<clinit> converts eleven minutes to milliseconds.
        const GRACE_MS: i64 = 11 * 60 * 1000;
        if canceled {
            return Decision::Canceled;
        }
        let Some(t) = self.trigger() else {
            return Decision::Inactive;
        };
        if now > t.wrapping_add(GRACE_MS) {
            Decision::TooLate
        } else if start_check > self.start_ms {
            Decision::Started
        } else if muted {
            Decision::Muted
        } else if archived {
            Decision::Archived
        } else {
            Decision::Continue
        }
    }
}

impl std::fmt::Debug for Reminder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reminder([redacted])")
    }
}
