//! Group management over `xmlns="w:g2"` (docs/protocol/groups.md): requests
//! are queued on the durable action queue and their replies are ingested into
//! `group:<jid>` snapshots plus `GroupCreated`/`GroupUpdated` journal events.
//! Group messages themselves (sender keys) are a separate slice.
use crate::{
    Error, Result,
    binary::Node,
    model::{
        ids::{ContactId, GroupId},
        jid::{Jid, Server},
        time::Timestamp,
    },
    store::{ProtocolStore, Table},
    sync::{Group, GroupUpdate, SyncEvent},
};
use serde::{Deserialize, Serialize};
mod changes;
mod community;
mod description;
mod details;
mod growth;
mod lifecycle;
mod modify;
pub use lifecycle::{GroupDeactivation, Participation};
mod links;
pub use details::GroupReplyDetails;
pub use growth::GrowthLock;
pub use links::suggested_groups_request;
mod settings;
mod suggestions;
pub use community::{
    Community, CommunityChild, CommunityIndex, LinkIssue, UnresolvedLink, communities,
};
pub use description::GroupDescription;
pub use settings::{GroupSettings, HistoryShareMode};
pub use suggestions::bulk::{
    SuggestionAction, SuggestionBulkInput, SuggestionBulkPreview, SuggestionCapacitySource,
    SuggestionDecision, SuggestionIdentity, SuggestionPrompt, SuggestionRequest, SuggestionResult,
    SuggestionRowTransition, SuggestionTarget, SuggestionUpdates, preview_suggestion_bulk,
};
pub use suggestions::{
    SuggestionCache, SuggestionCounts, SuggestionManagement, apply_suggested_groups,
    mark_suggestions_viewed, prepare_suggested_groups, reloaded_suggested_groups,
    saved_suggested_groups, suggested_group_cache, suggested_group_counts, suggestion_management,
};

const XMLNS: &str = "w:g2";
const INGESTED_PREFIX: &str = "groups-ingested:";
const PENDING_PREFIX: &str = "groups-pending-ingestion:";
const ACTION_KINDS: [&str; 11] = [
    "group-create",
    "group-info",
    "group-refresh",
    "group-subject",
    "group-description",
    "group-add",
    "group-remove",
    "group-promote",
    "group-demote",
    "group-leave",
    "group-invite",
];

/// The action settlement and recovery marker share one commit. This marks only
/// newly received replies, rather than backfilling historical snapshots at login.
pub(crate) fn mark_pending_in(
    tx: &mut crate::store::WriteTx<'_>,
    kind: &str,
    id: &str,
) -> Result<()> {
    if ACTION_KINDS.contains(&kind) {
        tx.put_json(
            Table::Checkpoints,
            format!("{PENDING_PREFIX}{id}").as_bytes(),
            1,
            &true,
        )?;
    }
    Ok(())
}

/// Apply a session's pending group reply once. Unsupported/truncated replies
/// remain inspectable without preventing unrelated receiving; storage errors
/// still stop the session rather than masking a failed durable commit.
pub(crate) fn apply_pending(store: &ProtocolStore, id: &str) -> Result<bool> {
    let pending: Option<bool> = store.read(|tx| {
        tx.get_json(
            Table::Checkpoints,
            format!("{PENDING_PREFIX}{id}").as_bytes(),
            1,
        )
    })?;
    if pending != Some(true) {
        return Ok(false);
    }
    let Some((outcome, reply)) = store.read(|tx| super::actions::view_in(tx, id))? else {
        return Err(invalid("pending group action is missing"));
    };
    if !ACTION_KINDS.contains(&outcome.kind.as_str())
        || !matches!(
            outcome.status,
            super::actions::ActionStatus::Ok | super::actions::ActionStatus::Error
        )
    {
        return Err(invalid("pending group action is not settled"));
    }
    if outcome.settlement_sequence.is_none() {
        tracing::warn!(
            "pending group reply has unknown legacy settlement order; saved response preserved"
        );
        return Ok(false);
    }
    let request = super::actions::request(store, id)?;
    match store.write(|tx| {
        ingest_reply_in(
            tx,
            &outcome.kind,
            &outcome,
            request.as_ref(),
            reply.as_ref(),
        )
    }) {
        Err(Error::InvalidInput {
            field: "group",
            reason,
        }) => {
            tracing::warn!(%reason, "queued group reply remains unapplied; saved response preserved");
            Ok(false)
        }
        result => result,
    }
}

/// Recover only replies marked during session settlement, without transmitting
/// their requests again or replaying already consumed historical action rows.
pub(crate) fn recover_pending(store: &ProtocolStore) -> Result<usize> {
    let mut applied = 0;
    for (outcome, _) in super::actions::settled_for_kinds(store, &ACTION_KINDS)? {
        applied += usize::from(apply_pending(store, &outcome.id)?);
    }
    Ok(applied)
}

fn invalid(msg: &'static str) -> Error {
    Error::invalid("group", msg)
}

fn group_server() -> Result<Jid> {
    Jid::parse("g.us")
}

fn require_group(jid: &Jid) -> Result<Jid> {
    jid.require_group_id()?;
    Ok(jid.clone())
}

fn require_user(jid: &Jid) -> Result<Jid> {
    if !jid.is_user_like() || jid.device != 0 {
        return Err(invalid(
            "participants must be phone-number or LID identities",
        ));
    }
    Ok(jid.to_non_ad())
}

fn iq(id: &str, kind: &str, to: Jid, children: Vec<Node>) -> Node {
    Node::new("iq")
        .attr("id", id)
        .attr("xmlns", XMLNS)
        .attr("type", kind)
        .attr("to", to)
        .children(children)
}

fn participants(jids: &[Jid]) -> Result<Vec<Node>> {
    if jids.is_empty() || jids.len() > 256 {
        return Err(invalid("between one and 256 participants"));
    }
    jids.iter()
        .map(|j| Ok(Node::new("participant").attr("jid", require_user(j)?)))
        .collect()
}

fn queue(
    store: &ProtocolStore,
    kind: &str,
    label: &str,
    node: impl FnOnce(&str) -> Result<Node>,
) -> Result<String> {
    super::actions::queue(store, kind, label, node)
}

/// `<create subject key><participant/>…</create>` to the group server
/// (`LX/AWf.A00`). Returns the action id; the reply names the new group.
pub fn queue_create(store: &ProtocolStore, subject: &str, members: &[Jid]) -> Result<String> {
    if subject.trim().is_empty() || subject.chars().count() > 100 {
        return Err(invalid("subject must be 1..=100 characters"));
    }
    // APK 43.72 6qK.onFinish -> 7uq.A00 fetches fresh state; the displayed
    // deadline is not a local release. Preserve the existing group-create
    // guard until an explicit inactive update, including after that deadline.
    if let Some(lock) = super::notifications::recorded_active_reachout_timelock(store)? {
        return Err(Error::invalid(
            "group",
            format!(
                "WhatsApp reach-out timelock remains active (reported end unix {}); group creation requires an explicit inactive update",
                lock.ends,
            ),
        ));
    }
    let mut members = participants(members)?;
    // 2.26.37.71 AWf.A00 0112..0166: a participant whose trusted-contact
    // token we hold gets `<privacy>token</privacy>`; without it the server
    // refused our create with 463 `account_reachout_restricted` (observed).
    for member in &mut members {
        let jid = member
            .get_attr("jid")
            .and_then(|v| v.as_jid().cloned())
            .ok_or_else(|| invalid("participant jid"))?;
        if let Some(token) = super::presence::held_tctoken(store, &jid)? {
            *member = member
                .clone()
                .children(vec![Node::new("privacy").bytes(token)]);
        }
    }
    let key = super::messaging::new_message_id()?;
    let subject = subject.to_owned();
    queue(store, "group-create", "create group", move |id| {
        Ok(iq(
            id,
            "set",
            group_server()?,
            vec![
                Node::new("create")
                    .attr("subject", subject)
                    .attr("key", key)
                    .children(members),
            ],
        ))
    })
}

/// `<query request="interactive"/>` (`GetGroupInfoProtocolHelper.A00`).
pub fn queue_info(store: &ProtocolStore, group: &Jid) -> Result<String> {
    let group = require_group(group)?;
    queue(store, "group-info", "group info", move |id| {
        info_request(&group, id)
    })
}

/// The same group-info query as a plain node, for a caller holding its own
/// connection rather than draining the durable action queue. A fan-out has to
/// know the membership before it can address anything, and it needs the answer
/// inside the one bounded connection it is allowed.
pub fn info_request(group: &Jid, id: &str) -> Result<Node> {
    Ok(iq(
        id,
        "get",
        require_group(group)?,
        vec![Node::new("query").attr("request", "interactive")],
    ))
}

/// Queue one classic batch query. APK 37.71 EJy selector 4 emits this
/// per_group_dirty_recovery context; 9QE selector 11 emits group@jid.
/// No automatic retry or truncated follow-up is queued by this operation.
pub fn queue_refresh(store: &ProtocolStore, groups: &[Jid]) -> Result<String> {
    queue_refresh_mode(store, groups, false)
}

/// Opt into APK-derived bounded continuation of authenticated truncated results.
/// Initial zero estimates derive round limit 2 in APK 37.71 job A0G 04a2..04f4.
/// Refused, unanswered or unsupported responses never generate another request.
pub fn queue_refresh_follow_up(store: &ProtocolStore, groups: &[Jid]) -> Result<String> {
    queue_refresh_mode(store, groups, true)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RefreshContinuation {
    root: String,
    round: u8,
    remaining: Vec<TruncatedGroup>,
}

fn require_batch_group(jid: &Jid) -> Result<Jid> {
    require_group(jid)?;
    // APK43.72 FetchTruncatedGroupsJob.A0L -> 1bd.A01 requires 1bc
    // before either request branch. Reuse the pinned constructor predicate;
    // do not tighten generic JID parsing or rewrite saved action payloads.
    if jid.user.is_empty()
        || jid.is_ad()
        || super::messaging::ack_non_user_text_valid(&jid.to_string()) != Some(true)
    {
        return Err(invalid(
            "batch refresh group is not constructible by the pinned group parser",
        ));
    }
    Ok(jid.clone())
}

/// Apply the pinned worker's typed-target admission to historical queued work.
pub(crate) fn validate_saved_batch_targets(node: &Node) -> Result<()> {
    let query = node
        .child("query")
        .ok_or_else(|| invalid("saved batch refresh query is missing"))?;
    let groups = query.child_nodes();
    if groups.is_empty() {
        return Err(invalid("saved batch refresh has no groups"));
    }
    for group in groups {
        if group.description != "group" {
            return Err(invalid("saved batch refresh target is not a group"));
        }
        let jid = attr_string(group, "jid")
            .ok_or_else(|| invalid("saved batch refresh group is missing"))?;
        // Do not include persisted target text in local diagnostics.
        let jid = Jid::parse(&jid).map_err(|_| invalid("saved batch refresh group is invalid"))?;
        require_batch_group(&jid)?;
    }
    Ok(())
}

fn refresh_node(id: &str, groups: &[TruncatedGroup], follow_up: bool) -> Result<Node> {
    let children = groups
        .iter()
        .map(|g| Ok(Node::new("group").attr("jid", require_batch_group(&Jid::parse(&g.jid)?)?)))
        .collect::<Result<Vec<_>>>()?;
    Ok(iq(
        id,
        "get",
        group_server()?,
        vec![
            Node::new("query")
                .attr(
                    "context",
                    if follow_up {
                        "per_group_dirty_recovery_truncatable"
                    } else {
                        "per_group_dirty_recovery"
                    },
                )
                .children(children),
        ],
    ))
}

fn queue_refresh_mode(store: &ProtocolStore, groups: &[Jid], follow_up: bool) -> Result<String> {
    if groups.is_empty() || groups.len() > 256 {
        return Err(invalid(
            "batch refresh requires one to 256 groups (local bound)",
        ));
    }
    let mut unique = std::collections::BTreeSet::new();
    let mut inputs = Vec::new();
    for group in groups {
        require_batch_group(group)?;
        if !unique.insert(group.to_string()) {
            return Err(invalid("batch refresh has duplicate groups"));
        }
        inputs.push(TruncatedGroup {
            jid: group.to_string(),
            size: 0,
        });
    }
    store.write(|tx| queue_refresh_in(tx, &inputs, follow_up, "refresh groups"))
}

fn queue_refresh_in(
    tx: &mut crate::store::WriteTx<'_>,
    inputs: &[TruncatedGroup],
    follow_up: bool,
    label: &str,
) -> Result<String> {
    let id = super::actions::queue_in(tx, "group-refresh", label, |id| {
        refresh_node(id, inputs, follow_up)
    })?;
    if follow_up {
        tx.put_json(
            Table::Checkpoints,
            format!("group-refresh-job:{id}").as_bytes(),
            1,
            &RefreshContinuation {
                root: id.clone(),
                round: 0,
                remaining: Vec::new(),
            },
        )?;
    }
    Ok(id)
}

#[derive(Serialize, Deserialize)]
struct DirtyNotification {
    fingerprint: String,
    action: String,
}

/// Acknowledge a `w:gp2` group notification other than `groups_dirty`
/// (that one is applied and ACKed by [`handle_dirty_notification`]).
///
/// **Confirmed, 2.26.37.71:** `Fbq` registers `w:gp2`; its handler `0yv`
/// extends `0yO` (`BaseNotificationHandler.handleAndAckNotification`), which
/// ACKs every notification after `A09`, or through `AAR.A00` when `A09`
/// deferred with `A07(true)` (32 sites in `0yv.A09`, none adding an `error`
/// attribute). `Cp2.A05` writes id/to/class/type/participant.
/// **Observed:** leaving these unacknowledged ended sessions with a
/// `stream:error` echoing `ack class=notification type=w:gp2`.
/// The membership/subject changes they carry are not applied here; the
/// durable encrypted capture keeps them, and group sends fetch membership
/// fresh. Malformed id/from/participant is an error (captured, no ACK).
pub fn notification_ack(node: &Node) -> Result<Option<Node>> {
    if node
        .child_nodes()
        .first()
        .is_some_and(|child| child.description == "groups_dirty")
    {
        return Ok(None);
    }
    super::notifications::base_ack(node, "w:gp2")
}

/// Apply a `w:gp2` membership, subject or supported settings change.
///
/// **Confirmed static, 2.26.37.71** `0yv.A09` (`GroupNotificationHandler`):
/// the child name selects the change: `add` (`0406`) and `remove` (`0fb4`)
/// read their `<participant jid=…>` children through `A5V.A01`, `promote`
/// (`0ac4`) and `demote` (`0730`) likewise, and `subject` (`102c`) reads
/// `subject`, `s_t` and `s_o`. The APK then updates its group store (`0yw`).
/// Only create can initialize a group from the nested group record.
/// Other membership changes require an existing snapshot.
/// Parent-side notices can enter the journal even without a group snapshot.
/// Malformed participants are skipped. False means nothing was changed.
/// APK 43.72 0w9.A09 supplies setting and moderation changes for known
/// groups, including default-subgroup suspension updates to saved parents.
/// Description and timer changes require an existing record of that field.
/// Requires the existing notification ACK envelope to be valid before any
/// store access. This validates locally; it does not send an ACK or capture.
pub fn apply_change_notification(store: &ProtocolStore, node: &Node) -> Result<bool> {
    if node.description != "notification"
        || node.get_attr("type").and_then(|v| v.as_text()) != Some("w:gp2")
    {
        return Ok(false);
    }
    // Public callers must meet the same control-envelope prerequisite as the
    // receive actor before changing routing authority. Validation is local.
    if notification_ack(node)?.is_none() {
        return Ok(false);
    }
    let Some(group) = super::receipts::jid(node, "from").filter(Jid::is_group) else {
        return Ok(false);
    };
    let jids = |change: &Node| -> Vec<String> {
        change
            .child_nodes()
            .iter()
            .filter(|c| c.description == "participant")
            .filter_map(|c| attr_string(c, "jid").and_then(|raw| Jid::parse(&raw).ok()))
            .filter(|jid| jid.is_user_like() && !jid.is_ad())
            .map(|jid| jid.to_string())
            .collect()
    };
    let key = key(&group.to_string());
    store.write(|tx| {
        if let Some(event) = node.child_nodes().first()
            && event.description == "create"
        {
            return lifecycle::apply_create(tx, &group, node, event);
        }
        if let Some(event) = node.child_nodes().first()
            && let Some(changed) = links::record_notice(tx, &group, node, event)?
        {
            return Ok(changed);
        }
        if let Some(event) = node.child_nodes().first()
            && event.description == "modify"
        {
            return modify::apply(tx, &group, node, event);
        }
        let Some(mut snapshot): Option<GroupSnapshot> =
            tx.get_json(Table::Checkpoints, key.as_bytes(), 1)?
        else {
            return Ok(false);
        };
        if snapshot.deactivation == Some(GroupDeactivation::ParentDeleted) {
            return Ok(false);
        }
        let before = snapshot.clone();
        let mut related_changed = false;
        // APK43.72 0w9.A09 selects0Tp.A0D (index0) as the event.
        // Additional siblings may carry metadata, not another routing change.
        for change in node.child_nodes().iter().take(1) {
            match change.description.as_str() {
                "delete"
                    if snapshot.jid == group.to_string() && group.require_group_id().is_ok() =>
                {
                    related_changed = lifecycle::apply_delete(tx, &mut snapshot, node, change)?;
                }
                "add" => {
                    for jid in jids(change) {
                        if !snapshot.members.iter().any(|m| m.jid == jid) {
                            snapshot.members.push(Member { jid, role: None });
                        }
                    }
                }
                "remove" => {
                    let gone = jids(change);
                    snapshot.members.retain(|m| !gone.contains(&m.jid));
                }
                "promote" | "demote" => {
                    let role = (change.description == "promote").then(|| "admin".to_owned());
                    for jid in jids(change) {
                        if let Some(member) = snapshot.members.iter_mut().find(|m| m.jid == jid) {
                            member.role = role.clone();
                        }
                    }
                }
                "subject" => {
                    snapshot.subject = attr_string(change, "subject");
                    snapshot.subject_time = attr_u64(change, "s_t");
                    snapshot.subject_owner = attr_string(change, "s_o");
                }
                "link" | "unlink" => {
                    if snapshot.jid == group.to_string() && group.require_group_id().is_ok() {
                        related_changed = snapshot.apply_siblings(tx, node, change)?;
                        snapshot.apply_parent_event(node, change);
                    }
                }
                // 0w9.A09 2028..204c and 4fda..504a -> Fch case 2 -> 0wE.A0o.
                "allow_non_admin_sub_group_creation" | "not_allow_non_admin_sub_group_creation" => {
                    if snapshot.jid == group.to_string()
                        && group.require_group_id().is_ok()
                        && snapshot.group_type == Some(GroupType::Parent)
                        && changes::version(node, "t").is_some()
                        && let Some(settings) = snapshot.settings.as_mut()
                    {
                        settings.allow_non_admin_sub_group_creation =
                            change.description == "allow_non_admin_sub_group_creation";
                        if settings.allow_non_admin_sub_group_creation {
                            snapshot.suggested_groups_hint = None;
                        }
                    }
                }
                "description" | "ephemeral" | "not_ephemeral" => {
                    if snapshot.jid == group.to_string() && group.require_group_id().is_ok() {
                        snapshot.apply_content_event(tx, node, change)?;
                    }
                }
                _ => {
                    if snapshot.jid == group.to_string()
                        && group.require_group_id().is_ok()
                        && let Some(settings) = snapshot.settings.as_mut()
                    {
                        settings.apply_event(tx, node, change)?;
                        if snapshot.group_type == Some(GroupType::DefaultSubgroup)
                            && let Some(parent) = snapshot.linked_parent.as_deref()
                        {
                            related_changed =
                                changes::apply_parent_suspension(tx, parent, node, change)?;
                        }
                    }
                }
            }
        }
        if snapshot.members != before.members
            && node.child_nodes().first().is_some_and(|event| {
                matches!(
                    event.description.as_str(),
                    "add" | "remove" | "promote" | "demote"
                )
            })
        {
            lifecycle::refresh_participation(tx, &mut snapshot, Some(&before))?;
        }
        if snapshot == before {
            return Ok(related_changed);
        }
        snapshot.updated_at = Timestamp::now();
        tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &snapshot)?;
        Ok(true)
    })
}

/// Apply the supported w:gp2/groups_dirty notification before acknowledging.
/// APK 37.71 0yv.A09 2912..2990/6548..6572 queues zero-estimate truncatable
/// refresh; 0yO.A01 dispatches before ACK. Unknown shapes receive no ACK.
/// Capture must already be durable and the stream authenticated by the caller.
pub fn handle_dirty_notification(store: &ProtocolStore, node: &Node) -> Result<Option<Node>> {
    if node.description != "notification"
        || node.get_attr("type").and_then(|v| v.as_text()) != Some("w:gp2")
        // APK43.72 0w9.A09/0Tp.A0D selects the first event; metadata
        // siblings do not remove dirty-refresh scheduling/ACK ownership.
        || !node.child_nodes().first().is_some_and(|child| child.description == "groups_dirty")
    {
        return Ok(None);
    }
    // Local input restrictions are stronger than the APK raw-string extraction.
    // Invalid/empty lists stay captured rather than acknowledging an empty job.
    let prepare = || -> Result<_> {
        let from = super::notifications::ack_route(node, "from")
            .ok_or_else(|| invalid("dirty notification source is missing or invalid"))?;
        let id = node
            .get_attr("id")
            .and_then(|v| v.as_text())
            .filter(|id| !id.is_empty() && id.len() <= 128)
            .ok_or_else(|| invalid("dirty notification ID is missing or outside local bound"))?;
        let participant = if node.get_attr("participant").is_some() {
            Some(
                super::notifications::ack_route(node, "participant")
                    .ok_or_else(|| invalid("dirty notification participant is invalid"))?,
            )
        } else {
            None
        };
        let children = node.child_nodes()[0].child_nodes();
        if children.len() > 256 {
            return Err(invalid("dirty notification list is excessive"));
        }
        let mut unique = std::collections::BTreeSet::new();
        let mut inputs = Vec::new();
        // APK43.72 0w9.A09 calls0Tp.A0N("group"), ignoring unrelated
        // child names while preserving validation of selected group entries.
        for group in children.iter().filter(|child| child.description == "group") {
            if group.get_attr("jid").is_none() {
                continue;
            }
            let jid = super::receipts::jid(group, "jid")
                .ok_or_else(|| invalid("dirty notification group identity is invalid"))?;
            require_batch_group(&jid)?;
            if jid.user.is_empty() || jid.is_ad() || !unique.insert(jid.to_string()) {
                return Err(invalid(
                    "dirty notification group identity is empty, device or duplicate",
                ));
            }
            inputs.push(TruncatedGroup {
                jid: jid.to_string(),
                size: 0,
            });
        }
        if inputs.is_empty() {
            return Err(invalid("dirty notification has no supported groups"));
        }
        // CmG.A02/A00 extracts from/id/type/participant; recipient/category/edit
        // belong to its separate receipt wrapper, so are not echoed here.
        let mut ack = Node::new("ack")
            .attr(
                "to",
                super::receipts::ack_wire_address(node, "from", from.clone()),
            )
            .attr("id", id)
            .attr("class", "notification")
            .attr("type", "w:gp2");
        if let Some(participant) = &participant {
            ack = ack.attr(
                "participant",
                super::receipts::ack_wire_address(node, "participant", participant.clone()),
            );
        }
        use sha2::{Digest, Sha256};
        let key = format!(
            "groups-dirty:{}",
            hex::encode(Sha256::digest(
                serde_json::to_vec(&(from.to_string(), id))
                    .map_err(|_| invalid("dirty source serialization failed"))?
            ))
        );
        let fingerprint = hex::encode(Sha256::digest(
            serde_json::to_vec(&(inputs.clone(), participant))
                .map_err(|_| invalid("dirty inputs serialization failed"))?,
        ));
        Ok((inputs, ack, key, fingerprint))
    };
    let (inputs, ack, key, fingerprint) = match prepare() {
        Ok(prepared) => prepared,
        Err(Error::InvalidInput { reason, .. }) => {
            tracing::warn!(%reason, "group dirty notification unsupported; captured without ACK");
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let accepted = store.write(|tx| {
        if let Some(saved) =
            tx.get_json::<DirtyNotification>(Table::Checkpoints, key.as_bytes(), 1)?
        {
            // Repeat ACK is safe; never rotate/resend an existing query ID.
            return Ok(saved.fingerprint == fingerprint);
        }
        let action = queue_refresh_in(tx, &inputs, true, "refresh dirty groups")?;
        tx.put_json(
            Table::Checkpoints,
            key.as_bytes(),
            1,
            &DirtyNotification {
                fingerprint,
                action,
            },
        )?;
        Ok(true)
    })?;
    if !accepted {
        tracing::warn!(
            "group dirty notification ID conflicts with saved inputs; captured without ACK"
        );
    }
    Ok(accepted.then_some(ack))
}

fn first_refresh_partition(
    inputs: Vec<TruncatedGroup>,
) -> (Vec<TruncatedGroup>, Vec<TruncatedGroup>) {
    // APK 37.71 job A0G 00de..0126 flushes above participant budget,
    // resetting the accumulator to zero after the inserted first pair.
    // 10000 is our conservative local budget, equal to the APK floor before
    // its unknown feature cap; it does not claim identical heap/feature state.
    let mut first = Vec::new();
    let mut remaining = Vec::new();
    let mut cost = 0u32;
    let mut split = false;
    for group in inputs {
        if !split && cost != 0 && cost + group.size > 10000 {
            split = true;
        }
        if split {
            remaining.push(group);
        } else {
            cost += group.size;
            first.push(group);
        }
    }
    (first, remaining)
}

/// `<subject>text</subject>` (`LX/0Xm.A0E`).
pub fn queue_subject(store: &ProtocolStore, group: &Jid, subject: &str) -> Result<String> {
    let group = require_group(group)?;
    if subject.trim().is_empty() || subject.chars().count() > 100 {
        return Err(invalid("subject must be 1..=100 characters"));
    }
    let subject = subject.to_owned();
    queue(store, "group-subject", "set subject", move |id| {
        Ok(iq(
            id,
            "set",
            group,
            vec![Node::new("subject").text(subject)],
        ))
    })
}

/// `<description id [prev]><body>text</body></description>`; an empty text
/// deletes (`delete="true"`). Shape inferred from the public protocol.
pub fn queue_description(
    store: &ProtocolStore,
    group: &Jid,
    text: &str,
    previous_id: Option<&str>,
) -> Result<String> {
    let group = require_group(group)?;
    if text.chars().count() > 2048 {
        return Err(invalid("description must be at most 2048 characters"));
    }
    let text = text.to_owned();
    let previous = previous_id.map(str::to_owned);
    queue(store, "group-description", "set description", move |id| {
        let mut description = Node::new("description");
        if let Some(prev) = &previous {
            description = description.attr("prev", prev.as_str());
        }
        let description = if text.trim().is_empty() {
            description.attr("delete", "true")
        } else {
            description
                .attr("id", super::messaging::new_message_id()?)
                .children(vec![Node::new("body").text(text)])
        };
        Ok(iq(id, "set", group, vec![description]))
    })
}

fn queue_membership(
    store: &ProtocolStore,
    group: &Jid,
    action: &'static str,
    members: &[Jid],
) -> Result<String> {
    let group = require_group(group)?;
    let members = participants(members)?;
    queue(
        store,
        &format!("group-{action}"),
        &format!("{action} participants"),
        move |id| {
            Ok(iq(
                id,
                "set",
                group,
                vec![Node::new(action).children(members)],
            ))
        },
    )
}

/// `<add><participant/>…</add>` (`LX/0Xm.A03`).
pub fn queue_add(store: &ProtocolStore, group: &Jid, members: &[Jid]) -> Result<String> {
    queue_membership(store, group, "add", members)
}
/// `<remove><participant/>…</remove>` (public protocol; `remove` is a token).
pub fn queue_remove(store: &ProtocolStore, group: &Jid, members: &[Jid]) -> Result<String> {
    queue_membership(store, group, "remove", members)
}
/// `<promote>…</promote>` (`LX/9Ms.A0Z`).
pub fn queue_promote(store: &ProtocolStore, group: &Jid, members: &[Jid]) -> Result<String> {
    queue_membership(store, group, "promote", members)
}
/// `<demote>…</demote>` (`LX/9Ms.A0Z`).
pub fn queue_demote(store: &ProtocolStore, group: &Jid, members: &[Jid]) -> Result<String> {
    queue_membership(store, group, "demote", members)
}

/// `<leave><group id/></leave>` to the group server (`LX/0Xm.A0C`).
pub fn queue_leave(store: &ProtocolStore, group: &Jid) -> Result<String> {
    let group = require_group(group)?;
    queue(store, "group-leave", "leave group", move |id| {
        Ok(iq(
            id,
            "set",
            group_server()?,
            vec![Node::new("leave").children(vec![Node::new("group").attr("id", group)])],
        ))
    })
}

/// `<invite/>`: `get` returns the current invite code, `set` revokes it and
/// returns a new one (`get` inferred from `LX/EnG.A00`; `set` public protocol).
pub fn queue_invite(store: &ProtocolStore, group: &Jid, revoke: bool) -> Result<String> {
    let group = require_group(group)?;
    let kind = if revoke { "set" } else { "get" };
    queue(
        store,
        "group-invite",
        if revoke {
            "revoke invite link"
        } else {
            "invite link"
        },
        move |id| Ok(iq(id, kind, group, vec![Node::new("invite")])),
    )
}

/// One participant of a stored snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// Participant JID as sent (phone-number or LID).
    pub jid: String,
    /// `admin`, `superadmin` or absent.
    pub role: Option<String>,
}

/// Classification derived from complete group reply child elements.
/// APK 37.71 ADs.A01 uses precedence parent=1, default_sub_group=3,
/// general_chat=6, linked_parent=2, otherwise=0 (0044..0064).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupType {
    /// No classification child in the complete reply (APK value 0).
    Ordinary,
    /// Parent group child (APK value 1).
    Parent,
    /// Linked parent child (APK value 2).
    LinkedSubgroup,
    /// Default subgroup child (APK value 3).
    DefaultSubgroup,
    /// General chat child (APK value 6).
    GeneralChat,
}

fn group_type(node: &Node) -> GroupType {
    // 8kZ.A1Z and 1xi.A1U test child presence, not text or attributes.
    if node.child("parent").is_some() {
        GroupType::Parent
    } else if node.child("default_sub_group").is_some() {
        GroupType::DefaultSubgroup
    } else if node.child("general_chat").is_some() {
        GroupType::GeneralChat
    } else if node.child("linked_parent").is_some() {
        GroupType::LinkedSubgroup
    } else {
        GroupType::Ordinary
    }
}

/// Stored snapshot of a group (`group:<jid>`), built from full replies or create notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupSnapshot {
    /// Group JID.
    pub jid: String,
    /// Saved classification after supported link changes. Unknown on historical rows and stubs.
    #[serde(default)]
    pub group_type: Option<GroupType>,
    /// Local deletion state. Older snapshots contain no such evidence.
    #[serde(default)]
    pub deactivation: Option<GroupDeactivation>,
    /// Cached local account role. Historical records default to unset.
    #[serde(default)]
    pub participation: Participation,
    /// Parent chat flag cleared on self promotion. None means unobserved.
    #[serde(default)]
    pub admin_dialog_acknowledged: Option<bool>,
    /// Announcement group hint recorded on self demotion for an offline query.
    #[serde(default)]
    pub suggested_groups_hint: Option<String>,
    /// Parent JID from a complete reply or a subsequent parent-group event.
    #[serde(default)]
    pub linked_parent: Option<String>,
    /// Last complete reply settings, unknown on legacy rows or invite stubs.
    #[serde(default)]
    pub settings: Option<GroupSettings>,
    /// Complete description record. Unknown on historical rows and invite stubs.
    #[serde(default)]
    pub description: Option<GroupDescription>,
    /// Size from a complete reply or create event. May differ from current local members.
    #[serde(default)]
    pub size: Option<i32>,
    /// Latest observed ephemeral expiration, unknown for old rows and local stubs.
    #[serde(default)]
    pub ephemeral_expiration: Option<i32>,
    /// Subject.
    pub subject: Option<String>,
    /// Subject change time (`s_t`, seconds).
    pub subject_time: Option<u64>,
    /// Subject owner (`s_o`).
    pub subject_owner: Option<String>,
    /// Creator (`creator`).
    pub creator: Option<String>,
    /// Creation time (`creation`, seconds).
    pub creation: Option<u64>,
    /// Participants with roles.
    pub members: Vec<Member>,
    /// Current invite code, when fetched.
    pub invite_code: Option<String>,
    /// Last update.
    pub updated_at: Timestamp,
}

fn attr_string(node: &Node, name: &str) -> Option<String> {
    let value = node.get_attr(name)?;
    value
        .as_text()
        .map(str::to_owned)
        .or_else(|| value.as_jid().map(|j| j.to_string()))
}

fn attr_u64(node: &Node, name: &str) -> Option<u64> {
    node.get_attr(name)?.as_text()?.parse().ok()
}

fn invite_stub(group: &str, updated_at: Timestamp) -> GroupSnapshot {
    GroupSnapshot {
        jid: group.to_owned(),
        group_type: None,
        deactivation: None,
        participation: Participation::Unset,
        admin_dialog_acknowledged: None,
        suggested_groups_hint: None,
        linked_parent: None,
        settings: None,
        description: None,
        size: None,
        ephemeral_expiration: None,
        subject: None,
        subject_time: None,
        subject_owner: None,
        creator: None,
        creation: None,
        members: Vec::new(),
        invite_code: None,
        updated_at,
    }
}

pub(crate) fn key(jid: &str) -> String {
    format!("group:{jid}")
}

fn require_complete_group(node: &Node) -> Result<()> {
    // APK 37.71 ADs.A0C 002e..0078 returns a size-only A9s for truncated
    // groups, before constructing AAO. Replacing membership would invent removals.
    if let Some(flag) = node.get_attr("truncated") {
        let flag = flag
            .as_text()
            .ok_or_else(|| invalid("invalid group truncated flag"))?;
        if flag.eq_ignore_ascii_case("true") {
            return Err(invalid(
                "truncated group reply requires refresh; existing snapshot preserved",
            ));
        }
        // Local validation is stricter than Java Boolean.parseBoolean, which
        // treats any string other than case-insensitive true as false.
        if !flag.eq_ignore_ascii_case("false") {
            return Err(invalid("invalid group truncated flag"));
        }
    }
    Ok(())
}

/// Parse a complete group. Truncation, invalid flags or a malformed description yield no snapshot.
pub fn parse_group(node: &Node) -> Option<GroupSnapshot> {
    parse_complete(node).ok().flatten()
}

fn parse_complete(node: &Node) -> Result<Option<GroupSnapshot>> {
    if node.description != "group" {
        return Ok(None);
    }
    require_complete_group(node)?;
    let Some(jid) = attr_string(node, "id") else {
        return Ok(None);
    };
    let jid = if jid.contains('@') {
        jid
    } else {
        format!("{jid}@g.us")
    };
    let details = GroupReplyDetails::read_fields(node, GroupReplyDetails::FULL)?;
    let members = details
        .members
        .ok_or_else(|| invalid("full group omitted participants"))?;
    Ok(Some(GroupSnapshot {
        jid,
        description: details.description,
        size: details.size,
        ephemeral_expiration: Some(details.ephemeral_expiration),
        group_type: Some(group_type(node)),
        deactivation: None,
        participation: Participation::Unset,
        admin_dialog_acknowledged: None,
        suggested_groups_hint: None,
        settings: Some(details.settings),
        // APK 37.71 ADs.A03 0000..002a reads linked_parent child and typed
        // group jid. An unsupported/missing identity stays absent; type is
        // independently determined by child presence, not valid parent data.
        linked_parent: node
            .child("linked_parent")
            .and_then(|parent| super::receipts::jid(parent, "jid"))
            .filter(|jid| jid.server == Server::Group && !jid.user.is_empty() && !jid.is_ad())
            .map(|jid| jid.to_string()),
        subject: attr_string(node, "subject"),
        subject_time: attr_u64(node, "s_t"),
        subject_owner: attr_string(node, "s_o"),
        creator: attr_string(node, "creator"),
        creation: attr_u64(node, "creation"),
        members,
        invite_code: None,
        updated_at: Timestamp::now(),
    }))
}

fn parse_members(node: &Node) -> Vec<Member> {
    let mut members: Vec<Member> = Vec::new();
    let mut member_indices = std::collections::HashMap::new();
    for participant in node
        .child_nodes()
        .iter()
        .filter(|c| c.description == "participant")
    {
        // A `<participant>` carrying `error` is one the server refused to add
        // (**observed** 2026-09-22 on a `group create` reply: the snapshot said
        // two members while the next info fetch said one, and the fan-out then
        // had nobody to address). It is not a member, so it is not counted.
        if participant.get_attr("error").is_some() {
            continue;
        }
        // APK 37.71 ADs.A05 002e..0046 casts jid to UserJid and skips null;
        // DeviceJid extends Jid directly, not UserJid. Our user-level snapshot
        // uses the supported user-like namespaces without an agent/device.
        let Some(jid) = attr_string(participant, "jid")
            .and_then(|raw| Jid::parse(&raw).ok())
            .filter(|jid| jid.is_user_like() && !jid.is_ad())
        else {
            continue;
        };
        let member = Member {
            jid: jid.to_string(),
            role: attr_string(participant, "type"),
        };
        // ADs.A05 016c..0172 uses Map.put on 1xf.A1H's LinkedHashMap:
        // last value wins, with the first insertion position retained.
        if let Some(&index) = member_indices.get(&member.jid) {
            members[index] = member;
        } else {
            member_indices.insert(member.jid.clone(), members.len());
            members.push(member);
        }
    }
    members
}

fn unique_info_group(reply: &Node) -> Result<Option<&Node>> {
    // Local correlation rule, shared with normal group preparation: one IQ
    // cannot authorize choosing one of several membership snapshots. APK37.71
    // ADs parses a selected group node, not proof of an outer first-child policy.
    let mut groups = reply
        .child_nodes()
        .iter()
        .filter(|node| node.description == "group");
    let group = groups.next();
    if groups.next().is_some() {
        return Err(invalid("group info reply carries multiple group elements"));
    }
    Ok(group)
}

/// Save the snapshot from a `w:g2` info reply obtained outside the durable
/// action queue, emitting the same `GroupCreated`/`GroupUpdated` events the
/// queued path does. Returns false when the reply carries no `group` element.
/// Truncated or multiple-group replies return an error and preserve the snapshot.
///
/// A fan-out needs the membership inside the one connection it is allowed, so
/// it issues [`info_request`] itself; the result must still land in the same
/// snapshot the rest of the client reads.
pub fn record_info_reply(store: &ProtocolStore, reply: &Node) -> Result<bool> {
    let Some(node) = unique_info_group(reply)? else {
        return Ok(false);
    };
    let Some(group) = parse_complete(node)? else {
        return Ok(false);
    };
    save_snapshot(store, group)?;
    Ok(true)
}

fn to_model(snapshot: &GroupSnapshot) -> Option<Group> {
    let id = GroupId::from_jid(&Jid::parse(&snapshot.jid).ok()?).ok()?;
    let participants = snapshot
        .members
        .iter()
        .filter_map(|m| ContactId::from_jid(&Jid::parse(&m.jid).ok()?).ok())
        .collect();
    Some(Group {
        id,
        subject: snapshot.subject.clone(),
        participants,
        revision: None,
    })
}

/// Apply every settled group action once: `group` replies replace the
/// snapshot (and emit `GroupCreated` for a new one or `GroupUpdated` for a
/// changed subject or membership); `invite` replies save the code; refused
/// actions are only marked seen. State, events and the marker commit atomically.
pub fn ingest(store: &ProtocolStore) -> Result<usize> {
    let mut applied = 0usize;
    for (outcome, reply) in super::actions::settled_for_kinds(store, &ACTION_KINDS)? {
        let kind = outcome.kind.as_str();
        // Load a candidate without nesting transactions. ingest_reply_in
        // rechecks this request, outcome and reply under the final write lock.
        let request = super::actions::request(store, &outcome.id)?;
        if store
            .write(|tx| ingest_reply_in(tx, kind, &outcome, request.as_ref(), reply.as_ref()))?
        {
            applied += 1;
        }
    }
    Ok(applied)
}

fn ingest_reply_in(
    tx: &mut crate::store::WriteTx<'_>,
    kind: &str,
    outcome: &super::actions::ActionOutcome,
    request: Option<&Node>,
    reply: Option<&Node>,
) -> Result<bool> {
    let marker = format!("{INGESTED_PREFIX}{}", outcome.id);
    let seen: Option<bool> = tx.get_json(Table::Checkpoints, marker.as_bytes(), 1)?;
    if seen.unwrap_or(false) {
        tx.delete(
            Table::Checkpoints,
            format!("{PENDING_PREFIX}{}", outcome.id).as_bytes(),
        )?;
        return Ok(false);
    }
    // Enumeration is only a candidate. Reload original action authority and
    // all projection inputs inside this commit, after the once-only short cut.
    // Account ownership is enforced by the shared action view; a stale saved
    // snapshot cannot authorize membership or journal changes.
    let Some((current, current_reply, current_request)) =
        super::actions::view_in_write(tx, &outcome.id)?
    else {
        return Err(invalid("group projection action disappeared"));
    };
    if current != *outcome
        || kind != current.kind
        || !ACTION_KINDS.contains(&kind)
        || !matches!(
            current.status,
            super::actions::ActionStatus::Ok | super::actions::ActionStatus::Error
        )
        || current_reply.as_ref() != reply
        || Some(&current_request) != request
    {
        return Err(invalid("group projection inputs changed before commit"));
    }
    if outcome.status == super::actions::ActionStatus::Ok
        && let Some(reply) = reply
    {
        apply_reply_in(tx, kind, request, reply)?;
    }
    // Snapshot, journal events and this marker share the same commit. Otherwise
    // concurrent ingestion or an intervening reply can apply a saved reply twice.
    tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &true)?;
    tx.delete(
        Table::Checkpoints,
        format!("{PENDING_PREFIX}{}", outcome.id).as_bytes(),
    )?;
    Ok(true)
}

fn apply_reply_in(
    tx: &mut crate::store::WriteTx<'_>,
    kind: &str,
    request: Option<&Node>,
    reply: &Node,
) -> Result<()> {
    if kind == "group-refresh" {
        return apply_refresh_in(tx, request, reply);
    }
    let group_node = if kind == "group-info" {
        Some(
            unique_info_group(reply)?
                .ok_or_else(|| invalid("group info reply has no group element"))?,
        )
    } else {
        reply.child("group")
    };
    if let Some(node) = group_node {
        let group = parse_complete(node)?;
        if kind == "group-info" && group.is_none() {
            // Do not consume a pending projection when the selected group has
            // no usable identity. Snapshot absence is not successful application.
            return Err(invalid("group info reply has no usable group identity"));
        }
        if let Some(group) = group {
            if kind == "group-info" {
                // A correlated IQ id alone does not authorize replacing another
                // group's membership. parse_group also accepts a short numeric id.
                let expected = request.and_then(|r| super::receipts::jid(r, "to"));
                if expected.as_ref() != Jid::parse(&group.jid).ok().as_ref() {
                    return Err(invalid(
                        "group info reply does not name the requested group",
                    ));
                }
            }
            return save_snapshot_in(tx, group);
        }
    }
    if kind == "group-invite" {
        let Some(code) = reply.child("invite").and_then(|n| attr_string(n, "code")) else {
            return Ok(());
        };
        // The request's `to` is the group.
        let Some(request) = request else {
            return Ok(());
        };
        let Some(group) = attr_string(request, "to") else {
            return Ok(());
        };
        let mut snapshot: GroupSnapshot = tx
            .get_json(Table::Checkpoints, key(&group).as_bytes(), 1)?
            .unwrap_or_else(|| invite_stub(&group, Timestamp::now()));
        snapshot.invite_code = Some(code);
        snapshot.updated_at = Timestamp::now();
        return tx.put_json(Table::Checkpoints, key(&group).as_bytes(), 1, &snapshot);
    }
    if kind == "group-leave" {
        // The request names the group inside `leave/group@id`.
        if let Some(request) = request
            && let Some(group) = request
                .child("leave")
                .and_then(|l| l.child("group"))
                .and_then(|g| attr_string(g, "id"))
        {
            tx.delete(Table::Checkpoints, key(&group).as_bytes())?;
        }
    }
    Ok(())
}

/// One group whose batch response contains only size, not complete membership.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TruncatedGroup {
    /// Concrete group identity. Stored encrypted; CLI summaries do not print it.
    pub jid: String,
    /// APK 37.71 AX9 permits size 0..=19999; this is not a member list.
    pub size: u32,
}

/// Durable projection result, separate from the outer IQ action status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RefreshOutcome {
    /// Complete snapshots committed in this batch.
    pub complete: usize,
    /// Size-only groups returned by this response; not a member list.
    pub truncated: Vec<TruncatedGroup>,
    /// APK GroupForbidden results (group@error=403); snapshots retained.
    pub forbidden: usize,
    /// APK GroupNotExist results (group@error=404); snapshots retained.
    pub not_found: usize,
    /// Whether this action opted into the bounded continuation chain.
    #[serde(default)]
    pub automatic_follow_up: bool,
    /// Current round, zero for initial or noncontinuing refreshes.
    #[serde(default)]
    pub round: u8,
    /// Next durable query ID, when a recognized result permits continuation.
    #[serde(default)]
    pub next_action: Option<String>,
    /// All groups still needing full results, including unsent partitions.
    #[serde(default)]
    pub pending: Vec<TruncatedGroup>,
    /// Pending work remains but APK-derived round limit 2 was reached.
    #[serde(default)]
    pub exhausted: bool,
}

/// Inspect the projection result of one settled batch, without transmitting.
pub fn refresh_outcome(store: &ProtocolStore, id: &str) -> Result<Option<RefreshOutcome>> {
    store.read(|tx| {
        let report: Option<RefreshOutcome> = tx.get_json(
            Table::Checkpoints,
            format!("group-refresh-result:{id}").as_bytes(),
            1,
        )?;
        Ok(report.map(|mut report| {
            // Pre-continuation reports contain truncated inputs but no pending
            // field. Recover inspection counts without writes or new queries.
            if !report.automatic_follow_up && report.pending.is_empty() {
                report.pending.clone_from(&report.truncated);
            }
            report
        }))
    })
}

fn apply_refresh_in(
    tx: &mut crate::store::WriteTx<'_>,
    request: Option<&Node>,
    reply: &Node,
) -> Result<()> {
    let request = request.ok_or_else(|| invalid("batch refresh request is missing"))?;
    let id =
        attr_string(request, "id").ok_or_else(|| invalid("batch refresh request ID is missing"))?;
    let query = request
        .child("query")
        .ok_or_else(|| invalid("batch refresh query is missing"))?;
    let expected: std::collections::BTreeSet<_> = query
        .child_nodes()
        .iter()
        .filter_map(|group| attr_string(group, "jid"))
        .collect();
    if expected.is_empty() {
        return Err(invalid("batch refresh request has no groups"));
    }
    // APK 37.71 Aov selectors 10/11 decode groups/group with AZM selector 15.
    // Validate correlation/union before any snapshot or outcome write.
    if reply.child_nodes().len() != 1 || reply.child_nodes()[0].description != "groups" {
        return Err(invalid("batch refresh reply requires one groups container"));
    }
    let nodes = reply.child_nodes()[0].child_nodes();
    if nodes.len() != expected.len() {
        return Err(invalid("batch refresh reply omits or adds groups"));
    }
    let mut found = std::collections::BTreeSet::new();
    let mut snapshots = Vec::new();
    let mut outcome = RefreshOutcome::default();
    for node in nodes {
        if node.description != "group" || node.child("error").is_some() {
            return Err(invalid(
                "batch refresh contains an unsupported group result; snapshots preserved",
            ));
        }
        let raw = attr_string(node, "id")
            .ok_or_else(|| invalid("batch refresh group has no identity"))?;
        let jid = if raw.contains('@') {
            raw
        } else {
            format!("{raw}@g.us")
        };
        if !expected.contains(&jid) || !found.insert(jid.clone()) {
            return Err(invalid(
                "batch refresh contains an unexpected or duplicate group",
            ));
        }
        if let Some(error) = node.get_attr("error") {
            // APK 37.71 AXA/AXB.AAK 0070..009c require exact 403/404
            // and construct 9PO; A74 puts the code in the per-group result map.
            match error.as_text() {
                Some("403") => outcome.forbidden += 1,
                Some("404") => outcome.not_found += 1,
                _ => {
                    return Err(invalid(
                        "batch refresh contains an unrecognized group error",
                    ));
                }
            }
        } else if node.get_attr("truncated").and_then(|v| v.as_text()) == Some("true") {
            // AX9.AAK 0064..008e checks primitive long size 0..19999;
            // 0098..00bc requires exact lowercase true before constructing 9PN.
            let size = node
                .get_attr("size")
                .and_then(|v| v.as_text())
                .and_then(|raw| raw.parse::<i64>().ok())
                .filter(|n| (0..=19999).contains(n))
                .ok_or_else(|| invalid("truncated batch group requires size 0..19999"))?;
            outcome.truncated.push(TruncatedGroup {
                jid,
                size: size as u32,
            });
        } else {
            snapshots.push(
                parse_complete(node)?
                    .ok_or_else(|| invalid("batch refresh group has no identity"))?,
            );
            outcome.complete += 1;
        }
    }
    for snapshot in snapshots {
        save_snapshot_in(tx, snapshot)?;
    }
    let continuation: Option<RefreshContinuation> = tx.get_json(
        Table::Checkpoints,
        format!("group-refresh-job:{id}").as_bytes(),
        1,
    )?;
    if let Some(continuation) = continuation {
        outcome.automatic_follow_up = true;
        outcome.round = continuation.round;
        // A0G 036a..03b8 retains original input order when removing processed
        // groups. Response order does not control the next partition.
        for requested in query.child_nodes() {
            let jid = attr_string(requested, "jid").unwrap_or_default();
            if let Some(group) = outcome.truncated.iter().find(|g| g.jid == jid) {
                outcome.pending.push(group.clone());
            }
        }
        outcome.pending.extend(continuation.remaining);
        // APK A0G 0420..0436 schedules only nonempty pending work with round
        // below the bound; 0474..049a creates a new job with round+1. New read
        // queries are distinct actions; an unanswered action is never replayed.
        if !outcome.pending.is_empty() && continuation.round < 2 {
            let (next, remaining) = first_refresh_partition(outcome.pending.clone());
            let next_id = super::actions::queue_in(tx, "group-refresh", "refresh groups", |id| {
                refresh_node(id, &next, true)
            })?;
            tx.put_json(
                Table::Checkpoints,
                format!("group-refresh-job:{next_id}").as_bytes(),
                1,
                &RefreshContinuation {
                    root: continuation.root,
                    round: continuation.round + 1,
                    remaining,
                },
            )?;
            outcome.next_action = Some(next_id);
        } else {
            outcome.exhausted = !outcome.pending.is_empty();
        }
    } else {
        outcome.pending = outcome.truncated.clone();
    }
    tx.put_json(
        Table::Checkpoints,
        format!("group-refresh-result:{id}").as_bytes(),
        1,
        &outcome,
    )
}

fn save_snapshot(store: &ProtocolStore, group: GroupSnapshot) -> Result<()> {
    store.write(|tx| save_snapshot_in(tx, group))
}

fn save_snapshot_in(tx: &mut crate::store::WriteTx<'_>, mut group: GroupSnapshot) -> Result<()> {
    let previous: Option<GroupSnapshot> =
        tx.get_json(Table::Checkpoints, key(&group.jid).as_bytes(), 1)?;
    if let Some(previous) = &previous {
        group.deactivation = previous.deactivation;
        if group.group_type == Some(GroupType::Parent) && previous.group_type == group.group_type {
            group.admin_dialog_acknowledged = previous.admin_dialog_acknowledged;
            if group
                .settings
                .is_some_and(|s| !s.allow_non_admin_sub_group_creation)
                && group.deactivation.is_none()
            {
                group
                    .suggested_groups_hint
                    .clone_from(&previous.suggested_groups_hint);
            }
        }
        if group.deactivation == Some(GroupDeactivation::ParentDeleted) {
            group.members.clear();
        }
        group.invite_code = previous.invite_code.clone();
        // 0w9.A09 stores notification ordering separately from group info.
        if let (Some(old), Some(new)) = (&previous.settings, &mut group.settings) {
            new.join_approval_timestamp_ms = old.join_approval_timestamp_ms;
        }
    }
    lifecycle::refresh_participation(tx, &mut group, previous.as_ref())?;
    let Some(model) = to_model(&group) else {
        return Err(invalid("group reply carries an invalid JID"));
    };
    match previous {
        None => {
            tx.append_event(SyncEvent::GroupCreated(model))?;
        }
        Some(previous) => {
            if previous.subject != group.subject {
                tx.append_event(SyncEvent::GroupUpdated(GroupUpdate::Subject {
                    id: model.id.clone(),
                    subject: group.subject.clone(),
                }))?;
            }
            let before: std::collections::BTreeSet<_> =
                previous.members.iter().map(|m| m.jid.clone()).collect();
            let after: std::collections::BTreeSet<_> =
                group.members.iter().map(|m| m.jid.clone()).collect();
            let added: Vec<ContactId> = after
                .difference(&before)
                .filter_map(|j| ContactId::from_jid(&Jid::parse(j).ok()?).ok())
                .collect();
            let removed: Vec<ContactId> = before
                .difference(&after)
                .filter_map(|j| ContactId::from_jid(&Jid::parse(j).ok()?).ok())
                .collect();
            if !added.is_empty() {
                tx.append_event(SyncEvent::GroupUpdated(GroupUpdate::ParticipantsAdded {
                    id: model.id.clone(),
                    participants: added,
                }))?;
            }
            if !removed.is_empty() {
                tx.append_event(SyncEvent::GroupUpdated(GroupUpdate::ParticipantsRemoved {
                    id: model.id.clone(),
                    participants: removed,
                }))?;
            }
        }
    }
    // The first complete snapshot supersedes any association-only observation.
    tx.delete(
        Table::Checkpoints,
        links::sibling_key(&group.jid).as_bytes(),
    )?;
    tx.put_json(Table::Checkpoints, key(&group.jid).as_bytes(), 1, &group)
}

/// All stored group snapshots.
pub fn list(store: &ProtocolStore) -> Result<Vec<GroupSnapshot>> {
    store.read(|tx| {
        let mut out = Vec::new();
        let mut cursor = None;
        loop {
            let rows = tx.scan_after(Table::Checkpoints, 1, cursor.as_deref(), 256)?;
            let done = rows.len() < 256;
            cursor = rows.last().map(|(key, _)| key.clone());
            for (key, _) in rows {
                if !key.starts_with(b"group:") {
                    continue;
                }
                if let Some(snapshot) = tx.get_json::<GroupSnapshot>(Table::Checkpoints, &key, 1)? {
                    out.push(snapshot);
                }
            }
            if done {
                return Ok(out);
            }
        }
    })
}

/// One stored snapshot.
pub fn get(store: &ProtocolStore, group: &Jid) -> Result<Option<GroupSnapshot>> {
    store.read(|tx| get_in(tx, group))
}
pub(crate) fn get_in(tx: &crate::store::ReadTx<'_>, group: &Jid) -> Result<Option<GroupSnapshot>> {
    let group = require_group(group)?.to_string();
    tx.get_json(Table::Checkpoints, key(&group).as_bytes(), 1)
}

pub use super::participant_hash::{
    DeviceParticipantHashVersion, participant_device_hash, participant_hash, participant_hash_v2,
};

/// One recipient device and the sender-key distribution ciphertext addressed
/// to it.
#[derive(Debug, Clone)]
pub struct FanoutTarget {
    /// The device this `<to>` addresses.
    pub device: Jid,
    /// `pkmsg` for a new session, `msg` for an established one, exactly as the
    /// direct path reports it.
    pub kind: &'static str,
    /// The encrypted sender-key distribution message for this device.
    pub ciphertext: Vec<u8>,
}

/// What a sender-key stanza carries, which decides its `type` and the extra
/// markers the recipient needs to render it. Each variant mirrors the direct
/// envelope for the same content (`messaging::direct_typed`,
/// `messaging::direct_media`), because the payload inside `skmsg` is the same
/// `Message` a direct send would carry.
///
/// **Inferred** for groups: the markers go on the top-level `skmsg` `enc`, the
/// one that carries the content. `LX/Cp3->A09` is the shared `enc` builder and
/// emits `mediatype` and `decrypt-fail="hide"` under their own conditions; which
/// of a fan-out's encs those conditions select was not traced. The per-device
/// encs carry only the sender-key distribution, which is not media and not an
/// add-on, so they stay minimal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StanzaContent<'a> {
    /// `type="text"`, nothing else.
    Text,
    /// `type="reaction"`, `enc decrypt-fail="hide"` and `meta
    /// content_type="add_on"`, observed together on the official client's
    /// reactions (see `messaging::direct_typed`).
    Reaction,
    /// `type="media"` and `enc mediatype=<kind>` (`image`, `ptt`), as
    /// `messaging::direct_media` sends.
    Media(&'a str),
}

impl StanzaContent<'_> {
    fn message_type(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Reaction => "reaction",
            Self::Media(_) => "media",
        }
    }
}

/// Build the outgoing sender-key stanza for a group or broadcast chat.
///
/// Structure, **confirmed** from comparison 2.26.37.71:
///
/// ```text
/// <message to=<chat> id=<id> type=<type>>
///   <participants>
///     <to jid=<device>><enc v="2" type="pkmsg"|"msg">…</enc></to>   × N
///   </participants>
///   <enc v="2" type="skmsg">…</enc>
/// </message>
/// ```
///
/// * `<participants>` wraps an already-built child list (`LX/BpZ.<init>(VL)`,
///   which holds the literal — **confirmed**; the string has 31 references, so
///   an earlier note that binary-token node names cannot be found by string
///   search was wrong). `SendLiveLocationKeyJob->A0G` builds the same container
///   without obfuscation, which is the easiest place to re-read this shape.
/// * Each child is `<to>` with a `jid` attribute, carrying the enc elements as
///   children — `LX/Cp3->A08` builds that list with element name `"to"` at all
///   three construction sites, and `LX/Cp3->A0A(jid, encList)` sets `jid` then
///   appends each enc.
/// * An outgoing `<enc>` carries `v` and `type` always, and `count`,
///   `mediatype`, `native_flow_name`, `duration`, `decrypt-fail="hide"`,
///   `state="false"` and `session_type="pq"` only under their own conditions
///   (`LX/Cp3->A09`, **confirmed**). None applies to a plain first send, so
///   `v` and `type` alone is the correct minimal case, not an omission.
/// * The enc `type` strings come from `LX/Cp3->A06`, the outgoing mapper:
///   `0=msg, 1=pkmsg, 2=skmsg, 3=frskmsg, 4=msmsg` — the exact inverse of the
///   `LX/C9c->A00` reader the receive path already matches.
///
/// The top-level `skmsg` being a **sibling** of `<participants>` rather than
/// nested inside it was inferred from `LX/Cp3->A08` returning only the `<to>`
/// list; it is now **observed**: one stanza in exactly this shape was
/// transmitted on 2026-09-22 and server-acknowledged. That run also had no
/// `phash`, for a group whose membership had just been fetched — accepted once,
/// which is not the same as generally optional.
///
/// `addressing_mode` is **confirmed** from `SendE2EMessageJob->A06`
/// (2.26.37.71) at `12d0..1322`: the value is `"lid"` when
/// `groupParticipantsManager.A0k(chat)` or `LX/0DE->A0W(chat)` holds and `"pn"`
/// otherwise, and `13d8..13fc` emits it whenever it is non-null *and* the chat
/// JID is not itself the LID form. A `g.us` chat is never that form, so a group
/// send always carries it. **Observed** live on 2026-09-22: every incoming
/// stanza from the operator's group carried `addressing_mode="lid"` with a LID
/// `participant`, so that group is LID-addressed and an outgoing stanza must
/// match it. `None` omits the attribute.
///
/// `phash` is `groupParticipantHash` verbatim (`A06` `1300`), emitted only when
/// that job field is non-null. It is now computed rather than omitted — see
/// [`participant_hash_v2`], whose construction was solved against a value the
/// server itself returned — and `None` still omits the attribute.
///
/// **Not emitted, because their conditions are unread:** `device_fanout`,
/// `category`, `t`, `expiration`, `recipient`/`recipient_pn`, and the
/// per-`<to>` `peer_recipient_lid` and `eph_setting` (`LX/Cp3->A07` gates the
/// former on `DeviceJid.isPrimary()` and an `LX/0DO` device resolved through an
/// inverse LID map).
///
/// Nothing in this function sends.
pub fn sender_key_stanza(
    chat: &Jid,
    id: &str,
    content: StanzaContent<'_>,
    addressing_mode: Option<&str>,
    phash: Option<&str>,
    targets: &[FanoutTarget],
    skmsg: &[u8],
) -> Result<Node> {
    if id.is_empty() || id.len() > 128 {
        return Err(Error::invalid("group_send", "invalid stanza id"));
    }
    // An empty fan-out is legitimate only when the distribution went out of
    // band: `includeSenderKeysInMessage` is a per-send flag, so a real client
    // does not always carry sender keys in the message.
    if skmsg.is_empty() || skmsg.len() > 1_048_576 {
        return Err(Error::invalid("group_send", "invalid skmsg size"));
    }
    // **Observed live 2026-11-01** (two own accounts, five controlled sends):
    // the server ACKs a group `type=reaction` stanza that carries
    // `<participants>` (sender-key distributions) but delivers it to nobody;
    // its ACK has no `count`. The same reaction with `type=text`, or as a
    // reaction with the distribution sent beforehand as a direct message and
    // no `<participants>`, was delivered and decrypted. Removing `meta`,
    // `decrypt-fail` or reordering `meta` before `enc` did not help. Refuse
    // the dropped shape here so no caller can build it again.
    if content == StanzaContent::Reaction && !targets.is_empty() {
        return Err(Error::invalid(
            "group_send",
            "a group reaction cannot carry sender-key distributions; deliver them out of band first",
        ));
    }
    let mut participants = Vec::with_capacity(targets.len());
    for target in targets {
        if !matches!(target.kind, "pkmsg" | "msg") {
            return Err(Error::invalid(
                "group_send",
                "a distribution child is pkmsg or msg",
            ));
        }
        if target.ciphertext.is_empty() {
            return Err(Error::invalid(
                "group_send",
                "empty distribution ciphertext",
            ));
        }
        // A `<to>` names a *device*, and a device address goes on the wire as
        // an AD-JID — the form that carries an explicit agent and device byte —
        // even when both are zero. **Observed** 2026-09-22: every `participant`
        // the server stamps on an incoming group stanza decodes as `AgentDevice`
        // with `device=0`, while the group `from` beside it decodes as `Plain`.
        // Our `Jid` only reaches for the AD encoding when the agent or device is
        // non-zero, so a primary device would otherwise be encoded as a plain
        // user JID and the server has no device to deliver that enc to.
        let device = Jid::new_ad(
            target.device.user.clone(),
            target.device.agent,
            target.device.device,
            target.device.server.clone(),
        )?;
        participants.push(Node::new("to").attr("jid", device).children(vec![
                Node::new("enc")
                    .attr("v", "2")
                    .attr("type", target.kind)
                    .bytes(target.ciphertext.clone()),
            ]));
    }
    let mut node = Node::new("message")
        .attr("to", chat.clone())
        .attr("id", id)
        .attr("type", content.message_type());
    if let Some(phash) = phash {
        // APK 37.71 AzR.A03 produces "3:" as well as "2:". Accept the
        // explicit builder input without changing automatic version selection.
        if phash.len() > 32
            || !phash.starts_with(['1', '2', '3'])
            || phash.as_bytes().get(1) != Some(&b':')
        {
            return Err(Error::invalid(
                "group_send",
                "phash is a versioned `<n>:<base64>` value",
            ));
        }
        node = node.attr("phash", phash);
    }
    if let StanzaContent::Media(kind) = content
        && !matches!(kind, "image" | "ptt" | "document" | "video")
    {
        return Err(Error::invalid("group_send", "unsupported media type"));
    }
    if let Some(mode) = addressing_mode {
        if !matches!(mode, "pn" | "lid") {
            return Err(Error::invalid("group_send", "addressing_mode is pn or lid"));
        }
        node = node.attr("addressing_mode", mode);
    }
    let mut children = Vec::new();
    if !participants.is_empty() {
        children.push(Node::new("participants").children(participants));
    }
    let mut enc = Node::new("enc").attr("v", "2").attr("type", "skmsg");
    match content {
        StanzaContent::Text => {}
        StanzaContent::Reaction => enc = enc.attr("decrypt-fail", "hide"),
        StanzaContent::Media(kind) => enc = enc.attr("mediatype", kind),
    }
    children.push(enc.bytes(skmsg.to_vec()));
    if content == StanzaContent::Reaction {
        children.push(Node::new("meta").attr("content_type", "add_on"));
    }
    Ok(node.children(children))
}

#[cfg(test)]
mod tests {
    #[test]
    fn elapsed_reachout_deadline_does_not_release_group_create() {
        let (_dir, store) = store();
        let update = |active: bool| {
            Node::new("notification")
                .attr("type", "mex")
                .attr("id", "restriction-fixture")
                .attr("from", "s.whatsapp.net")
                .children(vec![
                    Node::new("update")
                        .attr("op_name", "NotificationUserReachoutTimelockUpdate")
                        .bytes(
                            serde_json::to_vec(&serde_json::json!({"data": {
                                "xwa2_notify_account_reachout_timelock": {
                                    "is_active": active, "time_enforcement_ends": "1"
                                }
                            }}))
                            .unwrap(),
                        ),
                ])
        };
        super::super::notifications::record_reachout_timelock(&store, &update(true)).unwrap();
        let peer = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        let error = queue_create(&store, "Lab", std::slice::from_ref(&peer)).unwrap_err();
        assert!(error.to_string().contains("explicit inactive update"));
        assert!(super::super::actions::outcomes(&store).unwrap().is_empty());
        assert!(
            super::super::actions::reserve_pending(&store)
                .unwrap()
                .is_empty()
        );
        // The same active record remains after refusal; inspection's elapsed
        // deadline must not turn into permission at the operation boundary.
        assert!(
            super::super::notifications::recorded_active_reachout_timelock(&store)
                .unwrap()
                .is_some()
        );
        super::super::notifications::record_reachout_timelock(&store, &update(false)).unwrap();
        queue_create(&store, "Lab", &[peer]).unwrap();
        assert_eq!(
            super::super::actions::reserve_pending(&store)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn create_carries_held_trusted_contact_tokens_as_privacy() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("c.redb"),
            account_id: AccountId::new("t").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([4; 32]))),
            create: true,
        })
        .unwrap();
        let (a, b) = ("15555550100@s.whatsapp.net", "15555550101@s.whatsapp.net");
        store
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    format!("incoming-trusted-contact:{a}").as_bytes(),
                    1,
                    &serde_json::json!({"token": [7, 7, 7]}),
                )
            })
            .unwrap();
        let id = queue_create(
            &store,
            "s",
            &[Jid::parse(a).unwrap(), Jid::parse(b).unwrap()],
        )
        .unwrap();
        let request = super::super::actions::request(&store, &id)
            .unwrap()
            .unwrap();
        let members = request.child("create").unwrap().child_nodes();
        let privacy = members[0].child("privacy").unwrap();
        assert_eq!(
            privacy.content,
            crate::binary::NodeContent::Bytes(vec![7, 7, 7].into())
        );
        assert!(members[1].child("privacy").is_none());
    }

    #[test]
    fn change_notifications_update_only_a_saved_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("g.redb"),
            account_id: AccountId::new("t").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([3; 32]))),
            create: true,
        })
        .unwrap();
        let group = "120363000000000001@g.us";
        let a = "111111111111111@lid";
        let b = "222222222222222@lid";
        let note = |children: Vec<Node>| {
            Node::new("notification")
                .attr("from", Jid::parse(group).unwrap())
                .attr("type", "w:gp2")
                .attr("id", "1")
                .children(children)
        };
        let part = |jid: &str| Node::new("participant").attr("jid", jid);
        let add_b = note(vec![Node::new("add").children(vec![part(b)])]);
        // No saved snapshot: nothing is invented.
        assert!(!apply_change_notification(&store, &add_b).unwrap());
        let snapshot = GroupSnapshot {
            jid: group.into(),
            group_type: None,
            deactivation: None,
            participation: Participation::Unset,
            admin_dialog_acknowledged: None,
            suggested_groups_hint: None,
            linked_parent: None,
            settings: None,
            description: None,
            size: None,
            ephemeral_expiration: None,
            subject: Some("old".into()),
            subject_time: None,
            subject_owner: None,
            creator: None,
            creation: None,
            members: vec![Member {
                jid: a.into(),
                role: Some("superadmin".into()),
            }],
            invite_code: None,
            updated_at: Timestamp::now(),
        };
        store
            .write(|tx| tx.put_json(Table::Checkpoints, key(group).as_bytes(), 1, &snapshot))
            .unwrap();
        let saved_before = store
            .read(|tx| tx.get(Table::Checkpoints, key(group).as_bytes(), 1))
            .unwrap();
        let journal_before = store.journal_head().unwrap();
        let missing_id = Node::new("notification")
            .attr("from", Jid::parse(group).unwrap())
            .attr("type", "w:gp2")
            .children(vec![Node::new("add").children(vec![part(b)])]);
        for refused in [
            missing_id.clone(),
            missing_id.clone().attr("id", ""),
            missing_id
                .attr("id", "BAD-PARTICIPANT")
                .attr("participant", ""),
        ] {
            assert!(apply_change_notification(&store, &refused).is_err());
            assert_eq!(
                store
                    .read(|tx| tx.get(Table::Checkpoints, key(group).as_bytes(), 1))
                    .unwrap(),
                saved_before
            );
            assert_eq!(store.journal_head().unwrap(), journal_before);
        }
        let unselected_remove = note(vec![
            Node::new("unsupported"),
            Node::new("remove").children(vec![part(a)]),
        ]);
        assert!(!apply_change_notification(&store, &unselected_remove).unwrap());
        assert_eq!(
            store
                .read(|tx| tx.get(Table::Checkpoints, key(group).as_bytes(), 1))
                .unwrap(),
            saved_before
        );
        let selected_add = note(vec![
            Node::new("add").children(vec![part(b)]),
            Node::new("remove").children(vec![part(a)]),
        ]);
        assert!(apply_change_notification(&store, &selected_add).unwrap());
        let after_selected: GroupSnapshot = store
            .read(|tx| tx.get_json(Table::Checkpoints, key(group).as_bytes(), 1))
            .unwrap()
            .unwrap();
        assert!(
            after_selected.members.iter().any(|member| member.jid == a),
            "later sibling cannot remove an existing member"
        );
        assert!(!apply_change_notification(&store, &add_b).unwrap());
        assert!(!apply_change_notification(&store, &add_b).unwrap());
        assert!(
            apply_change_notification(
                &store,
                &note(vec![Node::new("promote").children(vec![part(b)])])
            )
            .unwrap()
        );
        assert!(
            apply_change_notification(
                &store,
                &note(vec![
                    Node::new("subject")
                        .attr("subject", "new")
                        .attr("s_t", "1700000000")
                        .attr("s_o", b)
                ])
            )
            .unwrap()
        );
        assert!(
            apply_change_notification(
                &store,
                &note(vec![Node::new("remove").children(vec![part(a)])])
            )
            .unwrap()
        );
        let saved: GroupSnapshot = store
            .read(|tx| tx.get_json(Table::Checkpoints, key(group).as_bytes(), 1))
            .unwrap()
            .unwrap();
        assert_eq!(
            saved.members,
            vec![Member {
                jid: b.into(),
                role: Some("admin".into())
            }]
        );
        assert_eq!(saved.subject.as_deref(), Some("new"));
        assert_eq!(saved.subject_time, Some(1_700_000_000));
        assert_eq!(saved.subject_owner.as_deref(), Some(b));
    }

    /// The stanza structure confirmed from LX/Cp3: a `<participants>` wrapper
    /// of `<to jid=…>` children each carrying its own `enc`, beside a top-level
    /// `skmsg`. Also checks it survives the wire codec, since it is the shape
    /// that would go out on a live account.
    #[test]
    fn sender_key_stanza_matches_the_traced_structure() {
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let targets = vec![
            FanoutTarget {
                device: Jid::parse("15551234567:1@s.whatsapp.net").unwrap(),
                kind: "pkmsg",
                ciphertext: vec![1, 2, 3],
            },
            FanoutTarget {
                device: Jid::parse("15559876543@s.whatsapp.net").unwrap(),
                kind: "msg",
                ciphertext: vec![4, 5, 6],
            },
        ];
        let node = sender_key_stanza(
            &chat,
            "M1",
            StanzaContent::Text,
            Some("lid"),
            Some("2:79jEAyGD"),
            &targets,
            &[9; 32],
        )
        .unwrap();
        assert_eq!(node.description, "message");
        assert_eq!(node.get_attr("to").unwrap().as_jid(), Some(&chat));
        assert_eq!(node.get_attr("id").unwrap().as_text(), Some("M1"));

        let children = node.child_nodes();
        assert_eq!(children.len(), 2, "participants and the skmsg are siblings");
        let participants = &children[0];
        assert_eq!(participants.description, "participants");
        assert_eq!(participants.child_nodes().len(), 2);
        for (child, expected) in participants.child_nodes().iter().zip(["pkmsg", "msg"]) {
            assert_eq!(child.description, "to");
            assert!(child.get_attr("jid").is_some());
            let enc = &child.child_nodes()[0];
            assert_eq!(enc.description, "enc");
            assert_eq!(enc.get_attr("v").unwrap().as_text(), Some("2"));
            assert_eq!(enc.get_attr("type").unwrap().as_text(), Some(expected));
        }
        // The device suffix on a target must survive into its `<to jid=…>`,
        // and every `<to>` must name a device in the AD form the server uses,
        // including the primary whose agent and device are both zero.
        for (child, device) in participants.child_nodes().iter().zip([1, 0]) {
            let jid = child.get_attr("jid").unwrap().as_jid().unwrap();
            assert_eq!(jid.device, device);
            assert_eq!(
                jid.kind,
                crate::model::jid::JidKind::AgentDevice,
                "a <to> names a device, so it encodes as an AD-JID"
            );
        }
        let skmsg = &children[1];
        assert_eq!(skmsg.description, "enc");
        assert_eq!(skmsg.get_attr("type").unwrap().as_text(), Some("skmsg"));

        // Confirmed from A06 and observed live on this group.
        assert_eq!(
            node.get_attr("addressing_mode").unwrap().as_text(),
            Some("lid")
        );
        // Nothing we could not read is emitted.
        for absent in ["device_fanout", "category", "t", "expiration"] {
            assert!(
                node.get_attr(absent).is_none(),
                "{absent} must not be guessed"
            );
        }
        // Omitting it is a choice the caller makes, not a default.
        assert!(
            sender_key_stanza(
                &chat,
                "M1",
                StanzaContent::Text,
                None,
                None,
                &targets,
                &[9; 32]
            )
            .unwrap()
            .get_attr("addressing_mode")
            .is_none()
        );
        assert!(
            sender_key_stanza(
                &chat,
                "M1",
                StanzaContent::Text,
                Some("web"),
                None,
                &targets,
                &[9; 32]
            )
            .is_err()
        );

        let dict = crate::binary::TokenDictionary::comparison_2_26_37_71();
        let encoded = crate::binary::Encoder::new(dict).encode(&node).unwrap();
        let decoded =
            crate::binary::Decoder::new(&encoded[1..], dict, &crate::profile::Limits::default())
                .decode_node()
                .unwrap();
        assert_eq!(decoded, node, "the send stanza must survive the wire codec");
    }

    #[test]
    fn a_refused_participant_is_not_a_member() {
        let group = Node::new("group")
            .attr("id", "120363000000000001")
            .children(vec![
                Node::new("participant")
                    .attr("jid", "15551234567@s.whatsapp.net")
                    .attr("type", "superadmin"),
                Node::new("participant")
                    .attr("jid", "15559876543@s.whatsapp.net")
                    .attr("error", "403"),
            ]);
        let snapshot = parse_group(&group).unwrap();
        assert_eq!(snapshot.members.len(), 1);
        assert_eq!(snapshot.members[0].jid, "15551234567@s.whatsapp.net");
    }

    #[test]
    fn member_map_uses_user_identities_and_last_duplicate_role() {
        // Synthetic ADs.A05 branch fixture: typed user JIDs, skipped casts,
        // LinkedHashMap replacement, plus our observed create-error exclusion.
        let alice = Jid::parse("15550000001@s.whatsapp.net").unwrap();
        let bob = Jid::parse("90000000002@lid").unwrap();
        let mut children = vec![
            Node::new("participant")
                .attr("jid", alice.clone())
                .attr("type", "admin"),
            Node::new("participant").attr("jid", bob.clone()),
            Node::new("participant")
                .attr("jid", alice.to_string())
                .attr("type", "superadmin"),
            Node::new("participant")
                .attr("jid", bob.clone())
                .attr("error", "403"),
            Node::new("participant"),
        ];
        for invalid in [
            "",
            "broken",
            "s.whatsapp.net",
            "120363000000000001@g.us",
            "status@broadcast",
            "15550000001:1@s.whatsapp.net",
            "90000000002.1@lid",
        ] {
            children.push(Node::new("participant").attr("jid", invalid));
        }
        let node = Node::new("group")
            .attr("id", "120363000000000001@g.us")
            .children(children);
        let (_dir, s) = store();
        assert!(record_info_reply(&s, &Node::new("iq").children(vec![node])).unwrap());
        let snapshot = get(&s, &Jid::parse("120363000000000001@g.us").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            snapshot.members,
            vec![
                Member {
                    jid: alice.to_string(),
                    role: Some("superadmin".into())
                },
                Member {
                    jid: bob.to_string(),
                    role: None
                },
            ]
        );
        let events = s
            .read(|tx| {
                tx.read_events(
                    &crate::store::ConsumerId::new("member-map-test")?,
                    crate::model::ids::EventCursor::START,
                    64,
                )
            })
            .unwrap();
        let SyncEvent::GroupCreated(created) = &events.events[0].event else {
            panic!("expected group creation")
        };
        assert_eq!(
            created.participants.len(),
            2,
            "journal must not contain duplicate or invalid members"
        );
    }

    /// A reaction and a media status carry the same markers their direct
    /// envelopes do, on the `skmsg` that holds the content — and only there.
    #[test]
    fn group_notifications_other_than_dirty_are_acked_once() {
        let text = |n: &Node, k: &str| n.get_attr(k).and_then(|v| v.as_text()).map(str::to_owned);
        let note = |child: &str| {
            Node::new("notification")
                .attr("from", "120363000000000001@g.us")
                .attr("type", "w:gp2")
                .attr("id", "2468")
                .attr("participant", "111111111111111@lid")
                .children(vec![Node::new(child)])
        };
        for child in [
            "create",
            "add",
            "remove",
            "subject",
            "promote",
            "unknown_future",
        ] {
            let ack = notification_ack(&note(child)).unwrap().unwrap();
            assert_eq!(ack.description, "ack");
            assert_eq!(text(&ack, "id").as_deref(), Some("2468"));
            assert_eq!(text(&ack, "class").as_deref(), Some("notification"));
            assert_eq!(text(&ack, "type").as_deref(), Some("w:gp2"));
            assert!(ack.get_attr("to").is_some() && ack.get_attr("participant").is_some());
            assert!(ack.get_attr("error").is_none());
        }
        // groups_dirty has its own apply-then-ACK path; never ACKed twice.
        assert!(notification_ack(&note("groups_dirty")).unwrap().is_none());
        assert!(
            notification_ack(&Node::new("notification").attr("type", "psa"))
                .unwrap()
                .is_none()
        );
        let no_id = Node::new("notification")
            .attr("type", "w:gp2")
            .attr("from", "120363000000000001@g.us");
        assert!(notification_ack(&no_id).is_err());
    }

    #[test]
    fn sender_key_stanza_marks_reactions_and_media() {
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let target = FanoutTarget {
            device: Jid::parse("15551234567@s.whatsapp.net").unwrap(),
            kind: "pkmsg",
            ciphertext: vec![1],
        };
        let targets = std::slice::from_ref(&target);
        // The server drops a group reaction that carries distributions
        // (observed live 2026-11-01), so that shape is refused.
        let error = sender_key_stanza(
            &chat,
            "M",
            StanzaContent::Reaction,
            None,
            None,
            targets,
            &[1],
        )
        .unwrap_err();
        assert!(error.to_string().contains("out of band"), "{error}");
        let reaction =
            sender_key_stanza(&chat, "M", StanzaContent::Reaction, None, None, &[], &[1]).unwrap();
        assert!(reaction.child("participants").is_none());
        assert_eq!(
            reaction.get_attr("type").unwrap().as_text(),
            Some("reaction")
        );
        let skmsg = reaction
            .child_nodes()
            .iter()
            .find(|n| n.description == "enc")
            .unwrap();
        assert_eq!(
            skmsg.get_attr("decrypt-fail").unwrap().as_text(),
            Some("hide")
        );
        let meta = reaction.child("meta").unwrap();
        assert_eq!(
            meta.get_attr("content_type").unwrap().as_text(),
            Some("add_on")
        );

        let media = sender_key_stanza(
            &chat,
            "M",
            StanzaContent::Media("image"),
            None,
            None,
            targets,
            &[1],
        )
        .unwrap();
        assert_eq!(media.get_attr("type").unwrap().as_text(), Some("media"));
        let skmsg = media
            .child_nodes()
            .iter()
            .find(|n| n.description == "enc")
            .unwrap();
        assert_eq!(
            skmsg.get_attr("mediatype").unwrap().as_text(),
            Some("image")
        );
        assert!(media.child("meta").is_none());
        let to = &media.child("participants").unwrap().child_nodes()[0];
        assert!(to.child_nodes()[0].get_attr("mediatype").is_none());

        assert!(
            sender_key_stanza(
                &chat,
                "M",
                StanzaContent::Media("sticker"),
                None,
                None,
                targets,
                &[1]
            )
            .is_err(),
            "no media kind is sent before its direct envelope exists"
        );
    }

    #[test]
    fn sender_key_stanza_refuses_malformed_input() {
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        let ok = FanoutTarget {
            device: Jid::parse("15551234567@s.whatsapp.net").unwrap(),
            kind: "pkmsg",
            ciphertext: vec![1],
        };
        // An empty fan-out is allowed (out-of-band distribution) and simply
        // omits `<participants>`; an empty skmsg and an empty id are not.
        let bare = sender_key_stanza(
            &chat,
            "M",
            StanzaContent::Text,
            Some("lid"),
            None,
            &[],
            &[1],
        )
        .unwrap();
        for phash in ["1:79jEAyGD", "2:79jEAyGD", "3:79jEAyGD"] {
            let stanza = sender_key_stanza(
                &chat,
                "M",
                StanzaContent::Text,
                Some("lid"),
                Some(phash),
                &[],
                &[1],
            )
            .unwrap();
            assert_eq!(
                stanza.get_attr("phash").and_then(|value| value.as_text()),
                Some(phash)
            );
        }
        assert!(
            sender_key_stanza(
                &chat,
                "M",
                StanzaContent::Text,
                Some("lid"),
                Some("4:79jEAyGD"),
                &[],
                &[1]
            )
            .is_err()
        );
        assert!(bare.child("participants").is_none());
        assert_eq!(bare.child_nodes().len(), 1);
        assert!(
            sender_key_stanza(
                &chat,
                "M",
                StanzaContent::Text,
                Some("lid"),
                None,
                std::slice::from_ref(&ok),
                &[]
            )
            .is_err()
        );
        assert!(
            sender_key_stanza(
                &chat,
                "",
                StanzaContent::Text,
                Some("lid"),
                None,
                std::slice::from_ref(&ok),
                &[1]
            )
            .is_err()
        );
        // A distribution child is never an skmsg.
        let wrong = FanoutTarget {
            kind: "skmsg",
            ..ok.clone()
        };
        assert!(
            sender_key_stanza(
                &chat,
                "M",
                StanzaContent::Text,
                Some("lid"),
                None,
                &[wrong],
                &[1]
            )
            .is_err()
        );
        // Empty per-device ciphertext.
        let empty = FanoutTarget {
            ciphertext: Vec::new(),
            ..ok
        };
        assert!(
            sender_key_stanza(
                &chat,
                "M",
                StanzaContent::Text,
                Some("lid"),
                None,
                &[empty],
                &[1]
            )
            .is_err()
        );
    }

    use super::*;
    use crate::{
        model::ids::AccountId,
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    use std::sync::Arc;

    fn store() -> (tempfile::TempDir, ProtocolStore) {
        let dir = tempfile::tempdir().unwrap();
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9u8; 32]))),
            create: true,
        })
        .unwrap();
        (dir, s)
    }

    #[test]
    fn community_admin_effects_require_self_and_current_parent_policy() {
        let (_dir, s) = store();
        let parent = Jid::parse("901@g.us").unwrap();
        let child = Jid::parse("902@g.us").unwrap();
        let own = Jid::parse("100@lid").unwrap();
        s.write(|tx| super::super::group_send::record_own_lid(tx, &own))
            .unwrap();
        let mut p = parse_group(
            &Node::new("group")
                .attr("id", "901")
                .children(vec![Node::new("parent")]),
        )
        .unwrap();
        p.admin_dialog_acknowledged = Some(true);
        save_snapshot(&s, p.clone()).unwrap();
        let mut c = parse_group(&Node::new("group").attr("id", "902").children(vec![
            Node::new("default_sub_group"),
            Node::new("linked_parent").attr("jid", parent.clone()),
        ]))
        .unwrap();
        save_snapshot(&s, c.clone()).unwrap();
        let read = || get(&s, &parent).unwrap().unwrap();
        let request = || suggested_groups_request(&s, &parent, "Q").unwrap();
        let apply = |id: &str, route: &Jid, event: Node| {
            apply_change_notification(
                &s,
                &Node::new("notification")
                    .attr("type", "w:gp2")
                    .attr("from", route.clone())
                    .attr("id", id)
                    .children(vec![event]),
            )
            .unwrap()
        };
        let change = |id: &str, kind: &str, user: &Jid| {
            apply(
                id,
                &child,
                Node::new(kind).children(vec![Node::new("participant").attr("jid", user.clone())]),
            )
        };
        assert!(change(
            "OTHER",
            "linked_group_promote",
            &Jid::parse("200@lid").unwrap()
        ));
        assert_eq!(read().admin_dialog_acknowledged, Some(true));
        assert!(change("P", "linked_group_promote", &own));
        assert_eq!(read().admin_dialog_acknowledged, Some(false));
        assert!(apply(
            "ALLOW",
            &parent,
            Node::new("allow_non_admin_sub_group_creation")
        ));
        assert!(change("D1", "linked_group_demote", &own));
        assert!(request().is_none());
        assert!(apply(
            "DENY",
            &parent,
            Node::new("not_allow_non_admin_sub_group_creation")
        ));
        assert!(change("D2", "linked_group_demote", &own));
        assert!(!change("P", "linked_group_promote", &own));
        save_snapshot(&s, p).unwrap();
        assert_eq!(read().admin_dialog_acknowledged, Some(false));
        let iq = request().unwrap();
        let crate::binary::NodeContent::Text(body) = &iq.child("query").unwrap().content else {
            panic!("missing body")
        };
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"queryId":"26012055225051917","variables":{"group_input":{"group_id":"901@g.us","sub_group_hint":"902@g.us","query_context":"INTERACTIVE"}}})
        );
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
        assert!(suggested_groups_request(&s, &parent, "").is_err());
        c.linked_parent = None;
        save_snapshot(&s, c).unwrap();
        assert!(request().is_none());
        assert!(apply(
            "ALLOW2",
            &parent,
            Node::new("allow_non_admin_sub_group_creation")
        ));
        assert_eq!(read().suggested_groups_hint, None);
    }

    #[test]
    fn group_modify_recovery_is_atomic_and_does_not_invent_members() {
        let (_dir, s) = store();
        let group = Jid::parse("901@g.us").unwrap();
        let note = |id: &str| {
            Node::new("notification")
                .attr("type", "w:gp2")
                .attr("id", id)
                .attr("from", group.clone())
                .attr("participant", Jid::parse("100@lid").unwrap())
                .children(vec![Node::new("modify").children(vec![
                    Node::new("participant").attr("jid", Jid::parse("200@lid").unwrap()),
                ])])
        };
        let reserve = || super::super::actions::reserve_pending(&s).unwrap();
        assert!(!apply_change_notification(&s, &note("BAD").attr("t", "broken")).unwrap());
        assert!(reserve().is_empty());
        assert!(apply_change_notification(&s, &note("MISSING")).unwrap());
        assert!(!apply_change_notification(&s, &note("MISSING")).unwrap());
        assert!(get(&s, &group).unwrap().is_none());
        let actions = reserve();
        assert_eq!(actions.len(), 1);
        assert_eq!(
            super::super::receipts::jid(&actions[0], "to"),
            Some(group.clone())
        );
        assert!(actions[0].child("query").is_some());
        let snapshot = parse_group(&Node::new("group").attr("id", "901")).unwrap();
        save_snapshot(&s, snapshot.clone()).unwrap();
        assert!(apply_change_notification(&s, &note("ABSENT")).unwrap());
        assert_eq!(get(&s, &group).unwrap(), Some(snapshot));
        assert_eq!(reserve().len(), 1);
    }

    #[test]
    fn group_modify_merges_existing_destination_and_refreshes_self_rank() {
        let (_dir, s) = store();
        let group = Jid::parse("901@g.us").unwrap();
        let old = Jid::parse("100@lid").unwrap();
        let new = Jid::parse("200@lid").unwrap();
        s.write(|tx| super::super::group_send::record_own_lid(tx, &new))
            .unwrap();
        let member = |jid: Jid| Node::new("participant").attr("jid", jid);
        save_snapshot(
            &s,
            parse_group(&Node::new("group").attr("id", "901").children(vec![
                member(old.clone()).attr("type", "superadmin"),
                member(new.clone()),
            ]))
            .unwrap(),
        )
        .unwrap();
        let note = Node::new("notification")
            .attr("type", "w:gp2")
            .attr("id", "MOD")
            .attr("from", group.clone())
            .attr("participant", old)
            .children(vec![
                Node::new("modify").children(vec![member(new.clone())]),
            ]);
        assert!(apply_change_notification(&s, &note).unwrap());
        let row = get(&s, &group).unwrap().unwrap();
        assert_eq!(row.participation, Participation::SuperAdmin);
        assert_eq!(
            row.members,
            vec![Member {
                jid: new.to_string(),
                role: Some("superadmin".into())
            }]
        );
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn group_participation_tracks_saved_rank_and_membership() {
        let (_dir, s) = store();
        let jid = Jid::parse("901@g.us").unwrap();
        let own = Jid::parse("100@lid").unwrap();
        let participant = || Node::new("participant").attr("jid", own.clone());
        let read = || get(&s, &jid).unwrap().unwrap();
        let save = |role: &str| {
            let row = parse_group(
                &Node::new("group")
                    .attr("id", "901")
                    .children(vec![participant().attr("type", role)]),
            )
            .unwrap();
            save_snapshot(&s, row).unwrap();
        };
        save("superadmin");
        assert_eq!(read().participation, Participation::Unset);
        s.write(|tx| super::super::group_send::record_own_lid(tx, &own))
            .unwrap();
        save("superadmin");
        assert_eq!(read().participation, Participation::SuperAdmin);
        let mut legacy = serde_json::to_value(read()).unwrap();
        legacy.as_object_mut().unwrap().remove("participation");
        assert_eq!(
            serde_json::from_value::<GroupSnapshot>(legacy)
                .unwrap()
                .participation,
            Participation::Unset
        );
        for (id, kind, expected) in [
            ("D", "demote", Participation::Participant),
            ("P", "promote", Participation::Admin),
            ("R", "remove", Participation::NotParticipant),
            ("A", "add", Participation::Participant),
        ] {
            let event = Node::new("notification")
                .attr("type", "w:gp2")
                .attr("from", jid.clone())
                .attr("id", id)
                .children(vec![Node::new(kind).children(vec![participant()])]);
            assert!(apply_change_notification(&s, &event).unwrap());
            assert_eq!(read().participation, expected);
            assert!(!apply_change_notification(&s, &event).unwrap());
        }
        save("unexpected");
        assert_eq!(read().participation, Participation::Unset);
    }

    #[test]
    fn group_delete_integrity_routes_by_membership_and_replays_once() {
        let (_dir, s) = store();
        let own = Jid::parse("100@lid").unwrap();
        s.write(|tx| super::super::group_send::record_own_lid(tx, &own))
            .unwrap();
        let parent = Jid::parse("901@g.us").unwrap();
        let save = |id: &str, kind: &str, member: &str| {
            let mut children = vec![Node::new(kind)];
            if kind != "parent" {
                children.push(Node::new("linked_parent").attr("jid", parent.clone()));
            }
            for address in [member, "200@lid"] {
                children.push(
                    Node::new("participant")
                        .attr("jid", Jid::parse(address).unwrap())
                        .attr("type", "admin"),
                );
            }
            let row = parse_group(&Node::new("group").attr("id", id).children(children)).unwrap();
            save_snapshot(&s, row).unwrap();
        };
        save("901", "parent", "100@lid");
        save("902", "default_sub_group", "100@lid");
        save("903", "general_chat", "100@lid");
        save("904", "default_sub_group", "300@lid");
        save("905", "default_sub_group", "123456789@s.whatsapp.net");
        let read = |id: &str| {
            get(&s, &Jid::parse(&format!("{id}@g.us")).unwrap())
                .unwrap()
                .unwrap()
        };
        let note = |id: &str| {
            Node::new("notification")
                .attr("type", "w:gp2")
                .attr("id", "INT")
                .attr("from", Jid::parse(&format!("{id}@g.us")).unwrap())
                .children(vec![
                    Node::new("delete").attr("reason", "integrity_delete_parent"),
                ])
        };
        let unknown = read("905");
        assert!(apply_change_notification(&s, &note("901")).unwrap());
        for id in ["901", "902"] {
            let row = read(id);
            assert_eq!(row.deactivation, Some(GroupDeactivation::Integrity));
            assert_eq!(row.participation, Participation::NotParticipant);
            assert_eq!(row.members.len(), 1);
            assert_eq!(row.members[0].jid, "200@lid");
            assert_eq!(row.members[0].role, None);
        }
        assert_eq!(read("902").linked_parent, Some(parent.to_string()));
        for id in ["903", "904"] {
            let row = read(id);
            assert_eq!(row.group_type, Some(GroupType::Ordinary));
            assert_eq!(row.linked_parent, None);
            assert_eq!(row.deactivation, None);
            assert_eq!(row.members.len(), 2);
        }
        assert_eq!(read("905"), unknown);
        save("903", "general_chat", "100@lid");
        assert!(!apply_change_notification(&s, &note("901")).unwrap());
        assert_eq!(read("903").linked_parent, Some(parent.to_string()));
        assert!(apply_change_notification(&s, &note("903")).unwrap());
        let fallback = read("903");
        assert_eq!(fallback.deactivation, Some(GroupDeactivation::Deactivated));
        assert_eq!(fallback.members.len(), 1);
        assert_eq!(fallback.members[0].role, None);
    }

    #[test]
    fn group_delete_reason_and_class_select_deactivation() {
        for (kind, reason, expected) in [
            ("default_sub_group", "delete_parent", true),
            ("general_chat", "delete_parent", true),
            ("general_chat", "deactivate_general_chat", true),
            ("locked", "delete_parent", false),
            ("locked", "other", true),
            ("default_sub_group", "integrity_delete_parent", false),
        ] {
            let (_dir, s) = store();
            let jid = Jid::parse("901@g.us").unwrap();
            let row = parse_group(
                &Node::new("group")
                    .attr("id", "901")
                    .children(vec![Node::new(kind)]),
            )
            .unwrap();
            save_snapshot(&s, row).unwrap();
            let note = Node::new("notification")
                .attr("type", "w:gp2")
                .attr("id", "DEL")
                .attr("from", jid.clone())
                .children(vec![Node::new("delete").attr("reason", reason)]);
            assert_eq!(apply_change_notification(&s, &note).unwrap(), expected);
            assert_eq!(
                get(&s, &jid).unwrap().unwrap().deactivation,
                expected.then_some(GroupDeactivation::Deactivated)
            );
        }
    }

    #[test]
    fn group_delete_detaches_only_matching_edges_and_replay_preserves_new_links() {
        let (_dir, s) = store();
        let parent = Jid::parse("901@g.us").unwrap();
        let child = Jid::parse("902@g.us").unwrap();
        let group = |id: &str, kind: Node| {
            parse_group(&Node::new("group").attr("id", id).children(vec![
                kind,
                Node::new("participant").attr("jid", Jid::parse("100@lid").unwrap()),
            ]))
            .unwrap()
        };
        let p = group("901", Node::new("parent"));
        let c = group(
            "902",
            Node::new("linked_parent").attr("jid", parent.clone()),
        );
        save_snapshot(&s, p.clone()).unwrap();
        save_snapshot(&s, c.clone()).unwrap();
        let edge = links::sibling_key("903@g.us");
        let other = links::sibling_key("904@g.us");
        s.write(|tx| {
            tx.put_json(Table::Checkpoints, edge.as_bytes(), 1, &parent.to_string())?;
            tx.put_json(Table::Checkpoints, other.as_bytes(), 1, &"905@g.us")
        })
        .unwrap();
        let note = |jid: Jid, reason: &str| {
            Node::new("notification")
                .attr("type", "w:gp2")
                .attr("id", "DEL")
                .attr("from", jid)
                .children(vec![Node::new("delete").attr("reason", reason)])
        };
        let del = note(parent.clone(), "delete_parent");
        for n in [
            note(child.clone(), "delete_parent"),
            del.clone().attr("t", "bad"),
        ] {
            assert!(!apply_change_notification(&s, &n).unwrap());
        }
        assert_eq!(get(&s, &parent).unwrap(), Some(p.clone()));
        assert!(apply_change_notification(&s, &del).unwrap());
        let saved = get(&s, &parent).unwrap().unwrap();
        assert_eq!(saved.deactivation, Some(GroupDeactivation::ParentDeleted));
        assert!(saved.members.is_empty());
        assert_eq!(get(&s, &child).unwrap().unwrap().linked_parent, None);
        let index = communities(&s).unwrap();
        assert!(index.parents.is_empty());
        assert_eq!(index.unresolved.len(), 2);
        assert!(index.unresolved.iter().any(|r| r.child.jid == "904@g.us"));
        save_snapshot(&s, c.clone()).unwrap();
        save_snapshot(&s, p).unwrap();
        assert!(!apply_change_notification(&s, &del).unwrap());
        assert_eq!(
            get(&s, &child).unwrap().unwrap().linked_parent,
            c.linked_parent
        );
        assert!(get(&s, &parent).unwrap().unwrap().members.is_empty());
    }

    #[test]
    fn group_create_fills_only_empty_invite_stubs_and_replay_cannot_restore_a_removed_row() {
        let (_dir, s) = store();
        let jid = Jid::parse("901@g.us").unwrap();
        let row = key(&jid.to_string());
        let mut stub = invite_stub(&jid.to_string(), Timestamp::now());
        stub.invite_code = Some("private".to_owned());
        let save = |snapshot: &GroupSnapshot| {
            s.write(|tx| tx.put_json(Table::Checkpoints, row.as_bytes(), 1, snapshot))
                .unwrap()
        };
        let note = Node::new("notification")
            .attr("type", "w:gp2")
            .attr("from", jid.clone())
            .attr("id", "NEW")
            .children(vec![Node::new("create").children(
                vec![Node::new("group").attr("id","901").attr("size","12").attr("subject","title")],
            )]);
        let mut historical = stub.clone();
        historical.creator = Some("111@lid".into());
        save(&historical);
        assert!(!apply_change_notification(&s, &note).unwrap());
        assert_eq!(get(&s, &jid).unwrap(), Some(historical));
        save(&stub);
        assert!(apply_change_notification(&s, &note).unwrap());
        let snapshot = get(&s, &jid).unwrap().unwrap();
        assert_eq!(snapshot.invite_code, stub.invite_code);
        assert_eq!(snapshot.size, Some(12));
        assert_eq!(snapshot.subject.as_deref(), Some("title"));
        assert!(
            s.write(|tx| tx.delete(Table::Checkpoints, row.as_bytes()))
                .unwrap()
        );
        assert!(!apply_change_notification(&s, &note).unwrap());
        assert!(get(&s, &jid).unwrap().is_none());
    }

    #[test]
    fn group_moderation_uses_settled_flags_and_repairs_only_default_subgroup_parents() {
        use super::super::{abprops, actions};
        let (_dir, s) = store();
        let parent = Jid::parse("123@g.us").unwrap();
        let child = Jid::parse("124@g.us").unwrap();
        let other = Jid::parse("125@g.us").unwrap();
        let link = || Node::new("linked_parent").attr("jid", parent.clone());
        let save = |jid: &Jid, children| {
            let group = Node::new("group")
                .attr("id", jid.clone())
                .children(children);
            record_info_reply(&s, &Node::new("iq").children(vec![group])).unwrap();
        };
        save(&parent, vec![Node::new("parent")]);
        save(&child, vec![link(), Node::new("default_sub_group")]);
        save(&other, vec![link()]);
        let read = |jid: &Jid| get(&s, jid).unwrap().unwrap().settings.unwrap();
        let apply = |jid: &Jid, event: Node| {
            let note = Node::new("notification")
                .attr("from", jid.clone())
                .attr("type", "w:gp2")
                .attr("id", "MOD")
                .children(vec![event]);
            apply_change_notification(&s, &note).unwrap()
        };
        let id = abprops::queue(&s).unwrap();
        assert!(!apply(&child, Node::new("allow_admin_reports")));
        actions::reserve_pending(&s).unwrap();
        let flags = ["3695", "14851", "7141"].map(|code| {
            Node::new("prop")
                .attr("config_code", code)
                .attr("config_value", "1")
        });
        actions::record_reply(
            &s,
            &Node::new("iq")
                .attr("type", "result")
                .attr("id", id)
                .children(vec![
                    Node::new("props")
                        .attr("hash", "h")
                        .children(flags.to_vec()),
                ]),
        )
        .unwrap();
        let timer = |trigger: &str| {
            Node::new("ephemeral")
                .attr("trigger", trigger)
                .attr("expiration", "60")
        };
        assert!(!apply(&child, timer("invalid")));
        assert!(apply(&child, timer("1")));
        assert_eq!(
            get(&s, &child).unwrap().unwrap().ephemeral_expiration,
            Some(60)
        );
        assert!(apply(&child, Node::new("allow_admin_reports")));
        assert!(read(&child).allow_admin_reports);
        assert!(!read(&parent).allow_admin_reports);
        assert!(apply(&child, Node::new("not_allow_admin_reports")));
        assert!(!read(&child).allow_admin_reports);
        assert!(apply(&other, Node::new("suspended")));
        assert!(!read(&parent).suspended);
        let suspend = || Node::new("suspended").attr("can_auto_file", "false");
        assert!(apply(&child, suspend()));
        for jid in [&child, &parent] {
            assert!(read(jid).suspended);
            assert_eq!(read(jid).can_auto_file, Some(true));
        }
        assert!(!apply(&child, Node::new("suspended")));
        assert_eq!(read(&child).can_auto_file, Some(true));
        save(&parent, vec![Node::new("parent")]);
        assert!(apply(&child, suspend()));
        assert!(read(&parent).suspended);
        assert!(apply(&child, Node::new("unsuspended")));
        for jid in [&child, &parent] {
            assert!(!read(jid).suspended);
            assert_eq!(read(jid).can_auto_file, Some(false));
        }
        assert!(read(&other).suspended);
    }

    #[test]
    fn group_projection_rechecks_account_and_settlement_inside_commit() {
        for change in ["account", "settlement"] {
            let (_dir, s) = store();
            let account = crate::session::AccountRecord {
                generation: s.generation(),
                signal_registration_id: Some(31),
                ..Default::default()
            };
            s.write(|tx| account.save(tx)).unwrap();
            let group = Jid::parse("12345-67890@g.us").unwrap();
            let id = queue_info(&s, &group).unwrap();
            super::super::actions::reserve_pending(&s).unwrap();
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", "result")
                .children(vec![
                    Node::new("group")
                        .attr("id", group.clone())
                        .attr("subject", "Saved"),
                ]);
            super::super::actions::record_reply(&s, &reply).unwrap();
            let (outcome, saved_reply) = s
                .read(|tx| super::super::actions::view_in(tx, &id))
                .unwrap()
                .unwrap();
            let request = super::super::actions::request(&s, &id).unwrap();
            s.write(|tx| {
                if change == "account" {
                    let mut changed = account.clone();
                    changed.signal_registration_id = Some(32);
                    changed.save(tx)
                } else {
                    let key = format!("action-outbox:{id}");
                    let mut row: serde_json::Value =
                        tx.get_json(Table::Checkpoints, key.as_bytes(), 1)?.unwrap();
                    row["settlement_sequence"] = serde_json::json!(999);
                    tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &row)
                }
            })
            .unwrap();
            let before = s.read(|tx| tx.scan(Table::Checkpoints, 1, 10000)).unwrap();
            let head = s.journal_head().unwrap();
            assert!(
                s.write(|tx| ingest_reply_in(
                    tx,
                    "group-info",
                    &outcome,
                    request.as_ref(),
                    saved_reply.as_ref()
                ))
                .is_err(),
                "{change}"
            );
            assert_eq!(
                s.read(|tx| tx.scan(Table::Checkpoints, 1, 10000)).unwrap(),
                before
            );
            assert_eq!(s.journal_head().unwrap(), head);
            assert!(get(&s, &group).unwrap().is_none());
        }
    }

    fn text(node: &Node, name: &str) -> Option<String> {
        attr_string(node, name)
    }

    #[test]
    fn complete_group_classification_obeys_apk_child_precedence() {
        // APK 37.71 ADs.A01 0044..0064, A03 0014..002a; synthetic identities.
        // Text "false" still counts as presence; attributes do not classify.
        let group = Node::new("group")
            .attr("id", "120363000000000001")
            .attr("parent", "true")
            .attr("default_sub_group", "true");
        assert_eq!(
            parse_group(&group).unwrap().group_type,
            Some(GroupType::Ordinary)
        );
        let parent = Node::new("linked_parent").attr("jid", "120363000000000002@g.us");
        let cases = [
            (vec![parent.clone()], GroupType::LinkedSubgroup),
            (
                vec![parent.clone(), Node::new("general_chat").text("false")],
                GroupType::GeneralChat,
            ),
            (
                vec![
                    Node::new("general_chat"),
                    parent.clone(),
                    Node::new("default_sub_group"),
                ],
                GroupType::DefaultSubgroup,
            ),
            (
                vec![
                    Node::new("default_sub_group"),
                    parent,
                    Node::new("parent"),
                    Node::new("general_chat"),
                ],
                GroupType::Parent,
            ),
        ];
        for (children, expected) in cases {
            let snapshot = parse_group(&group.clone().children(children)).unwrap();
            assert_eq!(snapshot.group_type, Some(expected));
            assert_eq!(
                snapshot.linked_parent.as_deref(),
                Some("120363000000000002@g.us")
            );
        }
        for raw in [
            None,
            Some("15551234567@s.whatsapp.net"),
            Some("120363000000000002:1@g.us"),
            Some("@g.us"),
        ] {
            let mut parent = Node::new("linked_parent");
            if let Some(raw) = raw {
                parent = parent.attr("jid", raw);
            }
            let snapshot = parse_group(&group.clone().children(vec![parent])).unwrap();
            assert_eq!(snapshot.group_type, Some(GroupType::LinkedSubgroup));
            assert_eq!(snapshot.linked_parent, None);
        }
        assert!(parse_group(&group.attr("truncated", "true")).is_none());
    }

    #[test]
    fn community_index_joins_only_confirmed_parents_across_reopen() {
        let (dir, s) = store();
        let save = |s: &ProtocolStore, id: &str, kind: Option<&str>, parent: Option<&str>| {
            let mut tags = Vec::new();
            if let Some(link) = parent {
                tags.push(Node::new("linked_parent").attr("jid", link));
            }
            if let Some(tag) = kind {
                tags.push(Node::new(tag));
            }
            let group = Node::new("group")
                .attr("id", id)
                .attr("subject", "private subject")
                .children(tags);
            assert!(record_info_reply(s, &Node::new("iq").children(vec![group])).unwrap());
        };
        for (id, kind) in [
            ("103", Some("general_chat")),
            ("101", None),
            ("102", Some("default_sub_group")),
        ] {
            save(&s, id, kind, Some("100@g.us"));
        }
        let early = communities(&s).unwrap();
        assert!(early.parents.is_empty());
        assert_eq!(early.unresolved.len(), 3);
        assert!(
            early
                .unresolved
                .iter()
                .all(|r| r.reason == LinkIssue::MissingSnapshot)
        );
        save(&s, "100", Some("parent"), Some("101@g.us"));
        save(&s, "200", Some("parent"), None);
        save(&s, "301", Some("general_chat"), None);
        save(&s, "302", None, Some("302@g.us"));
        save(&s, "303", None, Some("101@g.us"));
        save(&s, "304", None, Some("400@g.us"));
        save(&s, "305", None, Some("123@s.whatsapp.net"));
        save(&s, "306", None, None);
        s.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                b"group:400@g.us",
                1,
                &serde_json::json!({"jid":"400@g.us","invite_code":"private invite"}),
            )
        })
        .unwrap();
        let head = s.journal_head().unwrap();
        drop(s);
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9u8; 32]))),
            create: false,
        })
        .unwrap();
        let index = communities(&s).unwrap();
        assert_eq!(s.journal_head().unwrap(), head);
        assert_eq!(index.parents.len(), 2);
        assert_eq!(index.parents[0].jid, "100@g.us");
        assert!(index.parents[1].children.is_empty());
        assert_eq!(
            index.parents[0]
                .children
                .iter()
                .map(|c| c.group_type)
                .collect::<Vec<_>>(),
            [
                GroupType::LinkedSubgroup,
                GroupType::DefaultSubgroup,
                GroupType::GeneralChat
            ]
        );
        assert_eq!(index.unclassified, 1);
        let json = serde_json::to_value(&index).unwrap();
        assert!(!json.to_string().contains("private"));
        assert_eq!(json["parents"][0]["children"][2]["jid"], "103@g.us");
        assert_eq!(
            index
                .unresolved
                .into_iter()
                .map(|link| link.reason)
                .collect::<Vec<_>>(),
            [
                LinkIssue::MissingAddress,
                LinkIssue::SelfLink,
                LinkIssue::NotParent,
                LinkIssue::UnclassifiedParent,
                LinkIssue::MissingAddress
            ]
        );
        save(&s, "101", None, Some("200@g.us"));
        let moved = communities(&s).unwrap();
        assert_eq!(moved.parents[0].children.len(), 2);
        assert_eq!(moved.parents[1].children[0].jid, "101@g.us");
        s.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                b"group:400@g.us",
                1,
                &serde_json::json!({"jid":"100@g.us"}),
            )
        })
        .unwrap();
        assert!(communities(&s).is_err());
    }

    #[test]
    fn group_classification_survives_reopen_without_guessing_historical_rows() {
        let (dir, s) = store();
        let jid = Jid::parse("120363000000000001@g.us").unwrap();
        let reply = Node::new("iq").children(vec![
            Node::new("group")
                .attr("id", jid.clone())
                .attr("size", "37")
                .attr("subject", "Example")
                .children(vec![
                    Node::new("announcement").text("false"),
                    Node::new("locked"),
                    Node::new("description")
                        .attr("id", "v1")
                        .attr("t", "123")
                        .children(vec![Node::new("body").text(" שבת ")]),
                    Node::new("growth_locked")
                        .attr("type", "invite")
                        .attr("expiration", "4294967297"),
                    Node::new("ephemeral").attr("expiration", "604800"),
                    Node::new("general_chat"),
                    Node::new("linked_parent").attr("jid", "120363000000000002@g.us"),
                ]),
        ]);
        assert!(record_info_reply(&s, &reply).unwrap());
        let current = get(&s, &jid).unwrap().unwrap();
        let mut old = serde_json::to_value(&current).unwrap();
        old.as_object_mut().unwrap().remove("group_type");
        old.as_object_mut().unwrap().remove("linked_parent");
        old.as_object_mut().unwrap().remove("settings");
        old.as_object_mut().unwrap().remove("description");
        old.as_object_mut().unwrap().remove("size");
        old.as_object_mut().unwrap().remove("ephemeral_expiration");
        let historical: GroupSnapshot = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(historical.group_type, None);
        assert_eq!(historical.linked_parent, None);
        assert_eq!(historical.settings, None);
        assert_eq!(historical.description, None);
        assert_eq!(historical.size, None);
        assert_eq!(historical.ephemeral_expiration, None);
        let old_jid = "120363000000000003@g.us";
        old["jid"] = serde_json::json!(old_jid);
        s.write(|tx| tx.put_json(Table::Checkpoints, key(old_jid).as_bytes(), 1, &old))
            .unwrap();
        drop(s);
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9u8; 32]))),
            create: false,
        })
        .unwrap();
        assert_eq!(get(&s, &jid).unwrap(), Some(current));
        let before = get(&s, &jid).unwrap().unwrap();
        assert_eq!(before.size, Some(37));
        assert_eq!(before.ephemeral_expiration, Some(604800));
        let desc = before.description.as_ref().unwrap();
        assert_eq!(desc.body.as_deref(), Some(" שבת "));
        assert_eq!(desc.id.as_deref(), Some("v1"));
        assert_eq!(desc.timestamp, 123);
        let head = s.journal_head().unwrap();
        let malformed = Node::new("iq").children(vec![
            Node::new("group")
                .attr("id", jid.clone())
                .attr("subject", "wrong")
                .children(vec![Node::new("description").children(vec![
                    Node::new("body").text("secret"),
                    Node::new("delete"),
                ])]),
        ]);
        assert!(record_info_reply(&s, &malformed).is_err());
        assert_eq!(get(&s, &jid).unwrap(), Some(before));
        assert_eq!(head, s.journal_head().unwrap());
        let index = communities(&s).unwrap();
        let flags = index.unresolved[0].child.settings.unwrap();
        assert!(flags.announcement && flags.locked);
        assert_eq!(
            flags.growth_lock,
            Some(GrowthLock::Invite {
                expiration: 4294967297
            })
        );
        let invalid = Node::new("iq").children(vec![
            Node::new("group")
                .attr("id", jid.clone())
                .children(vec![Node::new("growth_locked").attr("type", "invite")]),
        ]);
        assert!(record_info_reply(&s, &invalid).is_err());
        assert_eq!(get(&s, &jid).unwrap().unwrap().settings, Some(flags));
        let truncated = Node::new("iq").children(vec![
            Node::new("group")
                .attr("id", jid.clone())
                .attr("truncated", "true"),
        ]);
        assert!(record_info_reply(&s, &truncated).is_err());
        assert_eq!(get(&s, &jid).unwrap().unwrap().settings, Some(flags));
        let replacement = Node::new("iq").children(vec![
            Node::new("group")
                .attr("id", jid.clone())
                .attr("subject", "Example")
                .children(vec![
                    Node::new("general_chat"),
                    Node::new("linked_parent").attr("jid", "120363000000000002@g.us"),
                ]),
        ]);
        let head = s.journal_head().unwrap();
        assert!(record_info_reply(&s, &replacement).unwrap());
        assert_eq!(s.journal_head().unwrap(), head);
        assert_eq!(
            get(&s, &jid).unwrap().unwrap().settings,
            Some(GroupSettings {
                growth_lock: Some(GrowthLock::Unlocked),
                ..Default::default()
            })
        );
        assert_eq!(
            get(&s, &jid).unwrap().unwrap().description,
            Some(GroupDescription::default())
        );
        let refreshed = get(&s, &jid).unwrap().unwrap();
        assert_eq!(refreshed.size, Some(0));
        assert_eq!(refreshed.ephemeral_expiration, Some(0));
        let historical = get(&s, &Jid::parse(old_jid).unwrap()).unwrap().unwrap();
        assert_eq!(historical.group_type, None);
        assert_eq!(historical.linked_parent, None);
        assert_eq!(historical.settings, None);
        assert_eq!(historical.description, None);
        assert_eq!(historical.size, None);
        assert_eq!(historical.ephemeral_expiration, None);
    }

    #[test]
    fn mixed_refresh_outcome_and_full_snapshot_commit_once_across_restart() {
        let (dir, s) = store();
        let groups: Vec<Jid> = (0..4)
            .map(|n| Jid::parse(&format!("12345-678900000{n}@g.us")).unwrap())
            .collect();
        for group in &groups {
            record_info_reply(
                &s,
                &Node::new("iq").children(vec![
                    Node::new("group")
                        .attr("id", group.clone())
                        .attr("subject", "Before"),
                ]),
            )
            .unwrap();
        }
        let id = queue_refresh(&s, &groups).unwrap();
        super::super::actions::reserve_pending(&s).unwrap();
        // APK 37.71 AX9 size=0..19999 plus exact truncated=true;
        // AXA/AXB classify exact group@error 403/404. Synthetic group IDs.
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result")
            .children(vec![Node::new("groups").children(vec![
                    Node::new("group")
                        .attr("id", groups[0].clone())
                        .attr("subject", "After"),
                    Node::new("group")
                        .attr("id", groups[1].clone())
                        .attr("truncated", "true")
                        .attr("size", "19999"),
                    Node::new("group")
                        .attr("id", groups[2].clone())
                        .attr("error", "403"),
                    Node::new("group")
                        .attr("id", groups[3].clone())
                        .attr("error", "404"),
                ])]);
        assert!(super::super::actions::record_reply(&s, &reply).unwrap());
        let (outcome, saved) = s
            .read(|tx| super::super::actions::view_in(tx, &id))
            .unwrap()
            .unwrap();
        let request = super::super::actions::request(&s, &id).unwrap();
        let abort: Result<()> = s.write(|tx| {
            assert!(ingest_reply_in(
                tx,
                "group-refresh",
                &outcome,
                request.as_ref(),
                saved.as_ref()
            )?);
            assert!(
                tx.get_json::<RefreshOutcome>(
                    Table::Checkpoints,
                    format!("group-refresh-result:{id}").as_bytes(),
                    1
                )?
                .is_some()
            );
            Err(invalid("abort mixed projection"))
        });
        assert!(abort.is_err());
        assert!(refresh_outcome(&s, &id).unwrap().is_none());
        assert!(
            list(&s)
                .unwrap()
                .iter()
                .all(|g| g.subject.as_deref() == Some("Before"))
        );
        assert!(apply_pending(&s, &id).unwrap());
        drop(s);
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
            create: false,
        })
        .unwrap();
        assert_eq!(
            refresh_outcome(&s, &id).unwrap().unwrap(),
            RefreshOutcome {
                complete: 1,
                truncated: vec![TruncatedGroup {
                    jid: groups[1].to_string(),
                    size: 19999
                }],
                forbidden: 1,
                not_found: 1,
                pending: vec![TruncatedGroup {
                    jid: groups[1].to_string(),
                    size: 19999
                }],
                ..Default::default()
            }
        );
        assert_eq!(
            get(&s, &groups[0]).unwrap().unwrap().subject.as_deref(),
            Some("After")
        );
        for group in &groups[1..] {
            assert_eq!(
                get(&s, group).unwrap().unwrap().subject.as_deref(),
                Some("Before")
            );
        }
        assert_eq!(recover_pending(&s).unwrap(), 0);
        assert_eq!(ingest(&s).unwrap(), 0);
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
        assert_eq!(super::super::actions::reply(&s, &id).unwrap(), Some(reply));
        let events = s
            .read(|tx| {
                tx.read_events(
                    &crate::store::ConsumerId::new("mixed-test")?,
                    crate::model::ids::EventCursor::START,
                    64,
                )
            })
            .unwrap();
        assert_eq!(events.events.len(), 5);
    }

    #[test]
    fn follow_up_is_atomic_ordered_bounded_and_once_only_after_reopen() {
        let (dir, mut s) = store();
        let groups: Vec<Jid> = (0..3)
            .map(|n| Jid::parse(&format!("12345-678900000{n}@g.us")).unwrap())
            .collect();
        let mut id = queue_refresh_follow_up(&s, &groups).unwrap();
        for round in 0..=2 {
            let queued = super::super::actions::reserve_pending(&s).unwrap();
            assert_eq!(queued.len(), 1);
            assert_eq!(text(&queued[0], "id").as_deref(), Some(id.as_str()));
            let query = queued[0].child("query").unwrap();
            assert_eq!(
                text(query, "context").as_deref(),
                Some("per_group_dirty_recovery_truncatable")
            );
            // Source-derived bounded size, deliberately reverse server ordering.
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", "result")
                .children(vec![
                    Node::new("groups").children(
                        query
                            .child_nodes()
                            .iter()
                            .rev()
                            .map(|g| {
                                Node::new("group")
                                    .attr("id", text(g, "jid").unwrap())
                                    .attr("truncated", "true")
                                    .attr("size", "7000")
                            })
                            .collect(),
                    ),
                ]);
            super::super::actions::record_reply(&s, &reply).unwrap();
            if round == 0 {
                let (action, saved) = s
                    .read(|tx| super::super::actions::view_in(tx, &id))
                    .unwrap()
                    .unwrap();
                let abort: Result<()> = s.write(|tx| {
                    ingest_reply_in(
                        tx,
                        "group-refresh",
                        &action,
                        Some(&queued[0]),
                        saved.as_ref(),
                    )?;
                    Err(invalid("abort continuation"))
                });
                assert!(abort.is_err());
                assert!(refresh_outcome(&s, &id).unwrap().is_none());
                assert!(
                    super::super::actions::reserve_pending(&s)
                        .unwrap()
                        .is_empty()
                );
            }
            assert!(apply_pending(&s, &id).unwrap());
            let report = refresh_outcome(&s, &id).unwrap().unwrap();
            assert_eq!(report.round, round);
            assert!(report.automatic_follow_up);
            assert_eq!(
                report
                    .pending
                    .iter()
                    .map(|g| g.jid.clone())
                    .collect::<Vec<_>>(),
                groups.iter().map(ToString::to_string).collect::<Vec<_>>()
            );
            assert_eq!(report.exhausted, round == 2);
            assert_eq!(report.next_action.is_some(), round < 2);
            drop(s);
            s = ProtocolStore::open(OpenOptions {
                path: dir.path().join("p.redb"),
                account_id: AccountId::new("a").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
                create: false,
            })
            .unwrap();
            assert_eq!(refresh_outcome(&s, &id).unwrap(), Some(report.clone()));
            assert_eq!(recover_pending(&s).unwrap(), 0);
            assert_eq!(ingest(&s).unwrap(), 0);
            if let Some(next) = report.next_action {
                let request = super::super::actions::request(&s, &next).unwrap().unwrap();
                // 7000 + 7000 exceeds local floor: only first group queried.
                assert_eq!(request.child("query").unwrap().child_nodes().len(), 1);
                id = next;
            }
        }
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn follow_up_excludes_completed_errors_and_never_replays_uncertain_queries() {
        let (_dir, s) = store();
        let groups: Vec<Jid> = (0..4)
            .map(|n| Jid::parse(&format!("12345-678900000{n}@g.us")).unwrap())
            .collect();
        let id = queue_refresh_follow_up(&s, &groups).unwrap();
        super::super::actions::reserve_pending(&s).unwrap();
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
        assert_eq!(recover_pending(&s).unwrap(), 0);
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result")
            .children(vec![Node::new("groups").children(vec![
                    Node::new("group")
                        .attr("id", groups[0].clone())
                        .attr("subject", "Complete"),
                    Node::new("group")
                        .attr("id", groups[1].clone())
                        .attr("error", "403"),
                    Node::new("group")
                        .attr("id", groups[2].clone())
                        .attr("error", "404"),
                    Node::new("group")
                        .attr("id", groups[3].clone())
                        .attr("truncated", "true")
                        .attr("size", "0"),
                ])]);
        super::super::actions::record_reply(&s, &reply).unwrap();
        assert!(apply_pending(&s, &id).unwrap());
        let report = refresh_outcome(&s, &id).unwrap().unwrap();
        assert_eq!(
            (report.complete, report.forbidden, report.not_found),
            (1, 1, 1)
        );
        assert_eq!(report.pending.len(), 1);
        let next = report.next_action.unwrap();
        let queued = super::super::actions::reserve_pending(&s).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(
            text(&queued[0].child("query").unwrap().child_nodes()[0], "jid"),
            Some(groups[3].to_string())
        );
        let refusal = Node::new("iq")
            .attr("id", next.as_str())
            .attr("type", "error")
            .children(vec![Node::new("error").attr("code", "403")]);
        super::super::actions::record_reply(&s, &refusal).unwrap();
        apply_pending(&s, &next).unwrap();
        assert!(refresh_outcome(&s, &next).unwrap().is_none());
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn follow_up_stops_on_complete_unknown_and_root_refusal() {
        for case in ["complete", "unknown", "refused"] {
            let (_dir, s) = store();
            let group = Jid::parse("12345-6789000000@g.us").unwrap();
            let id = queue_refresh_follow_up(&s, std::slice::from_ref(&group)).unwrap();
            super::super::actions::reserve_pending(&s).unwrap();
            let mut node = Node::new("group").attr("id", group);
            if case == "unknown" {
                node = node.attr("error", "500");
            }
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", if case == "refused" { "error" } else { "result" })
                .children(if case == "refused" {
                    vec![Node::new("error").attr("code", "403")]
                } else {
                    vec![Node::new("groups").children(vec![node])]
                });
            super::super::actions::record_reply(&s, &reply).unwrap();
            assert_eq!(apply_pending(&s, &id).unwrap(), case != "unknown");
            let report = refresh_outcome(&s, &id).unwrap();
            assert_eq!(report.is_some(), case == "complete");
            if let Some(report) = report {
                assert_eq!(report.complete, 1);
                assert!(report.pending.is_empty());
                assert!(report.next_action.is_none());
                assert!(!report.exhausted);
            }
            assert!(
                super::super::actions::reserve_pending(&s)
                    .unwrap()
                    .is_empty()
            );
        }
    }

    fn dirty_fixture() -> Node {
        Node::new("notification")
            .attr("from", "s.whatsapp.net")
            .attr("id", "DIRTY1")
            .attr("type", "w:gp2")
            .attr("participant", "15555550100@s.whatsapp.net")
            .attr("recipient", "15555550101@s.whatsapp.net")
            .attr("category", "ignored")
            .attr("edit", "7")
            .children(vec![Node::new("groups_dirty").children(vec![
                Node::new("group"), // APK logs/skips missing jid.
                Node::new("group").attr("jid", "12345-6789000000@g.us"),
            ])])
    }

    #[test]
    fn dirty_notifications_queue_before_ack_and_deduplicate_across_restart() {
        let (dir, s) = store();
        let base = dirty_fixture();
        let mut children = base.child_nodes().to_vec();
        let mut entries = children[0].child_nodes().to_vec();
        entries.insert(0, Node::new("metadata").attr("jid", "not-a-group"));
        children[0] = children[0].clone().children(entries);
        children.push(Node::new("missing_participant_identification"));
        let node = base.children(children);
        let ack = handle_dirty_notification(&s, &node).unwrap().unwrap();
        assert!(
            notification_ack(&node).unwrap().is_none(),
            "dedicated dirty path owns the only ACK"
        );
        for name in ["recipient", "category", "edit"] {
            assert!(ack.get_attr(name).is_none());
        }
        assert_eq!(text(&ack, "participant"), text(&node, "participant"));
        assert_eq!(text(&ack, "to"), Some("s.whatsapp.net".into()));
        let actions = super::super::actions::outcomes(&s).unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].label, "refresh dirty groups");
        let request = super::super::actions::reserve_pending(&s).unwrap();
        assert_eq!(request.len(), 1);
        assert_eq!(
            text(request[0].child("query").unwrap(), "context").as_deref(),
            Some("per_group_dirty_recovery_truncatable")
        );
        drop(s);
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
            create: false,
        })
        .unwrap();
        assert_eq!(handle_dirty_notification(&s, &node).unwrap(), Some(ack));
        assert_eq!(super::super::actions::outcomes(&s).unwrap().len(), 1);
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
        let changed = Node::new("notification")
            .attr("from", "s.whatsapp.net")
            .attr("id", "DIRTY1")
            .attr("type", "w:gp2")
            .children(vec![Node::new("groups_dirty").children(vec![
                Node::new("group").attr("jid", "12345-6789100000@g.us"),
            ])]);
        assert!(handle_dirty_notification(&s, &changed).unwrap().is_none());
        assert_eq!(super::super::actions::outcomes(&s).unwrap().len(), 1);
    }

    #[test]
    fn new_batch_refresh_refuses_unconstructible_native_groups_without_mutation() {
        for text in [
            "0@g.us",
            "01@g.us",
            "123456789012345678901@g.us",
            "12345-67890@g.us",
            "10123-1234567890@g.us",
            "1234-1234567890@g.us",
            "12345-0234567890@g.us",
        ] {
            for follow_up in [false, true] {
                let (dir, s) = store();
                let group = Jid::parse(text).unwrap();
                let before = s
                    .read(|tx| {
                        Ok((
                            tx.scan(Table::Checkpoints, 1, 100)?,
                            tx.scan(Table::Outbox, 1, 100)?,
                        ))
                    })
                    .unwrap();
                let head = s.journal_head().unwrap();
                let result = if follow_up {
                    queue_refresh_follow_up(&s, &[group])
                } else {
                    queue_refresh(&s, &[group])
                };
                assert!(
                    result.is_err(),
                    "new query accepted a group rejected by pinned construction"
                );
                assert_eq!(
                    s.read(|tx| Ok((
                        tx.scan(Table::Checkpoints, 1, 100)?,
                        tx.scan(Table::Outbox, 1, 100)?
                    )))
                    .unwrap(),
                    before
                );
                assert_eq!(s.journal_head().unwrap(), head);
                let notification = dirty_fixture().children(vec![
                    Node::new("groups_dirty").children(vec![Node::new("group").attr("jid", text)]),
                ]);
                super::super::inbox::preserve(&s, &notification).unwrap();
                let captured = s.read(|tx| tx.scan(Table::Checkpoints, 1, 100)).unwrap();
                assert!(
                    handle_dirty_notification(&s, &notification)
                        .unwrap()
                        .is_none()
                );
                assert!(notification_ack(&notification).unwrap().is_none());
                assert_eq!(
                    s.read(|tx| tx.scan(Table::Checkpoints, 1, 100)).unwrap(),
                    captured
                );
                assert!(super::super::actions::outcomes(&s).unwrap().is_empty());
                assert_eq!(s.journal_head().unwrap(), head);
                drop(s);
                let s = ProtocolStore::open(OpenOptions {
                    path: dir.path().join("p.redb"),
                    account_id: AccountId::new("a").unwrap(),
                    key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9u8; 32]))),
                    create: false,
                })
                .unwrap();
                assert_eq!(
                    s.read(|tx| tx.scan(Table::Checkpoints, 1, 100)).unwrap(),
                    captured
                );
                assert!(
                    super::super::actions::reserve_pending(&s)
                        .unwrap()
                        .is_empty()
                );
                assert_eq!(s.journal_head().unwrap(), head);
            }
        }
        for text in [
            "1@g.us",
            "99999999999999999999@g.us",
            "12345-1234567890@g.us",
            "10080-1234567890@g.us",
        ] {
            for follow_up in [false, true] {
                let (_dir, s) = store();
                queue_refresh_mode(&s, &[Jid::parse(text).unwrap()], follow_up).unwrap();
                let requests = super::super::actions::reserve_pending(&s).unwrap();
                assert_eq!(requests.len(), 1);
                assert_eq!(
                    requests[0].child("query").unwrap().child_nodes()[0]
                        .get_attr("jid")
                        .and_then(|v| v.as_jid())
                        .map(ToString::to_string),
                    Some(text.to_owned())
                );
            }
        }
    }

    #[test]
    fn malformed_dirty_ack_routes_preserve_capture_and_all_work_after_reopen() {
        use crate::binary::AttributeValue;
        for field in ["from", "participant"] {
            for user in [
                "letters-private",
                "0",
                "01234",
                "1234567890123456",
                "１２３",
            ] {
                for typed in [false, true] {
                    let (dir, s) = store();
                    s.write(|tx| {
                        tx.put_json(Table::PeerIdentities, b"sentinel", 1, &true)?;
                        tx.put_json(Table::SignalSessions, b"sentinel", 1, &true)
                    })
                    .unwrap();
                    let text = format!("{user}@lid");
                    let value = if typed {
                        AttributeValue::from(Jid::parse(&text).unwrap())
                    } else {
                        AttributeValue::from(text.as_str())
                    };
                    let node = dirty_fixture().attr(field, value);
                    super::super::inbox::preserve(&s, &node).unwrap();
                    let snapshot = |store: &ProtocolStore| {
                        store
                            .read(|tx| {
                                Ok([
                                    tx.scan(Table::Account, 1, 100)?,
                                    tx.scan(Table::Checkpoints, 1, 100)?,
                                    tx.scan(Table::PeerIdentities, 1, 100)?,
                                    tx.scan(Table::SignalSessions, 1, 100)?,
                                    tx.scan(Table::Outbox, 1, 100)?,
                                ])
                            })
                            .unwrap()
                    };
                    let before = snapshot(&s);
                    let head = s.journal_head().unwrap();
                    assert!(handle_dirty_notification(&s, &node).unwrap().is_none());
                    assert!(
                        notification_ack(&node).unwrap().is_none(),
                        "dirty refusal cannot fall back to a generic ACK"
                    );
                    assert!(super::super::actions::outcomes(&s).unwrap().is_empty());
                    assert_eq!(snapshot(&s), before);
                    assert_eq!(s.journal_head().unwrap(), head);
                    drop(s);
                    let s = ProtocolStore::open(OpenOptions {
                        path: dir.path().join("p.redb"),
                        account_id: AccountId::new("a").unwrap(),
                        key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes(
                            [9u8; 32],
                        ))),
                        create: false,
                    })
                    .unwrap();
                    assert!(handle_dirty_notification(&s, &node).unwrap().is_none());
                    assert!(notification_ack(&node).unwrap().is_none());
                    assert_eq!(snapshot(&s), before);
                    assert_eq!(s.journal_head().unwrap(), head);
                }
            }
        }
    }

    #[test]
    fn unsupported_dirty_notifications_do_not_ack_or_queue() {
        for case in [
            "empty",
            "bad-jid",
            "duplicate",
            "other-child",
            "missing-id",
            "bad-participant",
            "empty-user-source",
            "empty-user-participant",
        ] {
            let (_dir, s) = store();
            let mut node = Node::new("notification")
                .attr("from", "s.whatsapp.net")
                .attr("type", "w:gp2");
            if case != "missing-id" {
                node = node.attr("id", "fixture");
            }
            if case == "bad-participant" {
                node = node.attr("participant", "user:broken@s.whatsapp.net");
            }
            if case == "empty-user-source" {
                node = node.attr("from", "@s.whatsapp.net");
            }
            if case == "empty-user-participant" {
                node = node.attr("participant", "@lid");
            }
            let group = Node::new("group").attr(
                "jid",
                if case == "bad-jid" {
                    "12345@s.whatsapp.net"
                } else {
                    "12345-67890@g.us"
                },
            );
            let children = match case {
                "empty" => vec![],
                "duplicate" => vec![group.clone(), group],
                "other-child" => vec![Node::new("unknown")],
                _ => vec![group],
            };
            node = node.children(vec![Node::new("groups_dirty").children(children)]);
            assert!(
                handle_dirty_notification(&s, &node).unwrap().is_none(),
                "{case}"
            );
            assert!(super::super::actions::outcomes(&s).unwrap().is_empty());
        }
    }

    #[test]
    fn historical_report_inspection_recovers_pending_count_without_queueing() {
        let (_dir, s) = store();
        s.write(|tx| tx.put_json(Table::Checkpoints, b"group-refresh-result:old", 1,
            &serde_json::json!({"complete":0,"truncated":[{"jid":"12345-67890@g.us","size":100}],"forbidden":0,"not_found":0}))).unwrap();
        let report = refresh_outcome(&s, "old").unwrap().unwrap();
        assert_eq!(report.pending, report.truncated);
        assert!(!report.automatic_follow_up);
        assert!(report.next_action.is_none());
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn truncated_refresh_size_requires_apk_bounds_and_explicit_value() {
        for size in [
            None,
            Some("-1"),
            Some("20000"),
            Some("invalid"),
            Some("0"),
            Some("19999"),
        ] {
            let (_dir, s) = store();
            let group = Jid::parse("12345-6789000000@g.us").unwrap();
            let id = queue_refresh(&s, std::slice::from_ref(&group)).unwrap();
            super::super::actions::reserve_pending(&s).unwrap();
            let mut node = Node::new("group")
                .attr("id", group)
                .attr("truncated", "true");
            if let Some(size) = size {
                node = node.attr("size", size);
            }
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", "result")
                .children(vec![Node::new("groups").children(vec![node])]);
            super::super::actions::record_reply(&s, &reply).unwrap();
            assert_eq!(
                apply_pending(&s, &id).unwrap(),
                matches!(size, Some("0" | "19999"))
            );
            assert_eq!(
                refresh_outcome(&s, &id).unwrap().is_some(),
                matches!(size, Some("0" | "19999"))
            );
            assert!(list(&s).unwrap().is_empty());
        }
    }

    #[test]
    fn batch_refresh_applies_only_complete_correlated_snapshots_atomically() {
        for case in [
            "complete",
            "bad_description",
            "bad_growth_lock",
            "truncated",
            "missing",
            "duplicate",
            "unexpected",
            "error",
        ] {
            let (_dir, s) = store();
            let first = Jid::parse("12345-6789000000@g.us").unwrap();
            let second = Jid::parse("12345-6789100000@g.us").unwrap();
            for group in [&first, &second] {
                record_info_reply(
                    &s,
                    &Node::new("iq").children(vec![
                        Node::new("group")
                            .attr("id", group.clone())
                            .attr("subject", "Before"),
                    ]),
                )
                .unwrap();
            }
            let before = serde_json::to_value(list(&s).unwrap()).unwrap();
            let id = queue_refresh(&s, &[first.clone(), second.clone()]).unwrap();
            assert!(queue_refresh(&s, &[]).is_err());
            assert!(queue_refresh(&s, &[first.clone(), first.clone()]).is_err());
            assert!(queue_refresh(&s, &[Jid::parse("g.us").unwrap()]).is_err());
            assert!(
                queue_refresh(&s, &[Jid::parse("15555550100@s.whatsapp.net").unwrap()]).is_err()
            );
            let request = super::super::actions::reserve_pending(&s)
                .unwrap()
                .pop()
                .unwrap();
            // Literal APK 37.71 EJy selector 4 / 9QE selector 11 shape.
            assert_eq!(attr_string(&request, "to").as_deref(), Some("g.us"));
            assert_eq!(attr_string(&request, "xmlns").as_deref(), Some("w:g2"));
            let query = request.child("query").unwrap();
            assert_eq!(
                attr_string(query, "context").as_deref(),
                Some("per_group_dirty_recovery")
            );
            assert_eq!(query.child_nodes().len(), 2);
            assert_eq!(
                attr_string(&query.child_nodes()[0], "jid"),
                Some(first.to_string())
            );
            let full = |jid: &Jid| {
                Node::new("group")
                    .attr("id", jid.clone())
                    .attr("subject", "After")
            };
            let mut children = vec![full(&first), full(&second)];
            match case {
                "bad_growth_lock" => {
                    children[1] = full(&second).children(vec![
                        Node::new("growth_locked")
                            .attr("type", "invite")
                            .attr("expiration", "bad"),
                    ])
                }
                "bad_description" => {
                    children[1] =
                        full(&second).children(vec![Node::new("description").attr("t", "invalid")])
                }
                "truncated" => children[1] = full(&second).attr("truncated", "true"),
                "missing" => {
                    children.pop();
                }
                "duplicate" => children[1] = full(&first),
                "unexpected" => children[1] = full(&Jid::parse("12345-6789200000@g.us").unwrap()),
                "error" => children[1] = full(&second).attr("error", "500"),
                _ => {}
            }
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", "result")
                .children(vec![Node::new("groups").children(children)]);
            assert!(super::super::actions::record_reply(&s, &reply).unwrap());
            assert_eq!(
                apply_pending(&s, &id).unwrap(),
                case == "complete",
                "{case}"
            );
            if case == "complete" {
                assert!(
                    list(&s)
                        .unwrap()
                        .iter()
                        .all(|g| g.subject.as_deref() == Some("After"))
                );
                assert!(!apply_pending(&s, &id).unwrap());
                assert_eq!(ingest(&s).unwrap(), 0);
            } else {
                assert_eq!(
                    serde_json::to_value(list(&s).unwrap()).unwrap(),
                    before,
                    "{case}"
                );
                assert!(ingest(&s).is_err());
                assert_eq!(
                    s.read(|tx| tx.get_json::<bool>(
                        Table::Checkpoints,
                        format!("{PENDING_PREFIX}{id}").as_bytes(),
                        1
                    ))
                    .unwrap(),
                    Some(true)
                );
            }
            assert_eq!(super::super::actions::reply(&s, &id).unwrap(), Some(reply));
            assert!(
                super::super::actions::reserve_pending(&s)
                    .unwrap()
                    .is_empty()
            );
            let events = s
                .read(|tx| {
                    tx.read_events(
                        &crate::store::ConsumerId::new("batch-refresh-test")?,
                        crate::model::ids::EventCursor::START,
                        64,
                    )
                })
                .unwrap();
            assert_eq!(
                events.events.len(),
                if case == "complete" { 4 } else { 2 },
                "{case}"
            );
        }
    }

    #[test]
    fn startup_recovery_uses_sequence_across_pending_ids_and_preserves_unknown_order() {
        for legacy in [false, true] {
            let (dir, s) = store();
            let group = Jid::parse("12345-67890@g.us").unwrap();
            let mut ids = [
                queue_info(&s, &group).unwrap(),
                queue_info(&s, &group).unwrap(),
            ];
            ids.sort();
            ids.reverse();
            super::super::actions::reserve_pending(&s).unwrap();
            for (id, subject) in ids.iter().zip(["Earlier", "Latest"]) {
                super::super::actions::record_reply(
                    &s,
                    &Node::new("iq")
                        .attr("id", id.as_str())
                        .attr("type", "result")
                        .children(vec![
                            Node::new("group")
                                .attr("id", group.clone())
                                .attr("subject", subject),
                        ]),
                )
                .unwrap();
                if legacy {
                    s.write(|tx| {
                        let key = format!("action-outbox:{id}");
                        let mut row: serde_json::Value =
                            tx.get_json(Table::Checkpoints, key.as_bytes(), 1)?.unwrap();
                        row.as_object_mut().unwrap().remove("settlement_sequence");
                        tx.put_json(Table::Checkpoints, key.as_bytes(), 1, &row)
                    })
                    .unwrap();
                }
            }
            drop(s);
            let s = ProtocolStore::open(OpenOptions {
                path: dir.path().join("p.redb"),
                account_id: AccountId::new("a").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
                create: false,
            })
            .unwrap();
            let before = s.read(|tx| tx.scan(Table::Checkpoints, 1, 100)).unwrap();
            assert_eq!(recover_pending(&s).unwrap(), if legacy { 0 } else { 2 });
            if legacy {
                assert!(!apply_pending(&s, &ids[0]).unwrap());
                assert!(get(&s, &group).unwrap().is_none());
                assert_eq!(
                    s.read(|tx| tx.scan(Table::Checkpoints, 1, 100)).unwrap(),
                    before
                );
            } else {
                assert_eq!(
                    get(&s, &group).unwrap().unwrap().subject.as_deref(),
                    Some("Latest")
                );
                assert_eq!(recover_pending(&s).unwrap(), 0);
            }
            assert!(
                super::super::actions::reserve_pending(&s)
                    .unwrap()
                    .is_empty()
            );
        }
    }

    #[test]
    fn ambiguous_group_info_cannot_replace_membership_on_recovery() {
        for case in [
            "duplicate",
            "foreign_second",
            "missing",
            "missing_id",
            "invalid_id_type",
            "single",
        ] {
            let (dir, s) = store();
            let group = Jid::parse("12345-67890@g.us").unwrap();
            let old = Node::new("group")
                .attr("id", group.clone())
                .attr("subject", "Before");
            assert!(record_info_reply(&s, &Node::new("iq").children(vec![old])).unwrap());
            let original = get(&s, &group).unwrap().unwrap();
            let id = queue_info(&s, &group).unwrap();
            super::super::actions::reserve_pending(&s).unwrap();
            let updated = Node::new("group")
                .attr("id", group.clone())
                .attr("subject", "After");
            let nodes = match case {
                "duplicate" => vec![updated.clone(), updated],
                "foreign_second" => {
                    vec![updated, Node::new("group").attr("id", "99999-12345@g.us")]
                }
                "missing" => vec![],
                "missing_id" => vec![Node::new("group").attr("subject", "After")],
                "invalid_id_type" => vec![Node::new("group").attr(
                    "id",
                    crate::binary::AttributeValue::Bytes(bytes::Bytes::from_static(b"\xff")),
                )],
                _ => vec![updated],
            };
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", "result")
                .children(nodes);
            assert!(super::super::actions::record_reply(&s, &reply).unwrap());
            drop(s);
            let s = ProtocolStore::open(OpenOptions {
                path: dir.path().join("p.redb"),
                account_id: AccountId::new("a").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
                create: false,
            })
            .unwrap();
            let before = s.read(|tx| tx.scan(Table::Checkpoints, 1, 1000)).unwrap();
            let head = s.journal_head().unwrap();
            assert_eq!(recover_pending(&s).unwrap(), usize::from(case == "single"));
            if case == "single" {
                assert_eq!(
                    get(&s, &group).unwrap().unwrap().subject.as_deref(),
                    Some("After")
                );
            } else {
                assert_eq!(get(&s, &group).unwrap().unwrap(), original);
                assert_eq!(
                    s.read(|tx| tx.scan(Table::Checkpoints, 1, 1000)).unwrap(),
                    before
                );
                assert_eq!(s.journal_head().unwrap(), head);
                assert!(super::super::actions::reply(&s, &id).unwrap().is_some());
            }
            if matches!(case, "duplicate" | "foreign_second") {
                assert!(
                    record_info_reply(&s, &reply).is_err(),
                    "ambiguous direct projection accepted"
                );
                assert_eq!(get(&s, &group).unwrap().unwrap(), original);
            }
            assert_eq!(recover_pending(&s).unwrap(), 0);
            assert!(
                super::super::actions::reserve_pending(&s)
                    .unwrap()
                    .is_empty()
            );
        }
    }

    #[test]
    fn session_pending_projection_survives_restart_and_skips_truncated_reply() {
        let (dir, s) = store();
        let first = Jid::parse("12345-67890@g.us").unwrap();
        let second = Jid::parse("12345-67891@g.us").unwrap();
        let incomplete = queue_info(&s, &first).unwrap();
        let complete = queue_info(&s, &second).unwrap();
        super::super::actions::reserve_pending(&s).unwrap();
        for (id, group) in [
            (
                &incomplete,
                Node::new("group")
                    .attr("id", first.clone())
                    .attr("truncated", "true"),
            ),
            (
                &complete,
                Node::new("group")
                    .attr("id", second.clone())
                    .attr("subject", "Saved before interruption"),
            ),
        ] {
            assert!(
                super::super::actions::record_reply(
                    &s,
                    &Node::new("iq")
                        .attr("id", id.as_str())
                        .attr("type", "result")
                        .children(vec![group])
                )
                .unwrap()
            );
        }
        assert!(
            list(&s).unwrap().is_empty(),
            "only settlement has committed"
        );
        drop(s);
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9; 32]))),
            create: false,
        })
        .unwrap();
        assert_eq!(recover_pending(&s).unwrap(), 1);
        assert!(get(&s, &first).unwrap().is_none());
        assert_eq!(
            get(&s, &second).unwrap().unwrap().subject.as_deref(),
            Some("Saved before interruption")
        );
        assert_eq!(recover_pending(&s).unwrap(), 0);
        assert!(!apply_pending(&s, &complete).unwrap());
        assert_eq!(
            s.read(|tx| tx.get_json::<bool>(
                Table::Checkpoints,
                format!("{PENDING_PREFIX}{incomplete}").as_bytes(),
                1
            ))
            .unwrap(),
            Some(true)
        );
        assert!(
            super::super::actions::reply(&s, &incomplete)
                .unwrap()
                .is_some()
        );
        assert!(
            super::super::actions::reserve_pending(&s)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn ingestion_snapshot_invite_leave_and_marker_rollback_together() {
        for kind in ["group-info", "group-invite", "group-leave"] {
            let (dir, s) = store();
            let group = Jid::parse("120363000000000001@g.us").unwrap();
            let initial = Node::new("group")
                .attr("id", group.clone())
                .attr("subject", "Before")
                .children(vec![
                    Node::new("participant").attr("jid", "15550000001@s.whatsapp.net"),
                ]);
            record_info_reply(&s, &Node::new("iq").children(vec![initial.clone()])).unwrap();
            let before = serde_json::to_value(get(&s, &group).unwrap()).unwrap();
            let id = match kind {
                "group-info" => queue_info(&s, &group),
                "group-invite" => queue_invite(&s, &group, false),
                _ => queue_leave(&s, &group),
            }
            .unwrap();
            super::super::actions::reserve_pending(&s).unwrap();
            let children = match kind {
                "group-info" => vec![initial.attr("subject", "After")],
                "group-invite" => vec![Node::new("invite").attr("code", "synthetic-code")],
                _ => vec![],
            };
            let reply = Node::new("iq")
                .attr("id", id.as_str())
                .attr("type", "result")
                .children(children);
            assert!(super::super::actions::record_reply(&s, &reply).unwrap());
            let outcome = super::super::actions::outcomes(&s)
                .unwrap()
                .into_iter()
                .find(|outcome| outcome.id == id)
                .unwrap();
            let request = super::super::actions::request(&s, &id).unwrap();
            let marker = format!("{INGESTED_PREFIX}{id}");
            let failed: Result<()> = s.write(|tx| {
                assert!(ingest_reply_in(
                    tx,
                    kind,
                    &outcome,
                    request.as_ref(),
                    Some(&reply)
                )?);
                assert_eq!(
                    tx.get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1)?,
                    Some(true)
                );
                assert_eq!(
                    tx.get_json::<bool>(
                        Table::Checkpoints,
                        format!("{PENDING_PREFIX}{id}").as_bytes(),
                        1
                    )?,
                    None
                );
                Err(invalid("test rollback after snapshot and marker writes"))
            });
            assert!(failed.is_err());
            drop(s);
            let reopen = || {
                ProtocolStore::open(OpenOptions {
                    path: dir.path().join("p.redb"),
                    account_id: AccountId::new("a").unwrap(),
                    key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9u8; 32]))),
                    create: false,
                })
                .unwrap()
            };
            let s = reopen();
            assert_eq!(
                serde_json::to_value(get(&s, &group).unwrap()).unwrap(),
                before
            );
            assert_eq!(
                s.read(|tx| tx.get_json::<bool>(Table::Checkpoints, marker.as_bytes(), 1))
                    .unwrap(),
                None
            );
            let event_count = |s: &ProtocolStore| {
                s.read(|tx| {
                    tx.read_events(
                        &crate::store::ConsumerId::new("atomic-group-test")?,
                        crate::model::ids::EventCursor::START,
                        64,
                    )
                })
                .unwrap()
                .events
                .len()
            };
            assert_eq!(
                s.read(|tx| tx.get_json::<bool>(
                    Table::Checkpoints,
                    format!("{PENDING_PREFIX}{id}").as_bytes(),
                    1
                ))
                .unwrap(),
                Some(true),
                "pending recovery survives aborted projection"
            );
            assert_eq!(event_count(&s), 1, "aborted subject event must roll back");
            assert_eq!(ingest(&s).unwrap(), 1);
            assert_eq!(
                recover_pending(&s).unwrap(),
                0,
                "CLI ingestion clears session recovery marker"
            );
            let after = get(&s, &group).unwrap();
            match kind {
                "group-info" => assert_eq!(after.unwrap().subject.as_deref(), Some("After")),
                "group-invite" => assert_eq!(
                    after.unwrap().invite_code.as_deref(),
                    Some("synthetic-code")
                ),
                _ => assert!(after.is_none()),
            }
            assert_eq!(event_count(&s), if kind == "group-info" { 2 } else { 1 });
            drop(s);
            let s = reopen();
            assert_eq!(ingest(&s).unwrap(), 0, "committed marker survives restart");
            assert_eq!(event_count(&s), if kind == "group-info" { 2 } else { 1 });
        }
    }

    #[test]
    fn truncated_replies_preserve_members_events_and_saved_action_after_restart() {
        let (dir, s) = store();
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        let complete = Node::new("iq").children(vec![
            Node::new("group")
                .attr("id", group.clone())
                .attr("subject", "Original")
                .children(vec![
                    Node::new("participant").attr("jid", "15550000001@s.whatsapp.net"),
                    Node::new("participant").attr("jid", "15550000002@s.whatsapp.net"),
                ]),
        ]);
        assert!(record_info_reply(&s, &complete).unwrap());
        let before = serde_json::to_value(get(&s, &group).unwrap()).unwrap();
        // APK ADs.A0C returns the id/size result before reading full metadata.
        // Even a partial participant child must not become a complete snapshot.
        let partial = Node::new("group")
            .attr("id", group.clone())
            .attr("truncated", "true")
            .attr("size", "2")
            .children(vec![
                Node::new("participant").attr("jid", "15550000001@s.whatsapp.net"),
            ]);
        assert!(parse_group(&partial).is_none());
        let id = queue_info(&s, &group).unwrap();
        let _ = super::super::actions::reserve_pending(&s).unwrap();
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result")
            .children(vec![partial]);
        assert!(
            record_info_reply(&s, &reply)
                .unwrap_err()
                .to_string()
                .contains("existing snapshot preserved")
        );
        assert!(super::super::actions::record_reply(&s, &reply).unwrap());
        assert!(
            ingest(&s)
                .unwrap_err()
                .to_string()
                .contains("requires refresh")
        );
        drop(s);
        let s = ProtocolStore::open(OpenOptions {
            path: dir.path().join("p.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([9u8; 32]))),
            create: false,
        })
        .unwrap();
        assert!(ingest(&s).is_err(), "unprocessed reply remains diagnosable");
        assert_eq!(
            serde_json::to_value(get(&s, &group).unwrap()).unwrap(),
            before
        );
        assert_eq!(super::super::actions::reply(&s, &id).unwrap(), Some(reply));
        let marker: Option<bool> = s
            .read(|tx| {
                tx.get_json(
                    Table::Checkpoints,
                    format!("{INGESTED_PREFIX}{id}").as_bytes(),
                    1,
                )
            })
            .unwrap();
        assert!(marker.is_none());
        let events = s
            .read(|tx| {
                tx.read_events(
                    &crate::store::ConsumerId::new("truncated-test")?,
                    crate::model::ids::EventCursor::START,
                    64,
                )
            })
            .unwrap();
        assert_eq!(events.events.len(), 1);
        assert_eq!(events.events[0].event.kind(), "group_created");
    }

    #[test]
    fn truncated_flag_validation_keeps_complete_results_available() {
        let group = Node::new("group").attr("id", "120363000000000001@g.us");
        assert!(parse_group(&group).is_some());
        for flag in ["false", "FALSE"] {
            assert!(parse_group(&group.clone().attr("truncated", flag)).is_some());
        }
        for flag in ["true", "TRUE", "", "unknown", "0"] {
            let node = group.clone().attr("truncated", flag);
            assert!(parse_group(&node).is_none());
            assert!(require_complete_group(&node).is_err());
        }
        let non_text = group.attr("truncated", Jid::parse("g.us").unwrap());
        assert!(parse_group(&non_text).is_none());
        assert!(require_complete_group(&non_text).is_err());
    }

    #[test]
    fn request_shapes_follow_the_documented_builders() {
        let (_d, s) = store();
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        let alice = Jid::parse("15550000001@s.whatsapp.net").unwrap();
        let id = queue_create(&s, "Lab", std::slice::from_ref(&alice)).unwrap();
        let req = super::super::actions::request(&s, &id).unwrap().unwrap();
        assert_eq!(text(&req, "to").as_deref(), Some("g.us"));
        assert_eq!(text(&req, "xmlns").as_deref(), Some("w:g2"));
        assert_eq!(text(&req, "type").as_deref(), Some("set"));
        let create = req.child("create").unwrap();
        assert_eq!(text(create, "subject").as_deref(), Some("Lab"));
        assert_eq!(text(create, "key").map(|k| k.len()), Some(32));
        assert_eq!(create.child_nodes().len(), 1);
        assert_eq!(create.child_nodes()[0].description, "participant");

        let id = queue_info(&s, &group).unwrap();
        let req = super::super::actions::request(&s, &id).unwrap().unwrap();
        assert_eq!(text(&req, "type").as_deref(), Some("get"));
        assert_eq!(
            text(req.child("query").unwrap(), "request").as_deref(),
            Some("interactive")
        );

        let id = queue_leave(&s, &group).unwrap();
        let req = super::super::actions::request(&s, &id).unwrap().unwrap();
        assert_eq!(text(&req, "to").as_deref(), Some("g.us"));
        let inner = req.child("leave").unwrap().child("group").unwrap();
        assert_eq!(
            text(inner, "id").as_deref(),
            Some(group.to_string().as_str())
        );

        for (action, f) in [
            (
                "add",
                queue_add as fn(&ProtocolStore, &Jid, &[Jid]) -> Result<String>,
            ),
            ("remove", queue_remove),
            ("promote", queue_promote),
            ("demote", queue_demote),
        ] {
            let id = f(&s, &group, std::slice::from_ref(&alice)).unwrap();
            let req = super::super::actions::request(&s, &id).unwrap().unwrap();
            assert_eq!(
                text(&req, "to").as_deref(),
                Some(group.to_string().as_str())
            );
            assert!(req.child(action).is_some(), "{action}");
        }
        let id = queue_invite(&s, &group, true).unwrap();
        let req = super::super::actions::request(&s, &id).unwrap().unwrap();
        assert_eq!(text(&req, "type").as_deref(), Some("set"));
        assert!(req.child("invite").is_some());
        assert!(queue_create(&s, "", std::slice::from_ref(&alice)).is_err());
        assert!(queue_info(&s, &alice).is_err(), "not a group");
        assert!(queue_add(&s, &group, &[]).is_err());
    }

    #[test]
    fn replies_build_snapshots_and_events_once() {
        let (_d, s) = store();
        let group = Jid::parse("120363000000000001@g.us").unwrap();
        let alice = Jid::parse("15550000001@s.whatsapp.net").unwrap();
        let bob = Jid::parse("15550000002@s.whatsapp.net").unwrap();
        let id = queue_create(&s, "Lab", std::slice::from_ref(&alice)).unwrap();
        let _ = super::super::actions::reserve_pending(&s).unwrap();
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result")
            .children(vec![
                Node::new("group")
                    .attr("id", group.clone())
                    .attr("subject", "Lab")
                    .attr("creator", alice.clone())
                    .attr("creation", "1700000000")
                    .children(vec![
                        Node::new("participant")
                            .attr("jid", alice.clone())
                            .attr("type", "superadmin"),
                        Node::new("participant").attr("jid", bob.clone()),
                    ]),
            ]);
        assert!(super::super::actions::record_reply(&s, &reply).unwrap());
        assert_eq!(ingest(&s).unwrap(), 1);
        assert_eq!(ingest(&s).unwrap(), 0, "idempotent");
        let saved = get(&s, &group).unwrap().unwrap();
        assert_eq!(saved.subject.as_deref(), Some("Lab"));
        assert_eq!(saved.members.len(), 2);
        assert_eq!(saved.members[0].role.as_deref(), Some("superadmin"));
        assert_eq!(list(&s).unwrap().len(), 1);
        // A later info reply without bob and a new subject emits updates.
        let id = queue_info(&s, &group).unwrap();
        let _ = super::super::actions::reserve_pending(&s).unwrap();
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result")
            .children(vec![
                Node::new("group")
                    .attr("id", group.clone())
                    .attr("subject", "Lab 2")
                    .children(vec![Node::new("participant").attr("jid", alice.clone())]),
            ]);
        assert!(super::super::actions::record_reply(&s, &reply).unwrap());
        assert_eq!(ingest(&s).unwrap(), 1);
        let saved = get(&s, &group).unwrap().unwrap();
        assert_eq!(saved.subject.as_deref(), Some("Lab 2"));
        assert_eq!(saved.members.len(), 1);
        // Invite code attaches to the snapshot.
        let id = queue_invite(&s, &group, false).unwrap();
        let _ = super::super::actions::reserve_pending(&s).unwrap();
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result")
            .children(vec![Node::new("invite").attr("code", "ABCDEFG")]);
        assert!(super::super::actions::record_reply(&s, &reply).unwrap());
        assert_eq!(ingest(&s).unwrap(), 1);
        assert_eq!(
            get(&s, &group).unwrap().unwrap().invite_code.as_deref(),
            Some("ABCDEFG")
        );
        // Leaving removes the snapshot.
        let id = queue_leave(&s, &group).unwrap();
        let _ = super::super::actions::reserve_pending(&s).unwrap();
        let reply = Node::new("iq")
            .attr("id", id.as_str())
            .attr("type", "result");
        assert!(super::super::actions::record_reply(&s, &reply).unwrap());
        assert_eq!(ingest(&s).unwrap(), 1);
        assert!(get(&s, &group).unwrap().is_none());
        let events = s
            .read(|tx| {
                tx.read_events(
                    &crate::store::ConsumerId::new("t")?,
                    crate::model::ids::EventCursor::START,
                    64,
                )
            })
            .unwrap();
        let kinds: Vec<_> = events.events.iter().map(|e| e.event.kind()).collect();
        assert!(kinds.contains(&"group_created"));
        assert!(kinds.contains(&"group_updated"));
    }
}
