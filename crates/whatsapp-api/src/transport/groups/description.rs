//! Android 2.26.43.72 8B4.A04 and the 11i description record.
use super::{Node, Result, Server, attr_string, invalid};
use crate::binary::NodeContent;
use serde::{Deserialize, Serialize};

/// Description from a complete reply or notification. The default represents 11i.A05.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupDescription {
    /// UTF-8 text, including an explicit empty string. None for 11i.A05.
    pub body: Option<String>,
    /// The description ID is read only for nonempty text.
    pub id: Option<String>,
    /// Signed t attribute as supplied, default zero.
    pub timestamp: i64,
    /// Supported user identity, if present.
    pub participant: Option<String>,
    /// Optional phone identity, separate from participant.
    pub participant_pn: Option<String>,
}

impl std::fmt::Debug for GroupDescription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupDescription([redacted])")
    }
}

impl GroupDescription {
    pub(super) fn parse(group: &Node) -> Result<Self> {
        // 8B4.A04 0000..006c. 0Tp.A0F always selects the first child.
        let Some(desc) = group.child("description") else {
            return Ok(Self::default());
        };
        Self::parse_with_metadata(desc, desc)
    }

    // 8B4.A04 reads body and ID on the description. Its second argument
    // supplies the author and timestamp (outer node for 0w9.A09 1008).
    pub(super) fn parse_with_metadata(desc: &Node, metadata: &Node) -> Result<Self> {
        let body = match desc.child("body") {
            Some(_) if desc.child("delete").is_some() => {
                return Err(invalid("group description has both body and delete"));
            }
            Some(child) => match &child.content {
                // 0Tp.A0I reads bytes via 08u.A0C (UTF-8).
                NodeContent::Text(s) => s.clone(),
                NodeContent::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
                _ => return Err(invalid("group description body has no data")),
            },
            // 0086..00a0 checks description attributes even on a deletion.
            None if desc.attributes.is_empty() => return Ok(Self::default()),
            None => String::new(),
        };
        // 00a0..0112 skips the ID on empty text but still reads metadata.
        let id = if body.is_empty() {
            None
        } else {
            attr_string(desc, "id")
        };
        let timestamp = match attr_string(metadata, "t") {
            None => 0,
            Some(raw) => raw
                .parse()
                .map_err(|_| invalid("invalid group description timestamp"))?,
        };
        let user = |key| {
            super::super::receipts::jid(metadata, key).filter(|j| j.is_user_like() && !j.is_ad())
        };
        Ok(Self {
            body: Some(body),
            id,
            timestamp,
            participant: user("participant").map(|j| j.to_string()),
            participant_pn: user("participant_pn")
                .filter(|j| j.server == Server::User)
                .map(|j| j.to_string()),
        })
    }
}

#[test]
fn description_distinguishes_missing_empty_and_conflicting_children() {
    let parse = |node: Node| GroupDescription::parse(&Node::new("group").children(vec![node]));
    let desc = Node::new("description");
    for node in [
        desc.clone(),
        desc.clone().children(vec![Node::new("delete")]),
    ] {
        assert_eq!(parse(node).unwrap(), GroupDescription::default());
    }
    let meta = desc
        .clone()
        .attr("t", "-4")
        .attr("id", "private")
        .attr("participant", "123@lid")
        .attr("participant_pn", "456@s.whatsapp.net");
    for children in [
        vec![],
        vec![Node::new("delete")],
        vec![Node::new("body").text("")],
    ] {
        let value = parse(meta.clone().children(children)).unwrap();
        assert_eq!(value.body.as_deref(), Some(""));
        assert_eq!(value.id, None);
        assert_eq!(value.timestamp, -4);
        assert_eq!(value.participant.as_deref(), Some("123@lid"));
        assert_eq!(value.participant_pn.as_deref(), Some("456@s.whatsapp.net"));
    }
    let value = parse(meta.clone().children(vec![
        Node::new("body").bytes(b" \xff ".as_slice()),
        Node::new("body").text("ignored"),
    ]))
    .unwrap();
    assert_eq!(value.body.as_deref(), Some(" � "));
    assert_eq!(value.id.as_deref(), Some("private"));
    assert_eq!(format!("{value:?}"), "GroupDescription([redacted])");
    let wrong = parse(
        desc.clone()
            .attr("participant", "12@g.us")
            .attr("participant_pn", "123@lid"),
    )
    .unwrap();
    assert!(wrong.participant.is_none() && wrong.participant_pn.is_none());
    for bad in [
        desc.clone().attr("t", "9223372036854775808"),
        desc.clone().children(vec![Node::new("body")]),
        meta.children(vec![Node::new("body").text("private"), Node::new("delete")]),
    ] {
        assert!(!parse(bad).unwrap_err().to_string().contains("private"));
    }
}
