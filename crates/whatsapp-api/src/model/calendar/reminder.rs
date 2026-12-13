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
    /// Start alarm outside the symmetric eleven-minute window.
    OutsideWindow,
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
        } else {
            chat_check(muted, archived)
        }
    }
}

// LX/8bm.<clinit> and LX/8bn.<clinit> both convert eleven minutes.
const GRACE_MS: i64 = 11 * 60 * 1000;

fn chat_check(muted: bool, archived: bool) -> Decision {
    if muted {
        Decision::Muted
    } else if archived {
        Decision::Archived
    } else {
        Decision::Continue
    }
}

pub(super) fn start_fire(
    start: i64,
    now: i64,
    canceled: bool,
    muted: bool,
    archived: bool,
) -> Decision {
    // LX/8bn.run 0070–0096 uses Java Math.abs(long), including MIN_VALUE.
    if canceled {
        Decision::Canceled
    } else if start.wrapping_sub(now).wrapping_abs() > GRACE_MS {
        Decision::OutsideWindow
    } else {
        chat_check(muted, archived)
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

impl Response {
    fn allowed(&self) -> bool {
        use super::Attendance;
        match self.attendance {
            Some(Attendance::Going | Attendance::Maybe) => true,
            Some(Attendance::NotGoing) => false,
            // LX/8dg.invoke 190a and 193a read property 0x520d.
            Some(Attendance::Unknown) | None => self.include_unknown,
        }
    }
}

impl Candidate {
    fn elapsed(&self, clock_ms: i64) -> bool {
        // LX/89h.A0A uses end when present and permits equality.
        self.end_ms.unwrap_or(self.event.start_ms) < clock_ms
    }
}

impl Change {
    fn previous(&self) -> Option<&Reminder> {
        match self {
            Self::Remove { previous } | Self::Edit { previous, .. } => Some(previous),
            Self::Add { .. } | Self::AttendanceUpdate { .. } => None,
        }
    }

    fn next(&self) -> Option<(&Candidate, Option<&Response>)> {
        match self {
            Self::Remove { .. } => None,
            Self::Edit {
                current, incoming, ..
            }
            | Self::Add { current, incoming } => Some((current, incoming.as_ref())),
            Self::AttendanceUpdate { current, response } => Some((current, Some(response))),
        }
    }

    // LX/8dD.invoke cases 5 and 6 cancel on a negative RSVP only for C4O.
    fn declined(&self) -> Decision {
        if matches!(self, Self::AttendanceUpdate { .. }) {
            Decision::CancelCurrent
        } else {
            Decision::Skip
        }
    }

    pub(super) fn start(&self, clock_ms: i64) -> super::CalendarResult {
        // LX/8Tu.C4X and C4j call A01 for the original start regardless of A09.
        let cancel_previous = self.previous().is_some();
        let decision = self.next().map(|(c, r)| {
            // LX/8Tu.A08 and A03 check elapsed time. A06 uses A01 directly
            // without the reminder feature, cancellation or offset guards.
            if c.elapsed(clock_ms) {
                Decision::Elapsed
            } else if r.is_none_or(Response::allowed) {
                Decision::Schedule
            } else {
                self.declined()
            }
        });
        super::CalendarResult::StartChange {
            cancel_previous,
            decision,
        }
    }

    pub(super) fn evaluate(&self, enabled: bool) -> super::CalendarResult {
        // LX/8Tu.A02 checks the old flag and offset independently of the replacement.
        let cancel_previous = enabled && self.previous().is_some_and(|e| e.trigger().is_some());
        let decision = self.next().map(|(c, r)| {
            if !enabled {
                return Decision::Disabled;
            }
            if c.elapsed(c.eligibility_ms) {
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
            if r.is_none_or(Response::allowed) {
                c.event.schedule(enabled, c.schedule_ms)
            } else {
                self.declined()
            }
        });
        super::CalendarResult::ReminderChange {
            cancel_previous,
            decision,
        }
    }
}

/// Settings resolved at notification time, independent of alarm creation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayContext {
    sdk_int: i32,
    channel_capable: bool,
    channel_present: bool,
    incoming: Option<Response>,
}

/// Source of the channel argument passed to the notification helper.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Empty argument on older Android releases or unsupported settings.
    Empty,
    /// Existing chat channel, including a non-null empty ID.
    Chat,
    /// Android's other_notifications@1 fallback.
    Other,
}

/// Result of channel selection and the last attendance check.
#[derive(Debug, Serialize)]
pub struct Display {
    channel: Channel,
    invoke_display: bool,
}

pub(super) fn display(decision: &Decision, context: Option<&DisplayContext>) -> Option<Display> {
    if !matches!(decision, Decision::Continue) {
        return None;
    }
    let ctx = context?;
    // LX/8bn.run 00ce and LX/8bm.run 0106 call LX/00c.A02 (SDK >= 26).
    // LX/1dS.A0F falls back only on null, not an empty channel string.
    let channel = if ctx.sdk_int < 26 || !ctx.channel_capable {
        Channel::Empty
    } else if ctx.channel_present {
        Channel::Chat
    } else {
        Channel::Other
    };
    // LX/8dM.invoke 0038 and 0118 gate A00 on a fresh LX/87y.A01 response.
    Some(Display {
        channel,
        invoke_display: ctx.incoming.as_ref().is_none_or(Response::allowed),
    })
}
