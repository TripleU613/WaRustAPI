//! Private Android event snapshots and invitations.
mod label;
pub use label::{DateLocale, SummaryAction};
mod reminder;
use super::message::{Degrees, LocationThumbnail};
pub use reminder::{
    Change as ReminderChange, Decision as ReminderDecision, Display, DisplayContext, Reminder,
};
use serde::{Deserialize, Serialize};
/// Android EC5 status before local membership overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvitationStatus {
    /// Android status 0.
    Unknown,
    /// Android status 1.
    Active,
    /// Android status 2.
    Canceled,
    /// Android status 3.
    Suspended,
    /// Android status 4.
    Deleted,
    /// Android status 5.
    LeftEvent,
    /// Android status 6.
    RemovedFromInviteList,
}
/// Received Android event.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    /// Name.
    pub name: String,
    /// Description.
    pub description: Option<String>,
    /// Wire cancellation flag, independent of invitation status.
    pub canceled: bool,
    /// Start time in milliseconds.
    pub start_ms: i64,
    /// End time in milliseconds.
    pub end_ms: Option<i64>,
    /// Private location, possibly labels only.
    pub location: Option<EventLocation>,
    /// Inert sender-supplied join link.
    pub join_link: Option<String>,
    /// Whether extra guests are allowed.
    pub extra_guests_allowed: Option<bool>,
    /// Whether this event represents a scheduled call.
    pub scheduled_call: Option<bool>,
    /// Sender reminder flag.
    pub has_reminder: Option<bool>,
    /// Reminder offset in seconds.
    pub reminder_offset_sec: Option<i64>,
}
impl std::fmt::Debug for CalendarEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CalendarEvent([redacted])")
    }
}
/// Event location with a coordinate pair or text labels.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventLocation {
    /// Latitude.
    pub latitude: Option<Degrees<90>>,
    /// Longitude.
    pub longitude: Option<Degrees<180>>,
    /// Name.
    pub name: Option<String>,
    /// Address.
    pub address: Option<String>,
}
impl std::fmt::Debug for EventLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventLocation([redacted])")
    }
}
/// Received event invitation.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventInvitation {
    /// Event identifier.
    pub id: String,
    /// Title.
    pub title: String,
    /// Caption.
    pub caption: String,
    /// Status interpreted from the invitation enum before runtime overrides.
    pub status: InvitationStatus,
    /// Original status number.
    pub status_code: Option<i32>,
    /// Wire cancellation flag, independent of invitation status.
    pub canceled: Option<bool>,
    /// Positive unconverted invitation start value.
    pub start: Option<i64>,
    /// Positive unconverted invitation end value.
    pub end: Option<i64>,
    /// Sender update time in microseconds.
    pub last_updated_usec: i64,
    /// Inert sender-supplied call link.
    pub call_link: Option<String>,
    /// Cover image handle.
    pub cover_image_handle: Option<String>,
    /// Location name.
    pub location_name: Option<String>,
    /// Optional signature-checked preview.
    pub thumbnail: Option<LocationThumbnail>,
}
impl std::fmt::Debug for EventInvitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventInvitation([redacted])")
    }
}

/// Private event cover metadata.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventCover {
    /// Sealed reference bound to the original inbox record.
    pub reference: super::message::MediaReference,
    /// Display caption.
    pub caption: Option<String>,
}
impl std::fmt::Debug for EventCover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventCover([redacted])")
    }
}

/// Android EBC response before any attendance aggregation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Attendance {
    /// Missing or unrecognized value.
    Unknown,
    /// Attending.
    Going,
    /// Declined.
    NotGoing,
    /// Tentative.
    Maybe,
}
/// Authenticated event reply, retained independently from the original event.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventResponse {
    /// Parent ID in the envelope chat.
    pub event_id: super::ids::MessageId,
    /// Authenticated parent author.
    pub creator: String,
    /// Interpreted response.
    pub attendance: Attendance,
    /// Sender timestamp in milliseconds.
    pub timestamp_ms: i64,
    /// Nonnegative additional guest count.
    pub extra_guests: i32,
}
impl std::fmt::Debug for EventResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventResponse([redacted])")
    }
}

pub(crate) fn trim_label(s: &str) -> &str {
    // Android 2.26.43.72 0Cf.A0R and 0Fv.A01 use Java space or whitespace.
    s.trim_matches(|c: char| {
        (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
    })
}

impl InvitationStatus {
    pub(crate) fn from_code(code: Option<i32>) -> Self {
        // EC5.forNumber and FPi.CR7 0080–00d4. Field 7 is independent.
        match code {
            Some(1) => Self::Active,
            Some(2) => Self::Canceled,
            Some(3) => Self::Suspended,
            Some(4) => Self::Deleted,
            Some(5) => Self::LeftEvent,
            Some(6) => Self::RemovedFromInviteList,
            _ => Self::Unknown,
        }
    }
}

/// Resolved inputs for Android's event text, reminder or invitation checks.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CalendarPreview {
    /// Default English plain event summary in LX/1ac.A00.
    EventSummary {
        /// Private name, never echoed.
        event_name: String,
        /// Supplied LX/09F.BVC result for the selected identity.
        is_self: bool,
        /// Action and any date inputs.
        action: SummaryAction,
    },
    /// Start notification after successful event and chat lookup.
    StartFire {
        /// Event start in milliseconds.
        start_ms: i64,
        /// Adjusted clock in milliseconds.
        now_ms: i64,
        /// Event cancellation.
        canceled: bool,
        /// Chat notification suppression.
        muted: bool,
        /// Chat archive flag.
        archived: bool,
        /// Optional settings and fresh RSVP after initial checks.
        display: Option<DisplayContext>,
    },
    /// Event start alarm, independent of advance reminders.
    StartChange {
        /// Adjusted clock at the start alarm eligibility check.
        now_ms: i64,
        /// Event change with resolved attendance.
        change: ReminderChange,
    },
    /// Preview a reminder lifecycle callback.
    ReminderChange {
        /// Resolved property 0x559c.
        enabled: bool,
        /// Supplied event change.
        change: ReminderChange,
    },
    /// LX/8Tu.A05 after caller eligibility checks.
    ReminderSchedule {
        /// Event reminder inputs.
        event: Reminder,
        /// Resolved property 0x559c.
        enabled: bool,
        /// Adjusted clock in milliseconds.
        now_ms: i64,
    },
    /// Initial LX/8bm.run checks after event and chat lookup.
    ReminderFire {
        /// Event reminder inputs.
        event: Reminder,
        /// Current cancellation flag.
        canceled: bool,
        /// Adjusted clock at the grace check.
        now_ms: i64,
        /// Separate clock at the event start check.
        start_check_ms: i64,
        /// Resolved notification suppression.
        muted: bool,
        /// Current chat state.
        archived: bool,
        /// Optional settings and fresh RSVP after initial checks.
        display: Option<DisplayContext>,
    },
    /// FOx.CR7 text checks only. The preview never returns the supplied text.
    EventText {
        /// Optional event name to validate.
        name: Option<String>,
        /// Description if present.
        description: Option<String>,
        /// Location name if present.
        location_name: Option<String>,
        /// Location address if present.
        address: Option<String>,
        /// Resolved property 0x183f.
        name_limit: i32,
        /// Resolved property 0x1840.
        detail_limit: i32,
    },
    /// FPi.CR7 status after resolving parser context.
    Invitation {
        /// Resolved property 0x67fa.
        feature_level: i32,
        /// Original EC5 value.
        status_code: Option<i32>,
        /// F2D.A0W.
        history_sync: bool,
        /// Whether F2D.A0C is non-null.
        bundle_sender_context: bool,
    },
}

impl std::fmt::Debug for CalendarPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CalendarPreview([redacted])")
    }
}

/// Redacted results of the selected checks.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CalendarResult {
    /// Redacted plain event summary metadata.
    EventSummary {
        /// Selected Android resource, absent for a bare name.
        resource_id: Option<&'static str>,
        /// Final UTF-16 units including calendar prefix.
        kept_utf16: usize,
        /// Whether the earlier 1,024-unit limit was crossed.
        shortened: bool,
        /// Whether the cut split a surrogate pair.
        split_surrogate: bool,
    },
    /// Initial checks for a start notification.
    StartFire {
        /// First outcome before display processing.
        decision: ReminderDecision,
        /// Present when display settings were provided and initial checks passed.
        #[serde(skip_serializing_if = "Option::is_none")]
        display: Option<Display>,
    },
    /// Event start alarm requests only.
    StartChange {
        /// Whether to cancel the original start alarm.
        cancel_previous: bool,
        /// Replacement action, absent on removal.
        decision: Option<ReminderDecision>,
    },
    /// Ordered reminder effects for one callback.
    ReminderChange {
        /// Whether to request cancellation of the original reminder first.
        cancel_previous: bool,
        /// New decision, absent for removal.
        decision: Option<ReminderDecision>,
    },
    /// Local alarm decision only.
    Reminder {
        /// First matching outcome.
        decision: ReminderDecision,
        /// Present when display settings were provided and initial checks passed.
        #[serde(skip_serializing_if = "Option::is_none")]
        display: Option<Display>,
    },
    /// First failed text check in Android order.
    EventText {
        /// EpW check number or null if all text checks pass.
        failed_check: Option<u8>,
    },
    /// Original status and context-dependent display value.
    Invitation {
        /// Status before context overrides.
        original: InvitationStatus,
        /// None if the invitation feature is disabled.
        displayed: Option<InvitationStatus>,
    },
}

impl CalendarPreview {
    /// Apply the resolved Android 2.26.43.72 checks offline.
    pub fn evaluate(&self) -> CalendarResult {
        match self {
            Self::EventSummary {
                event_name,
                is_self,
                action,
            } => action.evaluate(event_name, *is_self),
            Self::StartFire {
                start_ms,
                now_ms,
                canceled,
                muted,
                archived,
                display,
            } => {
                let decision =
                    reminder::start_fire(*start_ms, *now_ms, *canceled, *muted, *archived);
                CalendarResult::StartFire {
                    display: reminder::display(
                        &decision,
                        display.as_ref(),
                        reminder::NotificationKind::Start,
                    ),
                    decision,
                }
            }
            Self::StartChange { now_ms, change } => change.start(*now_ms),
            Self::ReminderChange { enabled, change } => change.evaluate(*enabled),
            Self::ReminderSchedule {
                event,
                enabled,
                now_ms,
            } => CalendarResult::Reminder {
                decision: event.schedule(*enabled, *now_ms),
                display: None,
            },
            Self::ReminderFire {
                event,
                canceled,
                now_ms,
                start_check_ms,
                muted,
                archived,
                display,
            } => {
                let decision = event.fire(*canceled, *now_ms, *start_check_ms, *muted, *archived);
                CalendarResult::Reminder {
                    display: reminder::display(
                        &decision,
                        display.as_ref(),
                        reminder::NotificationKind::Reminder(event),
                    ),
                    decision,
                }
            }
            Self::Invitation {
                feature_level,
                status_code,
                history_sync,
                bundle_sender_context,
            } => {
                let original = InvitationStatus::from_code(*status_code);
                // FPi.CR7 0150–0170 calls 7gG.A00 for bundled history sync.
                let hidden = *history_sync
                    && *bundle_sender_context
                    && matches!(
                        original,
                        InvitationStatus::Deleted
                            | InvitationStatus::LeftEvent
                            | InvitationStatus::RemovedFromInviteList
                    );
                CalendarResult::Invitation {
                    original,
                    displayed: (*feature_level >= 2).then_some(if hidden {
                        InvitationStatus::Unknown
                    } else {
                        original
                    }),
                }
            }
            Self::EventText {
                name,
                description,
                location_name,
                address,
                name_limit,
                detail_limit,
            } => {
                // FOx.CR7 0054–008c, 0134–017a and 02ce–0378 compare
                // trimmed String.length() in UTF-16 code units.
                let over =
                    |s: &str, limit: i32| limit < 0 || s.encode_utf16().count() > limit as usize;
                let name = name.as_deref().map(trim_label).unwrap_or_default();
                let failed_check = if name.is_empty() || over(name, *name_limit) {
                    Some(28)
                } else {
                    [(description, 22), (location_name, 23), (address, 24)]
                        .into_iter()
                        .find_map(|(text, code)| {
                            text.as_deref()
                                .is_some_and(|v| over(trim_label(v), *detail_limit))
                                .then_some(code)
                        })
                };
                CalendarResult::EventText { failed_check }
            }
        }
    }
}
