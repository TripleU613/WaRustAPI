//! Android 2.26.43.72 8B4.A0C optional complete-reply fields.
use super::{GroupDescription, Member, Node, Result, attr_string, invalid, require_complete_group};

/// A read-only projection of one non-truncated group node. Omission is
/// distinct from an empty list or a description record without text.
#[derive(Clone, PartialEq, Eq)]
pub struct GroupReplyDetails {
    /// Settings read independently of the participants and description mask.
    pub settings: super::GroupSettings,
    /// Ordered, deduplicated participants when requested.
    pub members: Option<Vec<Member>>,
    /// Parsed size or participant map length when requested.
    pub size: Option<i32>,
    /// None when the description branch was skipped.
    pub description: Option<GroupDescription>,
    /// Signed ephemeral expiration value, zero on absence or parse failure.
    pub ephemeral_expiration: i32,
}

impl std::fmt::Debug for GroupReplyDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupReplyDetails([redacted])")
    }
}

impl GroupReplyDetails {
    /// 8B4.A0C 019c and 01d8 test independent low bits.
    pub const PARTICIPANTS: i32 = 1;
    /// Enable description parsing, including validation of conflicting children.
    pub const DESCRIPTION: i32 = 2;
    /// 7Nt.A7r and 7Nv.A7r supply both bits.
    pub const FULL: i32 = Self::PARTICIPANTS | Self::DESCRIPTION;

    /// Parse the selected fields without writing a snapshot. The caller
    /// supplies the original Android parser mask. Higher bits are ignored.
    pub fn parse(node: &Node, mask: i32) -> Result<Self> {
        if node.description != "group" || node.get_attr("id").is_none() {
            return Err(invalid("expected a group with identity"));
        }
        require_complete_group(node)?;
        Self::read_fields(node, mask)
    }

    pub(super) fn read_fields(node: &Node, mask: i32) -> Result<Self> {
        let (members, size) = if mask & Self::PARTICIPANTS != 0 {
            let members = super::parse_members(node);
            // 8B4.A0C 01b0..01d4 and 0HF.A00 use map size on bad input.
            let count =
                i32::try_from(members.len()).map_err(|_| invalid("group member count overflow"))?;
            let size = attr_string(node, "size")
                .and_then(|s| s.parse().ok())
                .unwrap_or(count);
            (Some(members), Some(size))
        } else {
            (None, None)
        };
        let description = if mask & Self::DESCRIPTION != 0 {
            Some(GroupDescription::parse(node)?)
        } else {
            None
        };
        // 8B4.A00 catches malformed int attributes and keeps the default.
        let ephemeral_expiration = node
            .child("ephemeral")
            .and_then(|n| attr_string(n, "expiration"))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        Ok(Self {
            settings: super::GroupSettings::parse(node)?,
            members,
            size,
            description,
            ephemeral_expiration,
        })
    }
}

#[test]
fn group_fields_follow_independent_reply_bits() {
    let participant = Node::new("participant").attr("jid", "123@lid");
    let base = Node::new("group").attr("id", "120363000000000001");
    let children = vec![
        participant.clone(),
        participant.attr("type", "admin"),
        Node::new("participant")
            .attr("jid", "456@lid")
            .attr("error", "403"),
        Node::new("description").children(vec![Node::new("body").text("private")]),
        Node::new("ephemeral").attr("expiration", "86400"),
    ];
    let node = base.clone().attr("size", "19").children(children.clone());
    for mask in [0, 1, 2, 3, 4, 5, 6, 7, -1] {
        let fields = GroupReplyDetails::parse(&node, mask).unwrap();
        assert_eq!(fields.size, (mask & 1 != 0).then_some(19));
        assert_eq!(fields.members.is_some(), mask & 1 != 0);
        if let Some(members) = &fields.members {
            assert_eq!(members.len(), 1);
            assert_eq!(members[0].role.as_deref(), Some("admin"));
        }
        assert_eq!(
            fields.description.as_ref().and_then(|d| d.body.as_deref()),
            (mask & 2 != 0).then_some("private")
        );
        assert_eq!(fields.ephemeral_expiration, 86400);
        assert_eq!(format!("{fields:?}"), "GroupReplyDetails([redacted])");
    }
    for (raw, size, expiration) in [
        ("", 1, 0),
        (" 2", 1, 0),
        ("2147483648", 1, 0),
        ("-1", -1, -1),
        ("+42", 42, 42),
    ] {
        let mut cs = children.clone();
        cs.pop();
        cs.push(Node::new("ephemeral").attr("expiration", raw));
        let snapshot = super::parse_group(&base.clone().attr("size", raw).children(cs)).unwrap();
        assert_eq!(snapshot.size, Some(size));
        assert_eq!(snapshot.ephemeral_expiration, Some(expiration));
    }
    let broken = base.clone().children(vec![
        Node::new("description").children(vec![Node::new("body")]),
    ]);
    assert!(GroupReplyDetails::parse(&broken, 1).is_ok());
    assert!(GroupReplyDetails::parse(&broken, 2).is_err());
    assert!(GroupReplyDetails::parse(&base.clone().attr("truncated", "true"), 0).is_err());
    let empty = GroupReplyDetails::parse(&base, 3).unwrap();
    assert_eq!(empty.members, Some(vec![]));
    assert_eq!(empty.size, Some(0));
    assert_eq!(empty.description, Some(GroupDescription::default()));
    assert_eq!(empty.ephemeral_expiration, 0);
}
