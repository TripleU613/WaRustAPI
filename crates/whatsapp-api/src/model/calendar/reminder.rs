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
    /// Event end (or start if absent) has passed.
    Elapsed,
    /// Event state failed the Android identity check.
    Ineligible,
    /// Attendance callback requests cancellation.
    CancelCurrent,
    /// Attendance callback takes no action.
    Skip,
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

/// Local inputs to LX/8Tu.A07 and A04 after event lookup.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    event: Reminder,
    end_ms: Option<i64>,
    canceled: bool,
    eligible_state: bool,
    eligibility_ms: i64,
    schedule_ms: i64,
}

/// LX/8dg.invoke case 42 uses the first matching local attendance entry.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    attendance: Option<super::Attendance>,
    include_unknown: bool,
}

/// A single event callback. Feature settings are assumed stable during it.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// LX/8Tu.C4j for one removed event.
    Remove {
        /// Event before removal.
        previous: Reminder,
    },
    /// LX/8Tu.C4X for a pair of event messages.
    Edit {
        /// Original event.
        previous: Reminder,
        /// Replacement event.
        current: Candidate,
        /// Absent for a locally authored event.
        incoming: Option<Response>,
    },
    /// LX/8Tu.A07 for an event without replacement.
    Add {
        /// Newly available event.
        current: Candidate,
        /// Absent for a locally authored event.
        incoming: Option<Response>,
    },
    /// LX/8Tu.C4O update code 41.
    AttendanceUpdate {
        /// Current event.
        current: Candidate,
        /// Resolved RSVP lookup.
        response: Response,
    },
}

impl Change {
    pub(super) fn evaluate(&self, enabled: bool) -> super::CalendarResult {
        use super::Attendance;
        let (previous, next) = match self {
            Self::Remove { previous } => (Some(previous), None),
            Self::Edit {
                previous,
                current,
                incoming,
            } => (Some(previous), Some((current, incoming.as_ref()))),
            Self::Add { current, incoming } => (None, Some((current, incoming.as_ref()))),
            Self::AttendanceUpdate { current, response } => (None, Some((current, Some(response)))),
        };
        // LX/8Tu.A02 checks the old flag and offset independently of the replacement.
        let cancel_previous = enabled && previous.is_some_and(|e| e.trigger().is_some());
        let decision = next.map(|(c, r)| {
            if !enabled {
                return Decision::Disabled;
            }
            // LX/89h.A0A uses end when present and permits equality.
            if c.end_ms.unwrap_or(c.event.start_ms) < c.eligibility_ms {
                return Decision::Elapsed;
            }
            if c.canceled {
                return Decision::Canceled;
            }
            // LX/8Tu.A04 and A07 require 7M3.A03 == 02X.A00.
            if !c.eligible_state {
                return Decision::Ineligible;
            }
            if c.event.trigger().is_none() {
                return Decision::Inactive;
            }
            let allowed = match r {
                None => true,
                Some(response) => match response.attendance {
                    Some(Attendance::Going | Attendance::Maybe) => true,
                    Some(Attendance::NotGoing) => false,
                    // LX/8dg.invoke 190a and 193a read property 0x520d.
                    Some(Attendance::Unknown) | None => response.include_unknown,
                },
            };
            if allowed {
                c.event.schedule(enabled, c.schedule_ms)
            }
            // LX/8dD.invoke case 5 only requests cancellation for C4O.
            else if matches!(self, Self::AttendanceUpdate { .. }) {
                Decision::CancelCurrent
            } else {
                Decision::Skip
            }
        });
        super::CalendarResult::ReminderChange {
            cancel_previous,
            decision,
        }
    }
}
