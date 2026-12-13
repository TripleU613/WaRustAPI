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
    /// Local journal counterpart of Android 1fD.A03 when the original is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_event_id: Option<super::ids::EventId>,
    /// Base wire ID of a matching acknowledged status posted by this account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_post_id: Option<MessageId>,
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
    /// Matching incoming status journal event at projection time, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_event_id: Option<super::ids::EventId>,
    /// Base wire ID of a matching acknowledged status posted by this account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_post_id: Option<MessageId>,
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

/// Inert invite category from Android 2.26.43.72 EBD and FWj.A06.
/// This sender claim does not establish group membership or link validity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusInviteGroupType {
    /// Explicit default or an unmapped value reaching the reader.
    Default,
    /// Parent group.
    Parent,
    /// Subgroup.
    Sub,
    /// Default subgroup.
    DefaultSub,
}

/// Inert display metadata only. Presence does not authenticate an image.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusPreviewImage {
    /// Android signed width, including explicit zero.
    pub width: Option<i32>,
    /// Android signed height, including explicit zero.
    pub height: Option<i32>,
    /// Sender's key timestamp converted from seconds to milliseconds.
    pub key_timestamp_ms: Option<i64>,
    /// Encrypted hash field was present.
    pub has_encrypted_hash: bool,
    /// Media key field was present.
    pub has_media_key: bool,
}

impl std::fmt::Debug for StatusPreviewImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusPreviewImage([redacted])")
    }
}

/// Private presentation metadata for a text status.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusPreview {
    /// Explicit style, including a sender-selected automatic layout.
    pub layout: Option<PreviewLayout>,
    /// Present only when the matched text is recognized in the body.
    pub link: Option<StatusLink>,
    /// Remote thumbnail metadata, independent of the inline image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_thumbnail: Option<StatusPreviewImage>,
    /// Separate favicon metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<StatusPreviewImage>,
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
    /// Optional V2 invite category. Absent in older journal entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_group_type: Option<StatusInviteGroupType>,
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
    /// Whether the Android list metadata branch applies at projection time.
    /// Absent for older journal entries. Never confers access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_metadata_applied: Option<bool>,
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
    /// Android DiB.66 on a group route. Absent for status broadcasts and older records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_group_status: bool,
    /// Declared origin and ordered status credits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<Box<StatusAttribution>>,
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

/// Android status context category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusSource {
    /// Android Image category.
    Image,
    /// Android Video category.
    Video,
    /// Android Gif category.
    Gif,
    /// Android Audio category.
    Audio,
    /// Android Text category.
    Text,
    /// Android StandaloneMusic category.
    StandaloneMusic,
}

/// Android status context category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusOrigin {
    /// Android None category.
    None,
    /// Android ResharedFromMention category.
    ResharedFromMention,
    /// Android ResharedFromPost category.
    ResharedFromPost,
    /// Android ResharedManyTimes category.
    ResharedManyTimes,
    /// Android ForwardedFromStatus category.
    ForwardedFromStatus,
}

/// Private status provenance. No author, membership or URL is verified.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusAttribution {
    /// Android EBc reshare category.
    pub origin: Option<StatusOrigin>,
    /// Android EBn source medium.
    pub source: Option<StatusSource>,
    /// Declared group status bit, including explicit false.
    pub group: Option<bool>,
    /// Display credits in sender order.
    pub credits: Vec<StatusCredit>,
}
/// Sender-declared display credit. Source codes are specific to each variant.
/// URLs remain inert and identifiers never control routing.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusCredit {
    /// Android Reshare attribution.
    Reshare {
        /// Declared source.
        source: i32,
        /// Declared duration.
        duration: i32,
        /// Declared channel jid.
        channel_jid: String,
        /// Declared channel message id.
        channel_message_id: i32,
        /// Declared multiple.
        multiple: bool,
    },
    /// Android ExternalShare attribution.
    ExternalShare {
        /// Declared action url.
        action_url: String,
        /// Declared source.
        source: i32,
        /// Declared duration.
        duration: i32,
        /// Declared fallback url.
        fallback_url: String,
    },
    /// Android Music attribution.
    Music {
        /// Declared author name.
        author_name: String,
        /// Declared song id.
        song_id: String,
        /// Declared title.
        title: String,
        /// Declared author.
        author: String,
        /// Declared artist attribution.
        artist_attribution: String,
        /// Declared explicit.
        explicit: bool,
    },
    /// Android GroupStatus attribution.
    GroupStatus {
        /// Declared author jid.
        author_jid: String,
    },
    /// Android Rl attribution.
    Rl {
        /// Declared source.
        source: i32,
    },
    /// Android AiCreated attribution.
    AiCreated {
        /// Declared source.
        source: i32,
    },
    /// Android Layouts attribution.
    Layouts,
    /// Android NewsletterStatus attribution.
    NewsletterStatus,
    /// Android CloseSharing attribution.
    CloseSharing,
    /// Android UsernameStatus attribution.
    UsernameStatus,
}
impl std::fmt::Debug for StatusCredit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusCredit([redacted])")
    }
}
impl std::fmt::Debug for StatusAttribution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusAttribution([redacted])")
    }
}
