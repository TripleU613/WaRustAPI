//! Android 2.26.43.72 0w9.A09 subgroup-side community notifications.
use super::super::receipts;
use super::{GroupSnapshot, GroupType, Jid, Node, changes::version};

fn text<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    node.get_attr(name)?.as_text()
}

// 0w9.A03 collects non-null A02 results in a LinkedHashSet. For a fixed
// role, 89S.equals distinguishes JID, exact subject and subject timestamp.
// Stop at the second distinct record because both handlers require size 1.
fn single_parent(event: &Node) -> Option<Jid> {
    let mut records = event
        .child_nodes()
        .iter()
        .filter(|node| node.description == "group")
        .filter_map(|node| {
            let jid = receipts::jid(node, "jid")?;
            jid.require_group_id().ok()?;
            let subject = text(node, "subject").filter(|s| !s.is_empty())?;
            // 0w9.A02 0028..0058 falls back to zero on malformed subject_ts.
            // Comparing seconds is equivalent to multiplying i32 by 1000 in i64.
            let seconds = text(node, "subject_ts")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            Some((jid, subject, seconds))
        });
    let first = records.next()?;
    records.all(|r| r == first).then_some(first.0)
}

impl GroupSnapshot {
    pub(super) fn apply_parent_event(&mut self, notification: &Node, event: &Node) {
        if self.group_type.is_none() || version(notification, "t").is_none() {
            return;
        }
        let linking = match event.description.as_str() {
            "link" if text(event, "link_type") == Some("parent_group") => true,
            // 18ca..18ee excludes integrity_delete_parent (3) and general chat (6).
            "unlink"
                if text(event, "unlink_type") == Some("parent_group")
                    && text(event, "unlink_reason") != Some("integrity_delete_parent")
                    && self.group_type != Some(GroupType::GeneralChat) =>
            {
                false
            }
            _ => return,
        };
        let Some(parent) = single_parent(event) else {
            return;
        };
        let parent = parent.to_string();
        if parent == self.jid {
            return;
        }
        if linking {
            // 444a..4506 constructs the receiving group as type 2.
            self.group_type = Some(GroupType::LinkedSubgroup);
            self.linked_parent = Some(parent);
        } else {
            // 0jY.A0T schedules 8bk.run 085a..0870 keyed by subgroup.
            self.group_type = Some(GroupType::Ordinary);
            self.linked_parent = None;
        }
    }
}
