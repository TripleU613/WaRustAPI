//! Android 2.26.43.72 FZp.Cw9. Work only on a supplied single-poll snapshot.
use super::{PollAddition, PollOptionDecision, PollOptionRow, PollOptionSource};

/// Persisted option and its child linkage for one poll.
#[derive(Clone, Copy)]
pub struct PollStoredOption<'a> {
    /// message_poll_option._id
    pub id: i64,
    /// add_option_message_row_id
    pub child: Option<i64>,
    /// contributor_jid_row_id
    pub contributor: Option<i64>,
    /// Decoded option_sha256.
    pub digest: Option<[u8; 32]>,
    /// Option fields and timestamp state.
    pub option: PollOptionRow<'a>,
}

/// Local rows for a single poll. Reference vectors contain option IDs,
/// including repeated references from different ballots.
#[derive(Default)]
pub struct PollOptionSnapshot<'a> {
    /// Persisted order.
    pub rows: Vec<PollStoredOption<'a>>,
    /// message_add_on_poll_vote_selected_option references.
    pub selected: Vec<i64>,
    /// poll_vote_delivered_option references.
    pub delivered: Vec<i64>,
}

/// Acknowledgement for the supplied proposal, after deadline validation.
#[derive(Clone, Copy)]
pub struct PollOptionAck {
    /// Original child direction.
    pub from_me: bool,
    /// 18c.A00
    pub parent_state: i32,
    /// 18U.B96()
    pub status: i32,
    /// 18U.A0k
    pub child: i64,
    /// 18U.A0E
    pub time_ms: i64,
}

impl std::fmt::Debug for PollStoredOption<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollStoredOption([redacted])")
    }
}
impl std::fmt::Debug for PollOptionSnapshot<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollOptionSnapshot([redacted])")
    }
}
impl std::fmt::Debug for PollOptionAck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollOptionAck([redacted])")
    }
}

/// Result for the supplied snapshot. Only Accepted changes its rows.
#[derive(Debug, PartialEq, Eq)]
pub enum PollAckResult {
    /// Ineligible message state, timestamp or child.
    Ignored,
    /// An accepted option already carries this child.
    AlreadyResolved,
    /// No single consistent pending candidate.
    Unresolved,
    /// Separate rejection handling required.
    Duplicate,
    /// Separate rejection handling required.
    Capacity,
    /// The timestamp or replacement was applied. Decision indexes refer to pre-update rows.
    Accepted(PollOptionDecision),
}

impl PollOptionSnapshot<'_> {
    /// Reconcile a validated own acknowledgement against this poll. Supply
    /// a complete snapshot with the child stanza ID and contributor resolved.
    pub fn acknowledge(
        &mut self,
        proposal: &PollAddition,
        ack: PollOptionAck,
        limit: usize,
    ) -> PollAckResult {
        use PollAckResult::*;
        use PollOptionSource::*;
        // 1e4.<clinit>/A00/A04 ranks at or above 4, excluding 1dX.A0J
        // statuses 7,20,21. Unknown status has rank -1.
        if !ack.from_me
            || ack.parent_state != 0
            || ack.child == -1
            || ack.time_ms <= 0
            || !matches!(
                ack.status,
                4 | 15 | 5 | 11 | 12 | 13 | 8 | 18 | 17 | 16 | 9 | 10 | 6 | 22
            )
        {
            return Ignored;
        }
        // FZp.Cw9 00c4..017c checks child row identity before label matching.
        let mut pending = None;
        let mut ambiguous = false;
        for (i, r) in self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.child == Some(ack.child))
        {
            if matches!(r.option.source, Added(_)) {
                return AlreadyResolved;
            }
            if r.option.source != Pending || pending.replace(i).is_some() {
                ambiguous = true;
            }
        }
        let Some(i) = pending.filter(|_| !ambiguous) else {
            return Unresolved;
        };
        let mut candidate = self.rows[i];
        // Require the caller's supplied proposal and row to agree.
        if candidate.digest != Some(proposal.digest)
            || candidate.option.name != Some(proposal.name.as_str())
            || candidate.contributor.is_none_or(|id| id == -1)
            || self.rows.iter().filter(|r| r.id == candidate.id).count() != 1
        {
            return Unresolved;
        }
        let options: Vec<_> = self.rows.iter().map(|r| r.option).collect();
        let decision = proposal.resolve_option(
            &options,
            limit,
            Some(ack.time_ms),
            candidate.option.stanza_id,
        );
        candidate.option.source = Added(ack.time_ms);
        match decision {
            PollOptionDecision::Duplicate => return Duplicate,
            PollOptionDecision::Capacity => return Capacity,
            PollOptionDecision::Deferred => return Unresolved,
            PollOptionDecision::Insert => {
                // Cw9 0558..05dc and 16P.A00: an already accepted digest is not timestamped again.
                if self
                    .rows
                    .iter()
                    .any(|r| r.digest == candidate.digest && matches!(r.option.source, Added(_)))
                {
                    return Unresolved;
                }
                self.rows[i] = candidate;
            }
            PollOptionDecision::ReplaceDuplicate(j) | PollOptionDecision::Displace(j) => {
                let old = self.rows[j].id;
                if self.rows.iter().filter(|r| r.id == old).count() != 1 {
                    return Unresolved;
                }
                if matches!(decision, PollOptionDecision::ReplaceDuplicate(_)) {
                    // 16P.A0E updates the accepted row. A04 clears the pending row.
                    candidate.id = old;
                    self.rows[j] = candidate;
                    self.rows.remove(i);
                } else {
                    // Cw9 0466..0486, 16P.A01: promote pending and remove
                    // the displaced option and both kinds of vote references.
                    self.rows[i] = candidate;
                    self.rows.remove(j);
                    self.selected.retain(|id| *id != old);
                    self.delivered.retain(|id| *id != old);
                }
            }
        }
        Accepted(decision)
    }
}

#[cfg(test)]
mod tests {
    use super::{PollAckResult::*, PollOptionSource::*, *};
    fn fixture() -> (PollAddition, PollOptionAck, PollOptionSnapshot<'static>) {
        let p = PollAddition {
            poll_id: crate::model::ids::MessageId::new("P").unwrap(),
            creator: "local".into(),
            name: "B".into(),
            hash: None,
            digest: [2; 32],
        };
        let ack = PollOptionAck {
            from_me: true,
            parent_state: 0,
            status: 4,
            child: 42,
            time_ms: 100,
        };
        let mut rows = vec![];
        for (id, name, source) in [(1, "A", Added(200)), (2, "B", Pending)] {
            rows.push(PollStoredOption {
                id,
                child: Some(40 + id),
                contributor: Some(5),
                digest: Some([id as u8; 32]),
                option: PollOptionRow {
                    name: Some(name),
                    source,
                    hash: None,
                    stanza_id: Some(name),
                },
            });
        }
        (
            p,
            ack,
            PollOptionSnapshot {
                rows,
                selected: vec![1, 9, 1],
                delivered: vec![9, 1],
            },
        )
    }
    #[test]
    fn replacement_preserves_duplicate_identity_but_removes_displaced_references() {
        for duplicate in [false, true] {
            let (p, a, mut s) = fixture();
            if duplicate {
                s.rows[0].option.name = Some(" B ");
            }
            let result = s.acknowledge(&p, a, 1);
            assert_eq!(
                result,
                Accepted(if duplicate {
                    PollOptionDecision::ReplaceDuplicate(0)
                } else {
                    PollOptionDecision::Displace(0)
                })
            );
            assert_eq!(s.rows.len(), 1);
            assert_eq!(s.rows[0].id, if duplicate { 1 } else { 2 });
            assert_eq!(s.rows[0].option.source, Added(100));
            assert_eq!(s.selected, if duplicate { vec![1, 9, 1] } else { vec![9] });
            assert_eq!(s.delivered, if duplicate { vec![9, 1] } else { vec![9] });
            assert_eq!(s.acknowledge(&p, a, 1), AlreadyResolved);
        }
    }
    #[test]
    fn only_unique_eligible_children_can_acquire_time() {
        let (p, a, mut s) = fixture();
        for status in [-1, 0, 1, 2, 3, 7, 14, 19, 20, 21, 23] {
            assert_eq!(s.acknowledge(&p, PollOptionAck { status, ..a }, 2), Ignored);
        }
        for bad in [
            PollOptionAck { child: -1, ..a },
            PollOptionAck { time_ms: 0, ..a },
            PollOptionAck {
                from_me: false,
                ..a
            },
            PollOptionAck {
                parent_state: 1,
                ..a
            },
        ] {
            assert_eq!(s.acknowledge(&p, bad, 2), Ignored);
        }
        s.rows.push(PollStoredOption { id: 3, ..s.rows[1] });
        assert_eq!(s.acknowledge(&p, a, 2), Unresolved);
        s.rows.pop();
        assert_eq!(s.rows[1].option.source, Pending);
        assert_eq!(
            s.acknowledge(&p, a, 2),
            Accepted(PollOptionDecision::Insert)
        );
        assert_eq!(s.acknowledge(&p, a, 2), AlreadyResolved);
    }
    #[test]
    fn losing_claims_do_not_change_ballots() {
        let (p, mut a, mut s) = fixture();
        a.time_ms = 201;
        assert_eq!(s.acknowledge(&p, a, 1), Capacity);
        s.rows[0].option.name = Some("B");
        assert_eq!(s.acknowledge(&p, a, 1), Duplicate);
        assert_eq!(s.rows[1].option.source, Pending);
        assert_eq!(s.selected, [1, 9, 1]);
        assert_eq!(s.delivered, [9, 1]);
    }
}
