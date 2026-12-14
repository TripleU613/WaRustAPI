//! Messages as a tagged domain enum with an explicit `Unsupported` form
//! (docs/design/README.md section 9).

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use super::ids::{ChatId, DeviceAddress, MessageId};
use super::time::Timestamp;

/// Sender expectations. Missing counts are distinct from zero.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    /// Wire caption.
    pub caption: Option<String>,
    /// Declared image count.
    pub expected_images: Option<u32>,
    /// Declared video count.
    pub expected_videos: Option<u32>,
}
impl std::fmt::Debug for Album {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Album([redacted])")
    }
}

/// Private Android group invitation.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupInvitation {
    /// Target group JID.
    pub group: String,
    /// Private invite code.
    pub code: String,
    /// Unconverted invite expiration, independent of message expiry.
    pub expiration: i64,
    /// Group name limited to 500 UTF-16 units.
    pub name: String,
    /// Sender caption.
    pub caption: String,
    /// Whether the target is a parent group.
    pub parent: bool,
    /// Optional signature-checked preview.
    pub thumbnail: Option<LocationThumbnail>,
}
impl std::fmt::Debug for GroupInvitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupInvitation([redacted])")
    }
}

/// Direction of a message relative to our account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Direction {
    /// Sent by this account.
    Outgoing,
    /// Received from another party.
    Incoming,
}

/// Composite logical message key. Message IDs are not assumed globally unique.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MessageKey {
    /// The chat the message belongs to.
    pub chat: ChatId,
    /// The sending device, when known. `None` for our own outgoing messages
    /// before the sending device is fixed.
    pub sender: Option<DeviceAddress>,
    /// Direction relative to this account.
    pub direction: Direction,
    /// Wire identifier.
    pub id: MessageId,
}

/// A reference to another message (reply target, reaction target, edit target).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MessageRef {
    /// Key of the referenced message.
    pub key: MessageKey,
}

/// Media kind for already-encoded content (docs/design/README.md section 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    /// Still image.
    Image,
    /// Video.
    Video,
    /// Audio / voice note.
    Audio,
    /// Document.
    Document,
    /// Sticker.
    Sticker,
}

/// Verified same-chat, same-author album membership at projection time.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumLink {
    /// ID of the saved album header in the enclosing message's chat.
    pub parent_id: MessageId,
    /// Raw Android association index, with no ordering guarantee.
    pub message_index: Option<i32>,
}
impl std::fmt::Debug for AlbumLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AlbumLink([redacted])")
    }
}

/// An opaque, encrypted-at-rest media reference. The plaintext structure is
/// profile-specific and only materialized inside the media module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaReference {
    /// The source requires spoiler presentation. Older ordinary records omit it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoiler: bool,
    /// Receive-only association. Absent in older records and outgoing references.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<Box<AlbumLink>>,
    /// Encrypted reference envelope (see `store::envelope`).
    pub sealed: Bytes,
    /// Declared media kind.
    pub kind: MediaKind,
    /// Declared MIME type (label only).
    pub mime_type: String,
    /// Declared plaintext length, if known.
    pub length: Option<u64>,
}

/// Sender-supplied question and response embedded in a reply.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotedQuestion {
    /// Optional Android Dd6 identifier, independent of stanza IDs.
    pub server_id: Option<i32>,
    /// Question body or media caption.
    pub prompt: Option<String>,
    /// Original attachment type, without any keys or download selector.
    pub media: Option<MediaKind>,
    /// Text from the embedded question response.
    pub response: String,
}
impl std::fmt::Debug for QuotedQuestion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuotedQuestion([redacted])")
    }
}

/// Private question text with its original presentation and optional quote.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextQuestion {
    /// Question body.
    pub body: String,
    /// Referenced message, without the embedded body.
    pub quoted: Option<MessageRef>,
    /// Inner extended text presentation.
    pub style: crate::transport::quotes::TextStyle,
}
impl std::fmt::Debug for TextQuestion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TextQuestion([redacted])")
    }
}

/// Private reply to a question or status, as reported by its sender.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionAnswer {
    /// Original answer, without whitespace normalization.
    pub body: String,
    /// Scoped reference. Receipt does not prove the parent exists.
    pub target: MessageKey,
    /// Optional participant claim, separate from the authenticated sender.
    pub participant: Option<String>,
}
impl std::fmt::Debug for QuestionAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuestionAnswer([redacted])")
    }
}

/// Private content with an Android spoiler wrapper or context flag. Conceal until revealed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spoiler {
    /// Text and optional quote.
    Text {
        /// Concealed body.
        body: String,
        /// Original presentation.
        style: crate::transport::quotes::TextStyle,
        /// Optional parent.
        quoted: Option<MessageRef>,
    },
    /// Image, audio or video. No thumbnail or media bytes in the journal.
    Media {
        /// Account-bound reference.
        reference: MediaReference,
        /// Concealed caption.
        caption: Option<String>,
        /// Optional parent.
        quoted: Option<MessageRef>,
    },
}
impl std::fmt::Debug for Spoiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Spoiler([redacted])")
    }
}

/// Media carried by a question or a wrapped reply.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionMedia {
    /// Account-bound reference to the original wrapped message.
    pub reference: MediaReference,
    /// Optional image or video caption.
    pub caption: Option<String>,
    /// Optional parent message.
    pub quoted: Option<MessageRef>,
}
impl std::fmt::Debug for QuestionMedia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("QuestionMedia([redacted])")
    }
}

/// Domain message content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum MessageContent {
    /// Received Android text question. No reply is generated.
    Question(Box<TextQuestion>),
    /// Wrapped text reply to a question.
    QuestionReply(Box<TextQuestion>),
    /// A keyed question response.
    QuestionResponse(Box<QuestionAnswer>),
    /// A keyed answer to a status question.
    StatusQuestionAnswer(Box<QuestionAnswer>),
    /// Concealed text or attachment.
    Spoiler(Box<Spoiler>),
    /// Android question with a media attachment.
    MediaQuestion(Box<QuestionMedia>),
    /// Android question reply with a media attachment.
    MediaQuestionReply(Box<QuestionMedia>),
    /// Interaction with a sticker on a status.
    StatusStickerInteraction(Box<super::status_notification::StatusStickerInteraction>),
    /// Sender-reported relationship between two statuses.
    StatusNotification(Box<super::status_notification::StatusNotification>),
    /// Plain text (may quote another message).
    Text {
        /// Body text.
        body: String,
        /// Reply target, if any.
        quoted: Option<MessageRef>,
        /// Colour and font of a styled full-screen text status. Default (all
        /// `None`) for an ordinary chat message, which carries no styling.
        #[serde(default)]
        style: crate::transport::quotes::TextStyle,
    },
    /// Reaction to another message. `emoji == None` removes a reaction.
    Reaction {
        /// The reacted-to message.
        target: MessageRef,
        /// Emoji, or `None` for removal.
        emoji: Option<String>,
    },
    /// Edit of a previous message by the same sender.
    Edit {
        /// The edited message.
        target: MessageRef,
        /// Replacement content.
        replacement: Box<MessageContent>,
    },
    /// Revocation ("delete for everyone") of a previous message.
    Revoke {
        /// The revoked message.
        target: MessageRef,
    },
    /// A sender proposed an option for a saved Android poll.
    PollOptionAdded(Box<super::poll_results::PollAddition>),
    /// Received poll creation with Android-specific options or version.
    AndroidPoll {
        /// Private creation metadata.
        poll: Box<super::poll_results::AndroidPoll>,
        /// Optional quoted parent.
        quoted: Option<MessageRef>,
    },
    /// Totals reported by a sender, independent of local ballots.
    PollSnapshot {
        /// Ordered snapshot.
        snapshot: Box<super::poll_results::PollSnapshot>,
        /// Optional reply reference.
        quoted: Option<MessageRef>,
    },
    /// A wrapped option image. The wrapper alone identifies no poll.
    PollOptionImage {
        /// Account-bound image and caption.
        image: Box<super::poll_results::PollOptionImage>,
        /// Optional reply reference.
        quoted: Option<MessageRef>,
    },
    /// Authenticated calendar response.
    EventResponse(Box<super::calendar::EventResponse>),
    /// Received Android event cover. The wrapper alone identifies no event.
    EventCover {
        /// Account-bound image and caption.
        cover: Box<super::calendar::EventCover>,
        /// Optional reply reference.
        quoted: Option<MessageRef>,
    },
    /// Media with an already-encoded payload.
    Media {
        /// Media reference (encrypted at rest).
        reference: MediaReference,
        /// Optional caption.
        caption: Option<String>,
        /// Remote filename, treated strictly as a label.
        file_name: Option<String>,
        /// Reply target named by the media's contextInfo, if any. Omitted when
        /// absent, so existing records and intent hashes are unchanged.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quoted: Option<MessageRef>,
    },
    /// A poll (comparison `pollCreationMessageV3`).
    Poll {
        /// Poll question.
        name: String,
        /// Option names in wire order.
        options: Vec<String>,
        /// How many options a voter may select; `0` means no limit.
        selectable_count: u32,
    },
    /// This account's vote on a poll; `selected` holds option names.
    PollVote {
        /// The poll being voted on.
        target: MessageRef,
        /// Selected option names (empty retracts the vote).
        selected: Vec<String>,
    },
    /// A change to this chat's disappearing-message timer (comparison
    /// `protocolMessage` type `EPHEMERAL_SETTING`; docs/protocol/chat-actions.md §3).
    DisappearingTimer {
        /// New timer in seconds; `0` means off.
        seconds: u32,
    },
    /// A change to this chat's advanced privacy ("limit sharing") setting
    /// (comparison `protocolMessage` type `LIMIT_SHARING`/`ACP2_SETTING`;
    /// docs/protocol/chat-actions.md §5).
    ChatPrivacy {
        /// Whether sharing/forwarding out of the chat is limited.
        limited: bool,
    },
    /// Keep (or un-keep) a message in the chat despite its disappearing timer
    /// (comparison `keepInChatMessage`; docs/protocol/chat-actions.md §4).
    KeepInChat {
        /// The kept/un-kept message.
        target: MessageRef,
        /// `true` keeps the message for everyone; `false` undoes a keep.
        keep: bool,
    },
    /// Content the library cannot interpret for this profile.
    Unsupported(UnsupportedMessage),
    /// Incoming calendar metadata.
    CalendarEvent {
        /// Private sender data.
        event: Box<super::calendar::CalendarEvent>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Incoming calendar metadata.
    EventInvitation {
        /// Private sender data.
        event: Box<super::calendar::EventInvitation>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// An invitation to administer or follow a channel.
    ChannelInvitation {
        /// Private sender claims. Receipt never changes membership.
        invite: Box<ChannelInvitation>,
        /// Optional quoted message.
        quoted: Option<MessageRef>,
    },
    /// Inert invitation. Receipt does not change membership.
    GroupInvitation {
        /// Private invite details.
        invite: Box<GroupInvitation>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Sender-declared album header.
    Album {
        /// Private metadata, independent of received media.
        album: Box<Album>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received sticker pack manifest.
    StickerPack {
        /// Private metadata only.
        pack: Box<super::sticker_pack::StickerPack>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received order snapshot.
    Order {
        /// Private order metadata.
        order: Box<super::menu::Order>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received business catalog.
    Catalog {
        /// Private snapshot.
        catalog: Box<super::menu::Catalog>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received product.
    Product {
        /// Private sender data.
        product: Box<super::menu::ProductCard>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received carousel.
    Carousel {
        /// Private sender data.
        carousel: Box<super::menu::Carousel>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Incoming Android native-flow menu.
    InteractiveMenu {
        /// Private sender data.
        menu: Box<super::menu::InteractiveMenu>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received template display content.
    TemplateMenu {
        /// Private template data.
        menu: Box<super::menu::TemplateMenu>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received button choices.
    ButtonMenu {
        /// Private button metadata.
        menu: Box<super::menu::ButtonMenu>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received Android list menu.
    ListMenu {
        /// Ordered choices and optional product information.
        menu: Box<super::menu::ListMenu>,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Received template, list or button selection.
    Selection {
        /// Sender-supplied selection data.
        reply: SelectionReply,
        /// Optional parent reference.
        quoted: Option<MessageRef>,
    },
    /// Private call history reported by the sender.
    CallLog(Box<super::call_log::CallLog>),
    /// A request to share a phone number. No response is generated.
    PhoneNumberRequest {
        /// Optional quoted message.
        quoted: Option<MessageRef>,
    },
    /// A request for a location. No coordinates are shared automatically.
    LocationRequest {
        /// Optional quoted message.
        quoted: Option<MessageRef>,
    },
    /// A reported cancellation of a request, with no sharing-state mutation.
    LocationRequestCancelled(LocationCancellation),
    /// One received live-location message, with no freshness guarantee.
    LiveLocation {
        /// The point recorded in this message.
        snapshot: LiveLocationSnapshot,
        /// Optional quoted message.
        quoted: Option<MessageRef>,
    },
    /// A received static map pin. The optional link is untrusted text.
    Location {
        /// Coordinates and sender-provided labels.
        pin: LocationPin,
        /// Optional quoted message.
        quoted: Option<MessageRef>,
    },
    /// Incoming contact sharing. No address book mutation is implied.
    Contacts {
        /// Sender-provided strings, unverified and never parsed as commands.
        cards: SharedContacts,
        /// Optional quoted message reference.
        quoted: Option<MessageRef>,
    },
}

/// A finite geographic angle, bounded by the latitude or longitude limit.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "f64")]
pub struct Degrees<const LIMIT: u8>(f64);

impl<const LIMIT: u8> std::fmt::Debug for Degrees<LIMIT> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Degrees([redacted])")
    }
}

// Construction and deserialization both exclude NaN, so equality is reflexive.
impl<const LIMIT: u8> Eq for Degrees<LIMIT> {}

impl<const LIMIT: u8> TryFrom<f64> for Degrees<LIMIT> {
    type Error = &'static str;
    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if value.abs() <= f64::from(LIMIT) {
            Ok(Self(value))
        } else {
            Err("invalid geographic coordinate")
        }
    }
}

impl<const LIMIT: u8> Degrees<LIMIT> {
    /// Numeric value in degrees.
    pub fn value(self) -> f64 {
        self.0
    }
}

/// Untrusted inline preview with a recognized signature. Decoding is explicit and optional.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Bytes")]
pub struct LocationThumbnail(Bytes);

impl LocationThumbnail {
    /// Original wire bytes. A signature does not establish image validity.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for LocationThumbnail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocationThumbnail([redacted])")
    }
}

impl TryFrom<Bytes> for LocationThumbnail {
    type Error = &'static str;

    fn try_from(bytes: Bytes) -> Result<Self, Self::Error> {
        // APK 2.26.43.72 E2EThumbnailValidator.<clinit> and A02([BI).
        // The 64 KiB ceiling is local, matching our inbound envelope limit.
        if bytes.len() <= 65536
            && (bytes.starts_with(b"\xff\xd8\xff") || bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        {
            Ok(Self(bytes))
        } else {
            Err("unsupported location thumbnail")
        }
    }
}

/// Private Android channel invitation metadata.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInvitation {
    /// Channel address.
    pub channel: String,
    /// Display name, truncated to Android's code point limit.
    pub name: String,
    /// An admin invitation can omit the caption.
    pub caption: Option<String>,
    /// Present only for admin invitations, in milliseconds.
    pub admin_expiration_ms: Option<i64>,
    /// Optional bounded preview.
    pub thumbnail: Option<LocationThumbnail>,
}
impl std::fmt::Debug for ChannelInvitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChannelInvitation([redacted])")
    }
}

/// Android selection replies, without executing any associated action.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionReply {
    /// Native flow result, kept as untrusted message data.
    NativeFlow {
        /// Flow name.
        name: String,
        /// Original parameter text. No parsing or action is implied.
        params_json: String,
        /// Wire version.
        version: i32,
        /// Display body.
        text: String,
        /// Android EXTENSIONS_1 format. False denotes DEFAULT.
        extensions_1: bool,
    },
    /// Template button selection.
    Template {
        /// Selected identifier.
        id: String,
        /// Display label.
        text: String,
        /// Wire index.
        index: u32,
        /// Optional carousel card index.
        carousel: Option<u32>,
    },
    /// List selection.
    List {
        /// Display title.
        title: String,
        /// Display description.
        description: String,
        /// Selected row identifier.
        row_id: String,
        /// True for Android SINGLE_SELECT, false for UNKNOWN.
        single_select: bool,
    },
    /// Display-text button.
    Button {
        /// Selected identifier.
        id: String,
        /// Display label.
        text: String,
    },
}
impl std::fmt::Debug for SelectionReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SelectionReply([redacted])")
    }
}

/// Sender claims with an optional local link to the saved request.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationCancellation {
    /// Matching saved direct request at projection time. No sharing action is implied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_event_id: Option<super::ids::EventId>,
    /// APK-derived request key. This does not prove a matching message exists.
    /// Older journal entries predate this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Box<MessageKey>>,
    /// Request ID asserted by the sender.
    pub id: MessageId,
    /// Sender's perspective on authorship.
    pub from_me: Option<bool>,
    /// Raw remote identity claim.
    pub remote_jid: Option<String>,
    /// Raw participant claim.
    pub participant: Option<String>,
    /// Signed wire milliseconds, distinct from the envelope timestamp.
    pub sender_timestamp_ms: i64,
}

impl std::fmt::Debug for LocationCancellation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocationCancellation([redacted])")
    }
}

/// One private point from a live-location envelope. No tracking state is implied.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveLocationSnapshot {
    /// Latitude in degrees.
    pub latitude: Degrees<90>,
    /// Longitude in degrees.
    pub longitude: Degrees<180>,
    /// Sender-provided caption, including explicitly empty captions.
    pub caption: Option<String>,
    /// Android's signed protobuf sequence value, defaulting to zero.
    pub sequence: i64,
    /// Optional untrusted preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<LocationThumbnail>,
}

impl std::fmt::Debug for LiveLocationSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LiveLocationSnapshot([redacted])")
    }
}

/// Static location from an Android message. No link is opened.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationPin {
    /// Latitude in degrees.
    pub latitude: Degrees<90>,
    /// Longitude in degrees.
    pub longitude: Degrees<180>,
    /// Optional place name.
    pub name: Option<String>,
    /// Optional address.
    pub address: Option<String>,
    /// Optional sender-supplied URL, retained as opaque text.
    pub url: Option<String>,
    /// Optional untrusted map preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<LocationThumbnail>,
}

impl std::fmt::Debug for LocationPin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocationPin([redacted])")
    }
}

/// Android single contact and contacts array have different projections.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SharedContacts {
    /// One contact with independently optional fields.
    Single {
        /// Display label.
        display_name: Option<String>,
        /// Original vCard text.
        vcard: Option<String>,
        /// Sender's self-contact declaration.
        is_self_contact: Option<bool>,
    },
    /// Contact array in sender order.
    Bundle {
        /// Collection label.
        display_name: Option<String>,
        /// Up to 257 present vCards, including explicit empty strings.
        vcards: Vec<String>,
    },
}

impl std::fmt::Debug for SharedContacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedContacts([redacted])")
    }
}

/// A message whose type or encoding is not understood.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedMessage {
    /// A short hint about the type (for example a protobuf field number).
    pub type_hint: String,
    /// Bounded raw payload retained for later decoding. May be truncated;
    /// `truncated` records that.
    pub raw: Bytes,
    /// Whether `raw` was truncated to the configured bound.
    pub truncated: bool,
}

/// Disappearing-message and view-once indicators, preserved from the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct Ephemerality {
    /// Expiry timer in seconds, when the chat has disappearing messages.
    pub expiration_seconds: Option<u32>,
    /// Whether the content is view-once.
    pub view_once: bool,
}

/// A committed message in the domain model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Composite logical key.
    pub key: MessageKey,
    /// Server timestamp, if provided by the protocol.
    pub server_timestamp: Option<Timestamp>,
    /// Local observation time (always present).
    pub observed_at: Timestamp,
    /// Content.
    pub content: MessageContent,
    /// Unresolved sender declaration. Only a later journal header can
    /// establish membership. This never grants access to the parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_album: Option<Box<super::album::PendingAlbum>>,
    /// Private sender declarations for an admitted non-sticker attachment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_display: Option<Box<MediaDisplay>>,
    /// Private presentation fields for an admitted sticker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker_display: Option<Box<StickerDisplay>>,
    /// Sender-declared metadata on a status broadcast or group status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_context: Option<Box<super::status_notification::StatusContext>>,
    /// Link presentation attached to a text status, without fetching the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_preview: Option<Box<super::status_notification::StatusPreview>>,
    /// Sender-supplied partial selection, independent of the reply target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_text: Option<Box<SelectedText>>,
    /// Declared message features, independent of forwarding attribution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature_eligibilities: Option<Box<FeatureEligibilities>>,
    /// Sender-provided forwarding label and attribution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarding: Option<Box<Forwarding>>,
    /// Question and answer snapshot supplied with a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_question: Option<Box<QuotedQuestion>>,
    /// Sender-reported call in a text or media quote. This is not a local history record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_call: Option<Box<super::call_log::CallLog>>,
    /// A status answer carried by the quote inside a text or media reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_status: Option<Box<super::status_notification::QuotedStatusAnswer>>,
    /// Ephemerality indicators.
    pub ephemerality: Ephemerality,
}

/// A mutation applied to an existing message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageUpdate {
    /// The message that changed.
    pub key: MessageKey,
    /// The new content or state.
    pub change: MessageChange,
    /// Server timestamp of the change, if any.
    pub server_timestamp: Option<Timestamp>,
}

/// Kinds of message change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum MessageChange {
    /// Content replaced by an edit. Supported authenticated own-device updates
    /// retain the parent's key and stanza time; captions keep the original media reference.
    Edited(Box<MessageContent>),
    /// Reaction added, changed or removed by a device.
    Reaction {
        /// Reacting device.
        by: DeviceAddress,
        /// Emoji, or `None` for removal.
        emoji: Option<String>,
    },
    /// A vote on a poll, decrypted with the poll's message secret.
    PollVote {
        /// Voting device.
        by: DeviceAddress,
        /// Selected option names resolved from the poll; unknown hashes are
        /// reported in `unresolved` as lowercase hex.
        selected: Vec<String>,
        /// Selected option hashes that matched no known option.
        unresolved: Vec<String>,
    },
    /// Received sender revocation from the acting device.
    /// Journaling this action does not apply native timing, receipt cleanup or physical deletion.
    Revoked {
        /// Revoking device.
        by: DeviceAddress,
    },
    /// Received keep/unkeep action from a device (chat-actions.md §4).
    /// Recording the action does not enforce native keep permission/expiry.
    KeepInChat {
        /// Acting device.
        by: DeviceAddress,
        /// `true` if the message was kept for everyone; `false` if the keep
        /// was undone.
        kept: bool,
        /// Keeping sender's payload timestamp in milliseconds (APK 37.71
        /// BV3 field 3 -> D9L.A01 -> BnF.A02). This is distinct from the
        /// update's stanza-derived server timestamp and local observation time.
        /// Absent for omitted wire fields and historical journal records.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sender_timestamp: Option<Timestamp>,
        /// Wire ID of the keep/unkeep envelope, distinct from the target ID.
        /// APK 37.71 0Y5.A00 uses BnF's own key ID for equal-time ordering.
        /// Unknown for historical records or unsupported/missing envelope IDs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        update_id: Option<MessageId>,
    },
    /// The referenced original has not arrived; a tombstone is pending.
    PendingReference,
}

#[cfg(test)]
mod keep_serialization_tests {
    use super::*;

    #[test]
    fn legacy_keep_event_json_stays_readable_without_inventing_ordering_metadata() {
        // Literal pre-timestamp EventEnvelope, with the old KeepInChat shape.
        // Synthetic actor/target/ID only; no private historical record is copied.
        let legacy = r#"{
            "account_id":"fixture","account_generation":1,
            "event_id":"00000000000000000000000000000001",
            "cursor":13,"committed_at":777,
            "event":{"MessageUpdated":{
                "key":{"chat":{"Direct":{"user":"222","agent":0,"device":0,"server":"Lid","kind":"Plain"}},
                    "sender":null,"direction":"Outgoing","id":"ORIGINAL"},
                "change":{"KeepInChat":{"by":{"contact":{"user":"222","agent":0,"device":0,"server":"Lid","kind":"Plain"},"device":3},"kept":true}},
                "server_timestamp":123000
            }}
        }"#;
        let mut event: crate::sync::EventEnvelope = serde_json::from_str(legacy).unwrap();
        let crate::sync::SyncEvent::MessageUpdated(update) = &mut event.event else {
            panic!("update");
        };
        let MessageChange::KeepInChat {
            sender_timestamp,
            update_id,
            ..
        } = &mut update.change
        else {
            panic!("keep");
        };
        assert_eq!(*sender_timestamp, None);
        assert_eq!(*update_id, None);
        assert_eq!(update.server_timestamp, Some(Timestamp(123000)));
        assert_eq!(event.committed_at, Timestamp(777));
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            serde_json::from_str::<serde_json::Value>(legacy).unwrap()
        );
        let crate::sync::SyncEvent::MessageUpdated(update) = &mut event.event else {
            unreachable!();
        };
        let MessageChange::KeepInChat {
            sender_timestamp,
            update_id,
            ..
        } = &mut update.change
        else {
            unreachable!();
        };
        *sender_timestamp = Some(Timestamp(0));
        *update_id = Some(MessageId::new("KEEP-ACTION").unwrap());
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(
            json["event"]["MessageUpdated"]["change"]["KeepInChat"]["sender_timestamp"],
            0
        );
        assert_eq!(
            json["event"]["MessageUpdated"]["change"]["KeepInChat"]["update_id"],
            "KEEP-ACTION"
        );
        assert_eq!(json["event"]["MessageUpdated"]["key"]["id"], "ORIGINAL");
        assert_eq!(
            serde_json::from_value::<crate::sync::EventEnvelope>(json).unwrap(),
            event
        );
    }
}

/// Android forwarding context category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ForwardOrigin {
    /// Android Unknown category.
    Unknown,
    /// Android Chat category.
    Chat,
    /// Android Status category.
    Status,
    /// Android Channels category.
    Channels,
    /// Android MetaAi category.
    MetaAi,
    /// Android Ugc category.
    Ugc,
}

/// Android forwarding context category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelContent {
    /// Android Update category.
    Update,
    /// Android UpdateCard category.
    UpdateCard,
    /// Android LinkCard category.
    LinkCard,
}

/// Unverified forwarding metadata from private message context.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forwarding {
    /// Android base score before reshare policy.
    pub score: i32,
    /// Declared wire origin.
    pub origin: ForwardOrigin,
    /// Channel attribution.
    pub channel: Option<ForwardedChannel>,
    /// Claimed business owner.
    pub business_owner: Option<String>,
    /// Claimed bot identifier.
    pub bot: Option<String>,
}
impl std::fmt::Debug for Forwarding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Forwarding([redacted])")
    }
}

/// Unverified forwarding metadata from private message context.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardedChannel {
    /// Channel address.
    pub jid: String,
    /// Channel message number or -1 when absent.
    pub server_message_id: i32,
    /// Display name.
    pub name: String,
    /// Profile name.
    pub profile_name: Option<String>,
    /// Accessibility description.
    pub accessibility_text: Option<String>,
    /// Channel content category.
    pub kind: Option<ChannelContent>,
}
impl std::fmt::Debug for ForwardedChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ForwardedChannel([redacted])")
    }
}

/// Private context declarations. Absence differs from explicit false.
/// These are sender claims and grant no local permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureEligibilities {
    /// Sender requested no reactions.
    pub cannot_be_reacted_to: Option<bool>,
    /// Sender requested exclusion from ranking.
    pub cannot_be_ranked: Option<bool>,
    /// Sender marked the message as reshareable.
    pub can_be_reshared: Option<bool>,
    /// Sender advertised support for multiple reactions.
    pub can_receive_multi_react: Option<bool>,
    /// Score override when resharing is enabled, even without a forward label.
    pub reshare_score: Option<i32>,
}

impl MessageContent {
    // Only admitted reply roles have a usable target. Concealed media must
    // never produce a separately readable snapshot.
    pub(crate) fn snapshot_target(&self) -> Option<&MessageRef> {
        match self {
            Self::Text { quoted, .. }
            | Self::Media { quoted, .. }
            | Self::PollOptionImage { quoted, .. }
            | Self::EventCover { quoted, .. } => quoted.as_ref(),
            Self::Question(q) | Self::QuestionReply(q) => q.quoted.as_ref(),
            Self::MediaQuestion(q) | Self::MediaQuestionReply(q) => q.quoted.as_ref(),
            _ => None,
        }
    }
}

impl Message {
    /// Incoming status broadcast in the ordinary Android 24-hour window.
    /// This is a journal age filter. It cannot establish continued availability.
    pub fn is_recent_status(&self, now: Timestamp) -> bool {
        let Some(sent) = self.server_timestamp else {
            return false;
        };
        // Android 2.26.43.72 0wZ.A0I gates 0bd.A0R on the status broadcast.
        // 0096..00bc rejects timestamps strictly before the cutoff.
        if !matches!(&self.key.chat,ChatId::Broadcast(b) if b.is_status())
            || self.key.direction != Direction::Incoming
            || self.key.sender.is_none()
            || self.ephemerality.view_once
            || sent.0 <= 0
            || sent.0 > now.0
            || sent.0 < now.0.saturating_sub(86_400_000)
        {
            return false;
        }
        self.within_disappearing_timer(now)
    }

    /// Recheck the inbox deadline at display time. Never substitute local
    /// observation time for a missing stanza timestamp on timed messages.
    pub(crate) fn within_disappearing_timer(&self, now: Timestamp) -> bool {
        self.ephemerality.expiration_seconds.is_none_or(|ttl| {
            self.server_timestamp.is_some_and(|sent| {
                sent.0 > 0 && sent <= now && sent.0.saturating_add(i64::from(ttl) * 1000) > now.0
            })
        })
    }

    /// Score after Android's reshare override. Check forwarding separately for attribution.
    pub fn effective_forwarding_score(&self) -> Option<i32> {
        self.feature_eligibilities
            .as_ref()
            .and_then(|f| f.reshare_score)
            .or_else(|| self.forwarding.as_ref().map(|f| f.score))
    }
}

/// Private text fragment supplied by the sender. It does not authenticate a parent.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SelectedText(pub String);

impl std::fmt::Debug for SelectedText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SelectedText([redacted])")
    }
}

/// Untrusted Android sticker presentation. Never a download selector.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerDisplay {
    /// Android display flags. Bit 0 is Lottie, bit 1 AI and bit 2 avatar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_flags: Option<u8>,
    /// Sender-declared animation, independent of the Lottie bit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animated: Option<bool>,
    /// Declared key time converted to milliseconds with Android long arithmetic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_key_timestamp_ms: Option<i64>,
    /// Accessibility description supplied by the sender.
    pub accessibility_label: Option<String>,
    /// Uninterpreted emoji string, including multi-codepoint sequences.
    pub emojis: Option<String>,
    /// Raw premium value. This does not grant any entitlement.
    pub premium: Option<i32>,
    /// Raw sticker timestamp with no assumed unit.
    pub sent_timestamp: Option<i64>,
    /// Positive first-frame length declared by the sender.
    pub first_frame_length: Option<u32>,
    /// Bounded first-frame sidecar. No frame is decoded.
    pub first_frame_sidecar: Option<StickerSidecar>,
    /// Bounded inline preview with a recognized signature.
    pub thumbnail: Option<LocationThumbnail>,
}
impl std::fmt::Debug for StickerDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StickerDisplay([redacted])")
    }
}

/// Opaque first-frame data limited by Android FPx.A00.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Bytes")]
pub struct StickerSidecar(Bytes);
impl StickerSidecar {
    /// Original bytes. The length check does not validate their contents.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}
impl TryFrom<Bytes> for StickerSidecar {
    type Error = &'static str;
    fn try_from(bytes: Bytes) -> Result<Self, Self::Error> {
        // Android 2.26.43.72 FPx.A00 0224..022c.
        if bytes.len() <= 0x2800 {
            Ok(Self(bytes))
        } else {
            Err("oversized sticker sidecar")
        }
    }
}
impl std::fmt::Debug for StickerSidecar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StickerSidecar([redacted])")
    }
}

/// Sender declaration from Android 2.26.43.72 EBE.forNumber and class initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, prost::Enumeration)]
#[repr(i32)]
#[serde(rename_all = "snake_case")]
pub enum ImageSource {
    /// Android USER_IMAGE.
    UserImage = 0,
    /// Android AI_GENERATED.
    AiGenerated = 1,
    /// Android AI_MODIFIED.
    AiModified = 2,
    /// Android RASTERIZED_TEXT_STATUS.
    RasterizedTextStatus = 3,
}

/// Sender declaration from Android 2.26.43.72 E9s.forNumber and class initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, prost::Enumeration)]
#[repr(i32)]
#[serde(rename_all = "snake_case")]
pub enum VideoSource {
    /// Android USER_VIDEO.
    UserVideo = 0,
    /// Android AI_GENERATED.
    AiGenerated = 1,
}

/// Sender declaration from Android 2.26.43.72 EBG.forNumber and class initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, prost::Enumeration)]
#[repr(i32)]
#[serde(rename_all = "snake_case")]
pub enum GifAttribution {
    /// Android NONE.
    None = 0,
    /// Android GIPHY.
    Giphy = 1,
    /// Android TENOR.
    Tenor = 2,
    /// Android KLIPY.
    Klipy = 3,
}

/// Sender-provided display hints. Independent of the download selector and media verification.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaDisplay {
    /// Sender-declared image source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_source: Option<ImageSource>,
    /// Sender-declared video source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_source: Option<VideoSource>,
    /// Sender-declared gif attribution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif_attribution: Option<GifAttribution>,
    /// Private video candidates. Display requires runtime context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_links: Option<Box<super::video::VideoLinks>>,
    /// Display metadata for sender-declared processed videos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processed_videos: Vec<super::video::VideoVariant>,
    /// DiM.34 raw smart thumbnail timestamp, units unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart_thumbnail_ts: Option<i64>,
    /// Private, inert image QR candidate before Android feature selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_qr: Option<super::image_qr::ImageQr>,
    /// Validated progressive image declarations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progressive: Option<Box<super::progressive::ProgressiveImage>>,
    /// Duration of the complete externally shared video in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_video_seconds: Option<u32>,
    /// Presentation offset in milliseconds for a motion photo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_photo_offset_ms: Option<u64>,
    /// Ordered, inert Android annotations on this image or video.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<super::annotation::Annotation>,
    /// Untrusted accessibility description.
    pub accessibility_label: Option<String>,
    /// Image or video width in pixels.
    pub width: Option<u32>,
    /// Image or video height in pixels.
    pub height: Option<u32>,
    /// Audio or video duration in seconds.
    pub seconds: Option<u32>,
    /// Video playback as an animation.
    pub gif_playback: Option<bool>,
    /// Count of waveform bytes accepted by the Android audio reader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform_bytes: Option<u8>,
    /// Nonzero Android audio background color, including alpha.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_background_argb: Option<u32>,
    /// Audio push-to-talk flag.
    pub voice_note: Option<bool>,
    /// Document title, independent of the filename.
    pub title: Option<String>,
    /// Document page count.
    pub page_count: Option<u32>,
    /// Document declares a contact card.
    pub contact_vcard: Option<bool>,
    /// Remote thumbnail declaration, separate from the inline preview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_thumbnail: Option<super::dimensions::RemoteThumbnail>,
    /// Document thumbnail width.
    pub thumbnail_width: Option<u32>,
    /// Document thumbnail height.
    pub thumbnail_height: Option<u32>,
    /// Signature-checked inline preview. Image validity is unverified.
    pub thumbnail: Option<LocationThumbnail>,
}
impl std::fmt::Debug for MediaDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MediaDisplay([redacted])")
    }
}
