//! Android 2.26.43.72 management bulk selection and local dispatch decisions.
mod reply;
mod request;
use super::{Jid, ProtocolStore, Result, SuggestionManagement, invalid, management_in};
pub use reply::SuggestionIdentity;
pub use request::SuggestionRequest;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `2wQ.<clinit>` in ordinal order.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionAction {
    /// Accept selected suggestions.
    Approve,
    /// Decline selected suggestions.
    Reject,
    /// Withdraw suggestions.
    Cancel,
}

/// Offline inputs from the view model. Row-state keys are private group JIDs.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuggestionBulkInput {
    /// User-selected operation.
    pub action: SuggestionAction,
    /// Simulated result of 07p.A0T. No connectivity check is performed.
    pub available: bool,
    /// Optional current and maximum counts overriding saved links and configuration.
    pub capacity: Option<[i32; 2]>,
    /// Whether the partial-capacity prompt has been accepted.
    #[serde(default)]
    pub confirmed: bool,
    /// A06 state overrides by group. Missing entries start at zero.
    #[serde(default)]
    pub row_states: BTreeMap<String, i32>,
    /// Simulate a row callback at this zero-based visible index, excluding headers.
    /// None uses the bulk action and its idle-state filter.
    pub row_index: Option<usize>,
    /// Optional offline request fixture ID. No ID is generated or reserved.
    pub request_id: Option<String>,
    /// Optional simulated job completion, applied only after selection.
    pub simulated_result: Option<SuggestionResult>,
}

/// Typed offline equivalents of the two results consumed by 3jy case 18.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SuggestionResult {
    /// Offline binary IQ payload, including the leading flags byte.
    Iq {
        /// Expected correlation ID.
        expected_id: String,
        /// Private hexadecimal frame payload.
        frame_hex: String,
    },
    /// 2hK carries the group IDs associated with individual errors.
    Reply {
        /// Empty for an entirely successful selection.
        failed_groups: Vec<String>,
    },
    /// 2hL marks the entire job unsuccessful.
    Failure,
}

impl std::fmt::Debug for SuggestionResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Iq { .. } => f.write_str("Iq([redacted])"),
            Self::Failure => f.write_str("Failure"),
            Self::Reply { failed_groups } => f
                .debug_struct("Reply")
                .field("failure_count", &failed_groups.len())
                .finish(),
        }
    }
}

/// Simulated group-level UI updates. Maps contain private addresses.
#[derive(Serialize)]
pub struct SuggestionUpdates {
    /// Distinct groups entering row state 1.
    pub pending: BTreeMap<String, i32>,
    /// Group overrides for the following view. Unmentioned rows retain their state.
    pub settled: BTreeMap<String, i32>,
    /// Distinct successful groups in the action-specific notification.
    pub completed: usize,
    /// Distinct groups entering state 5.
    pub failed: usize,
    /// Recognized error values by group, populated only by an IQ payload.
    pub errors: BTreeMap<String, Vec<String>>,
    /// Optional identity attributes by zero-based target index. Private, unverified.
    pub identities: BTreeMap<usize, SuggestionIdentity>,
}

impl std::fmt::Debug for SuggestionUpdates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuggestionUpdates")
            .field("completed", &self.completed)
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl SuggestionResult {
    fn project(
        &self,
        action: SuggestionAction,
        targets: &[SuggestionTarget],
    ) -> Result<SuggestionUpdates> {
        // A03 emits bucket 0 first. subgroupAction$3.A00 converts it to state 1.
        let pending: BTreeMap<_, _> = targets.iter().map(|t| (t.group.clone(), 1)).collect();
        let mut settled = pending.clone();
        // 3jP 0332..039e passes 2/3/4 as A03's final parameter. The collector
        // maps bucket 2 to this action state, and bucket 1 to state 5.
        let success = match action {
            SuggestionAction::Approve => 2,
            SuggestionAction::Reject => 3,
            SuggestionAction::Cancel => 4,
        };
        let mut errors = BTreeMap::new();
        let mut identities = BTreeMap::new();
        match self {
            Self::Iq {
                expected_id,
                frame_hex,
            } => {
                let decoded = reply::decode(expected_id, frame_hex, action, targets)?;
                errors = decoded.errors;
                identities = decoded.identities;
                for (group, state) in &mut settled {
                    *state = if errors.contains_key(group) {
                        5
                    } else {
                        success
                    };
                }
            }
            Self::Failure => settled.values_mut().for_each(|v| *v = 5),
            Self::Reply { failed_groups } => {
                // 3jy.invokeSuspend 1b98..1bd6 subtracts the reported failures
                // from the original groups. A06 updates every row by group key.
                settled.values_mut().for_each(|v| *v = success);
                for group in failed_groups {
                    *settled
                        .get_mut(group)
                        .ok_or_else(|| invalid("unselected suggestion result group"))? = 5;
                }
            }
        }
        let failed = settled.values().filter(|v| **v == 5).count();
        let completed = settled.len() - failed;
        Ok(SuggestionUpdates {
            pending,
            settled,
            completed,
            failed,
            errors,
            identities,
        })
    }
}

/// Local outcome only. No variant establishes server acceptance.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionDecision {
    /// A0w finds no selectable rows.
    Empty,
    /// The availability predicate failed.
    Unavailable,
    /// Members can only cancel.
    MemberRestricted,
    /// The administrator row has no cancellation button.
    AdminRestricted,
    /// No matching Android bulk callback was found for this operation.
    NoBulkEntry,
    /// No room for additional groups.
    Full,
    /// Approval would exceed the remaining capacity.
    Confirm,
    /// Target list constructed locally.
    Selected,
}

/// Private target for a simulated action.
#[derive(Serialize)]
pub struct SuggestionTarget {
    /// Suggested group address.
    pub group: String,
    /// The 7x4 creator address, omitted for cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
}

impl std::fmt::Debug for SuggestionBulkInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuggestionBulkInput")
            .field("action", &self.action)
            .field("state_count", &self.row_states.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for SuggestionTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuggestionTarget")
            .field("has_creator", &self.creator.is_some())
            .finish_non_exhaustive()
    }
}

/// Origin of the limit used for the local approval decision.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionCapacitySource {
    /// Explicit current and maximum pair.
    Override,
    /// Saved group links and settled configuration property 1238.
    SavedProperty,
    /// Saved group links and the bundled Android default.
    ApkDefault,
}

fn saved_capacity(
    tx: &crate::store::ReadTx<'_>,
    parent: &Jid,
) -> Result<([i32; 2], SuggestionCapacitySource)> {
    // 0jY.A02 takes the size of 0ja.A04's parent-scoped set. Our local
    // projection may lack links that have not arrived on this client.
    let index = super::super::community::communities_in(tx)?;
    let id = parent.to_string();
    let used = index
        .parents
        .iter()
        .find(|p| p.jid == id)
        .ok_or_else(|| invalid("missing community snapshot for suggestion capacity"))?
        .children
        .len();
    let used = i32::try_from(used).map_err(|_| invalid("too many saved subgroups"))?;
    // ManagementViewModel.A05 0028..0038 adds one to 0x4d6.
    // 08Y.A0Q boxes 100 in v3 at 0876..0882 and stores it at 09c4.
    let (base, source) = match crate::transport::abprops::property_value_in(tx, 0x4d6)? {
        Some(v) => (v, SuggestionCapacitySource::SavedProperty),
        None => (100, SuggestionCapacitySource::ApkDefault),
    };
    if base < 0 {
        return Err(invalid("negative suggestion group limit"));
    }
    let limit = base
        .checked_add(1)
        .ok_or_else(|| invalid("suggestion group limit overflow"))?;
    Ok(([used, limit], source))
}

/// Display order matches management.existing followed by management.proposed.
/// Headers are omitted. Positions distinguish multiple creators of the same group.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SuggestionRowTransition {
    /// State when the operator selected the action.
    pub initial: i32,
    /// State during the simulated job.
    pub pending: i32,
    /// State after completion.
    pub settled: i32,
}

/// 2.26.43.72 2hO constructor fields A02, A01 and A00.
/// Confirmation re-enters A0w with the action, without freezing target IDs.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub struct SuggestionPrompt {
    /// Action carried by the confirmation callback.
    pub action: SuggestionAction,
    /// Number of idle rows when prompted.
    pub selected: i32,
    /// Places left at prompt time.
    pub remaining: i32,
}

/// A local decision. JSON targets include private JIDs.
#[derive(Debug, Serialize)]
pub struct SuggestionBulkPreview {
    /// Requested action.
    pub action: SuggestionAction,
    /// Initial buttons in binding order for a single row. None for bulk.
    pub row_buttons: Option<&'static [SuggestionAction]>,
    /// Result of the Android checks.
    pub decision: SuggestionDecision,
    /// Number of eligible rows before availability and role checks.
    pub eligible: usize,
    /// Current and maximum group counts when approval reached the capacity check.
    pub capacity: Option<[i32; 2]>,
    /// How the capacity was obtained.
    pub capacity_source: Option<SuggestionCapacitySource>,
    /// Native prompt values if partial capacity requires confirmation.
    pub prompt: Option<SuggestionPrompt>,
    /// Available places in the 2hO confirmation prompt.
    pub remaining: Option<i32>,
    /// Ordered selection, empty unless selected.
    pub targets: Vec<SuggestionTarget>,
    /// Private comparison payload if an ID was supplied and selection succeeded.
    pub request: Option<SuggestionRequest>,
    /// A06 transitions for every visible suggestion, empty without a simulated job.
    pub rows: Vec<SuggestionRowTransition>,
    /// Local UI projection when a simulated result accompanied a selection.
    pub updates: Option<SuggestionUpdates>,
}

/// Evaluate the current management view without changing it or sending anything.
pub fn preview_suggestion_bulk(
    store: &ProtocolStore,
    parent: &Jid,
    input: &SuggestionBulkInput,
) -> Result<Option<SuggestionBulkPreview>> {
    parent.require_group_id()?;
    store.read(|tx| {
        let Some(view) = management_in(tx, parent)? else {
            return Ok(None);
        };
        let mut preview = evaluate_with(view, input, || saved_capacity(tx, parent))?;
        if let Some(id) = input.request_id.as_deref()
            && preview.decision == SuggestionDecision::Selected
        {
            if let Some(SuggestionResult::Iq { expected_id, .. }) = &input.simulated_result
                && expected_id != id
            {
                return Err(invalid("suggestion request and reply IDs differ"));
            }
            preview.request = Some(request::encode(
                parent,
                id,
                preview.action,
                &preview.targets,
            )?);
        }
        Ok(Some(preview))
    })
}

fn evaluate_with(
    view: SuggestionManagement,
    input: &SuggestionBulkInput,
    resolve: impl FnOnce() -> Result<([i32; 2], SuggestionCapacitySource)>,
) -> Result<SuggestionBulkPreview> {
    use SuggestionDecision::*;
    let action = input.action;
    // A06 applies the state map by group JID. A0w ignores headers and
    // selects only 3Fq.A00 == 0, preserving section order and repetitions.
    let display = || view.existing.iter().chain(&view.proposed);
    let initial = |group: &str| input.row_states.get(group).copied().unwrap_or(0);
    // 2.26.43.72 A04 installs 3l5 case 2. Its invoke at 0322..0342
    // passes a singleton to 3jP case 1 without traversing A0w.
    let rows: Vec<_> = match input.row_index {
        // 2V4.A0c binds setupButtons only in state 0. Resolve the
        // position before checking state so the selection never shifts.
        Some(index) => {
            let row = display()
                .nth(index)
                .ok_or_else(|| invalid("suggestion row outside management view"))?;
            if initial(&row.jid) == 0 {
                vec![row]
            } else {
                Vec::new()
            }
        }
        None => display().filter(|r| initial(&r.jid) == 0).collect(),
    };
    // 2.26.43.72 2V4.setupButtons assigns 3Np cases 46/47 to ADMIN
    // and case 48 to MEMBER. Only idle rows reach this binding.
    let row_buttons = input.row_index.map(|_| -> &'static [SuggestionAction] {
        use SuggestionAction::*;
        match (rows.is_empty(), view.admin) {
            (true, _) => &[],
            (false, true) => &[Approve, Reject],
            (false, false) => &[Cancel],
        }
    });
    let mut result = SuggestionBulkPreview {
        row_buttons,
        action,
        decision: Empty,
        eligible: rows.len(),
        capacity: None,
        capacity_source: None,
        prompt: None,
        remaining: None,
        rows: Vec::new(),
        targets: Vec::new(),
        request: None,
        updates: None,
    };
    if rows.is_empty() {
        return Ok(result);
    }
    // 2.26.43.72 A0w direct callers: 3Np.onClick (approve), 3Pb.Bnu
    // (reject), 3PX.Bnu (2hO approval confirmation). Cancel is row-only.
    if input.row_index.is_none() && action == SuggestionAction::Cancel {
        result.decision = NoBulkEntry;
        return Ok(result);
    }
    // A missing button cannot launch the job or test availability.
    if row_buttons.is_some_and(|buttons| !buttons.contains(&action)) {
        result.decision = if view.admin {
            AdminRestricted
        } else {
            MemberRestricted
        };
        return Ok(result);
    }
    // 3jP.invokeSuspend case 1, 019a..0200, before the capacity check.
    if !input.available {
        result.decision = Unavailable;
        return Ok(result);
    }
    if !view.admin && action != SuggestionAction::Cancel {
        result.decision = MemberRestricted;
        return Ok(result);
    }
    if action == SuggestionAction::Approve {
        let ([used, limit], source) = match input.capacity {
            Some(pair) => (pair, SuggestionCapacitySource::Override),
            None => resolve()?,
        };
        result.capacity = Some([used, limit]);
        result.capacity_source = Some(source);
        if used < 0 || limit < 0 {
            return Err(invalid("invalid suggestion capacity"));
        }
        let count = i32::try_from(rows.len()).map_err(|_| invalid("too many suggestions"))?;
        // 3jP 0218..029a uses Java int arithmetic and 2LC.A06/A07 pair order.
        let excess = used.wrapping_add(count).wrapping_sub(limit);
        if excess > 0 {
            if used >= limit {
                result.decision = Full;
                return Ok(result);
            }
            if input.row_index.is_some() || !input.confirmed {
                result.decision = Confirm;
                let remaining = count.wrapping_sub(excess);
                result.remaining = Some(remaining);
                result.prompt = Some(SuggestionPrompt {
                    action,
                    selected: count,
                    remaining,
                });
                return Ok(result);
            }
        }
    }
    // 029a..039e builds both lists in full even after confirmation.
    // Ordinals 0/1 capture 7x4(group,creator), ordinal 2 captures groups.
    result.decision = Selected;
    result.targets = rows
        .into_iter()
        .map(|row| SuggestionTarget {
            group: row.jid.clone(),
            creator: (action != SuggestionAction::Cancel).then(|| row.creator.clone()),
        })
        .collect();
    result.updates = input
        .simulated_result
        .as_ref()
        .map(|r| r.project(action, &result.targets))
        .transpose()?;
    if let Some(updates) = &result.updates {
        // Android 2.26.43.72 ManagementViewModel.A06 0048..009c:
        // each emission replaces matching rows and carries forward every other state.
        result.rows = display()
            .map(|row| {
                let initial = initial(&row.jid);
                let pending = updates.pending.get(&row.jid).copied().unwrap_or(initial);
                let settled = updates.settled.get(&row.jid).copied().unwrap_or(pending);
                SuggestionRowTransition {
                    initial,
                    pending,
                    settled,
                }
            })
            .collect();
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::super::SuggestedGroup;
    use super::*;
    use SuggestionAction::*;
    use SuggestionDecision::*;
    fn evaluate(
        view: SuggestionManagement,
        input: &SuggestionBulkInput,
    ) -> Result<SuggestionBulkPreview> {
        evaluate_with(view, input, || Err(invalid("no saved test capacity")))
    }
    fn view(admin: bool) -> SuggestionManagement {
        let row = |id: &str, creator: &str, existing| SuggestedGroup {
            parent: "901@g.us".into(),
            jid: id.into(),
            creator: creator.into(),
            subject: None,
            description: None,
            creation_time: 1,
            total_participants_count: 0,
            is_existing_group: existing,
            hidden_group: false,
        };
        SuggestionManagement {
            admin,
            existing: vec![row("903@g.us", "100@lid", true)],
            proposed: vec![
                row("902@g.us", "101@lid", false),
                row("902@g.us", "102@lid", false),
            ],
        }
    }
    #[test]
    fn suggested_groups_bulk_state_role_and_target_shapes() {
        let mut i: SuggestionBulkInput =
            serde_json::from_str(r#"{"action":"reject","available":false}"#).unwrap();
        assert_eq!(evaluate(view(false), &i).unwrap().decision, Unavailable);
        i.available = true;
        assert_eq!(
            evaluate(view(false), &i).unwrap().decision,
            MemberRestricted
        );
        let result = evaluate(view(true), &i).unwrap();
        assert!(!format!("{result:?}").contains("@"));
        assert_eq!(result.targets[0].group, "903@g.us");
        assert_eq!(result.targets[2].creator.as_deref(), Some("102@lid"));
        i.row_states.insert("903@g.us".into(), -1);
        assert!(!format!("{i:?}").contains("@"));
        i.action = Cancel;
        let result = evaluate(view(false), &i).unwrap();
        assert_eq!(result.eligible, 2);
        assert_eq!(result.decision, NoBulkEntry);
        assert!(result.targets.is_empty());
        i.row_index = Some(1);
        let single = evaluate(view(false), &i).unwrap();
        assert_eq!(
            serde_json::to_value(single.targets).unwrap(),
            serde_json::json!([{"group":"902@g.us"}])
        );
        i.row_index = None;
        i.row_states.insert("902@g.us".into(), 1);
        i.available = false;
        assert_eq!(evaluate(view(false), &i).unwrap().decision, Empty);
    }
    #[test]
    fn suggested_groups_bulk_projects_partial_results_by_group_without_reselecting() {
        let mut i:SuggestionBulkInput=serde_json::from_str(r#"{"action":"approve","available":true,"capacity":[0,3],"simulated_result":{"kind":"reply","failed_groups":["902@g.us","902@g.us"]}}"#).unwrap();
        let preview = evaluate(view(true), &i).unwrap();
        assert!(!format!("{preview:?}").contains("@"));
        assert!(!format!("{:?}", i.simulated_result).contains("@"));
        assert_eq!(preview.targets.len(), 3);
        let u = preview.updates.unwrap();
        assert_eq!((u.completed, u.failed), (1, 1));
        assert_eq!(u.pending.len(), 2);
        assert!(u.pending.values().all(|v| *v == 1));
        assert_eq!(u.settled["903@g.us"], 2);
        assert_eq!(u.settled["902@g.us"], 5);
        i.row_states = u.settled;
        let blocked = evaluate(view(true), &i).unwrap();
        assert_eq!(blocked.decision, Empty);
        assert!(blocked.updates.is_none());
        i.row_states.remove("903@g.us");
        assert!(evaluate(view(true), &i).is_err());
    }

    #[test]
    fn suggested_groups_bulk_keeps_display_order_and_untouched_states() {
        let mut i: SuggestionBulkInput = serde_json::from_str(
            r#"{
            "action":"reject","available":true,"row_states":{"903@g.us":4,"999@g.us":1},
            "simulated_result":{"kind":"reply","failed_groups":["902@g.us"]}
        }"#,
        )
        .unwrap();
        let result = evaluate(view(true), &i).unwrap();
        let states = |v: SuggestionBulkPreview| {
            v.rows
                .into_iter()
                .map(|r| (r.initial, r.pending, r.settled))
                .collect::<Vec<_>>()
        };
        assert_eq!(states(result), [(4, 4, 4), (0, 1, 5), (0, 1, 5)]);
        i.row_states.clear();
        assert_eq!(
            states(evaluate(view(true), &i).unwrap()),
            [(0, 1, 3), (0, 1, 5), (0, 1, 5)]
        );
        i.available = false;
        assert!(evaluate(view(true), &i).unwrap().rows.is_empty());
        i.available = true;
        i.simulated_result = None;
        assert!(evaluate(view(true), &i).unwrap().rows.is_empty());
    }
    #[test]
    fn suggested_groups_bulk_maps_action_states_and_whole_job_failure() {
        let mut i: SuggestionBulkInput = serde_json::from_str(
            r#"{"action":"reject","available":true,"simulated_result":{"kind":"failure"}}"#,
        )
        .unwrap();
        let failure = evaluate(view(true), &i).unwrap().updates.unwrap();
        assert_eq!((failure.completed, failure.failed), (0, 2));
        assert!(failure.settled.values().all(|v| *v == 5));
        i.simulated_result = Some(SuggestionResult::Reply {
            failed_groups: vec![],
        });
        for (action, state) in [(Approve, 2), (Reject, 3)] {
            i.action = action;
            i.capacity = Some([0, 3]);
            let u = evaluate(view(true), &i).unwrap().updates.unwrap();
            assert_eq!((u.completed, u.failed), (2, 0));
            assert!(u.settled.values().all(|v| *v == state));
        }
        i.action = Cancel;
        i.row_index = Some(1);
        let u = evaluate(view(false), &i).unwrap().updates.unwrap();
        assert_eq!(u.settled["902@g.us"], 4);
        assert_eq!(u.completed, 1);
        i.row_index = None;
        i.action = Approve;
        i.capacity = Some([1, 3]);
        assert!(evaluate(view(true), &i).unwrap().updates.is_none());
    }

    #[test]
    fn suggested_groups_single_callback_selects_one_creator_and_updates_both_rows() {
        let mut i: SuggestionBulkInput = serde_json::from_str(
            r#"{
            "action":"approve","available":true,"row_index":2,"capacity":[2,3],
            "row_states":{"903@g.us":4,"902@g.us":0},
            "simulated_result":{"kind":"reply","failed_groups":[]}
        }"#,
        )
        .unwrap();
        let result = evaluate(view(true), &i).unwrap();
        assert_eq!(result.decision, Selected);
        assert_eq!((result.eligible, result.targets.len()), (1, 1));
        assert_eq!(result.targets[0].creator.as_deref(), Some("102@lid"));
        assert_eq!(
            result
                .rows
                .iter()
                .map(|r| (r.initial, r.pending, r.settled))
                .collect::<Vec<_>>(),
            [(4, 4, 4), (0, 1, 2), (0, 1, 2)]
        );
        assert_eq!(result.updates.unwrap().completed, 1);
        i.capacity = Some([3, 3]);
        assert_eq!(evaluate(view(true), &i).unwrap().decision, Full);
        assert_eq!(
            evaluate(view(false), &i).unwrap().decision,
            MemberRestricted
        );
        i.action = Cancel;
        i.row_index = Some(0);
        for state in 1..=5 {
            i.row_states.insert("903@g.us".into(), state);
            assert_eq!(evaluate(view(false), &i).unwrap().decision, Empty);
        }
        i.row_states.clear();
        let result = evaluate(view(false), &i).unwrap();
        assert_eq!(result.targets[0].group, "903@g.us");
        assert!(result.targets[0].creator.is_none());
        i.available = false;
        assert_eq!(evaluate(view(false), &i).unwrap().decision, Unavailable);
        i.row_index = Some(3);
        assert!(evaluate(view(true), &i).is_err());
    }

    #[test]
    fn suggested_groups_single_buttons_follow_role_before_availability() {
        let mut i: SuggestionBulkInput = serde_json::from_str(
            r#"{"action":"cancel","available":false,"row_index":1,"request_id":"fixture","simulated_result":{"kind":"failure"}}"#
        ).unwrap();
        for (admin, buttons) in [(true, vec![Approve, Reject]), (false, vec![Cancel])] {
            for action in [Approve, Reject, Cancel] {
                i.action = action;
                let v = evaluate(view(admin), &i).unwrap();
                assert_eq!(v.row_buttons, Some(buttons.as_slice()));
                assert_eq!(
                    v.decision,
                    if buttons.contains(&action) {
                        Unavailable
                    } else if admin {
                        AdminRestricted
                    } else {
                        MemberRestricted
                    }
                );
                assert!(v.targets.is_empty() && v.updates.is_none() && v.request.is_none());
            }
        }
        i.available = true;
        let v = evaluate(view(true), &i).unwrap();
        assert_eq!(v.decision, AdminRestricted);
        assert_eq!(
            serde_json::to_value(&v).unwrap()["row_buttons"],
            serde_json::json!(["approve", "reject"])
        );
        i.row_states.insert("902@g.us".into(), 5);
        assert_eq!(
            evaluate(view(true), &i).unwrap().row_buttons,
            Some([].as_slice())
        );
        i.row_index = None;
        let bulk = evaluate(view(true), &i).unwrap();
        assert!(bulk.row_buttons.is_none());
        assert_eq!(bulk.decision, NoBulkEntry);
        assert!(bulk.targets.is_empty() && bulk.updates.is_none() && bulk.request.is_none());
    }

    #[test]
    fn suggested_groups_bulk_confirmation_keeps_all_rows() {
        let mut i = SuggestionBulkInput {
            action: Approve,
            available: true,
            capacity: None,
            confirmed: false,
            row_states: BTreeMap::new(),
            simulated_result: None,
            row_index: None,
            request_id: None,
        };
        assert!(evaluate(view(true), &i).is_err());
        i.capacity = Some([2, 5]);
        assert_eq!(evaluate(view(true), &i).unwrap().decision, Selected);
        i.capacity = Some([3, 5]);
        let prompt = evaluate(view(true), &i).unwrap();
        assert_eq!(prompt.decision, Confirm);
        assert_eq!(prompt.remaining, Some(2));
        assert_eq!(
            prompt.prompt,
            Some(SuggestionPrompt {
                action: Approve,
                selected: 3,
                remaining: 2
            })
        );
        assert!(prompt.targets.is_empty());
        i.confirmed = true;
        assert_eq!(evaluate(view(true), &i).unwrap().targets.len(), 3);
        i.row_states.insert("903@g.us".into(), 1);
        i.capacity = Some([4, 5]);
        let fresh = evaluate(view(true), &i).unwrap();
        assert!(fresh.prompt.is_none());
        assert_eq!(fresh.targets.len(), 2);
        assert!(fresh.targets.iter().all(|r| r.group == "902@g.us"));
        i.capacity = Some([5, 5]);
        assert_eq!(evaluate(view(true), &i).unwrap().decision, Full);
        i.capacity = Some([-1, 5]);
        assert!(evaluate(view(true), &i).is_err());
    }
}
