//! Local correlation and storage for QuerySuggestedGroups. No live dispatch.
pub(super) mod bulk;
use super::super::{
    account_authority, messaging,
    mex::{self, SuggestedGroup},
    receipts,
};
use super::{GroupSnapshot, Jid, Node, ProtocolStore, Result, Table, invalid, key, links};
use crate::{
    session::AccountRecord,
    store::{ReadTx, WriteTx},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
struct Pending {
    id: String,
    authority: [u8; 32],
    snapshots: [u8; 32],
}

#[derive(Serialize, Deserialize)]
struct Saved {
    authority: [u8; 32],
    rows: Vec<SuggestedGroup>,
    #[serde(default)]
    changed: Option<bool>,
    #[serde(default)]
    banner_acknowledged: Option<bool>,
}

/// Parent-scoped Android TreeSet view of the last accepted response.
#[derive(Debug, Clone, Serialize)]
pub struct SuggestionCache {
    /// Full-record set difference on the last update. Unknown on older rows.
    pub changed: Option<bool>,
    /// Android 11T.A15. A change resets it. None means unobserved.
    pub banner_acknowledged: Option<bool>,
    /// Distinct comparator keys, ascending by time, group address and creator.
    pub rows: Vec<SuggestedGroup>,
}

// 3eR.compare -> 00l.A01 and Jid.compareTo. Java compares UTF-16 code units.
fn compare(a: &SuggestedGroup, b: &SuggestedGroup) -> std::cmp::Ordering {
    a.creation_time
        .cmp(&b.creation_time)
        .then_with(|| a.jid.encode_utf16().cmp(b.jid.encode_utf16()))
        .then_with(|| a.creator.encode_utf16().cmp(b.creator.encode_utf16()))
}

/// Parent-level counters from Android 8bX.run, independent of banner state.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct SuggestionCounts {
    /// Groups across all creators and times.
    pub distinct_groups: usize,
    /// Database rows newer than the supplied view time, including repeat groups.
    pub new_suggestions: usize,
}

impl Saved {
    fn database_rows(self) -> Vec<SuggestedGroup> {
        use std::collections::HashMap;
        // 8Oz.ATc composite primary key. 3Zc.A02 passes conflict mode 5
        // through 0KU.A09 to insertWithOnConflict, replacing the prior row.
        let mut by_key = HashMap::new();
        for mut row in self.rows {
            // 3Zc.A02 omits nonpositive counts. 8Oz.ATc sets default 0.
            row.total_participants_count = row.total_participants_count.max(0);
            by_key.insert(
                (row.parent.clone(), row.jid.clone(), row.creator.clone()),
                row,
            );
        }
        by_key.into_values().collect()
    }

    fn reloaded(self) -> Vec<SuggestedGroup> {
        let mut rows = self.database_rows();
        // 3Zc.A00 reads newest first, then manager A03 builds the TreeSet.
        rows.sort_unstable_by(compare);
        rows
    }

    fn counts(self, viewed: i64) -> SuggestionCounts {
        use std::collections::HashSet;
        let rows = self.database_rows();
        // 8bX.run 039a and 0472. Only the first query uses DISTINCT.
        SuggestionCounts {
            distinct_groups: rows
                .iter()
                .map(|r| r.jid.as_str())
                .collect::<HashSet<_>>()
                .len(),
            new_suggestions: rows.iter().filter(|r| r.creation_time > viewed).count(),
        }
    }

    fn cache(mut self) -> SuggestionCache {
        // Stable ordering retains the first value for equal TreeSet keys.
        self.rows.sort_by(compare);
        self.rows.dedup_by(|a, b| compare(a, b).is_eq());
        SuggestionCache {
            changed: self.changed,
            banner_acknowledged: self.banner_acknowledged,
            rows: self.rows,
        }
    }

    fn replace(previous: Option<Self>, authority: [u8; 32], rows: Vec<SuggestedGroup>) -> Self {
        use std::collections::HashSet;
        let old = previous
            .filter(|p| p.authority == authority)
            .map(Self::cache);
        // MemberSuggestedGroupsManager.A06 0008..0054 compares the previous
        // TreeSet to the incoming iterable using 3G4.equals on all fields.
        let before: HashSet<_> = old.iter().flat_map(|cache| cache.rows.iter()).collect();
        let incoming: HashSet<_> = rows.iter().collect();
        let changed = before != incoming;
        // 1Xl.A1X returns false for 0bC.A0r. 11Q.A01 names the A15 flag.
        let banner_acknowledged = if changed {
            Some(false)
        } else {
            old.as_ref().and_then(|v| v.banner_acknowledged)
        };
        Self {
            authority,
            rows,
            changed: Some(changed),
            banner_acknowledged,
        }
    }
}

fn pending(parent: &Jid) -> String {
    format!("community-suggestions-pending:{parent}")
}
fn saved(parent: &Jid) -> String {
    format!("community-suggestions:{parent}")
}

fn context(tx: &WriteTx<'_>, parent: &Jid) -> Result<Option<(GroupSnapshot, GroupSnapshot)>> {
    links::suggestion_context(parent, |jid| {
        tx.get_json(Table::Checkpoints, key(jid).as_bytes(), 1)
    })
}

fn digest(rows: &(GroupSnapshot, GroupSnapshot)) -> Result<[u8; 32]> {
    let bytes = serde_json::to_vec(rows).map_err(|_| invalid("invalid suggestion context"))?;
    Ok(Sha256::digest(bytes).into())
}

/// Create a fresh offline IQ and atomically supersede any previous pending
/// suggestion query for this parent. Does not queue or send anything.
pub fn prepare_suggested_groups(store: &ProtocolStore, parent: &Jid) -> Result<Option<Node>> {
    parent.require_group_id()?;
    store.write(|tx| {
        let Some(rows) = context(tx, parent)? else {
            return Ok(None);
        };
        let id = messaging::new_message_id()?;
        let node = links::suggestion_query(&rows.0, &rows.1, &id)?;
        let entry = Pending {
            id,
            snapshots: digest(&rows)?,
            authority: account_authority::fingerprint(
                tx.generation(),
                AccountRecord::load_in_write(tx)?.as_ref(),
            )?,
        };
        tx.put_json(Table::Checkpoints, pending(parent).as_bytes(), 1, &entry)?;
        Ok(Some(node))
    })
}

/// Apply an authenticated server result supplied by the caller. The response
/// must match the latest prepared ID, account and unchanged group snapshots.
/// Invalid or stale replies cannot replace the last good result.
pub fn apply_suggested_groups(store: &ProtocolStore, parent: &Jid, reply: &Node) -> Result<bool> {
    parent.require_group_id()?;
    if reply.description != "iq"
        || reply.get_attr("type").and_then(|v| v.as_text()) != Some("result")
        || reply.child("result").is_none()
        || reply.child("update").is_some()
        || (reply.get_attr("from").is_some()
            && receipts::jid(reply, "from") != Some(Jid::parse("s.whatsapp.net")?))
        || reply
            .get_attr("xmlns")
            .is_some_and(|v| v.as_text() != Some("w:mex"))
    {
        return Ok(false);
    }
    let Some(id) = reply.get_attr("id").and_then(|v| v.as_text()) else {
        return Ok(false);
    };
    store.write(|tx| {
        let k = pending(parent);
        let Some(entry) = tx.get_json::<Pending>(Table::Checkpoints, k.as_bytes(), 1)? else {
            return Ok(false);
        };
        if entry.id != id
            || entry.authority
                != account_authority::fingerprint(
                    tx.generation(),
                    AccountRecord::load_in_write(tx)?.as_ref(),
                )?
        {
            return Ok(false);
        }
        let Some(rows) = context(tx, parent)? else {
            return Ok(false);
        };
        if digest(&rows)? != entry.snapshots {
            return Ok(false);
        }
        let response = mex::parse_json_response(reply)?;
        let suggestions = response.suggested_groups(parent)?;
        // Keep 0iM.A0A's permissive projection for inspection, but never
        // replace saved data on an absent array or discarded edge.
        let complete = response
            .data()
            .and_then(|v| v.get("xwa2_group_query_by_id"))
            .and_then(|v| v.get("sub_group_suggestions"))
            .and_then(|v| v.get("edges"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|edges| edges.len() == suggestions.len());
        if !complete {
            return Err(invalid("incomplete suggested group list"));
        }
        // MemberSuggestedGroupsManager.A06 replaces parent-scoped suggestions.
        // Keep response order here, apart from membership and session state.
        let storage_key = saved(parent);
        let previous = tx.get_json::<Saved>(Table::Checkpoints, storage_key.as_bytes(), 1)?;
        let next = Saved::replace(previous, entry.authority, suggestions);
        tx.put_json(Table::Checkpoints, storage_key.as_bytes(), 1, &next)?;
        tx.delete(Table::Checkpoints, k.as_bytes())?;
        Ok(true)
    })
}

/// Read the last accepted suggestion list for this account, including an
/// explicitly empty list. A historical result grants no membership.
pub fn saved_suggested_groups(
    store: &ProtocolStore,
    parent: &Jid,
) -> Result<Option<Vec<SuggestedGroup>>> {
    Ok(read_saved(store, parent)?.map(|result| result.rows))
}

/// Inspect the Android cache order and parent banner state without writing.
pub fn suggested_group_cache(
    store: &ProtocolStore,
    parent: &Jid,
) -> Result<Option<SuggestionCache>> {
    Ok(read_saved(store, parent)?.map(Saved::cache))
}

/// Project the Android cold cache without modifying the saved response.
pub fn reloaded_suggested_groups(
    store: &ProtocolStore,
    parent: &Jid,
) -> Result<Option<Vec<SuggestedGroup>>> {
    Ok(read_saved(store, parent)?.map(Saved::reloaded))
}

/// Visible sections in Android management order. Empty sections have no header.
#[derive(Debug, Serialize)]
pub struct SuggestionManagement {
    /// True for a saved administrator or super administrator.
    pub admin: bool,
    /// First visible suggestion per existing group.
    pub existing: Vec<SuggestedGroup>,
    /// All visible proposals in cache order.
    pub proposed: Vec<SuggestedGroup>,
}

impl SuggestionManagement {
    fn project(saved: Saved, admin: bool, owns: impl Fn(&str) -> bool) -> Self {
        let mut existing = Vec::new();
        let mut proposed = Vec::new();
        let mut seen = std::collections::HashSet::new();
        // MemberSuggestedGroupsManagementViewModel.A02 0054..00da:
        // 09O.BVC filters member rows before the existing-group map lookup.
        for row in saved.cache().rows {
            if !admin && !owns(&row.creator) {
                continue;
            }
            if !row.is_existing_group {
                proposed.push(row);
            } else if seen.insert(row.jid.clone()) {
                existing.push(row);
            }
        }
        Self {
            admin,
            existing,
            proposed,
        }
    }
}

/// Read the role-filtered management sections without advancing view time.
pub fn suggestion_management(
    store: &ProtocolStore,
    parent: &Jid,
) -> Result<Option<SuggestionManagement>> {
    parent.require_group_id()?;
    store.read(|tx| management_in(tx, parent))
}

fn management_in(tx: &ReadTx<'_>, parent: &Jid) -> Result<Option<SuggestionManagement>> {
    use super::{Participation, lifecycle::OwnIds};

    let Some(result) = saved_in(tx, parent)? else {
        return Ok(None);
    };
    let own = OwnIds::read(tx)?;
    // 3jj case 21 calls 0i9.A0m. Only an unset rank consults the roster.
    let admin = super::get_in(tx, parent)?.is_some_and(|row| {
        let rank = match row.participation {
            Participation::Unset => own.rank(&row),
            role => role,
        };
        row.deactivation.is_none()
            && matches!(rank, Participation::Admin | Participation::SuperAdmin)
    });
    Ok(Some(SuggestionManagement::project(result, admin, |jid| {
        own.owns(jid)
    })))
}

#[derive(Serialize, Deserialize)]
struct LastView {
    authority: [u8; 32],
    seconds: i64,
}

fn view_key(parent: &Jid) -> String {
    format!("community-suggestions-view:{parent}")
}

/// Record a local opening of the suggestion manager. Returns the stored epoch
/// seconds. Does not acknowledge the banner or send a receipt.
pub fn mark_suggestions_viewed(store: &ProtocolStore, parent: &Jid) -> Result<i64> {
    record_view(store, parent, super::Timestamp::now().as_millis())
}

fn record_view(store: &ProtocolStore, parent: &Jid, local_ms: i64) -> Result<i64> {
    parent.require_group_id()?;
    store.write(|tx| {
        let authority = account_authority::fingerprint(
            tx.generation(),
            AccountRecord::load_in_write(tx)?.as_ref(),
        )?;
        // 3jj.invokeSuspend 1174..11e8 upserts community_settings independently
        // of response arrival. 08q.A00 falls back to A04 without an NTP baseline.
        let seconds = super::super::clock::a04_now_in_write(tx, local_ms)? / 1000;
        tx.put_json(
            Table::Checkpoints,
            view_key(parent).as_bytes(),
            1,
            &LastView { authority, seconds },
        )?;
        Ok(seconds)
    })
}

/// Inspect Android suggestion counts. An explicit cutoff overrides the saved
/// community view time for this read only. Missing view time defaults to zero.
pub fn suggested_group_counts(
    store: &ProtocolStore,
    parent: &Jid,
    view_time_seconds: Option<i64>,
) -> Result<Option<SuggestionCounts>> {
    parent.require_group_id()?;
    store.read(|tx| {
        let Some(result) = saved_in(tx, parent)? else {
            return Ok(None);
        };
        let cutoff = match view_time_seconds {
            Some(t) => t,
            None => tx
                .get_json::<LastView>(Table::Checkpoints, view_key(parent).as_bytes(), 1)?
                .filter(|v| v.authority == result.authority)
                .map_or(0, |v| v.seconds),
        };
        Ok(Some(result.counts(cutoff)))
    })
}

fn read_saved(store: &ProtocolStore, parent: &Jid) -> Result<Option<Saved>> {
    parent.require_group_id()?;
    store.read(|tx| saved_in(tx, parent))
}

fn saved_in(tx: &ReadTx<'_>, parent: &Jid) -> Result<Option<Saved>> {
    let Some(result) = tx.get_json::<Saved>(Table::Checkpoints, saved(parent).as_bytes(), 1)?
    else {
        return Ok(None);
    };
    let authority =
        account_authority::fingerprint(tx.generation(), AccountRecord::load(tx)?.as_ref())?;
    Ok((result.authority == authority).then_some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::ids::AccountId,
        store::{MasterKey, OpenOptions, StaticKeySource},
    };
    use serde_json::{Value, json};
    use std::sync::Arc;

    fn open(path: &std::path::Path) -> ProtocolStore {
        ProtocolStore::open(OpenOptions {
            path: path.to_owned(),
            account_id: AccountId::new("suggestions").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([7; 32]))),
            create: true,
        })
        .unwrap()
    }

    fn result(id: &str, edges: Value) -> Node {
        // Synthetic Java hash preimage for 0xc3e26f86, not a wire type name.
        let body = json!({"data":{"xwa2_group_query_by_id":{"__typename":"EI]MLO]",
            "sub_group_suggestions":{"edges":edges}}}});
        Node::new("iq")
            .attr("type", "result")
            .attr("id", id)
            .attr("from", "s.whatsapp.net")
            .children(vec![Node::new("result").text(body.to_string())])
    }

    fn edge() -> Value {
        json!({"node":{"id":"903@g.us","creator":{"id":"100@lid"},"subject":{"value":"private title"},
            "creation_time":"9223372036854775807","total_participants_count":"12.7",
            "hidden_group":1,"is_existing_group":"TRUE"}})
    }

    #[test]
    fn suggested_groups_converts_typed_edges_and_refuses_partial_models() {
        let parent = Jid::parse("901@g.us").unwrap();
        let parse = |reply: &Node| {
            mex::parse_json_response(reply)
                .unwrap()
                .suggested_groups(&parent)
        };
        let rows = parse(&result("id", json!([null, edge(), false, edge()]))).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], rows[1]);
        let row = &rows[0];
        assert_eq!(row.creation_time, i64::MAX);
        assert_eq!(row.total_participants_count, 12);
        assert_eq!(row.subject.as_deref(), Some("private title"));
        assert_eq!(row.description, None);
        assert!(row.is_existing_group && row.hidden_group);
        assert!(!format!("{row:?}").contains("private"));
        assert!(parse(&result("id", Value::Null)).unwrap().is_empty());
        for (key, value) in [
            ("creation_time", json!("9223372036854775808")),
            ("id", json!("100@lid")),
            ("creator", json!({"id":"901@g.us"})),
            ("creator", Value::Null),
        ] {
            let mut bad = edge();
            bad["node"][key] = value;
            let err = parse(&result("id", json!([edge(), bad]))).unwrap_err();
            assert!(!err.to_string().contains("private"));
        }
        for body in [
            json!({"data":{"xwa2_group_query_by_id":{"__typename":"wrong","sub_group_suggestions":{}}}}),
            json!({"data":{"xwa2_group_query_by_id":{"__typename":"EI]MLO]","sub_group_suggestions":{}}},"errors":[{}]}),
        ] {
            assert!(
                parse(&Node::new("iq").children(vec![Node::new("result").text(body.to_string())]))
                    .is_err()
            );
        }
    }

    #[test]
    fn suggested_groups_reload_replaces_by_creator_before_counting() {
        let parent = Jid::parse("901@g.us").unwrap();
        let mut base = mex::parse_json_response(&result("id", json!([edge()])))
            .unwrap()
            .suggested_groups(&parent)
            .unwrap()
            .remove(0);
        let first = base.clone();
        base.creation_time = 12;
        base.total_participants_count = -1;
        let mut other = base.clone();
        other.creator = "101@lid".into();
        other.total_participants_count = 7;
        let mut older = other.clone();
        older.jid = "905@g.us".into();
        older.creation_time = 0;
        let make = || {
            Saved::replace(
                None,
                [1; 32],
                vec![first.clone(), other.clone(), older.clone(), base.clone()],
            )
        };
        assert_eq!(
            make().counts(0),
            SuggestionCounts {
                distinct_groups: 2,
                new_suggestions: 2
            }
        );
        assert_eq!(make().counts(12).new_suggestions, 0);
        assert_eq!(make().counts(-1).new_suggestions, 3);
        let rows = make().reloaded();
        base.total_participants_count = 0;
        assert_eq!(rows, vec![older, base, other]);
    }

    #[test]
    fn suggested_groups_cache_compares_full_sets_and_keeps_first_equal_key() {
        let parent = Jid::parse("901@g.us").unwrap();
        let base = mex::parse_json_response(&result("id", json!([edge()])))
            .unwrap()
            .suggested_groups(&parent)
            .unwrap()
            .remove(0);
        let mut early = base.clone();
        early.creation_time = i64::MIN;
        let mut creator = base.clone();
        creator.creator = "101@lid".into();
        let mut group = base.clone();
        group.jid = "1000@g.us".into();
        let mut changed = base.clone();
        changed.hidden_group = !changed.hidden_group;
        let current = vec![
            creator.clone(),
            base.clone(),
            group.clone(),
            early.clone(),
            base.clone(),
        ];
        let mut saved = Saved::replace(None, [1; 32], current.clone());
        assert_eq!(saved.changed, Some(true));
        saved.banner_acknowledged = Some(true);
        let next = Saved::replace(
            Some(saved),
            [1; 32],
            vec![early.clone(), group.clone(), base.clone(), creator.clone()],
        );
        assert_eq!(next.changed, Some(false));
        assert_eq!(next.banner_acknowledged, Some(true));
        let edited = Saved::replace(
            Some(next),
            [1; 32],
            vec![
                creator.clone(),
                base.clone(),
                changed.clone(),
                group.clone(),
                early.clone(),
            ],
        );
        assert_eq!(edited.changed, Some(true));
        assert_eq!(edited.banner_acknowledged, Some(false));
        let cache = edited.cache();
        assert_eq!(cache.rows, vec![early, group, base, creator]);
        assert!(!format!("{cache:?}").contains("private title"));
        let legacy = serde_json::json!({"authority":vec![0;32],"rows":current});
        let old = serde_json::from_value::<Saved>(legacy).unwrap();
        assert_eq!(old.changed, None);
        assert_eq!(old.banner_acknowledged, None);
        let empty = Saved::replace(Some(old), [1; 32], Vec::new());
        assert_eq!(empty.changed, Some(false));
        assert_eq!(empty.banner_acknowledged, None);
    }

    #[test]
    fn suggested_groups_capacity_resolves_links_and_settled_limits_in_one_snapshot() {
        use crate::transport::{
            abprops, actions,
            groups::{self, Participation, SuggestionCapacitySource as Source, SuggestionDecision},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("capacity.redb");
        let store = open(&path);
        let parent = Jid::parse("901@g.us").unwrap();
        let mut group = groups::parse_group(
            &Node::new("group")
                .attr("id", "901")
                .children(vec![Node::new("parent")]),
        )
        .unwrap();
        group.participation = Participation::Admin;
        let mut second = edge();
        second["node"]["id"] = json!("904@g.us");
        let rows = mex::parse_json_response(&result("id", json!([edge(), second])))
            .unwrap()
            .suggested_groups(&parent)
            .unwrap();
        store
            .write(|tx| {
                let authority = account_authority::fingerprint(tx.generation(), None)?;
                tx.put_json(
                    Table::Checkpoints,
                    saved(&parent).as_bytes(),
                    1,
                    &Saved::replace(None, authority, rows),
                )?;
                tx.put_json(Table::Checkpoints, key("901@g.us").as_bytes(), 1, &group)
            })
            .unwrap();
        let mut input: groups::SuggestionBulkInput =
            serde_json::from_value(json!({"action":"approve","available":true})).unwrap();
        let preview = |s: &ProtocolStore, i: &groups::SuggestionBulkInput| {
            groups::preview_suggestion_bulk(s, &parent, i)
                .unwrap()
                .unwrap()
        };
        let initial = preview(&store, &input);
        assert_eq!(initial.capacity, Some([0, 101]));
        assert_eq!(initial.capacity_source, Some(Source::ApkDefault));
        let child = groups::parse_group(&Node::new("group").attr("id", "902").children(vec![
            Node::new("linked_parent").attr("jid", parent.clone()),
            Node::new("default_sub_group"),
        ]))
        .unwrap();
        groups::save_snapshot(&store, child).unwrap();
        store
            .write(|tx| {
                for (child, parent) in [
                    ("902@g.us", "901@g.us"),
                    ("905@g.us", "901@g.us"),
                    ("907@g.us", "906@g.us"),
                ] {
                    tx.put_json(
                        Table::Checkpoints,
                        links::sibling_key(child).as_bytes(),
                        1,
                        &parent,
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let id = abprops::queue(&store).unwrap();
        actions::reserve_pending(&store).unwrap();
        assert_eq!(preview(&store, &input).capacity, Some([2, 101]));
        let reply = Node::new("iq")
            .attr("id", id)
            .attr("type", "result")
            .children(vec![Node::new("props").attr("hash", "h").children(
                vec![Node::new("prop").attr("config_code","1238").attr("config_value","2")],
            )]);
        assert!(actions::record_reply(&store, &reply).unwrap());
        drop(store);
        let store = open(&path);
        input.request_id = Some("fixture-request".into());
        let current = preview(&store, &input);
        assert!(current.request.is_none());
        assert_eq!(current.capacity_source, Some(Source::SavedProperty));
        assert_eq!(current.capacity, Some([2, 3]));
        assert_eq!(current.decision, SuggestionDecision::Confirm);
        assert_eq!(current.remaining, Some(1));
        input.capacity = Some([1, 7]);
        let manual = preview(&store, &input);
        let req = manual.request.as_ref().unwrap();
        assert_eq!(
            req.frame_hex,
            preview(&store, &input).request.unwrap().frame_hex
        );
        assert!(!format!("{manual:?}").contains(&req.frame_hex));
        assert_eq!(manual.capacity_source, Some(Source::Override));
        assert_eq!(manual.decision, SuggestionDecision::Selected);
        input.capacity = None;
        assert_eq!(preview(&store, &input).capacity, Some([2, 3]));
    }

    #[test]
    fn suggested_groups_management_filters_before_collapsing_and_uses_saved_role() {
        let dir = tempfile::tempdir().unwrap();
        let s = open(&dir.path().join("rows.redb"));
        let parent = Jid::parse("901@g.us").unwrap();
        let own = Jid::parse("100@lid").unwrap();
        let read = || suggestion_management(&s, &parent).unwrap();
        assert!(read().is_none());
        let mut mine = mex::parse_json_response(&result("id", json!([edge()])))
            .unwrap()
            .suggested_groups(&parent)
            .unwrap()
            .remove(0);
        mine.creation_time = 10;
        let mut earlier = mine.clone();
        earlier.creator = "101@lid".into();
        earlier.creation_time = 9;
        let mut proposed = mine.clone();
        proposed.is_existing_group = false;
        proposed.creation_time = 8;
        let mut another = proposed.clone();
        another.creation_time = 7;
        let mut group =
            super::super::parse_group(&Node::new("group").attr("id", "901").children(
                vec![Node::new("participant").attr("jid",own.clone()).attr("type","admin")],
            ))
            .unwrap();
        s.write(|tx| {
            let authority = account_authority::fingerprint(tx.generation(), None)?;
            let item = Saved::replace(
                None,
                authority,
                vec![
                    mine.clone(),
                    proposed.clone(),
                    earlier.clone(),
                    another.clone(),
                ],
            );
            tx.put_json(Table::Checkpoints, saved(&parent).as_bytes(), 1, &item)
        })
        .unwrap();
        let unknown = read().unwrap();
        assert!(!unknown.admin && unknown.existing.is_empty() && unknown.proposed.is_empty());
        s.write(|tx| super::super::super::group_send::record_own_lid(tx, &own))
            .unwrap();
        let member = read().unwrap();
        assert_eq!(member.existing, vec![mine.clone()]);
        assert_eq!(member.proposed, vec![another, proposed]);
        assert!(!format!("{member:?}").contains("private title"));
        for (role, admin) in [
            (super::super::Participation::Unset, true),
            (super::super::Participation::Participant, false),
            (super::super::Participation::SuperAdmin, true),
            (super::super::Participation::NotParticipant, false),
        ] {
            group.participation = role;
            s.write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    key(&parent.to_string()).as_bytes(),
                    1,
                    &group,
                )
            })
            .unwrap();
            let view = read().unwrap();
            assert_eq!(view.admin, admin);
            assert_eq!(&view.existing[0], if admin { &earlier } else { &mine });
            assert_eq!(view.existing.len(), 1);
        }
        assert_eq!(
            saved_suggested_groups(&s, &parent).unwrap().unwrap().len(),
            4
        );
        assert_eq!(
            suggested_group_counts(&s, &parent, None)
                .unwrap()
                .unwrap()
                .new_suggestions,
            2
        );
    }

    #[test]
    fn suggested_groups_view_survives_refresh_and_is_scoped_to_parent_and_account() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("view.redb");
        let parent = Jid::parse("901@g.us").unwrap();
        let other = Jid::parse("902@g.us").unwrap();
        let s = open(&path);
        assert!(mark_suggestions_viewed(&s, &Jid::parse("100@lid").unwrap()).is_err());
        assert_eq!(record_view(&s, &parent, 12_999).unwrap(), 12);
        assert_eq!(suggested_group_counts(&s, &parent, None).unwrap(), None);
        let mut row = mex::parse_json_response(&result("id", json!([edge()])))
            .unwrap()
            .suggested_groups(&parent)
            .unwrap()
            .remove(0);
        row.creation_time = 12;
        s.write(|tx| {
            let authority = account_authority::fingerprint(tx.generation(), None)?;
            for jid in [&parent, &other] {
                row.parent = jid.to_string();
                let saved_rows = Saved::replace(None, authority, vec![row.clone()]);
                tx.put_json(Table::Checkpoints, saved(jid).as_bytes(), 1, &saved_rows)?;
            }
            Ok(())
        })
        .unwrap();
        drop(s);
        let s = open(&path);
        let count = |p: &Jid, t| {
            suggested_group_counts(&s, p, t)
                .unwrap()
                .unwrap()
                .new_suggestions
        };
        assert_eq!(count(&parent, Some(11)), 1);
        assert_eq!(count(&parent, None), 0);
        assert_eq!(count(&other, None), 1);
        assert_eq!(record_view(&s, &parent, 11_999).unwrap(), 11);
        assert_eq!(count(&parent, None), 1);
        assert_eq!(record_view(&s, &parent, -1_999).unwrap(), -1);
        s.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                view_key(&parent).as_bytes(),
                1,
                &LastView {
                    authority: [7; 32],
                    seconds: 99,
                },
            )
        })
        .unwrap();
        assert_eq!(count(&parent, None), 1);
        mark_suggestions_viewed(&s, &parent).unwrap();
        assert_eq!(count(&parent, None), 0);
        assert_eq!(
            suggested_group_cache(&s, &parent)
                .unwrap()
                .unwrap()
                .banner_acknowledged,
            Some(false)
        );
    }

    #[test]
    fn suggested_groups_correlate_across_restart_and_protect_previous_result() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("suggestions.redb");
        let store = open(&path);
        let parent = Jid::parse("901@g.us").unwrap();
        let child = Jid::parse("902@g.us").unwrap();
        let mut p = super::super::parse_group(
            &Node::new("group")
                .attr("id", "901")
                .children(vec![Node::new("parent")]),
        )
        .unwrap();
        p.suggested_groups_hint = Some(child.to_string());
        let mut c =
            super::super::parse_group(&Node::new("group").attr("id", "902").children(vec![
                Node::new("linked_parent").attr("jid", parent.clone()),
                Node::new("default_sub_group"),
            ]))
            .unwrap();
        super::super::save_snapshot(&store, p).unwrap();
        super::super::save_snapshot(&store, c.clone()).unwrap();
        let prepare = |s: &ProtocolStore| {
            prepare_suggested_groups(s, &parent)
                .unwrap()
                .unwrap()
                .get_attr("id")
                .unwrap()
                .as_text()
                .unwrap()
                .to_owned()
        };
        let old = prepare(&store);
        let current = prepare(&store);
        drop(store);
        let s = open(&path);
        let apply = |n: &Node| apply_suggested_groups(&s, &parent, n);
        let read = || saved_suggested_groups(&s, &parent).unwrap();
        assert!(!apply(&result(&old, json!([]))).unwrap());
        assert!(read().is_none());
        assert_eq!(suggested_group_counts(&s, &parent, None).unwrap(), None);
        let good = result(&current, json!([edge()]));
        assert!(apply(&good).unwrap());
        assert!(!apply(&good).unwrap());
        assert_eq!(read().unwrap().len(), 1);
        let cache = || suggested_group_cache(&s, &parent).unwrap().unwrap();
        assert_eq!(cache().changed, Some(true));
        let refresh = prepare(&s);
        assert!(apply(&result(&refresh, json!([edge(), edge()]))).unwrap());
        assert_eq!(read().unwrap().len(), 2);
        assert_eq!(cache().rows.len(), 1);
        assert_eq!(
            suggested_group_counts(&s, &parent, None)
                .unwrap()
                .unwrap()
                .new_suggestions,
            1
        );
        assert_eq!(
            suggested_group_counts(&s, &parent, Some(i64::MAX))
                .unwrap()
                .unwrap()
                .new_suggestions,
            0
        );
        assert_eq!(
            reloaded_suggested_groups(&s, &parent).unwrap().unwrap(),
            cache().rows
        );
        assert_eq!(cache().changed, Some(false));
        let id = prepare(&s);
        assert!(apply(&result(&id, json!([edge(), {}]))).is_err());
        assert!(apply(&result(&id, Value::Null)).is_err());
        assert!(apply(&result(&id, json!([false]))).is_err());
        assert!(!apply(&result(&id, json!([])).attr("xmlns", "other")).unwrap());
        c.subject = Some("changed".into());
        super::super::save_snapshot(&s, c).unwrap();
        assert!(!apply(&result(&id, json!([]))).unwrap());
        assert_eq!(read().unwrap().len(), 2);
        assert_eq!(cache().changed, Some(false));
        let last = prepare(&s);
        assert!(apply(&result(&last, json!([]))).unwrap());
        assert_eq!(read(), Some(vec![]));
        assert_eq!(cache().changed, Some(true));
        drop(s);
        let reopened = open(&path);
        let saved = suggested_group_cache(&reopened, &parent).unwrap().unwrap();
        assert_eq!(saved.banner_acknowledged, Some(false));
        assert!(saved.rows.is_empty());
        assert_eq!(
            suggested_group_counts(&reopened, &parent, None).unwrap(),
            Some(SuggestionCounts {
                distinct_groups: 0,
                new_suggestions: 0
            })
        );
        assert!(
            super::super::get(&reopened, &Jid::parse("903@g.us").unwrap())
                .unwrap()
                .is_none()
        );
    }
}
