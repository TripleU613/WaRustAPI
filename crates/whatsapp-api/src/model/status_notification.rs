//! Private Android status notification events.
use super::ids::MessageId;
use serde::{Deserialize, Serialize};

/// Android EBf notification category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusNotificationKind {
    /// Present but unspecified or unrecognized category.
    Unknown,
    /// A response to an Add Yours prompt.
    AddYours,
    /// Status reshare.
    Reshare,
    /// Reshared answer to a question.
    QuestionAnswerReshare,
    /// Reply to a group status.
    GroupStatusReply,
}

/// A claimed reference in the status feed, independent of the delivery chat.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusReference {
    /// Status message identifier.
    pub id: MessageId,
    /// Authorship relative to the current account, when attributable.
    pub from_account: Option<bool>,
    /// User-level participant claim, when supplied and parseable.
    pub participant: Option<String>,
}
impl std::fmt::Debug for StatusReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusReference([redacted])")
    }
}

/// Two status references. Neither requires locally available content.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusNotification {
    /// Relationship reported in this notification.
    pub kind: StatusNotificationKind,
    /// Earlier status.
    pub original: StatusReference,
    /// Responding status.
    pub response: StatusReference,
}
impl std::fmt::Debug for StatusNotification {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusNotification([redacted])")
    }
}

/// Android E9r interaction category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickerInteractionKind {
    /// Unspecified or unrecognized category.
    Unknown,
    /// Reaction to the referenced sticker.
    Reaction,
}

/// Private sticker interaction without any implied change to the target.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusStickerInteraction {
    /// Referenced message, scoped to the delivery chat or status feed.
    pub target: super::message::MessageKey,
    /// Claimed author of the referenced message.
    pub participant: Option<String>,
    /// Opaque Android sticker identifier.
    pub sticker_key: String,
    /// Reported interaction category.
    pub kind: StickerInteractionKind,
}
impl std::fmt::Debug for StatusStickerInteraction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusStickerInteraction([redacted])")
    }
}

/// Private Android question answer carried by a quoted status.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotedStatusAnswer {
    /// Original status under the quoting sender, distinct from the reply target.
    pub original: StatusReference,
    /// Sender-provided answer, possibly empty.
    pub text: String,
    /// Bounded JPEG or PNG preview when recognized.
    pub thumbnail: Option<super::message::LocationThumbnail>,
}
impl std::fmt::Debug for QuotedStatusAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuotedStatusAnswer([redacted])")
    }
}

/// Sender-selected Android status link layout (EBF).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewLayout {
    /// Select automatically.
    Auto,
    /// Compact layout.
    Compact,
    /// Full layout.
    Full,
    /// Immersive layout.
    Immersive,
}

/// Android extended text preview type (EBp).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewKind {
    /// No specialized presentation.
    None,
    /// Video link.
    Video,
    /// Placeholder card.
    Placeholder,
    /// Image link.
    Image,
    /// Payment link.
    PaymentLinks,
    /// Profile link.
    Profile,
}

/// Private presentation of a link in a text status.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusPreview {
    /// Explicit style, including a sender-selected automatic layout.
    pub layout: Option<PreviewLayout>,
    /// Present only when the matched text is recognized in the body.
    pub link: Option<StatusLink>,
}

/// Inert sender claims. No remote resource is resolved.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusLink {
    /// Exact substring from the message.
    pub matched_text: String,
    /// Sender-provided card title.
    pub title: Option<String>,
    /// Sender-provided card description.
    pub description: Option<String>,
    /// Preview type when present.
    pub kind: Option<PreviewKind>,
    /// Bounded inline image.
    pub thumbnail: Option<super::message::LocationThumbnail>,
}
impl std::fmt::Debug for StatusLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusLink([redacted])")
    }
}
impl std::fmt::Debug for StatusPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusPreview([redacted])")
    }
}

/// EB9 audience categories. These declarations never confer access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusAudienceKind {
    /// Missing or unrecognized category.
    Unknown,
    /// Close friends.
    CloseFriends,
    /// Named list.
    CustomList,
    /// Organization.
    Organization,
}
/// Private status audience description supplied by the sender.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusAudience {
    /// Audience category.
    pub kind: StatusAudienceKind,
    /// Optional list name.
    pub list_name: Option<String>,
    /// Optional list emoji.
    pub list_emoji: Option<String>,
    /// Optional organization identifier.
    pub org_id: Option<String>,
}
/// Sender-supplied status metadata, independent of link presentation.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusContext {
    /// Ranking version as read by Android.
    pub ranking_version: Option<i32>,
    /// Poster status identifier, never used as a lookup key.
    pub poster_status_id: Option<String>,
    /// Declared audience, without any membership inference.
    pub audience: Option<StatusAudience>,
}
impl std::fmt::Debug for StatusContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusContext([redacted])")
    }
}
impl std::fmt::Debug for StatusAudience {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusAudience([redacted])")
    }
}
