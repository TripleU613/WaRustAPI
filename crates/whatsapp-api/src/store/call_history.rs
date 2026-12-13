//! Account-local call history and read-only journal projections.
mod detail;
pub use detail::CallDetailRows;
mod info;
mod reminder;
use super::{ConsumerId, ReadTx, Table, WriteTx, to_json};
use crate::{
    Error, Result,
    model::{
        call_log::{CallHistoryKey, CallHistoryRow},
        ids::{AccountGeneration, EventCursor},
        message::MessageContent,
        time::Timestamp,
    },
    sync::SyncEvent,
};
pub use info::{CallInfoQuery, CallInfoRow};

/// Which Android call-log projection to return from a journal batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallHistoryView {
    /// Ordinary sender reports before Android's prior-row decision.
    Candidates,
    /// Only ordinary reports with local history, returning the local row.
    Matched,
    /// Quoted display snapshots, including quotes without local history.
    Quotes,
}

impl CallHistoryKey {
    fn record_key(&self, generation: AccountGeneration) -> Result<Vec<u8>> {
        // Android 2.26.43.72 0kd.A07 001a..006e binds exactly these four
        // columns. The group and timestamp are not lookup columns.
        to_json(&(
            "call-history-v1",
            generation,
            &self.call_id,
            &self.user,
            self.from_me,
            self.transaction_id,
        ))
    }

    /// Read the current generation's explicitly saved local row.
    pub fn read_local(&self, tx: &ReadTx<'_>) -> Result<Option<CallHistoryRow>> {
        let row: Option<CallHistoryRow> =
            tx.get_json(Table::Inbox, &self.record_key(tx.generation())?, 1)?;
        if row.as_ref().is_some_and(|r| &r.key != self) {
            return Err(Error::invalid("call_history", "stored call key mismatch"));
        }
        Ok(row)
    }

    /// Remove this local row only. Historical journal events are independent.
    pub fn delete_local(&self, tx: &mut WriteTx<'_>) -> Result<bool> {
        tx.delete(Table::Inbox, &self.record_key(tx.generation())?)
    }
}

impl CallHistoryRow {
    /// Save a trusted local row for this account. The last write for the
    /// exact key wins. Never import sender reports as local history.
    pub fn save_local(&self, tx: &mut WriteTx<'_>) -> Result<()> {
        tx.put_json(
            Table::Inbox,
            &self.key.record_key(tx.generation())?,
            1,
            self,
        )
    }
}

impl CallHistoryView {
    /// Join a bounded journal page with local history in one read snapshot.
    /// The limit counts events before filtering. No cursor is acknowledged.
    pub fn read(
        self,
        tx: &ReadTx<'_>,
        consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
    ) -> Result<Vec<CallHistoryRow>> {
        self.read_at(tx, consumer, after, limit, Timestamp::now())
    }

    pub(crate) fn read_at(
        self,
        tx: &ReadTx<'_>,
        consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
        now: Timestamp,
    ) -> Result<Vec<CallHistoryRow>> {
        let (page, _) = tx.display_page(consumer, after, limit, |_, message| {
            // FPs.CR7 can substitute a prior row. Check the host message
            // before that join so the local call time never extends its life.
            if !message.within_disappearing_timer(now) {
                return Ok(false);
            }
            let ordinary = matches!(message.content, MessageContent::CallLog(_));
            Ok(match self {
                Self::Quotes => !ordinary && message.quoted_call.is_some(),
                Self::Matched | Self::Candidates => ordinary,
            })
        })?;
        let mut rows = Vec::new();
        for event in page.events {
            let SyncEvent::NewMessage(message) = event.event else {
                continue;
            };
            let candidate = match self {
                Self::Quotes => CallHistoryRow::reconcile(&message, None),
                Self::Matched | Self::Candidates => CallHistoryRow::from_message(&message, None),
            };
            let Some(mut candidate) = candidate else {
                continue;
            };
            let prior = candidate.key.read_local(tx)?;
            // FPs.CR7 01ee..0248 copies only the local silence reason to
            // a candidate. An ordinary matched report returns the prior row.
            if self == Self::Matched {
                rows.extend(prior);
            } else {
                if let Some(local) = prior {
                    candidate.offer_silence_reason = local.offer_silence_reason;
                }
                rows.push(candidate);
            }
        }
        Ok(rows)
    }
}

/// Identifier-free diagnostic for an ordinary call report with a saved local row.
/// Keep an explicit allowlist here so new private fields never enter CLI output.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MatchedCallSummary {
    /// Local direction.
    pub from_me: bool,
    /// Local video flag.
    pub video: bool,
    /// Local Android result, not the wire value.
    pub result: i32,
    /// Number of participant entries.
    pub participant_count: usize,
    /// DxN.A09 call type after the video-specific mapping.
    pub display_call_type: i32,
    /// Android participant sheet classification for the matched history row.
    pub participant_sheet_code: i32,
    /// Display parts from saved local seconds when applicable.
    pub display_duration: Option<crate::model::call_log::CallDuration>,
    /// Clock path only. No call timestamp or device clock samples.
    pub time_source: Option<crate::model::call_log::CallTimeSource>,
    /// Default, Australian and Canadian English call duration strings.
    pub duration_labels: Option<crate::model::call_log::CallDurationLabels>,
    /// Default English data usage text for a qualifying local call.
    pub data_usage_en: Option<String>,
    /// Outgoing detail with Android property 0x4515 disabled.
    pub outcome_4515_off: Option<crate::model::call_log::CallOutcomeLabel>,
    /// Outgoing detail with Android property 0x4515 enabled.
    pub outcome_4515_on: Option<crate::model::call_log::CallOutcomeLabel>,
    /// Default call heading alternatives for the saved row.
    pub heading: Option<crate::model::call_log::CallHeading>,
    /// Optional notification explanation with the Android property requirement.
    pub notice: Option<crate::model::call_log::CallNotice>,
    /// Name display mode alternatives without the caller identity.
    pub caller_name_modes: Option<crate::model::call_log::CallerNameModes>,
    /// Android icon and color resources under each property combination.
    pub appearances: crate::model::call_log::CallAppearances,
    /// Distinct participants with final result 5.
    pub connected_participants: usize,
    /// Distinct participants with final result 5 or 100.
    pub participants_result_5_or_100: usize,
    /// Saved call result and notification predicates.
    pub notification_checks: crate::model::call_log::CallNotificationChecks,
    /// Android group checks over the saved participant map.
    pub group_checks: crate::model::call_log::CallGroupChecks,
    /// Local offer silence reason.
    pub offer_silence_reason: i32,
    /// Android DxN.A02 check using the stored call link.
    pub silence_invariant_holds: bool,
    /// Absent local projection versus present local details.
    pub has_local_details: bool,
    /// Every retained participant has its local source ID. No IDs are printed.
    pub participant_ids_complete: bool,
    /// Absent on older rows. An explicit None mode is serialized as a string.
    pub notification_mode: Option<crate::model::call_log::CallNotificationMode>,
    /// A joined reminder exists.
    pub has_reminder: bool,
    /// A joined call link exists.
    pub has_call_link: bool,
    /// A creator device was resolved.
    pub has_creator_device: bool,
    /// Joined video flag, absent without a joined DxL row.
    pub joinable_video_call: Option<bool>,
    /// Joined device flag, absent without a joined DxL row.
    pub self_other_device_connected: Option<bool>,
}

impl MatchedCallSummary {
    /// Return only redacted matches, in event order, without acknowledging the page.
    pub fn read(
        tx: &ReadTx<'_>,
        consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
    ) -> Result<Vec<Self>> {
        // FPs.CR7 01ee..0248 returns the existing row for an ordinary hit.
        Ok(CallHistoryView::Matched
            .read(tx, consumer, after, limit)?
            .into_iter()
            .map(|row| {
                let (group_checks, connected_participants, participants_result_5_or_100) =
                    row.participant_summary();
                let local = row.local.as_ref();
                let extra = local.and_then(|d| d.extra.as_ref());
                let display_duration = row.display_duration();
                Self {
                    from_me: row.key.from_me,
                    video: row.video,
                    result: row.result,
                    participant_count: row.participants.len(),
                    display_call_type: row.display_call_type(),
                    participant_sheet_code: row.participant_sheet_code(),
                    display_duration,
                    time_source: row.time_source(),
                    duration_labels: display_duration.map(|duration| duration.english_labels()),
                    data_usage_en: row.data_usage_en(),
                    outcome_4515_off: row.outcome_label(false),
                    outcome_4515_on: row.outcome_label(true),
                    heading: row.heading_with_groups(group_checks),
                    notice: row.notice(),
                    caller_name_modes: row.caller_modes_with_groups(group_checks),
                    appearances: row.appearances(),
                    connected_participants,
                    participants_result_5_or_100,
                    group_checks,
                    notification_checks: row.notification_checks(),
                    offer_silence_reason: row.offer_silence_reason,
                    silence_invariant_holds: row.silence_invariant_holds(false),
                    has_local_details: local.is_some(),
                    participant_ids_complete: local.is_some_and(|d| {
                        row.participants.iter().all(|(user, _)| {
                            d.participant_row_ids
                                .as_ref()
                                .is_some_and(|ids| ids.contains_key(user))
                        })
                    }),
                    notification_mode: local.and_then(|d| d.notification_mode),
                    has_reminder: local.is_some_and(|d| d.reminder.is_some()),
                    has_call_link: local.is_some_and(|d| d.call_link.is_some()),
                    has_creator_device: local
                        .and_then(|d| d.identifiers.as_ref())
                        .is_some_and(|i| i.creator_device.is_some()),
                    joinable_video_call: extra.map(|e| e.joinable_video_call),
                    self_other_device_connected: extra.map(|e| e.self_other_device_connected),
                }
            })
            .collect())
    }
}
