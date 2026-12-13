//! Local correlation and storage for QuerySuggestedGroups. No live dispatch.
use super::super::{
    account_authority, messaging,
    mex::{self, SuggestedGroup},
    receipts,
};
use super::{GroupSnapshot, Jid, Node, ProtocolStore, Result, Table, invalid, key, links};
use crate::{session::AccountRecord, store::WriteTx};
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
        tx.put_json(
            Table::Checkpoints,
            saved(parent).as_bytes(),
            1,
            &Saved {
                authority: entry.authority,
                rows: suggestions,
            },
        )?;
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
    parent.require_group_id()?;
    store.read(|tx| {
        let Some(result) = tx.get_json::<Saved>(Table::Checkpoints, saved(parent).as_bytes(), 1)?
        else {
            return Ok(None);
        };
        let authority =
            account_authority::fingerprint(tx.generation(), AccountRecord::load(tx)?.as_ref())?;
        if result.authority != authority {
            return Ok(None);
        }
        Ok(Some(result.rows))
    })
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
        let good = result(&current, json!([edge()]));
        assert!(apply(&good).unwrap());
        assert!(!apply(&good).unwrap());
        assert_eq!(read().unwrap().len(), 1);
        let id = prepare(&s);
        assert!(apply(&result(&id, json!([edge(), {}]))).is_err());
        assert!(apply(&result(&id, Value::Null)).is_err());
        assert!(apply(&result(&id, json!([false]))).is_err());
        assert!(!apply(&result(&id, json!([])).attr("xmlns", "other")).unwrap());
        c.subject = Some("changed".into());
        super::super::save_snapshot(&s, c).unwrap();
        assert!(!apply(&result(&id, json!([]))).unwrap());
        assert_eq!(read().unwrap().len(), 1);
        let last = prepare(&s);
        assert!(apply(&result(&last, json!([]))).unwrap());
        assert_eq!(read(), Some(vec![]));
        assert!(
            super::super::get(&s, &Jid::parse("903@g.us").unwrap())
                .unwrap()
                .is_none()
        );
    }
}
