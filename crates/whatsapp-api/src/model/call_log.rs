//! Private Android call log metadata, separate from local calling state.
mod confirmation;
pub use confirmation::{
    CallConfirmation, CallDisclosure, CallDisclosureInputs, CallReminderButton, CallSheetFrame,
    CallSheetLayout,
};
mod preview;
pub use preview::{CallPreviewInputs, DirectCallActivity, GroupCallActivity};
mod message_context;
mod message_headings;
mod message_mask;
pub use message_context::{ReminderContext, ReminderLink};
mod message_attachments;
mod message_audio;
mod message_caption;
mod message_currency;
mod message_currency_profile;
pub use message_currency::ReminderAmount;
pub use message_currency_profile::{ReminderCurrency, ReminderCurrencySource};
mod message_interactive;
pub use message_audio::{ReminderAudio, ReminderTranscription, TranscriptTrigger};
pub use message_caption::{ReminderAlbumItem, ReminderInteractiveCaption};
pub use message_interactive::{ReminderChoices, ReminderInteractive};
mod message_details;
mod message_files;
pub use message_attachments::{ReminderFile, ReminderMedia, ReminderPin};
#[cfg(test)]
mod message_attachment_tests;
mod message_legacy;
pub use message_legacy::SpecialReminderStyles;
mod message_mentions;
mod message_rich;
mod message_styles;
pub use message_rich::{
    ReminderMarkup, ReminderRange, ReminderRemoval, ReminderSpan, SpecialReminderMarkup,
    SpecialReminderRange,
};
pub use message_styles::OrdinaryReminderStyles;
#[cfg(test)]
mod message_renderer_tests;
pub use message_mentions::{
    ReminderMention, ReminderMentionContact, ReminderMentionName, ReminderMentions,
};
mod message_renderers;
pub use message_details::ReminderDetail;
pub use message_renderers::{ReminderRenderInputs, ReminderRenderer};
mod message_providers;
pub use message_providers::ReminderFormatter;
mod message_preview;
pub use message_preview::{
    ReminderCandidate, ReminderNotificationText, ReminderTextSettings, ReminderTextStep,
};
mod notification;
pub use notification::{
    ReminderContent, ReminderDispatch, ReminderMessage, ReminderNotice, ReminderPreview,
};
mod reminder;
pub use reminder::{
    CallReminderAction, CallReminderPicker, CallReminderPreset, CallReminderRequest,
};
mod primary;
pub use primary::{CallPrimaryPreview, CallTapContact};
mod gestures;
pub use gestures::{CallCheckTransition, CallGesture, CallGestureEffect};
mod binding;
pub use binding::{CallRowBackground, CallRowBinding, CallRowStyle, DurationPosition};
mod items;
pub use items::CallLogItem;
mod sources;
pub use sources::{CallListLoad, CallListSource};
mod sections;
pub use sections::{CallDay, CallListItem};
mod refresh;
pub use refresh::{CallListSnapshot, refresh_call_list};
mod selection;
pub use selection::{CallHistoryDisplay, CallRemovalEffects, CallSelection, CallSelectionFlags};
mod clock;
mod equality;
pub use clock::{CallClock, CallTimeSource};
mod duration;
pub use duration::CallDurationLabels;
mod appearance;
mod volume;
pub use appearance::{CallAppearance, CallAppearances};
mod heading;
pub use heading::{CallHeading, CallNotice, CallerNameModes};
mod participants;
pub mod ranking;
pub use participants::CallGroupChecks;
use serde::{Deserialize, Serialize};
/// Android 2.26.43.72 ECC.forNumber and class initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallOutcome {
    /// Android value 0.
    Connected,
    /// Android value 1.
    Missed,
    /// Android value 2.
    Failed,
    /// Android value 3.
    Rejected,
    /// Android value 4.
    AcceptedElsewhere,
    /// Android value 5.
    Ongoing,
    /// Android value 6.
    SilencedByDnd,
    /// Android value 7.
    SilencedUnknownCaller,
}
/// Android 2.26.43.72 EAL.forNumber and class initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallType {
    /// Android value 0.
    Regular,
    /// Android value 1.
    ScheduledCall,
    /// Android value 2.
    VoiceChat,
}
/// Private metadata from a received call log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallParticipant {
    /// Sender-reported user address.
    pub jid: String,
    /// Participant's reported outcome.
    pub outcome: CallOutcome,
}
impl std::fmt::Debug for CallParticipant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallParticipant([redacted])")
    }
}
/// Private metadata from a received call log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallLog {
    /// Whether video was indicated.
    pub video: bool,
    /// Overall outcome reported by the sender.
    pub outcome: CallOutcome,
    /// Category of call.
    pub call_type: CallType,
    /// Optional signed wire value. Android's reader does not apply this to local history.
    pub duration_secs: Option<i64>,
    /// Ordered participant reports.
    pub participants: Vec<CallParticipant>,
}
impl std::fmt::Debug for CallLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallLog([redacted])")
    }
}

use super::{
    ids::ChatId,
    message::{Direction, Message, MessageContent},
};

/// Account-local lookup columns from Android 2.26.43.72 F5A and 0kd.A07.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CallHistoryKey {
    /// 0Nv.A0B prefixes the message ID.
    pub call_id: String,
    /// Logical user identity before Android resolves the database row ID.
    pub user: String,
    /// Direction relative to this account.
    pub from_me: bool,
    /// FPs.CR7 014c always supplies -1.
    pub transaction_id: i32,
}

/// Local Android call_log columns after SQLite integer conversion.
/// Supply the already resolved key and optional group independently.
#[derive(Clone, Copy, Default)]
pub struct CallHistoryColumns {
    /// call_log._id, used to scope participant rows.
    pub row_id: i64,
    /// Local timestamp in milliseconds.
    pub timestamp: i64,
    /// Raw video_call integer.
    pub video_call: i32,
    /// Local duration column, independent of a sender's durationSecs.
    pub duration: i32,
    /// Local call_result code.
    pub call_result: i32,
    /// Local bytes_transferred column.
    pub bytes_transferred: i64,
    /// Raw is_joinable_group_call integer.
    pub is_joinable_group_call: i32,
    /// Raw terminated_by_device_switch integer.
    pub terminated_by_device_switch: i32,
    /// Nullable Android offer_silence_reason.
    pub offer_silence_reason: Option<i32>,
    /// Nullable Android call_type.
    pub call_type: Option<i32>,
}

/// One supplied call_log_participant_v2 row.
#[derive(Clone, Copy)]
pub struct CallParticipantColumns {
    /// Participant _id, which orders the Android cursor.
    pub row_id: i64,
    /// Owning call_log._id.
    pub call_log_row_id: i64,
    /// User row passed to the account-local resolver.
    pub jid_row_id: i32,
    /// Local participant result.
    pub call_result: i32,
}

/// Android 2.26.43.72 E8d database values for is_dnd_mode_on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallNotificationMode {
    /// No recorded notification restriction.
    None,
    /// Do Not Disturb mode.
    DoNotDisturb,
    /// Disabled call notifications.
    DisabledCalls,
    /// Disabled application notifications.
    DisabledApp,
    /// Disabled group notifications.
    DisabledGroup,
    /// Vibrate ringer mode.
    Vibrate,
    /// Silent ringer mode.
    Silent,
    /// Group chat addition.
    GroupChatAdd,
}

impl CallNotificationMode {
    fn from_column(value: i32) -> Self {
        // E8d.<clinit>, DxH/F/E/G/K/J/I constructors, F1o.A00 00e8..0122.
        match value {
            1 => Self::DoNotDisturb,
            2 => Self::DisabledCalls,
            3 => Self::DisabledApp,
            4 => Self::DisabledGroup,
            5 => Self::Vibrate,
            6 => Self::Silent,
            7 => Self::GroupChatAdd,
            _ => Self::None,
        }
    }
}

/// Private reminder from a joined Android call cursor.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallReminder {
    /// Non-null reminder_id, including an empty string.
    pub id: String,
    /// Local message_row_id.
    pub message_row_id: i64,
    /// Raw reminder_timestamp.
    pub timestamp: i64,
    /// Positive notified value.
    pub notified: bool,
}

impl std::fmt::Debug for CallReminder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallReminder([redacted])")
    }
}

/// Metadata for a joined call link. The invitation itself is never stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCallLink {
    /// Signed Android cursor ID widened to long.
    pub row_id: i64,
    /// Resolved user, if available in this account.
    pub creator: Option<super::ids::ContactId>,
}

impl std::fmt::Debug for LocalCallLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalCallLink([redacted])")
    }
}

/// Result of the account's JID lookup before Android device conversion.
pub enum CallCreator {
    /// Already a DeviceJid, including an explicit primary device.
    Device(super::ids::DeviceAddress),
    /// Ordinary user with its Android JID type.
    User(super::ids::ContactId, i32),
    /// Bare status_me or lid_me, which cannot supply a primary device.
    SelfUser,
}

impl std::fmt::Debug for CallCreator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallCreator([redacted])")
    }
}

/// Joined local call data from Android 2.26.43.72 0kf.A01.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCallExtra {
    /// Signed call_log_row_id.
    pub row_id: i64,
    /// Joined call_id, independent of the lookup key.
    pub call_id: String,
    /// Group resolved for this joined row.
    pub group: Option<super::ids::GroupId>,
    /// Nullable phash_identifier.
    pub phash_identifier: Option<String>,
    /// Positive joinable_video_call.
    pub joinable_video_call: bool,
    /// Positive self_other_device_connected.
    pub self_other_device_connected: bool,
    /// Positive is_lgc_add.
    pub is_lgc_add: bool,
}

impl std::fmt::Debug for LocalCallExtra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalCallExtra([redacted])")
    }
}

/// Private identifiers from the local call cursor, separate from the history key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCallIdentifiers {
    /// Creator resolved within this account.
    pub creator_device: Option<super::ids::DeviceAddress>,
    /// Opaque nullable call_random_id.
    pub call_random_id: Option<String>,
    /// Opaque nullable telecom_uuid.
    pub telecom_uuid: Option<String>,
}

impl std::fmt::Debug for LocalCallIdentifiers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalCallIdentifiers([redacted])")
    }
}

/// Local-only Android history fields. Never derived from a sender report.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCallDetails {
    /// Source call_log._id.
    pub row_id: i64,
    /// Private DxM row IDs by normalized user. Older records omitted these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participant_row_ids: Option<std::collections::BTreeMap<String, i64>>,
    /// Raw local duration column.
    pub duration: i32,
    /// Signed transfer count.
    pub bytes_transferred: i64,
    /// Whether the group call was marked joinable.
    pub joinable: bool,
    /// Whether a device switch terminated the call.
    pub terminated_by_device_switch: bool,
    /// Absent when the local mode column was never supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_mode: Option<CallNotificationMode>,
    /// Present only for a non-null joined reminder ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<CallReminder>,
    /// Joined link metadata, absent on older records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_link: Option<LocalCallLink>,
    /// Absent until the identifier columns have been read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifiers: Option<LocalCallIdentifiers>,
    /// Optional joined DxL row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<LocalCallExtra>,
}

/// Raw 0kf.A01 cursor columns. A missing or null call_log_row_id skips the join.
#[derive(Default)]
pub struct CallExtraColumns<'a> {
    /// Nullable joined row ID.
    pub call_log_row_id: Option<i64>,
    /// Required when a joined row exists.
    pub call_id: Option<&'a str>,
    /// Group lookup key in the same account.
    pub group_jid_row_id: i64,
    /// Optional participant hash identifier.
    pub phash_identifier: Option<&'a str>,
    /// Raw joinable video flag.
    pub joinable_video_call: i32,
    /// Raw other device flag.
    pub self_other_device_connected: i32,
    /// Raw LGC flag.
    pub is_lgc_add: i32,
}

impl std::fmt::Debug for CallExtraColumns<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallExtraColumns([redacted])")
    }
}

impl LocalCallDetails {
    /// Apply the optional joined record, preserving prior values on errors.
    pub fn apply_extra_columns(
        &mut self,
        columns: CallExtraColumns<'_>,
        resolve: impl FnOnce(i64) -> crate::Result<Option<super::ids::GroupId>>,
    ) -> crate::Result<()> {
        // 0kf.A01 0000..0040 checks nullness, not positivity, for the row ID.
        let Some(row_id) = columns.call_log_row_id else {
            self.extra = None;
            return Ok(());
        };
        let call_id = columns
            .call_id
            .ok_or_else(|| crate::Error::invalid("call_id", "missing joined call ID"))?;
        // 0kf.A01 0040..00de, DxL.<init> 0006..0022.
        self.extra = Some(LocalCallExtra {
            row_id,
            call_id: call_id.to_owned(),
            group: resolve(columns.group_jid_row_id)?,
            phash_identifier: columns.phash_identifier.map(str::to_owned),
            joinable_video_call: columns.joinable_video_call > 0,
            self_other_device_connected: columns.self_other_device_connected > 0,
            is_lgc_add: columns.is_lgc_add > 0,
        });
        Ok(())
    }

    /// Apply all three identifiers together. A failed lookup leaves prior data intact.
    /// Return Ok(None) from the resolver for missing or unrelated JIDs.
    pub fn apply_identifier_columns(
        &mut self,
        call_creator_device_jid_row_id: i64,
        call_random_id: Option<&str>,
        telecom_uuid: Option<&str>,
        resolve: impl FnOnce(i64) -> crate::Result<Option<CallCreator>>,
    ) -> crate::Result<()> {
        // Android 2.26.43.72 F1o.A00 0094..00e8, 014c..0168, 027c.
        // 0EB.A00 preserves devices and asks 0Dn.A0k users for their primary.
        let creator_device = match resolve(call_creator_device_jid_row_id)? {
            Some(CallCreator::Device(device)) => Some(device),
            Some(CallCreator::User(contact, 0 | 7 | 11 | 18 | 22 | 26)) => {
                Some(super::ids::DeviceAddress {
                    contact,
                    device: super::ids::DeviceIndex(0),
                })
            }
            // 0EG and 2LK override getPrimaryDevice and throw.
            Some(CallCreator::SelfUser) => {
                return Err(crate::Error::invalid(
                    "call_creator_device_jid_row_id",
                    "self user has no primary device",
                ));
            }
            _ => None,
        };
        self.identifiers = Some(LocalCallIdentifiers {
            creator_device,
            call_random_id: call_random_id.map(str::to_owned),
            telecom_uuid: telecom_uuid.map(str::to_owned),
        });
        Ok(())
    }

    /// Apply a cursor join. token_present means non-null, including empty.
    /// Resolve the creator only when Android would build the link.
    pub fn apply_link_columns(
        &mut self,
        call_link_id: Option<i32>,
        token_present: bool,
        creator_jid_row_id: i32,
        resolve: impl FnOnce(i64) -> Option<super::ids::ContactId>,
    ) {
        // Android 2.26.43.72 F1o.A00 0192..01f2 widens both signed IDs.
        self.call_link = call_link_id
            .filter(|id| *id != 0 && token_present)
            .map(|id| LocalCallLink {
                row_id: i64::from(id),
                creator: resolve(i64::from(creator_jid_row_id)),
            });
    }

    /// Replace the notification fields from the same local cursor row.
    /// Pass None for a missing or null reminder_id. Other reminder
    /// columns are ignored in that case. This schedules no notification.
    pub fn apply_notification_columns(
        &mut self,
        is_dnd_mode_on: i32,
        reminder_id: Option<&str>,
        message_row_id: i64,
        reminder_timestamp: i64,
        notified: i32,
    ) {
        self.notification_mode = Some(CallNotificationMode::from_column(is_dnd_mode_on));
        // F1o.A00 01f4..0266 and ElD.<init>. 2L9.A1N tests > 0.
        self.reminder = reminder_id.map(|id| CallReminder {
            id: id.to_owned(),
            message_row_id,
            timestamp: reminder_timestamp,
            notified: notified > 0,
        });
    }
}

/// Private local row or candidate for Android's received call history.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallHistoryRow {
    /// Scoped to the current account.
    pub key: CallHistoryKey,
    /// Group context is separate from the lookup user.
    pub group: Option<String>,
    /// Available server timestamp in milliseconds.
    pub timestamp_ms: Option<i64>,
    /// Received video flag.
    pub video: bool,
    /// Android local result, not the wire enum.
    pub result: i32,
    /// Local call type from FPs.CR7 01ae..01e8.
    pub call_type: i32,
    /// Extra local columns, absent on candidates and older saved rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<LocalCallDetails>,
    /// Participant results in wire order for reports or map order for local rows.
    pub participants: Vec<(String, i32)>,
    /// Already normalized local silence reason. Never supplied by the sender.
    pub offer_silence_reason: i32,
}

impl std::fmt::Debug for CallHistoryKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallHistoryKey([redacted])")
    }
}
impl std::fmt::Debug for CallHistoryRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallHistoryRow([redacted])")
    }
}

impl CallOutcome {
    /// Android 2.26.43.72 EGQ.A00, used for both overall and participant results.
    pub fn history_result(self) -> i32 {
        match self {
            Self::Connected => 5,
            Self::Missed | Self::SilencedByDnd | Self::SilencedUnknownCaller => 2,
            Self::Failed => 3,
            Self::Rejected => 4,
            Self::AcceptedElsewhere => 6,
            Self::Ongoing => 0,
        }
    }
}

impl CallHistoryColumns {
    /// Project one trusted local call with supplied participant rows.
    /// The resolver returns a normalized contact and Android JID type.
    /// A missing or ineligible user skips only that participant.
    pub fn project(
        self,
        key: CallHistoryKey,
        group: Option<&super::ids::GroupId>,
        rows: &[CallParticipantColumns],
        mut resolve: impl FnMut(i32) -> Option<(super::ids::ContactId, i32)>,
    ) -> CallHistoryRow {
        // Android 2.26.43.72 0kd.A07 00a4..00c2 orders by _id.
        let mut ordered: Vec<_> = rows
            .iter()
            .filter(|p| p.call_log_row_id == self.row_id)
            .collect();
        ordered.sort_by_key(|p| p.row_id);
        let mut positions = std::collections::BTreeMap::new();
        let mut participant_row_ids = std::collections::BTreeMap::new();
        let mut participants = Vec::new();
        for p in ordered {
            // F1o.A02 003a..006e, 0Dn.A0k and F1o.A03 001a..002e.
            let Some((user, 0 | 7 | 11 | 18 | 22 | 26)) = resolve(p.jid_row_id) else {
                continue;
            };
            // DxN.<init> 006c..0098 puts by UserJid into a LinkedHashMap.
            // F1o.A02 passes _id to DxM.<init>. A repeated map key
            // replaces both the stored result and its source row ID.
            participant_row_ids.insert(user.jid().to_string(), p.row_id);
            let next = participants.len();
            let i = *positions.entry(user.clone()).or_insert(next);
            if i == next {
                participants.push((user.jid().to_string(), p.call_result));
            } else {
                participants[i].1 = p.call_result;
            }
        }
        // F1o.A00 0000..011c. 2L9.A1N tests positive, not nonzero.
        CallHistoryRow {
            key,
            group: group.map(|g| g.jid().to_string()),
            timestamp_ms: Some(self.timestamp),
            video: self.video_call > 0,
            result: self.call_result,
            call_type: self.call_type.unwrap_or_default(),
            participants,
            offer_silence_reason: self.offer_silence_reason.unwrap_or_default(),
            local: Some(LocalCallDetails {
                participant_row_ids: Some(participant_row_ids),
                row_id: self.row_id,
                duration: self.duration,
                bytes_transferred: self.bytes_transferred,
                joinable: self.is_joinable_group_call > 0,
                terminated_by_device_switch: self.terminated_by_device_switch > 0,
                notification_mode: None,
                reminder: None,
                call_link: None,
                identifiers: None,
                extra: None,
            }),
        }
    }
}

impl CallHistoryRow {
    /// Build the FPs.CR7 candidate before the F2D.A0X return branch.
    /// Supply a prior row from the same account with a normalized silence reason.
    /// An unrelated row is a lookup miss. This never applies a history update.
    pub fn from_message(
        message: &Message,
        prior: Option<&CallHistoryRow>,
    ) -> Option<CallHistoryRow> {
        let MessageContent::CallLog(log) = &message.content else {
            return None;
        };
        Self::candidate(
            &message.key,
            log,
            message.server_timestamp.map(|t| t.0),
            prior,
        )
    }

    /// Android 2.26.43.72 FPs.CR7 0222..0248. The caller supplies an
    /// account-local history row. A quote is a private display snapshot.
    /// Ordinary received reports cannot manufacture local history.
    pub fn reconcile(message: &Message, prior: Option<&Self>) -> Option<Self> {
        Self::reconcile_history(message, prior.map_or(&[], std::slice::from_ref))
    }

    /// Supply rows from one account in database cursor order. Android
    /// 2.26.43.72 0kd.A07 0082..0088 moves to the last matching row.
    /// No timestamp sort, alias lookup or history write is performed.
    pub fn reconcile_history(message: &Message, history: &[Self]) -> Option<Self> {
        let ordinary = matches!(&message.content, MessageContent::CallLog(_));
        let mut candidate = if ordinary {
            Self::from_message(message, None)?
        } else {
            let reference = message.content.snapshot_target()?;
            if reference.key.chat != message.key.chat {
                return None;
            }
            // F2g.A05 2330..2346 and 23ae..23c4 pass the quoted key and zero time.
            Self::candidate(
                &reference.key,
                message.quoted_call.as_deref()?,
                Some(0),
                None,
            )?
        };
        let prior = history.iter().rfind(|row| row.key == candidate.key);
        if ordinary {
            return prior.cloned();
        }
        if let Some(row) = prior {
            candidate.offer_silence_reason = row.offer_silence_reason;
        }
        Some(candidate)
    }

    /// Secondary call detail in Android 2.26.43.72 CallLogActivityViewModel.A05.
    /// The caller supplies property 0x4515 because saved rows omit it.
    pub fn outcome_label(&self, property_4515: bool) -> Option<CallOutcomeLabel> {
        use CallOutcomeLabel::*;
        // A05 00fc..014c takes the duration branch even if details are missing.
        if !self.key.from_me || matches!(self.result, 5 | 8 | 100) {
            return None;
        }
        Some(match self.result {
            2 => NotAnswered,                  // 02e0, 0x7f125333
            3 => Unavailable,                  // 02c0, 0x7f125358
            4 if property_4515 => NotAnswered, // 02ca..02e0
            4 => Declined,                     // 02d6, 0x7f1252b4
            7 => Failed,                       // 0136, 0x7f120bb6
            _ => Canceled,                     // 0140, 0x7f120b47
        })
    }

    /// Numeric parts used by Android 2.26.43.72 CallLogActivityViewModel.A05.
    /// Missing details, negative durations and other result branches return None.
    pub fn display_duration(&self) -> Option<CallDuration> {
        if !matches!(self.result, 5 | 8 | 100) {
            return None;
        }
        // A05 02f4 reads DxN.A09, a local seconds column. Its conversion
        // through long milliseconds is exact for the complete i32 range.
        let total = u32::try_from(self.local.as_ref()?.duration).ok()?;
        Some(CallDuration {
            hours: (total >= 3600).then_some(total / 3600),
            minutes: (total >= 60).then_some(total / 60 % 60),
            seconds: total % 60,
        })
    }

    /// Android 2.26.43.72 CallLogMessageParticipantBottomSheetViewModel.A00.
    /// These are view model codes. Preserve the original result for other consumers.
    pub fn participant_sheet_code(&self) -> i32 {
        match (self.key.from_me, self.result) {
            // DxN.A0W checks incoming result 2 before the outgoing branch.
            (false, 2) => 45,
            (true, 7) => 47,
            _ => 46,
        }
    }

    /// Android 2.26.43.72 DxN.A09, used by DxN.toString for callType.
    /// Keep the raw stored type available for other consumers.
    pub fn display_call_type(&self) -> i32 {
        if self.video && matches!(self.call_type, 2 | 3) {
            0
        } else {
            self.call_type
        }
    }

    /// Counts for Android DxN.A08 and A0A, respectively. Supply normalized
    /// participant IDs. Later values replace earlier ones for the same ID.
    pub fn participant_result_counts(&self) -> (usize, usize) {
        let (_, connected, inclusive) = self.participant_summary();
        (connected, inclusive)
    }

    /// Evaluate the privacy-silence diagnostic on an existing local row.
    /// The argument supplements any saved link. Participant JIDs
    /// must already be normalized. This neither rejects nor modifies a row.
    pub fn silence_invariant_holds(&self, has_call_link: bool) -> bool {
        // Android 2.26.43.72 DxN.A02 0000..0038 checks only reason 2.
        if self.offer_silence_reason != 2 || self.result == 0 {
            return true;
        }
        if self.key.from_me {
            return false;
        }
        // A0W accepts incoming result 2. A0V tests the size of a map,
        // so repeated reports for one participant only contribute once.
        self.result == 2
            || has_call_link
            || self.group_context(
                self.participants
                    .first()
                    .is_some_and(|(first, _)| self.participants.iter().any(|(id, _)| id != first)),
            )
    }

    fn candidate(
        message_key: &super::message::MessageKey,
        log: &CallLog,
        timestamp_ms: Option<i64>,
        prior: Option<&Self>,
    ) -> Option<Self> {
        // FPs.CR7 0116..0158, 01cc..01e4 and 0202..0222.
        let (user, group) = match &message_key.chat {
            ChatId::Direct(user) => (user, None),
            ChatId::Group(g) => (
                &message_key.sender.as_ref()?.contact,
                Some(g.jid().to_string()),
            ),
            ChatId::Broadcast(_) => return None,
        };
        let key = CallHistoryKey {
            call_id: format!("call:{}", message_key.id.as_str()),
            user: user.jid().to_string(),
            from_me: message_key.direction == Direction::Outgoing,
            transaction_id: -1,
        };
        // 0kd.A07 compares all four columns. CR7 01ee..0202 copies
        // DxN.A0A after A02 validation, or supplies zero at 0236.
        let offer_silence_reason = prior
            .filter(|p| p.key == key)
            .map_or(0, |p| p.offer_silence_reason);
        Some(CallHistoryRow {
            local: None,
            key,
            group,
            offer_silence_reason,
            timestamp_ms,
            video: log.video,
            result: log.outcome.history_result(),
            call_type: match log.call_type {
                CallType::Regular => 0,
                CallType::ScheduledCall => 1,
                CallType::VoiceChat => 2,
            },
            participants: log
                .participants
                .iter()
                .map(|p| (p.jid.clone(), p.outcome.history_result()))
                .collect(),
        })
    }
}

impl std::fmt::Debug for CallHistoryColumns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallHistoryColumns([redacted])")
    }
}

impl std::fmt::Debug for CallParticipantColumns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallParticipantColumns([redacted])")
    }
}

impl std::fmt::Debug for LocalCallDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalCallDetails([redacted])")
    }
}

#[test]
fn android_call_notification_columns_keep_absence_and_unknown_distinct() {
    use CallNotificationMode as Mode;
    let legacy = serde_json::json!({"row_id":7,"duration":0,"bytes_transferred":0,"joinable":false,"terminated_by_device_switch":false});
    let mut local: LocalCallDetails = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(local.notification_mode, None);
    assert_eq!(serde_json::to_value(&local).unwrap(), legacy);
    for (value, mode) in [
        Mode::None,
        Mode::DoNotDisturb,
        Mode::DisabledCalls,
        Mode::DisabledApp,
        Mode::DisabledGroup,
        Mode::Vibrate,
        Mode::Silent,
        Mode::GroupChatAdd,
    ]
    .into_iter()
    .enumerate()
    {
        local.apply_notification_columns(value as i32, Some(""), i64::MAX, i64::MIN, -1);
        assert_eq!(local.notification_mode, Some(mode));
        let r = local.reminder.as_ref().unwrap();
        assert_eq!(
            (r.id.as_str(), r.message_row_id, r.timestamp, r.notified),
            ("", i64::MAX, i64::MIN, false)
        );
    }
    for unknown in [-1, 8, i32::MAX] {
        local.apply_notification_columns(unknown, None, 1, 2, 3);
        assert_eq!(local.notification_mode, Some(Mode::None));
        assert!(local.reminder.is_none());
    }
}

#[test]
fn local_call_identifiers_preserve_nulls_and_failed_resolution() {
    use super::ids::{ContactId, DeviceIndex};
    use super::jid::Jid;
    let mut local: LocalCallDetails = serde_json::from_value(serde_json::json!({
        "row_id":7,"duration":0,"bytes_transferred":0,"joinable":false,"terminated_by_device_switch":false
    })).unwrap();
    let contact = ContactId::from_jid(&Jid::parse("12345@lid").unwrap()).unwrap();
    for kind in [0, 7, 11, 18, 22, 26, 99] {
        local
            .apply_identifier_columns(-1, Some(""), None, |row| {
                assert_eq!(row, -1);
                Ok(Some(CallCreator::User(contact.clone(), kind)))
            })
            .unwrap();
        let ids = local.identifiers.as_ref().unwrap();
        assert_eq!(
            ids.creator_device.as_ref().map(|d| d.device),
            (kind != 99).then_some(DeviceIndex(0))
        );
        assert_eq!(ids.call_random_id.as_deref(), Some(""));
        assert_eq!(ids.telecom_uuid, None);
    }
    let saved = local.clone();
    for result in [
        Ok(Some(CallCreator::SelfUser)),
        Err(crate::Error::Cancelled),
    ] {
        assert!(
            local
                .apply_identifier_columns(1, None, Some("other"), |_| result)
                .is_err()
        );
        assert_eq!(local, saved);
    }
    local
        .apply_identifier_columns(0, None, None, |_| Ok(None))
        .unwrap();
    let ids = local.identifiers.unwrap();
    assert!(
        ids.creator_device.is_none() && ids.call_random_id.is_none() && ids.telecom_uuid.is_none()
    );
}

/// One supplied result of Android 2.26.43.72 0kd.A07's two left joins.
/// The key is resolved within the same account as the participant rows.
pub struct CallLookupRow<'a> {
    /// Four-column identity of this result.
    pub key: &'a CallHistoryKey,
    /// Parent call_log fields.
    pub call: CallHistoryColumns,
    /// The sole group_jid_row_id selected by 0kd.A07.
    pub group_jid_row_id: i64,
    /// Local creator lookup, independent of a link creator.
    pub call_creator_device_jid_row_id: i64,
    /// Nullable call_random_id.
    pub call_random_id: Option<&'a str>,
    /// Nullable telecom_uuid.
    pub telecom_uuid: Option<&'a str>,
    /// Raw notification mode.
    pub is_dnd_mode_on: i32,
    /// True for a non-null joined call_log_row_id, including zero.
    pub has_joinable_row: bool,
    /// Raw joined video flag.
    pub joinable_video_call: i32,
    /// Nullable joined identifier.
    pub phash_identifier: Option<&'a str>,
    /// Raw other-device flag.
    pub self_other_device_connected: i32,
    /// Raw LGC flag.
    pub is_lgc_add: i32,
    /// Joined link ID after Android getInt.
    pub call_link_id: Option<i32>,
    /// Whether the link token column is non-null.
    pub token_present: bool,
    /// Signed link creator row after Android getInt.
    pub creator_jid_row_id: i32,
}

impl std::fmt::Debug for CallLookupRow<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CallLookupRow([redacted])")
    }
}

impl CallHistoryKey {
    /// Project the final matching joined cursor row before any persistence.
    /// Supply account-local resolvers. A missing key performs no lookups.
    pub fn project_lookup(
        &self,
        cursor: &[CallLookupRow<'_>],
        participants: &[CallParticipantColumns],
        user: impl FnMut(i32) -> Option<(super::ids::ContactId, i32)>,
        mut group: impl FnMut(i64) -> crate::Result<Option<super::ids::GroupId>>,
        device: impl FnOnce(i64) -> crate::Result<Option<CallCreator>>,
        link_creator: impl FnOnce(i64) -> Option<super::ids::ContactId>,
    ) -> crate::Result<Option<CallHistoryRow>> {
        // 0kd.A07 001a..0088 binds four columns then calls moveToLast.
        let Some(selected) = cursor.iter().rfind(|r| r.key == self) else {
            return Ok(None);
        };
        // 0kd.A07 0090..00f2 reads this parent's participants first.
        let mut row = selected
            .call
            .project(self.clone(), None, participants, user);
        // F1o.A00 0058..0064, 013a..014c reads a signed int, then widens.
        row.group =
            group(i64::from(selected.group_jid_row_id as i32))?.map(|g| g.jid().to_string());
        let details = row
            .local
            .as_mut()
            .ok_or_else(|| crate::Error::invalid("call_history", "missing projected details"))?;
        details.apply_identifier_columns(
            selected.call_creator_device_jid_row_id,
            selected.call_random_id,
            selected.telecom_uuid,
            device,
        )?;
        // 0kf.A01 001e..0088 uses the same group column as a long.
        // The LEFT JOIN equality fixes the child row ID to the parent ID.
        details.apply_extra_columns(
            CallExtraColumns {
                call_log_row_id: selected.has_joinable_row.then_some(selected.call.row_id),
                call_id: Some(&selected.key.call_id),
                group_jid_row_id: selected.group_jid_row_id,
                phash_identifier: selected.phash_identifier,
                joinable_video_call: selected.joinable_video_call,
                self_other_device_connected: selected.self_other_device_connected,
                is_lgc_add: selected.is_lgc_add,
            },
            group,
        )?;
        details.apply_link_columns(
            selected.call_link_id,
            selected.token_present,
            selected.creator_jid_row_id,
            link_creator,
        );
        // 0kd.A07 does not select reminder_id.
        details.apply_notification_columns(selected.is_dnd_mode_on, None, 0, 0, 0);
        Ok(Some(row))
    }
}

#[test]
fn joined_call_lookup_selects_before_decoding_and_preserves_column_widths() {
    use super::ids::{ContactId, GroupId};
    use super::jid::Jid;
    let key = CallHistoryKey {
        call_id: "chosen".into(),
        user: "12345@lid".into(),
        from_me: false,
        transaction_id: -1,
    };
    let mut other = key.clone();
    other.transaction_id = 1;
    let wide = (1_i64 << 33) - 1;
    let entry = |row_id| CallLookupRow {
        key: &key,
        call: CallHistoryColumns {
            row_id,
            timestamp: row_id,
            ..Default::default()
        },
        group_jid_row_id: wide,
        call_creator_device_jid_row_id: row_id,
        call_random_id: Some("private"),
        telecom_uuid: None,
        is_dnd_mode_on: 5,
        has_joinable_row: true,
        joinable_video_call: 1,
        phash_identifier: None,
        self_other_device_connected: 0,
        is_lgc_add: 0,
        call_link_id: Some(8),
        token_present: true,
        creator_jid_row_id: -3,
    };
    let cursor = [
        entry(90),
        entry(0),
        CallLookupRow {
            key: &other,
            ..entry(99)
        },
    ];
    let part = |id| CallParticipantColumns {
        row_id: 1,
        call_log_row_id: id,
        jid_row_id: id as i32,
        call_result: 2,
    };
    let mut lookups = Vec::new();
    let row = key
        .project_lookup(
            &cursor,
            &[part(90), part(0)],
            |id| {
                assert_eq!(id, 0);
                Some((
                    ContactId::from_jid(&Jid::parse("12345@lid").unwrap()).unwrap(),
                    11,
                ))
            },
            |id| {
                lookups.push(id);
                Ok((id == wide)
                    .then(|| GroupId::from_jid(&Jid::parse("12345@g.us").unwrap()).unwrap()))
            },
            |id| {
                assert_eq!(id, 0);
                Ok(None)
            },
            |id| {
                assert_eq!(id, -3);
                None
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(lookups, [-1, wide]);
    assert_eq!(row.timestamp_ms, Some(0));
    assert!(row.group.is_none());
    assert_eq!(row.participants.len(), 1);
    let d = row.local.unwrap();
    assert_eq!(d.notification_mode, Some(CallNotificationMode::Vibrate));
    assert!(d.reminder.is_none() && d.call_link.is_some());
    let plain = CallLookupRow {
        has_joinable_row: false,
        token_present: false,
        ..entry(5)
    };
    let mut groups = Vec::new();
    let plain = key
        .project_lookup(
            &[plain],
            &[],
            |_| panic!(),
            |id| {
                groups.push(id);
                Ok(None)
            },
            |_| Ok(None),
            |_| panic!(),
        )
        .unwrap()
        .unwrap()
        .local
        .unwrap();
    assert_eq!(groups, [-1]);
    assert!(plain.extra.is_none() && plain.call_link.is_none());
    let extra = d.extra.unwrap();
    assert!(extra.group.is_some() && extra.joinable_video_call);
    assert_eq!((extra.row_id, extra.call_id.as_str()), (0, "chosen"));
    assert!(
        other
            .project_lookup(
                &cursor[..2],
                &[],
                |_| panic!(),
                |_| panic!(),
                |_| panic!(),
                |_| panic!()
            )
            .unwrap()
            .is_none()
    );
    assert!(
        key.project_lookup(
            &cursor,
            &[],
            |_| panic!(),
            |_| Ok(None),
            |_| Err(crate::Error::Cancelled),
            |_| panic!()
        )
        .is_err()
    );
}

/// Semantic labels for the outgoing call detail line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcomeLabel {
    /// Result 2 or result 4 with property 0x4515 enabled.
    NotAnswered,
    /// Result 3.
    Unavailable,
    /// Result 4 with property 0x4515 disabled.
    Declined,
    /// Result 7.
    Failed,
    /// Fallback for other outgoing results without duration.
    Canceled,
}

#[test]
fn call_outcome_respects_direction_duration_and_decline_property() {
    use CallOutcomeLabel::*;
    let key = CallHistoryKey {
        call_id: "fixture".into(),
        user: "12345@lid".into(),
        from_me: false,
        transaction_id: 0,
    };
    let mut row = CallHistoryColumns::default().project(key, None, &[], |_| None);
    row.local = None;
    for (result, off, on) in [
        (i32::MIN, Some(Canceled), Some(Canceled)),
        (2, Some(NotAnswered), Some(NotAnswered)),
        (3, Some(Unavailable), Some(Unavailable)),
        (4, Some(Declined), Some(NotAnswered)),
        (5, None, None),
        (7, Some(Failed), Some(Failed)),
        (8, None, None),
        (100, None, None),
        (i32::MAX, Some(Canceled), Some(Canceled)),
    ] {
        row.result = result;
        for (enabled, expected) in [(false, off), (true, on)] {
            row.key.from_me = false;
            assert_eq!(row.outcome_label(enabled), None);
            row.key.from_me = true;
            assert_eq!(row.outcome_label(enabled), expected);
        }
    }
    assert_eq!(
        serde_json::to_string(&NotAnswered).unwrap(),
        r#""not_answered""#
    );
}

/// Local call duration units in display order. Zero lower units are retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CallDuration {
    /// A03 selector 2, quantity resource 0x118.
    pub hours: Option<u32>,
    /// A03 selector 1, quantity resource 0x11d.
    pub minutes: Option<u32>,
    /// A03 selector 0, quantity resource 0x123.
    pub seconds: u32,
}

#[test]
fn call_duration_uses_local_seconds_and_keeps_zero_lower_units() {
    let key = CallHistoryKey {
        call_id: "fixture".into(),
        user: "12345@lid".into(),
        from_me: false,
        transaction_id: 0,
    };
    let mut row = CallHistoryColumns::default().project(key, None, &[], |_| None);
    for result in [5, 8, 100] {
        row.result = result;
        for (total, hours, minutes, seconds) in [
            (0, None, None, 0),
            (59, None, None, 59),
            (60, None, Some(1), 0),
            (3599, None, Some(59), 59),
            (3600, Some(1), Some(0), 0),
            (86401, Some(24), Some(0), 1),
            (i32::MAX, Some(596523), Some(14), 7),
        ] {
            row.local.as_mut().unwrap().duration = total;
            assert_eq!(
                row.display_duration(),
                Some(CallDuration {
                    hours,
                    minutes,
                    seconds
                })
            );
        }
    }
    for result in [0, 2, 4, 7, 9, 99] {
        row.result = result;
        assert_eq!(row.display_duration(), None);
    }
    row.result = 5;
    row.local.as_mut().unwrap().duration = -1;
    assert_eq!(row.display_duration(), None);
    row.local = None;
    assert_eq!(row.display_duration(), None);
}

#[test]
fn participant_sheet_code_uses_direction_and_local_result() {
    let key = CallHistoryKey {
        call_id: "fixture".into(),
        user: "12345@lid".into(),
        from_me: false,
        transaction_id: 0,
    };
    let mut row = CallHistoryColumns::default().project(key, None, &[], |_| None);
    for (result, incoming, outgoing) in [
        (i32::MIN, 46, 46),
        (0, 46, 46),
        (2, 45, 46),
        (4, 46, 46),
        (7, 46, 47),
        (i32::MAX, 46, 46),
    ] {
        row.result = result;
        row.key.from_me = false;
        assert_eq!(row.participant_sheet_code(), incoming);
        row.key.from_me = true;
        assert_eq!(row.participant_sheet_code(), outgoing);
        assert_eq!(row.result, result);
    }
}

#[test]
fn android_call_display_preserves_raw_types_and_counts_final_participant_results() {
    let key = CallHistoryKey {
        call_id: "fixture".into(),
        user: "12345@lid".into(),
        from_me: false,
        transaction_id: 0,
    };
    let mut row = CallHistoryColumns::default().project(key, None, &[], |_| None);
    for raw in [i32::MIN, -1, 0, 1, 2, 3, 4, i32::MAX] {
        row.call_type = raw;
        row.video = false;
        assert_eq!(row.display_call_type(), raw);
        row.video = true;
        assert_eq!(
            row.display_call_type(),
            if [2, 3].contains(&raw) { 0 } else { raw }
        );
        assert_eq!(row.call_type, raw);
    }
    assert_eq!(row.participant_result_counts(), (0, 0));
    row.participants = [
        ("a", 5),
        ("b", 100),
        ("c", 5),
        ("a", 4),
        ("b", 5),
        ("d", 100),
        ("e", -1),
        ("f", 101),
    ]
    .map(|(id, result)| (id.into(), result))
    .to_vec();
    assert_eq!(row.participant_result_counts(), (2, 3));
    assert_eq!(row.participants.len(), 8);
}

/// Android 2.26.43.72 DxN predicates for a saved call. These describe
/// local metadata, without asserting why a remote party did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CallNotificationChecks {
    /// A0W, incoming local result 2.
    pub missed: bool,
    /// A0b, incoming local result 4.
    pub rejected: bool,
    /// A0c, incoming with result outside 5, 6 and 9.
    pub incoming_except_5_6_9: bool,
    /// A0X, missed with offer silence reason 2.
    pub missed_privacy: bool,
    /// A0Y, missed with DND. Unknown for missed calls missing the mode.
    pub missed_dnd: Option<bool>,
    /// A0Z, missed with group notifications disabled.
    pub missed_group_disabled: Option<bool>,
    /// A0a, missed with application or call notifications disabled.
    pub missed_app_or_calls_disabled: Option<bool>,
    /// A0F diagnostic. Absent if notification data was never supplied.
    pub mode_invariant_holds: Option<bool>,
}

impl CallHistoryRow {
    /// Evaluate notification predicates without invoking Android assertions.
    /// The independent offer check remains available via silence_invariant_holds.
    pub fn notification_checks(&self) -> CallNotificationChecks {
        use CallNotificationMode as Mode;
        let incoming = !self.key.from_me;
        let missed = incoming && self.result == 2;
        let mode = self.local.as_ref().and_then(|d| d.notification_mode);
        // DxN.A0Y/A0Z/A0a return false before reading A0F on non-misses.
        let check = |predicate: fn(Mode) -> bool| {
            if missed {
                mode.map(predicate)
            } else {
                Some(false)
            }
        };
        CallNotificationChecks {
            missed,
            rejected: incoming && self.result == 4,
            incoming_except_5_6_9: incoming && !matches!(self.result, 5 | 6 | 9),
            missed_privacy: missed && self.offer_silence_reason == 2,
            missed_dnd: check(|m| m == Mode::DoNotDisturb),
            missed_group_disabled: check(|m| m == Mode::DisabledGroup),
            missed_app_or_calls_disabled: check(|m| {
                matches!(m, Mode::DisabledCalls | Mode::DisabledApp)
            }),
            // DxN.A0F 0090..00aa requires a group JID for DxG and DxI.
            // The other restricted modes use E8d.A00 (incoming only).
            mode_invariant_holds: mode.map(|m| match m {
                Mode::None => true,
                Mode::GroupChatAdd | Mode::DisabledGroup => incoming && self.group.is_some(),
                _ => incoming,
            }),
        }
    }
}

#[test]
fn saved_call_notification_checks_keep_offer_and_mode_independent() {
    let key = CallHistoryKey {
        call_id: "fixture".into(),
        user: "12345@lid".into(),
        from_me: false,
        transaction_id: 0,
    };
    let mut row = CallHistoryColumns::default().project(key, None, &[], |_| None);
    row.result = 2;
    row.offer_silence_reason = 2;
    let missing = row.notification_checks();
    assert!(missing.missed_privacy && missing.missed);
    assert_eq!(missing.missed_dnd, None);
    assert_eq!(missing.mode_invariant_holds, None);
    for mode in 0..=7 {
        row.local
            .as_mut()
            .unwrap()
            .apply_notification_columns(mode, None, 0, 0, 0);
        for outgoing in [false, true] {
            row.key.from_me = outgoing;
            for group in [false, true] {
                row.group = group.then(|| "12345@g.us".into());
                row.result = 2;
                let checks = row.notification_checks();
                assert_eq!(checks.missed_privacy, !outgoing);
                assert_eq!(checks.missed_dnd, Some(!outgoing && mode == 1));
                assert_eq!(
                    checks.missed_app_or_calls_disabled,
                    Some(!outgoing && matches!(mode, 2 | 3))
                );
                assert_eq!(checks.missed_group_disabled, Some(!outgoing && mode == 4));
                assert_eq!(
                    checks.mode_invariant_holds,
                    Some(match mode {
                        0 => true,
                        4 | 7 => group && !outgoing,
                        _ => !outgoing,
                    })
                );
            }
        }
    }
    row.local = None;
    row.key.from_me = false;
    row.offer_silence_reason = 0;
    for result in [-1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10] {
        row.result = result;
        let checks = row.notification_checks();
        assert_eq!(checks.rejected, result == 4);
        assert_eq!(checks.incoming_except_5_6_9, ![5, 6, 9].contains(&result));
        assert!(!checks.missed_privacy);
        assert_eq!(
            checks.missed_group_disabled,
            if result == 2 { None } else { Some(false) }
        );
    }
}
