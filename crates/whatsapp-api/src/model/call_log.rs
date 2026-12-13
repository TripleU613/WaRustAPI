//! Private Android call log metadata, separate from local calling state.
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
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Private candidate for Android's received call history. No database write.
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
    /// Android participant result codes in wire order, paired with their user.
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

    /// Evaluate the privacy-silence diagnostic on an existing local row.
    /// Supply call-link presence from the local history. Participant JIDs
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
            || self.group.is_some()
            || has_call_link
            || self
                .participants
                .first()
                .is_some_and(|(first, _)| self.participants.iter().any(|(jid, _)| jid != first))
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
