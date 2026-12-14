//! Domain model: identifiers, addresses, messages, receipts and send types.
//!
//! Identifiers are newtypes (docs/design/README.md section 9). A contact identifier is not a
//! phone number, and a cryptographic session belongs to a [`ids::DeviceAddress`],
//! never to a human-readable contact.

pub mod album;
pub mod annotation;
pub mod calendar;
pub mod call_log;
pub mod call_orientation;
pub mod channel_status;
pub mod dimensions;
pub mod ids;
pub mod image_qr;
pub mod jid;
/// Received list menus and product groups.
pub mod menu;
pub mod message;
mod notification_text;
pub mod phone;
pub mod poll_results;
pub mod preview;
pub mod progressive;
pub mod receipt;
pub mod send;
pub mod status_notification;
pub mod status_privacy;
pub mod status_ranking;
pub mod sticker_pack;
pub mod time;
pub mod video;
pub mod voice_seek;
pub mod voice_segments;
pub mod waveform;

pub use ids::{
    AccountGeneration, AccountId, ChatId, ClientRequestId, ContactId, DeviceAddress, DeviceIndex,
    EventCursor, EventId, GroupId, LocalMessageId, MessageId,
};
pub use jid::{Jid, JidKind, Server};
pub use message::{
    Direction, Message, MessageContent, MessageKey, MessageRef, MessageUpdate, UnsupportedMessage,
};
pub use phone::PhoneNumber;
pub use receipt::{Receipt, ReceiptKind};
pub use send::{
    AttemptProgress, DeliveryFact, DeliveryFactKind, SendRequest, SendStatus, SendTicket,
};
pub use time::Timestamp;
