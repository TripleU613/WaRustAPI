//! Offline, correlated subset of Android 2.26.43.72 7Oq and 8RN.ABJ.
use super::{Jid, Result, SuggestionAction, SuggestionTarget, invalid};
use crate::{
    binary::{AttributeValue, Decoder, Node, NodeContent, TokenDictionary, unpack_frame_payload},
    profile::Limits,
};
use std::collections::BTreeMap;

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
) -> Result<BTreeMap<String, Vec<String>>> {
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
    for t in targets {
        *expected
            .entry((t.group.clone(), t.creator.clone()))
            .or_insert(0usize) += 1;
    }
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
        let count = expected
            .get_mut(&(group.clone(), creator))
            .filter(|n| **n > 0)
            .ok_or_else(|| invalid("unselected suggestion reply item"))?;
        *count -= 1;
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
    Ok(errors)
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
        assert_eq!(reject(&wire).unwrap()["901@g.us"], ["404"]);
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
                .is_empty()
        );
        assert!(cancel(vec![row("901@g.us"), row("902@g.us").attr("error", "999")]).is_err());
    }
}
