//! Private, sender-reported poll and quiz totals.
use super::message::MediaReference;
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
