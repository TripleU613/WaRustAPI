//! Offline Android 2.26.43.72 newsletter status response pages.
//! The caller must supply the matching job context. No contact lookup,
//! picture retrieval, inbox mutation or network access occurs here.
use super::reactions::newsletter_answer_text;
use crate::{
    Error, Result,
    binary::{AttributeValue, Node, NodeContent},
    model::jid::{Jid, Server},
};

/// Job filter from the LX/7e1 static initializer. None means an unfiltered page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// CONTACTS.
    Contacts,
    /// REPLIED. Android treats the filter as proof of a reply.
    Replied,
    /// STARRED. Android still checks the row's flag.
    Starred,
}

/// Private result for a single job callback, preserving wire order.
pub struct Page {
    /// Job's newsletter.
    pub newsletter: Jid,
    /// Job's question status server ID, separate from each response.
    pub parent_server_id: i64,
    /// Whether this was a continuation request. Does not imply more pages.
    pub is_next_page: bool,
    /// Valid responses, in original order.
    pub answers: Vec<Answer>,
    /// Number of question_response children omitted locally.
    pub skipped: usize,
}

/// Private projection of LX/81P. Sender metadata is untrusted.
pub struct Answer {
    /// Status ID attribute.
    pub message_id: String,
    /// Status server ID attribute.
    pub status_server_id: i64,
    /// Opaque meta.response_server_id, including leading zeros.
    pub response_server_id: String,
    /// Status timestamp in milliseconds.
    pub timestamp_ms: i64,
    /// True only for literal is_sender="true".
    pub from_me: bool,
    /// Optional user identity from sender.lid, with no contact resolution.
    pub sender: Option<Jid>,
    /// Sender-supplied display label.
    pub notify_name: Option<String>,
    /// A nonempty picture path was present. The path itself is discarded.
    pub has_picture: bool,
    /// Private DiW.105 text.
    pub text: String,
    /// Replied filter or one reply marker.
    pub replied: bool,
    /// One star marker.
    pub starred: bool,
}
impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Page")
            .field("answers", &self.answers.len())
            .field("skipped", &self.skipped)
            .finish_non_exhaustive()
    }
}
impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Answer([redacted])")
    }
}

fn single<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    let mut it = node.child_nodes().iter().filter(|n| n.description == name);
    let child = it.next()?;
    it.next().is_none().then_some(child)
}
fn attr<'a>(node: &'a Node, name: &str) -> Option<&'a AttributeValue> {
    let mut it = node.attributes.iter().filter(|a| a.name == name);
    let value = &it.next()?.value;
    it.next().is_none().then_some(value)
}
fn text<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    attr(node, name)?.as_text()
}
fn jid(node: &Node, name: &str) -> Option<Jid> {
    match attr(node, name)? {
        AttributeValue::Jid(j) => Some(j.clone()),
        AttributeValue::Text(s) => Jid::parse(s).ok(),
        AttributeValue::Bytes(_) => None,
    }
}
fn server_id(node: &Node) -> Option<i64> {
    // 8B6.A06 and 8TV.ABJ case 42, 0326..035c.
    let n = text(node, "server_id")?.parse().ok()?;
    (99..=0x7fffe4a7).contains(&n).then_some(n)
}

/// Decode a result IQ for one known job. Mismatched job context or an
/// oversized page fails the page. Bad individual responses are skipped.
pub fn decode_page(
    iq: &Node,
    request_id: &str,
    newsletter: &Jid,
    parent_server_id: i64,
    filter: Option<Filter>,
    is_next_page: bool,
) -> Result<Page> {
    let invalid = || Error::invalid("newsletter_answers", "invalid or mismatched response page");
    // 7On.<init> 0032..0132. Also bind the caller's parent and newsletter.
    if iq.description != "iq"
        || request_id.is_empty()
        || text(iq, "id") != Some(request_id)
        || text(iq, "type") != Some("result")
        || newsletter.server != Server::Newsletter
        || newsletter.user.is_empty()
        || newsletter.is_ad()
        || jid(iq, "from").as_ref() != Some(newsletter)
    {
        return Err(invalid());
    }
    let list = single(iq, "question_responses").ok_or_else(invalid)?;
    if text(list, "type") != Some("status")
        || server_id(list) != Some(parent_server_id)
        || !matches!(list.content, NodeContent::Empty | NodeContent::Children(_))
    {
        return Err(invalid());
    }
    let mut answers = Vec::new();
    let mut skipped = 0;
    for (i, n) in list
        .child_nodes()
        .iter()
        .filter(|n| n.description == "question_response")
        .enumerate()
    {
        // 7On.<init> 0154..016a passes 0..=300. Locally count even
        // malformed rows before decoding to limit work per result.
        if i >= 300 {
            return Err(invalid());
        }
        if let Some(a) = answer(n, filter) {
            answers.push(a);
        } else {
            skipped += 1;
        }
    }
    Ok(Page {
        newsletter: newsletter.clone(),
        parent_server_id,
        is_next_page,
        answers,
        skipped,
    })
}

fn answer(row: &Node, filter: Option<Filter>) -> Option<Answer> {
    // 8TV.ABJ case 42, 01fa..056e. 8B9.A0L and A02 select status text.
    let status = single(row, "status")?;
    let meta = single(status, "meta")?;
    let sender = single(row, "sender")?;
    let id = text(status, "id")?;
    let response = text(meta, "response_server_id")?;
    if id.is_empty()
        || text(status, "type")? != "text"
        || text(meta, "interaction_type")? != "question_response"
        || !(1..=128).contains(&response.encode_utf16().count())
    {
        return None;
    }
    let seconds: i64 = text(status, "t")?.parse().ok()?;
    // 6oj.A0t and A0u. 7Og.A00 0092..00a0 converts seconds to ms.
    if !(0x5e0c5180..=0xf486c780).contains(&seconds) {
        return None;
    }
    let payload = match &single(status, "plaintext")?.content {
        NodeContent::Bytes(b) => b.as_ref(),
        NodeContent::Text(s) => s.as_bytes(),
        _ => return None,
    };
    let body = newsletter_answer_text(payload)?;
    // 8B9.A0Q and 7Og.A00 00ee..0106. Missing identity allows an
    // anonymous response. Do not retain or dereference the direct path.
    let path = text(single(sender, "picture")?, "direct_path")?;
    if path.encode_utf16().count() > 4096 {
        return None;
    }
    let notify_name = text(sender, "notify_name")
        .filter(|s| (1..=1024).contains(&s.encode_utf16().count()))
        .map(str::to_owned);
    let flags = single(row, "flags");
    let marked = |name| flags.and_then(|f| single(f, name)).is_some();
    Some(Answer {
        message_id: id.into(),
        status_server_id: server_id(status)?,
        response_server_id: response.into(),
        timestamp_ms: seconds * 1000,
        from_me: text(status, "is_sender") == Some("true"),
        sender: jid(sender, "lid").filter(|j| j.is_user_like() && !j.is_ad()),
        notify_name,
        has_picture: !path.is_empty(),
        text: body,
        // 7Og.A00 0182..01c6 and 7e1.A03. Only REPLIED forces a flag.
        replied: filter == Some(Filter::Replied) || marked("replied"),
        starred: marked("starred"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binary::{Decoder, Encoder, TokenDictionary};

    fn channel() -> Jid {
        Jid::parse("123@newsletter").unwrap()
    }
    fn iq(rows: Vec<Node>) -> Node {
        Node::new("iq")
            .attr("id", "request")
            .attr("type", "result")
            .attr("from", channel())
            .children(vec![
                Node::new("question_responses")
                    .attr("server_id", "321")
                    .attr("type", "status")
                    .children(rows),
            ])
    }
    fn row(response: &str, bytes: &'static [u8], flags: Vec<Node>) -> Node {
        Node::new("question_response").children(vec![
            Node::new("status")
                .attr("id", "private-id")
                .attr("server_id", "456")
                .attr("t", "1800000001")
                .attr("type", "text")
                .attr("is_sender", "true")
                .children(vec![
                    Node::new("plaintext").bytes(bytes),
                    Node::new("meta")
                        .attr("interaction_type", "question_response")
                        .attr("response_server_id", response),
                ]),
            Node::new("sender")
                .attr("lid", Jid::parse("55@lid").unwrap())
                .attr("notify_name", "private-name")
                .children(vec![
                    Node::new("picture").attr("direct_path", "/private-path"),
                ]),
            Node::new("flags").children(flags),
        ])
    }
    fn read(iq: &Node, filter: Option<Filter>) -> Result<Page> {
        decode_page(iq, "request", &channel(), 321, filter, true)
    }
    const A: &[u8] = b"\xca\x06\x03\x12\x01A";
    #[test]
    fn newsletter_answers_binary_page() {
        let input = iq(vec![
            row("007", A, vec![Node::new("starred")]),
            row("bad", b"broken", vec![]),
            row("008", A, vec![Node::new("replied")]),
        ]);
        let dict = TokenDictionary::comparison_2_26_37_71();
        let bytes = Encoder::new(dict).encode(&input).unwrap();
        let decoded = Decoder::new(&bytes[1..], dict, &Default::default())
            .decode_node()
            .unwrap();
        let p = read(&decoded, None).unwrap();
        assert_eq!(
            (p.parent_server_id, p.skipped, p.answers.len()),
            (321, 1, 2)
        );
        assert!(p.is_next_page);
        let a = &p.answers[0];
        assert_eq!(a.response_server_id, "007");
        assert_eq!(a.status_server_id, 456);
        assert_eq!(a.message_id, "private-id");
        assert_eq!(a.timestamp_ms, 1800000001000);
        assert_eq!(a.text, "A");
        assert_eq!(a.notify_name.as_deref(), Some("private-name"));
        assert_eq!(a.sender.as_ref().unwrap().to_string(), "55@lid");
        assert!(a.from_me && a.has_picture && a.starred && !a.replied);
        assert_eq!(p.answers[1].response_server_id, "008");
        assert!(p.answers[1].replied && !p.answers[1].starred);
        let debug = format!("{p:?} {a:?}");
        for secret in ["private", "007", "55@lid", "newsletter", "321"] {
            assert!(!debug.contains(secret));
        }
    }
    #[test]
    fn newsletter_answers_filter_and_unknown_sender() {
        let mut r = row("id", A, vec![]);
        let NodeContent::Children(nodes) = &mut r.content else {
            panic!()
        };
        nodes[1] = Node::new("sender").children(vec![Node::new("picture").attr("direct_path", "")]);
        nodes[0].attributes.retain(|a| a.name != "is_sender");
        let input = iq(vec![r]);
        for f in [
            None,
            Some(Filter::Replied),
            Some(Filter::Starred),
            Some(Filter::Contacts),
        ] {
            let p = read(&input, f).unwrap();
            let a = &p.answers[0];
            assert_eq!(a.replied, f == Some(Filter::Replied));
            assert!(!a.starred && !a.from_me && !a.has_picture);
            assert!(a.sender.is_none() && a.notify_name.is_none());
        }
    }
    #[test]
    fn newsletter_answers_reject_mismatch_and_bound_rows() {
        let empty = iq(vec![]);
        assert!(read(&empty, None).unwrap().answers.is_empty());
        assert!(decode_page(&empty, "other", &channel(), 321, None, false).is_err());
        assert!(decode_page(&empty, "request", &channel(), 322, None, false).is_err());
        assert!(
            decode_page(
                &empty,
                "request",
                &Jid::parse("456@newsletter").unwrap(),
                321,
                None,
                false
            )
            .is_err()
        );
        let mut ambiguous = empty;
        ambiguous.attributes.push(ambiguous.attributes[0].clone());
        assert!(read(&ambiguous, None).is_err());
        let r = row("id", A, vec![]);
        assert_eq!(
            read(&iq(vec![r.clone(); 300]), None).unwrap().answers.len(),
            300
        );
        assert!(read(&iq(vec![r; 301]), None).is_err());
        let mut duplicate = row("x", A, vec![]);
        let NodeContent::Children(children) = &mut duplicate.content else {
            panic!()
        };
        children.push(children[0].clone());
        let page = read(
            &iq(vec![
                duplicate,
                row(&"😀".repeat(64), A, vec![]),
                row(&"😀".repeat(65), A, vec![]),
            ]),
            None,
        )
        .unwrap();
        assert_eq!((page.answers.len(), page.skipped), (1, 2));
    }
}
