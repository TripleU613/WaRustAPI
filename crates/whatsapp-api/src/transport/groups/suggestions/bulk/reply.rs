//! Offline, correlated subset of Android 2.26.43.72 7Oq and 8RN.ABJ.
use super::{Jid, Result, SuggestionAction, SuggestionTarget, invalid};
use crate::{
    binary::{AttributeValue, Decoder, Node, NodeContent, TokenDictionary, unpack_frame_payload},
    profile::Limits,
};
use std::collections::{BTreeMap, VecDeque};

/// Optional reply attributes. These are metadata only, never identity authority.
#[derive(Default, serde::Serialize)]
pub struct SuggestionIdentity {
    /// Creator phone attribute on approval or rejection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_pn: Option<String>,
    /// Creator username on approval or rejection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_username: Option<String>,
    /// Generic phone attribute on rejection or cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone_number: Option<String>,
    /// Generic username on rejection or cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

impl std::fmt::Debug for SuggestionIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SuggestionIdentity([redacted])")
    }
}

impl SuggestionIdentity {
    fn read(row: &Node, action: SuggestionAction) -> Option<Self> {
        // 8B8.A00/A0N request UserJid, so a group or device is not a valid hint.
        let phone = |key| {
            address(row, key)
                .ok()
                .filter(|j| j.is_user_like() && !j.is_ad())
                .map(|j| j.to_string())
        };
        // 8B8.A0B/A0O and 8B6.A0J 0124..0188 use Java String.length.
        let username = |key| {
            row.get_attr(key)
                .and_then(AttributeValue::as_text)
                .filter(|text| (3..=35).contains(&text.encode_utf16().count()))
                .map(str::to_owned)
        };
        let mut data = Self::default();
        // 8RN.ABJ 11ea, 130e and 1358. Optional fields never substitute for
        // the required creator. The generic union accepts either field alone.
        if action != SuggestionAction::Cancel {
            data.creator_pn = phone("creator_pn");
            data.creator_username = username("creator_username");
        }
        if action != SuggestionAction::Approve {
            data.phone_number = phone("phone_number");
            data.username = username("username");
        }
        (data.creator_pn.is_some()
            || data.creator_username.is_some()
            || data.phone_number.is_some()
            || data.username.is_some())
        .then_some(data)
    }
}

pub(super) struct Decoded {
    pub(super) errors: BTreeMap<String, Vec<String>>,
    pub(super) identities: BTreeMap<usize, SuggestionIdentity>,
}

fn address(row: &Node, key: &str) -> Result<Jid> {
    match row.get_attr(key) {
        Some(AttributeValue::Jid(jid)) => Ok(jid.clone()),
        Some(AttributeValue::Text(s)) => {
            Jid::parse(s).map_err(|_| invalid("invalid suggestion reply address"))
        }
        _ => Err(invalid("missing suggestion reply address")),
    }
}

fn only<'a>(parent: &'a Node, tag: &str) -> Result<&'a Node> {
    match parent.child_nodes() {
        [child] if child.description == tag => Ok(child),
        _ => Err(invalid("unexpected suggestion reply branch")),
    }
}

pub(super) fn decode(
    expected_id: &str,
    frame_hex: &str,
    action: SuggestionAction,
    targets: &[SuggestionTarget],
) -> Result<Decoded> {
    if expected_id.is_empty() || frame_hex.len() > 65536 {
        return Err(invalid("invalid suggestion reply input"));
    }
    let limits = Limits::default();
    let frame = hex::decode(frame_hex).map_err(|_| invalid("invalid suggestion frame hex"))?;
    let payload =
        unpack_frame_payload(&frame, &limits).map_err(|_| invalid("invalid suggestion frame"))?;
    let iq = Decoder::new(&payload, TokenDictionary::comparison_2_26_37_71(), &limits)
        .decode_node()
        .map_err(|_| invalid("invalid suggestion node"))?;
    if iq.description != "iq"
        || iq.get_attr("type").and_then(AttributeValue::as_text) != Some("result")
        || iq.get_attr("id").and_then(AttributeValue::as_text) != Some(expected_id)
    {
        return Err(invalid("uncorrelated suggestion reply"));
    }
    // 7Oq.<init> 0050..010e and 018e..03ca. This local inspector admits
    // exactly one action and requires complete coverage of the preview.
    let branch = match action {
        SuggestionAction::Approve => "approve",
        SuggestionAction::Reject => "reject",
        SuggestionAction::Cancel => "cancel",
    };
    let rows = only(only(&iq, "sub_group_suggestions_action")?, branch)?.child_nodes();
    if !(1..=1000).contains(&rows.len()) || rows.len() != targets.len() {
        return Err(invalid("incomplete suggestion reply"));
    }
    let mut expected = BTreeMap::new();
    // Keep repeated targets distinct and attach optional attributes only
    // after matching the exact group/creator pair, regardless of wire order.
    for (index, t) in targets.iter().enumerate() {
        expected
            .entry((t.group.clone(), t.creator.clone()))
            .or_insert_with(VecDeque::new)
            .push_back(index);
    }
    let mut identities = BTreeMap::new();
    let mut errors = BTreeMap::new();
    for row in rows {
        if row.description != "sub_group_suggestion" || !matches!(row.content, NodeContent::Empty) {
            return Err(invalid("invalid suggestion reply item"));
        }
        // 8RN.ABJ cases 27/28/30, 8B8.A02 (group) and A07 (user).
        let jid = address(row, "jid")?;
        jid.require_group_id()?;
        let group = jid.to_string();
        let creator = if action == SuggestionAction::Cancel {
            if row.get_attr("creator").is_some() {
                return Err(invalid("unexpected cancellation creator"));
            }
            None
        } else {
            let creator = address(row, "creator")?;
            if !creator.is_user_like() || creator.is_ad() {
                return Err(invalid("invalid suggestion creator"));
            }
            Some(creator.to_string())
        };
        let index = expected
            .get_mut(&(group.clone(), creator))
            .and_then(VecDeque::pop_front)
            .ok_or_else(|| invalid("unselected suggestion reply item"))?;
        if let Some(identity) = SuggestionIdentity::read(row, action) {
            identities.insert(index, identity);
        }
        if let Some(value) = row.get_attr("error") {
            // 6of.A1Z names the attribute. 8ST..8SX add four approval-only
            // alternatives to 8B8.A08's 404. Never infer success on unknowns.
            let code = match value.as_text() {
                Some("404") => "404",
                Some(code @ ("409" | "419" | "433" | "500"))
                    if action == SuggestionAction::Approve =>
                {
                    code
                }
                _ => return Err(invalid("unknown suggestion reply error")),
            };
            errors
                .entry(group)
                .or_insert_with(Vec::new)
                .push(code.to_owned());
        }
    }
    Ok(Decoded { errors, identities })
}

#[cfg(test)]
mod tests {
    use super::super::SuggestionResult;
    use super::*;
    use crate::binary::Encoder;

    fn frame(branch: &str, rows: Vec<Node>) -> String {
        let node = Node::new("iq")
            .attr("id", "test")
            .attr("type", "result")
            .children(vec![
                Node::new("sub_group_suggestions_action")
                    .children(vec![Node::new(branch).children(rows)]),
            ]);
        hex::encode(
            Encoder::new(TokenDictionary::comparison_2_26_37_71())
                .encode(&node)
                .unwrap(),
        )
    }

    fn row(id: &str) -> Node {
        Node::new("sub_group_suggestion").attr("jid", Jid::parse(id).unwrap())
    }

    fn target(id: &str, creator: Option<&str>) -> SuggestionTarget {
        SuggestionTarget {
            group: id.into(),
            creator: creator.map(str::to_owned),
        }
    }

    #[test]
    fn suggestion_reply_matches_metadata_by_target_and_redacts_private_values() {
        let targets = [
            target("901@g.us", Some("101@lid")),
            target("901@g.us", Some("102@lid")),
        ];
        let frame_hex = frame(
            "reject",
            vec![
                row("901@g.us")
                    .attr("creator", "102@lid")
                    .attr("creator_pn", Jid::parse("123@s.whatsapp.net").unwrap())
                    .attr("creator_username", "private_creator")
                    .attr("phone_number", "456@s.whatsapp.net")
                    .attr("username", "private_user")
                    .attr("error", "404"),
                row("901@g.us")
                    .attr("creator", "101@lid")
                    .attr("username", "ab")
                    .attr("creator_pn", "901@g.us"),
            ],
        );
        let input = SuggestionResult::Iq {
            expected_id: "test".into(),
            frame_hex,
        };
        let result = input.project(SuggestionAction::Reject, &targets).unwrap();
        assert_eq!(result.identities.len(), 1);
        let identity = &result.identities[&1];
        assert_eq!(
            serde_json::to_value(identity).unwrap(),
            serde_json::json!({
            "creator_pn":"123@s.whatsapp.net","creator_username":"private_creator",
            "phone_number":"456@s.whatsapp.net","username":"private_user"})
        );
        assert_eq!(result.failed, 1);
        let debug = format!("{identity:?} {result:?}");
        assert!(!debug.contains("private") && !debug.contains('@'));
    }

    #[test]
    fn suggestion_reply_username_bounds_are_utf16_and_action_specific() {
        let name = "😀".repeat(17) + "a";
        let item = row("901@g.us")
            .attr("creator_username", name.clone())
            .attr("username", "a😀");
        let approved = SuggestionIdentity::read(&item, SuggestionAction::Approve).unwrap();
        assert_eq!(approved.creator_username.as_deref(), Some(name.as_str()));
        assert!(approved.username.is_none());
        let cancelled = SuggestionIdentity::read(&item, SuggestionAction::Cancel).unwrap();
        assert!(cancelled.creator_username.is_none());
        assert_eq!(cancelled.username.as_deref(), Some("a😀"));
        let invalid = row("901@g.us")
            .attr("creator_username", "😀".repeat(18))
            .attr("username", "😀");
        assert!(SuggestionIdentity::read(&invalid, SuggestionAction::Reject).is_none());
        let wire = frame(
            "approve",
            vec![row("901@g.us").attr("creator_pn", "101@lid")],
        );
        assert!(
            decode(
                "test",
                &wire,
                SuggestionAction::Approve,
                &[target("901@g.us", Some("101@lid"))]
            )
            .is_err()
        );
    }

    #[test]
    fn suggestion_reply_duplicate_cancellations_keep_distinct_optional_fields() {
        let wire = frame(
            "cancel",
            vec![
                row("901@g.us").attr("phone_number", "100@s.whatsapp.net"),
                row("901@g.us").attr("username", "second"),
            ],
        );
        let decoded = decode(
            "test",
            &wire,
            SuggestionAction::Cancel,
            &[target("901@g.us", None), target("901@g.us", None)],
        )
        .unwrap();
        assert_eq!(
            decoded.identities[&0].phone_number.as_deref(),
            Some("100@s.whatsapp.net")
        );
        assert_eq!(decoded.identities[&1].username.as_deref(), Some("second"));
        assert!(decoded.errors.is_empty());
    }

    #[test]
    fn suggestion_reply_mixed_approval_errors_survive_binary_decode() {
        let targets = [
            target("901@g.us", Some("101@lid")),
            target("902@g.us", Some("102@lid")),
        ];
        for code in ["404", "409", "419", "433", "500"] {
            let wire = frame(
                "approve",
                vec![
                    row("902@g.us")
                        .attr("creator", "102@lid")
                        .attr("error", code),
                    row("901@g.us").attr("creator", Jid::parse("101@lid").unwrap()),
                ],
            );
            let input = SuggestionResult::Iq {
                expected_id: "test".into(),
                frame_hex: wire.clone(),
            };
            assert!(!format!("{input:?}").contains(&wire));
            let result = input.project(SuggestionAction::Approve, &targets).unwrap();
            assert_eq!(result.settled["901@g.us"], 2);
            assert_eq!(result.settled["902@g.us"], 5);
            assert_eq!(result.errors["902@g.us"], [code]);
        }
    }

    #[test]
    fn suggestion_reply_rejects_wrong_actions_creators_and_incomplete_sets() {
        let targets = [target("901@g.us", Some("101@lid"))];
        let reject = |v: &str| decode("test", v, SuggestionAction::Reject, &targets);
        let valid = || row("901@g.us").attr("creator", "101@lid");
        let wire = frame("reject", vec![valid().attr("error", "404")]);
        assert_eq!(reject(&wire).unwrap().errors["901@g.us"], ["404"]);
        assert!(decode("other", &wire, SuggestionAction::Reject, &targets).is_err());
        assert!(reject(&frame("approve", vec![valid()])).is_err());
        assert!(reject(&frame("reject", vec![valid().attr("error", "409")])).is_err());
        assert!(
            reject(&frame(
                "reject",
                vec![row("901@g.us").attr("creator", "102@lid")]
            ))
            .is_err()
        );
        assert!(reject(&frame("reject", vec![row("901@g.us")])).is_err());
        assert!(reject(&frame("reject", vec![])).is_err());
        assert!(reject("ff").is_err());
        assert!(reject(&(wire + "00")).is_err());
    }

    #[test]
    fn suggestion_reply_cancel_preserves_multiplicity() {
        let targets = [target("901@g.us", None), target("902@g.us", None)];
        let cancel = |rows| {
            decode(
                "test",
                &frame("cancel", rows),
                SuggestionAction::Cancel,
                &targets,
            )
        };
        assert!(cancel(vec![row("901@g.us"), row("901@g.us")]).is_err());
        assert!(cancel(vec![row("901@g.us")]).is_err());
        assert!(
            cancel(vec![row("901@g.us"), row("902@g.us")])
                .unwrap()
                .errors
                .is_empty()
        );
        assert!(cancel(vec![row("901@g.us"), row("902@g.us").attr("error", "999")]).is_err());
    }
}
