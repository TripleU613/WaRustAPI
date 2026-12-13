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
