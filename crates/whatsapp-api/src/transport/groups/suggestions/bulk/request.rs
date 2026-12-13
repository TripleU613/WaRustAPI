//! Local binary fixtures for the Android 2.26.43.72 Dzb/Dyu constructors.
use super::{Jid, Result, SuggestionAction, SuggestionTarget, invalid};
use crate::binary::{Encoder, Node, TokenDictionary};
use serde::Serialize;

/// An unencrypted comparison-codec payload. Private JSON includes the flag byte.
#[derive(Serialize)]
pub struct SuggestionRequest {
    /// Encoded length including flags.
    pub bytes: usize,
    /// Private hexadecimal payload. Never logged by Debug.
    pub frame_hex: String,
}

impl std::fmt::Debug for SuggestionRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SuggestionRequest")
            .field("bytes", &self.bytes)
            .finish_non_exhaustive()
    }
}

impl SuggestionAction {
    pub(super) fn tag(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Cancel => "cancel",
        }
    }
}

pub(super) fn encode(
    parent: &Jid,
    id: &str,
    action: SuggestionAction,
    targets: &[SuggestionTarget],
) -> Result<SuggestionRequest> {
    parent.require_group_id()?;
    // Dyu(List,int) supplies 1..1000 to 0Tk.A07 on each branch.
    if !(1..=1000).contains(&targets.len()) || id.is_empty() {
        return Err(invalid("invalid suggestion request size or ID"));
    }
    let mut items = Vec::with_capacity(targets.len());
    for target in targets {
        let group = Jid::parse(&target.group).map_err(|_| invalid("invalid suggestion group"))?;
        group.require_group_id()?;
        // Dyu(group,user,int) 002e..003a and 006a..0076 write creator
        // before jid. Dyu(group,int) 001e..0030 only writes jid.
        let mut item = Node::new("sub_group_suggestion");
        match (action, target.creator.as_deref()) {
            (SuggestionAction::Cancel, None) => {}
            (SuggestionAction::Approve | SuggestionAction::Reject, Some(raw)) => {
                let creator = Jid::parse(raw).map_err(|_| invalid("invalid suggestion creator"))?;
                if !creator.is_user_like() || creator.is_ad() {
                    return Err(invalid("invalid suggestion creator"));
                }
                item = item.attr("creator", creator);
            }
            _ => return Err(invalid("wrong suggestion creator shape")),
        }
        items.push(item.attr("jid", group));
    }
    // Dzb(group,Dyu,Dyu,Dyu,String), DBi.A0h then B23.A0e.
    let branch = Node::new(action.tag()).children(items);
    let iq = Node::new("iq")
        .attr("xmlns", "w:g2")
        .attr("type", "set")
        .attr("to", parent.clone())
        .attr("id", id)
        .children(vec![
            Node::new("sub_group_suggestions_action").children(vec![branch]),
        ]);
    let bytes = Encoder::new(TokenDictionary::comparison_2_26_37_71())
        .encode(&iq)
        .map_err(|_| invalid("cannot encode suggestion preview"))?;
    Ok(SuggestionRequest {
        bytes: bytes.len(),
        frame_hex: hex::encode(bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        binary::{Decoder, unpack_frame_payload},
        profile::Limits,
    };
    fn target(group: &str, creator: Option<&str>) -> SuggestionTarget {
        SuggestionTarget {
            group: group.into(),
            creator: creator.map(str::to_owned),
        }
    }
    fn decode(request: &SuggestionRequest) -> Node {
        let frame = hex::decode(&request.frame_hex).unwrap();
        assert_eq!(request.bytes, frame.len());
        assert!(!format!("{request:?}").contains(&request.frame_hex));
        let limits = Limits::default();
        let data = unpack_frame_payload(&frame, &limits).unwrap();
        Decoder::new(&data, TokenDictionary::comparison_2_26_37_71(), &limits)
            .decode_node()
            .unwrap()
    }
    #[test]
    fn suggestion_request_preserves_typed_addresses_order_and_duplicate_groups() {
        let parent = Jid::parse("901@g.us").unwrap();
        for (action, tag) in [
            (SuggestionAction::Approve, "approve"),
            (SuggestionAction::Reject, "reject"),
            (SuggestionAction::Cancel, "cancel"),
        ] {
            let mut targets = Vec::new();
            let mut expected = Vec::new();
            for user in ["100@lid", "101@s.whatsapp.net"] {
                let mut item = Node::new("sub_group_suggestion");
                if tag != "cancel" {
                    item = item.attr("creator", Jid::parse(user).unwrap());
                }
                expected.push(item.attr("jid", Jid::parse("902@g.us").unwrap()));
                targets.push(target("902@g.us", (tag != "cancel").then_some(user)));
            }
            let request = encode(&parent, "probe", action, &targets).unwrap();
            let node = decode(&request);
            assert_eq!(
                node,
                Node::new("iq")
                    .attr("xmlns", "w:g2")
                    .attr("type", "set")
                    .attr("to", parent.clone())
                    .attr("id", "probe")
                    .children(vec![
                        Node::new("sub_group_suggestions_action")
                            .children(vec![Node::new(tag).children(expected)])
                    ])
            );
        }
    }
    #[test]
    fn suggestion_request_rejects_wrong_shape_and_enforces_list_bounds() {
        let parent = Jid::parse("901@g.us").unwrap();
        let cancel = |targets: &[SuggestionTarget]| {
            encode(&parent, "test", SuggestionAction::Cancel, targets)
        };
        assert!(cancel(&[]).is_err());
        let mut list: Vec<_> = (0..1000).map(|_| target("902@g.us", None)).collect();
        assert!(cancel(&list).is_ok());
        list.push(target("902@g.us", None));
        assert!(cancel(&list).is_err());
        assert!(cancel(&[target("902@g.us", Some("100@lid"))]).is_err());
        assert!(cancel(&[target("100@lid", None)]).is_err());
        for bad in [None, Some("902@g.us"), Some("100:2@lid")] {
            assert!(
                encode(
                    &parent,
                    "id",
                    SuggestionAction::Reject,
                    &[target("902@g.us", bad)]
                )
                .is_err()
            );
        }
    }
}
