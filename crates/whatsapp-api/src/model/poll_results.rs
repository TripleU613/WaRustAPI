//! Private, sender-reported poll and quiz totals.
mod ack;
pub use ack::{
    PollAckResult, PollChildVisibility, PollMessageViews, PollOptionAck, PollOptionSnapshot,
    PollStoredOption,
};
mod conflicts;
mod creator_edit;
pub use creator_edit::PollEditError;
pub(super) mod emoji;
mod images;
pub use images::{
    PollImageCache, PollImageCallback, PollImageEffects, PollImageLink, PollImageState,
};
mod local_add;
use super::message::MediaReference;
pub use conflicts::{PollOptionDecision, PollOptionRow, PollOptionSource};
pub use local_add::{LocalPollError, LocalPollRules, PreparedPollOption};
use serde::{Deserialize, Serialize};

/// One result row. Counts are claims, independent of delivered ballots.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollResult {
    /// Sender's option label.
    pub name: String,
    /// Signed Android long. Absent counts default to zero.
    pub votes: i64,
}
impl std::fmt::Debug for PollResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollResult([redacted])")
    }
}
/// A standalone result message preserving the sender's ordering.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollSnapshot {
    /// Snapshot title.
    pub name: String,
    /// Results in wire order.
    pub options: Vec<PollResult>,
    /// Whether the sender used the version 3 envelope.
    pub v3: bool,
    /// Whether the Android reader identifies a quiz.
    pub quiz: bool,
    /// Original type number, including unknown values.
    pub type_code: Option<i32>,
}
impl std::fmt::Debug for PollSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollSnapshot([redacted])")
    }
}
/// Ordinary image received in an Android poll option wrapper.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOptionImage {
    /// Saved image poll from this sender, when confirmed in this chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<super::ids::MessageId>,
    /// Scoped sender claim for an image received before its parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_parent_id: Option<super::ids::MessageId>,
    /// Declared plaintext file digest used for local association only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_sha256: Option<[u8; 32]>,
    /// Unique label matching the parent and declared plaintext file digest.
    /// This association alone does not verify downloaded bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option_name: Option<String>,
    /// Sealed reference to the original message.
    pub reference: MediaReference,
    /// Optional sender caption.
    pub caption: Option<String>,
}
impl std::fmt::Debug for PollOptionImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollOptionImage([redacted])")
    }
}

/// A private option with the sender's optional opaque hash.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidPollOption {
    /// Original option label.
    pub name: String,
    /// Supplied hash, never used to authenticate a vote.
    pub hash: Option<String>,
    /// Matching answer in a quiz.
    pub correct: bool,
}
impl std::fmt::Debug for AndroidPollOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AndroidPollOption([redacted])")
    }
}

/// Receive-only Android poll metadata.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidPoll {
    /// Creation envelope version.
    pub version: u8,
    /// Sender's question.
    pub name: String,
    /// Options in original wire order.
    pub options: Vec<AndroidPollOption>,
    /// Maximum selection count on the wire.
    pub selectable_count: u32,
    /// True for image polls.
    pub images: bool,
    /// True when a verified matching answer is present for a quiz.
    pub quiz: bool,
    /// Sender end time in milliseconds, without scheduling a timer.
    pub end_time_ms: Option<i64>,
    /// Sender's participant visibility declaration.
    pub hide_participant_name: Option<bool>,
    /// Sender's option addition declaration.
    pub allow_add_option: Option<bool>,
}
impl std::fmt::Debug for AndroidPoll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AndroidPoll([redacted])")
    }
}

/// Private option proposal, independent of the ballot ledger.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollAddition {
    /// Referenced poll in the authenticated chat.
    pub poll_id: super::ids::MessageId,
    /// Original author.
    pub creator: String,
    /// Untrimmed option text.
    pub name: String,
    /// Optional opaque sender hash.
    pub hash: Option<String>,
    /// SHA-256 of the original UTF-8 label, before Android Base64 encoding.
    pub digest: [u8; 32],
}
impl std::fmt::Debug for PollAddition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollAddition([redacted])")
    }
}

// Android 2.26.43.72 Exp.A02 0004..00a6 checks the list before lookup.
// Rust already has the decoded SHA-256 bytes. Empty lists withdraw a ballot.
pub(crate) fn valid_selection<T: AsRef<[u8]>>(hashes: &[T], limit: u32) -> bool {
    hashes.len() <= 12
        && (limit == 0 || hashes.len() <= limit as usize)
        && hashes.iter().enumerate().all(|(i, h)| {
            h.as_ref().len() == 32 && !hashes[..i].iter().any(|prev| prev.as_ref() == h.as_ref())
        })
}
