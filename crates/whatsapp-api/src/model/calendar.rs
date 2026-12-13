//! Private Android event snapshots and invitations.
use super::message::{Degrees, LocationThumbnail};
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
