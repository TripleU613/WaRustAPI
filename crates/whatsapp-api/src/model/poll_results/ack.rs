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
    /// Saved local child marked status 21 by the late acknowledgement branch.
    PastDeadline,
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

/// Android message modes and chat preview references for a single poll's chat.
/// Keys are message row IDs. Missing rows stay missing.
#[derive(Default)]
pub struct PollMessageViews {
    /// message.view_mode, including nullable values.
    pub persisted: std::collections::BTreeMap<i64, Option<i32>>,
    /// Loaded 18U.A0M values.
    pub cached: std::collections::BTreeMap<i64, i32>,
    /// Chat 0i4.A0a and A0B() message IDs when available.
    pub preview: [Option<i64>; 2],
}

impl std::fmt::Debug for PollMessageViews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollMessageViews([redacted])")
    }
}

/// Child visibility effect of an acknowledgement. No notification is dispatched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollChildVisibility {
    /// No child needs hiding.
    Unchanged,
    /// No linked row or the message update could not match a row.
    Missing,
    /// The supplied displaced message was removed and matching preview slots invalidated.
    LegacyDisplacement,
    /// Mode 100 was written in both supplied views.
    Hidden {
        /// Ecv.A00 matches at least one chat preview pointer.
        refresh_preview: bool,
    },
}

impl PollMessageViews {
    pub(crate) fn displace(&mut self, id: i64, displacement_property: i32) -> PollChildVisibility {
        if displacement_property >= 1 {
            self.hide(id)
        } else {
            // FZp.A02 -> 0wZ.A0X reason 16 -> 3fo.invoke case 3.
            self.persisted.remove(&id);
            self.cached.remove(&id);
            for slot in &mut self.preview {
                if *slot == Some(id) {
                    *slot = None;
                }
            }
            PollChildVisibility::LegacyDisplacement
        }
    }
    pub(crate) fn refresh(
        &mut self,
        before: [Option<i64>; 2],
        changed: Option<i64>,
        effect: PollChildVisibility,
        query: crate::model::preview::PreviewQuery<'_>,
    ) -> [Option<crate::model::preview::PreviewPointer>; 2] {
        let mut updates = [None; 2];
        if let Some(id) = changed
            && before.contains(&Some(id))
        {
            // Ecv.A00 supplies the same pair with independent slot match flags.
            let replacements = match effect {
                PollChildVisibility::LegacyDisplacement => query.after_delete(id),
                PollChildVisibility::Hidden {
                    refresh_preview: true,
                } => [query.after_hide(id, &self.persisted); 2],
                _ => return updates,
            };
            for (i, old) in before.into_iter().enumerate() {
                if old == Some(id) {
                    self.preview[i] = Some(replacements[i].id);
                    updates[i] = Some(replacements[i]);
                }
            }
        }
        updates
    }

    pub(crate) fn hide(&mut self, child: i64) -> PollChildVisibility {
        let Some(mode) = self.persisted.get_mut(&child) else {
            return PollChildVisibility::Missing;
        };
        // FZp.A06 and A02 pass 0x64 to 0xT.A0C, then DBc.A1J.
        *mode = Some(100);
        self.cached.insert(child, 100);
        PollChildVisibility::Hidden {
            refresh_preview: self.preview.contains(&Some(child)),
        }
    }
}

impl PollOptionSnapshot<'_> {
    /// As acknowledge_with_views, additionally refill any affected
    /// preview slots using this chat's pre-change available rows. The third
    /// result carries the newly applied row/sort pairs for changed slots only.
    pub fn acknowledge_with_preview(
        &mut self,
        proposal: &PollAddition,
        ack: PollOptionAck,
        limit: usize,
        views: &mut PollMessageViews,
        displacement_property: i32,
        query: crate::model::preview::PreviewQuery<'_>,
    ) -> (
        PollAckResult,
        PollChildVisibility,
        [Option<crate::model::preview::PreviewPointer>; 2],
    ) {
        let before = views.preview;
        let (result, effect, changed) =
            self.apply_with_views(proposal, ack, limit, views, displacement_property);
        let updates = views.refresh(before, changed, effect, query);
        (result, effect, updates)
    }

    /// Apply an acknowledgement including rejection cleanup. Supply the
    /// Android 1xJ.A00 property 0x9416 for previously accepted children.
    /// Rejected pending children always use the view-mode write.
    pub fn acknowledge_with_views(
        &mut self,
        proposal: &PollAddition,
        ack: PollOptionAck,
        limit: usize,
        views: &mut PollMessageViews,
        displacement_property: i32,
    ) -> (PollAckResult, PollChildVisibility) {
        let (result, effect, _) =
            self.apply_with_views(proposal, ack, limit, views, displacement_property);
        (result, effect)
    }

    fn apply_with_views(
        &mut self,
        proposal: &PollAddition,
        ack: PollOptionAck,
        limit: usize,
        views: &mut PollMessageViews,
        displacement_property: i32,
    ) -> (PollAckResult, PollChildVisibility, Option<i64>) {
        let mut changed = None;
        // The winning decision refers to positions before the replacement.
        let children: Vec<_> = self.rows.iter().map(|r| r.child).collect();
        let result = self.acknowledge(proposal, ack, limit);
        let effect = match result {
            PollAckResult::Duplicate | PollAckResult::Capacity => {
                // FZp.A04 always invokes 16P.A04, even after a failed hide.
                changed = Some(ack.child);
                let effect = views.hide(ack.child);
                self.rows.retain(|r| {
                    r.child != Some(ack.child) || r.option.source != PollOptionSource::Pending
                });
                effect
            }
            PollAckResult::Accepted(
                PollOptionDecision::ReplaceDuplicate(i) | PollOptionDecision::Displace(i),
            ) => {
                // Cw9 0608..0614, 0660..066c calls A02 on a loaded old child.
                match children[i] {
                    Some(id) if views.persisted.contains_key(&id) => {
                        changed = Some(id);
                        views.displace(id, displacement_property)
                    }
                    _ => PollChildVisibility::Missing,
                }
            }
            _ => PollChildVisibility::Unchanged,
        };
        (result, effect, changed)
    }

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
    fn rejected_children_clear_pending_even_when_the_message_is_missing() {
        use PollChildVisibility::*;
        for duplicate in [false, true] {
            for found in [false, true] {
                let (p, mut a, mut s) = fixture();
                a.time_ms = 201;
                if duplicate {
                    s.rows[0].option.name = Some("B");
                }
                let mut v = PollMessageViews {
                    preview: [None, Some(42)],
                    ..Default::default()
                };
                v.persisted.insert(41, Some(8));
                v.cached.insert(42, 5);
                if found {
                    v.persisted.insert(42, None);
                }
                let (decision, effect) = s.acknowledge_with_views(&p, a, 1, &mut v, 0);
                assert_eq!(decision, if duplicate { Duplicate } else { Capacity });
                assert_eq!(
                    effect,
                    if found {
                        Hidden {
                            refresh_preview: true,
                        }
                    } else {
                        Missing
                    }
                );
                assert_eq!(v.persisted.get(&42), found.then_some(&Some(100)));
                assert_eq!(v.cached[&42], if found { 100 } else { 5 });
                assert_eq!(v.persisted[&41], Some(8));
                assert_eq!(s.rows.len(), 1);
                assert_eq!(s.rows[0].child, Some(41));
                assert_eq!(s.selected, [1, 9, 1]);
                assert_eq!(s.delivered, [9, 1]);
                assert_eq!(
                    s.acknowledge_with_views(&p, a, 1, &mut v, 1),
                    (Unresolved, Unchanged)
                );
            }
        }
    }

    #[test]
    fn displacement_hides_old_child_only_when_enabled() {
        use PollChildVisibility::*;
        for property in [-1, 0, 1, 2] {
            for duplicate in [false, true] {
                let (p, a, mut s) = fixture();
                if duplicate {
                    s.rows[0].option.name = Some("B");
                }
                let mut v = PollMessageViews {
                    preview: [Some(42), None],
                    ..Default::default()
                };
                v.persisted.insert(41, Some(3));
                v.persisted.insert(42, None);
                let (result, effect) = s.acknowledge_with_views(&p, a, 1, &mut v, property);
                assert!(matches!(result, Accepted(_)));
                assert_eq!(
                    effect,
                    if property >= 1 {
                        Hidden {
                            refresh_preview: false,
                        }
                    } else {
                        LegacyDisplacement
                    }
                );
                assert_eq!(v.persisted.get(&41), (property >= 1).then_some(&Some(100)));
                assert_eq!(v.persisted[&42], None);
                assert_eq!(
                    s.acknowledge_with_views(&p, a, 1, &mut v, property),
                    (AlreadyResolved, Unchanged)
                );
                assert_eq!(format!("{v:?}"), "PollMessageViews([redacted])");
            }
        }
    }

    #[test]
    fn legacy_displacement_replaces_only_affected_slots_once() {
        use crate::model::preview::{PreviewPointer, PreviewQuery, PreviewRow};
        for old in [[Some(41), Some(41)], [Some(41), Some(99)], [None, Some(41)]] {
            let (p, a, mut s) = fixture();
            let mut views = PollMessageViews {
                preview: old,
                ..Default::default()
            };
            views.persisted.insert(41, Some(3));
            views.persisted.insert(42, None);
            views.cached.insert(41, 3);
            let rows = [
                PreviewRow {
                    id: 41,
                    sort: 999,
                    ..Default::default()
                },
                PreviewRow {
                    id: 42,
                    sort: 12,
                    ..Default::default()
                },
            ];
            let q = PreviewQuery {
                rows: &rows,
                now: 0,
                extended: true,
                mode_nine_fallback: false,
            };
            let (_, effect, updates) = s.acknowledge_with_preview(&p, a, 1, &mut views, 0, q);
            assert_eq!(effect, PollChildVisibility::LegacyDisplacement);
            assert_eq!(
                updates,
                old.map(|x| (x == Some(41)).then_some(PreviewPointer { id: 42, sort: 12 }))
            );
            assert!(!views.persisted.contains_key(&41) && !views.cached.contains_key(&41));
            assert_eq!(
                views.preview,
                old.map(|x| if x == Some(41) { Some(42) } else { x })
            );
            assert_eq!(
                s.acknowledge_with_preview(&p, a, 1, &mut views, 0, q),
                (AlreadyResolved, PollChildVisibility::Unchanged, [None; 2])
            );
        }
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
    #[test]
    fn hidden_preview_only_updates_matching_slots() {
        use crate::model::preview::{PreviewPointer, PreviewQuery, PreviewRow};
        for (hidden, property) in [(41, 1), (42, 0)] {
            let (p, mut a, mut s) = fixture();
            if hidden == 42 {
                a.time_ms = 201;
            }
            let mut views = PollMessageViews {
                preview: [Some(hidden), Some(99)],
                ..Default::default()
            };
            views
                .persisted
                .extend([(41, None), (42, None), (70, Some(100))]);
            let rows = [hidden, 70, 99].map(|id| PreviewRow {
                id,
                sort: if id == 99 { 3 } else { id },
                ..Default::default()
            });
            let q = PreviewQuery {
                rows: &rows,
                now: 0,
                extended: false,
                mode_nine_fallback: false,
            };
            let (_, effect, updates) =
                s.acknowledge_with_preview(&p, a, 1, &mut views, property, q);
            assert_eq!(
                effect,
                PollChildVisibility::Hidden {
                    refresh_preview: true
                }
            );
            assert_eq!(updates, [Some(PreviewPointer { id: 99, sort: 3 }), None]);
            let chat = crate::model::preview::ChatPreview {
                display: PreviewPointer {
                    id: hidden,
                    sort: hidden,
                },
                last: PreviewPointer { id: 99, sort: 3 },
                last_sticker_annotation_sort_id: 10,
                sort_timestamp: 200,
            };
            let write = chat
                .hidden_write(updates, |id| {
                    assert_eq!(id, 99);
                    Some((150, None))
                })
                .unwrap();
            assert_eq!(write.display, chat.last);
            assert_eq!(write.last, chat.last);
            assert_eq!(write.sort_timestamp, 150);
            assert_eq!(write.last_sticker_annotation_sort_id, 10);
            assert_eq!(views.preview, [Some(99); 2]);
            assert_eq!(
                s.acknowledge_with_preview(&p, a, 1, &mut views, property, q)
                    .2,
                [None; 2]
            );
        }
    }
}
