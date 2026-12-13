//! Android 2.26.43.72 FOy.CR7 and FOy.A01, ordinary full-content branch.
use super::{MessageContent, Node, SharedContext, buttons, calendar};
use crate::model::{
    jid::Jid,
    poll_results::{AndroidPoll, AndroidPollOption},
};
use prost::Message;
use std::collections::HashSet;

// DiW fields from FOy.CR7. V4 wraps DXv.message -> DiW.pollCreationMessage.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "49")]
    v1: Option<Creation>,
    #[prost(message, optional, tag = "60")]
    v2: Option<Creation>,
    #[prost(message, optional, tag = "64")]
    v3: Option<Creation>,
    #[prost(message, optional, tag = "93")]
    v4: Option<Wrapper>,
    #[prost(message, optional, tag = "111")]
    v5: Option<Creation>,
    #[prost(message, optional, tag = "119")]
    v6: Option<Creation>,
}
#[derive(Message)]
struct Wrapper {
    #[prost(bytes, optional, tag = "1")]
    message: Option<Vec<u8>>,
}
// DhK.dynamicMethod 00ba. Never copy encKey into event metadata.
#[derive(Message)]
struct Creation {
    #[prost(string, tag = "2")]
    name: String,
    #[prost(message, repeated, tag = "3")]
    options: Vec<Choice>,
    #[prost(uint32, optional, tag = "4")]
    count: Option<u32>,
    #[prost(message, optional, tag = "5")]
    context: Option<SharedContext>,
    #[prost(int32, optional, tag = "6")]
    content: Option<i32>,
    #[prost(int32, optional, tag = "7")]
    kind: Option<i32>,
    #[prost(message, optional, tag = "8")]
    answer: Option<Choice>,
    #[prost(int64, optional, tag = "9")]
    end: Option<i64>,
    #[prost(bool, optional, tag = "10")]
    hidden: Option<bool>,
    #[prost(bool, optional, tag = "11")]
    add: Option<bool>,
}
// Db9.dynamicMethod 0048.
#[derive(Message)]
pub(super) struct Choice {
    #[prost(string, tag = "1")]
    pub(super) name: String,
    #[prost(string, optional, tag = "2")]
    pub(super) hash: Option<String>,
}

fn creation(payload: &[u8]) -> Option<(u8, Creation)> {
    let fields = crate::signal::direct::payload_fields(payload).ok()?;
    let tag = match fields.as_slice() {
        [t] | [35, t] | [t, 35] => *t,
        _ => return None,
    };
    let e = Envelope::decode(payload).ok()?;
    let (version, p) = match tag {
        49 => (1, e.v1?),
        60 => (2, e.v2?),
        64 => (3, e.v3?),
        93 => {
            let raw = e.v4?.message?;
            let inner = crate::signal::direct::payload_fields(&raw).ok()?;
            if !matches!(inner.as_slice(), [49] | [35, 49] | [49, 35]) {
                return None;
            }
            (4, Envelope::decode(raw.as_slice()).ok()?.v1?)
        }
        111 => (5, e.v5?),
        119 => (6, e.v6?),
        _ => return None,
    };
    Some((version, p))
}

fn parse(payload: &[u8]) -> Option<(AndroidPoll, Option<SharedContext>)> {
    let (version, p) = creation(payload)?;
    project(version, p)
}

fn project(version: u8, p: Creation) -> Option<(AndroidPoll, Option<SharedContext>)> {
    let count = p.count?;
    // FOy.A01 0058, 012e..014a and 0338..0370. Java UTF-16 length and
    // the upper bound for setting 0x580, outside the special 0x9415 branch.
    if !(1..=5000).contains(&p.name.encode_utf16().count())
        || !(2..=12).contains(&p.options.len())
        || count as usize > p.options.len()
    {
        return None;
    }
    let quiz = p.kind == Some(1);
    let answer = if quiz {
        Some(p.answer.as_ref()?.name.as_str())
    } else {
        None
    };
    let mut seen = HashSet::new();
    let mut options = Vec::with_capacity(p.options.len());
    for choice in p.options {
        // FOy.A01 0264..0296. Use the stricter trimmed duplicate check (0x649e).
        if !(1..=2500).contains(&choice.name.encode_utf16().count())
            || !seen.insert(calendar::trimmed(choice.name.clone()))
        {
            return None;
        }
        let correct = answer == Some(choice.name.as_str());
        options.push(AndroidPollOption {
            name: choice.name,
            hash: choice.hash.filter(|s| !s.is_empty()),
            correct,
        });
    }
    if quiz && !options.iter().any(|o| o.correct) {
        return None;
    }
    Some((
        AndroidPoll {
            version,
            name: p.name,
            options,
            selectable_count: count,
            images: p.content == Some(2),
            quiz,
            end_time_ms: p.end,
            hide_participant_name: p.hidden,
            allow_add_option: p.add,
        },
        p.context,
    ))
}

pub(in crate::transport) struct VoteParent {
    pub edit: Option<(String, [u8; 32])>,
    pub name: String,
    pub secret: [u8; 32],
    pub options: Vec<String>,
    pub end: Option<i64>,
    pub selectable_count: u32,
    pub addable: bool,
    pub quiz_or_image: bool,
}

pub(in crate::transport) fn vote_parent(
    tx: &super::WriteTx<'_>,
    plain: &[u8],
    saved: &serde_json::Value,
    chat: &super::ChatId,
    creator: &Jid,
    id: &super::MessageId,
) -> crate::Result<Option<VoteParent>> {
    let Some(mut parent) = decoded_parent(plain) else {
        return Ok(None);
    };
    let originals = parent.options.len();
    if parent.addable {
        crate::store::poll::PollCheckpoint::extend_vote_options(
            tx,
            chat,
            &creator.to_non_ad().to_string(),
            id,
            &mut parent.options,
        )?;
    }
    filter_originals(saved, originals, &mut parent.options)?;
    Ok(Some(parent))
}

// 16C.A00 0b4e..0c16 retains original rows by membership in the edit
// and leaves additions intact. Resolve additions against the full sequence first.
pub(in crate::transport) fn filter_originals(
    saved: &serde_json::Value,
    originals: usize,
    options: &mut Vec<String>,
) -> crate::Result<Vec<usize>> {
    let indices = retained_indices(saved, originals)?;
    let mut position = 0;
    options.retain(|_| {
        let keep = position >= originals || indices.contains(&position);
        position += 1;
        keep
    });
    Ok(indices)
}

pub(super) fn retained_indices(
    saved: &serde_json::Value,
    originals: usize,
) -> crate::Result<Vec<usize>> {
    let Some(value) = saved["poll_edit"].get("retained") else {
        return Ok((0..originals).collect());
    };
    let invalid = || crate::Error::invalid("poll", "invalid retained original rows");
    let indices: Vec<usize> = serde_json::from_value(value.clone()).map_err(|_| invalid())?;
    if indices.len() < 2
        || indices.iter().any(|i| *i >= originals)
        || indices.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(invalid());
    }
    Ok(indices)
}

pub(in crate::transport) fn decoded_parent(plain: &[u8]) -> Option<VoteParent> {
    if let Some(poll) = super::super::polls::decode_poll(plain) {
        return Some(VoteParent {
            edit: None,
            name: poll.name,
            secret: poll.secret?,
            options: poll.options,
            end: None,
            selectable_count: poll.selectable_count,
            addable: false,
            quiz_or_image: false,
        });
    }
    extended_vote_parent(plain)
}

// FOy.A01 023c..02d6 builds F1C from the name and stores Db9.optionHash
// separately in A08. Only the name supplies the vote digest in A02.
fn named_choice(raw: &[u8]) -> bool {
    crate::signal::direct::payload_fields(raw)
        .is_ok_and(|fields| matches!(fields.as_slice(), [1] | [1, 2] | [2, 1]))
}

/// Accept full text and image parents with an unambiguous message secret.
/// FOy.A01 0388..03de keeps explicit zero distinct from absent endTime.
pub(super) fn extended_vote_parent(payload: &[u8]) -> Option<VoteParent> {
    use super::context::{field, repeated, root};
    let tag = root(payload)?;
    let raw = match tag {
        49 | 60 | 64 | 111 | 119 => field(payload, tag)?,
        // FOy.CR7 (2.26.43.72) follows DXv.message to DiW field 49.
        // Require one outer secret source and no second inner context.
        93 => {
            let inner = super::context::unwrap(payload)?;
            if crate::signal::direct::payload_fields(inner)
                .ok()?
                .as_slice()
                != [49]
            {
                return None;
            }
            field(inner, 49)?
        }
        _ => return None,
    };
    let fields = crate::signal::direct::payload_fields(raw).ok()?;
    if fields.iter().any(|n| !matches!(n, 2..=4 | 6..=11))
        || [6, 7, 8, 9, 10, 11]
            .iter()
            .any(|n| fields.iter().filter(|f| *f == n).count() > 1)
        || [2, 4]
            .iter()
            .any(|n| fields.iter().filter(|f| *f == n).count() != 1)
    {
        return None;
    }
    for choice in repeated(raw, 3, 13)? {
        if !named_choice(choice) {
            return None;
        }
    }
    // EAO.TEXT = 1, EAO.IMAGE = 2, E9n.POLL = 0, E9n.QUIZ = 1 (2.26.43.72).
    // FOy.A01 checks the declared answer. Dji.A01 and 0ft.A04 use
    // the option list and selection limit for the actual vote.
    let (version, p) = creation(payload)?;
    let quiz = p.kind == Some(1);
    if !matches!(p.content, None | Some(1 | 2))
        || !matches!(p.kind, None | Some(0 | 1))
        || p.hidden == Some(true)
        || p.answer.is_some() != quiz
        || ((quiz || p.content == Some(2)) && p.add == Some(true))
        || (quiz && !named_choice(field(raw, 8)?))
    {
        return None;
    }
    let (poll, _) = project(version, p)?;
    let secret = field(field(payload, 35)?, 3)?.try_into().ok()?;
    let addable = poll.allow_add_option == Some(true);
    Some(VoteParent {
        edit: None,
        name: poll.name,
        secret,
        options: poll.options.into_iter().map(|o| o.name).collect(),
        selectable_count: poll.selectable_count,
        end: poll.end_time_ms,
        addable,
        quiz_or_image: poll.quiz || poll.images,
    })
}

/// A locally created text poll uses the ordinary V3 schema. No secret
/// from an edit may replace the original outbox reservation.
pub(super) fn local_question_edit(parent: &MessageContent, replacement: &[u8]) -> bool {
    let MessageContent::Poll {
        options,
        selectable_count,
        ..
    } = parent
    else {
        return false;
    };
    editable_poll(replacement).is_some_and(|poll| {
        poll.version == 3
            && poll.selectable_count == *selectable_count
            && poll.end_time_ms.is_none()
            && poll.allow_add_option.is_none()
            && poll.options.iter().all(|o| o.hash.is_none())
            && poll.options.iter().map(|o| &o.name).eq(options)
    })
}

fn editable_poll(payload: &[u8]) -> Option<AndroidPoll> {
    let (poll, context) = parse(payload)?;
    if context.is_some() || poll.images || poll.quiz || poll.hide_participant_name == Some(true) {
        return None;
    }
    let tag = super::context::root(payload)?;
    let mut body = super::context::field(payload, tag)?;
    if tag == 93 {
        body = super::context::field(super::context::field(body, 1)?, 49)?;
    }
    let fields = crate::signal::direct::payload_fields(body).ok()?;
    if fields.iter().any(|f| !matches!(f,2..=4|6|7|9..=11))
        || [2, 4, 6, 7, 9, 10, 11]
            .iter()
            .any(|n| fields.iter().filter(|f| *f == n).count() > 1)
        || !super::context::repeated(body, 3, 13)?
            .into_iter()
            .all(named_choice)
    {
        return None;
    }
    Some(poll)
}

pub(super) struct PeerEdit {
    pub name: String,
    pub originals: usize,
    pub retained: Vec<usize>,
}

// 16C.A00 0b12..0c16 copies the question and filters original rows.
// EYm.A00 consumes retained originals in order. Require exact names and
// hashes here so the event never renames an option or changes its digest.
pub(super) fn peer_edit(parent: &[u8], replacement: &[u8], time: i64) -> Option<PeerEdit> {
    let mut original = editable_poll(parent)?;
    let mut edited = editable_poll(replacement)?;
    if original.end_time_ms.is_some_and(|end| time > end) {
        return None;
    }
    let originals = original.options.len();
    let mut remaining = original.options.iter().enumerate();
    let mut retained = Vec::new();
    for choice in &edited.options {
        let (position, _) = remaining.find(|(_, opt)| *opt == choice)?;
        retained.push(position);
    }
    original.options.clear();
    edited.options.clear();
    original.name.clone_from(&edited.name);
    (original == edited).then_some(PeerEdit {
        name: edited.name,
        originals,
        retained,
    })
}

pub(super) fn synchronized_edit(
    saved: &serde_json::Value,
    chat: &Jid,
    replacement: &[u8],
    time: i64,
) -> crate::Result<Option<PeerEdit>> {
    let wrapped = zeroize::Zeroizing::new(
        serde_json::from_value::<Vec<u8>>(saved["protobuf"].clone())
            .map_err(|_| crate::Error::invalid("poll", "invalid saved poll parent"))?,
    );
    let Some(plain) = super::super::own_device::payload(&wrapped, chat) else {
        return Ok(None);
    };
    let Some(edit) = peer_edit(&plain, replacement, time) else {
        return Ok(None);
    };
    // Only V3 has an own-device ballot reader. Other versions remain question-only.
    if edit.retained.len() != edit.originals && super::super::polls::decode_poll(&plain).is_none() {
        return Ok(None);
    }
    let prior = retained_indices(saved, edit.originals)?;
    Ok(edit
        .retained
        .iter()
        .all(|i| prior.contains(i))
        .then_some(edit))
}

pub(in crate::transport) fn valid(payload: &[u8]) -> bool {
    parse(payload).is_some()
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    let (poll, context) = parse(payload)?;
    let (quoted, expiry) = buttons::contexts(key, node, own, context, None)?;
    Some((
        MessageContent::AndroidPoll {
            poll: Box::new(poll),
            quoted,
        },
        expiry,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn nested(tag: u32, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &body.to_vec(), &mut out);
        out
    }
    #[test]
    fn poll_edit_removals_keep_original_ids_and_added_rows() {
        let build = |labels: &[&str]| {
            super::super::super::polls::creation_payload(
                "Q",
                &labels.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                1,
                [7; 32],
            )
            .unwrap()
        };
        let parent = build(&["A", "B", "C"]);
        let edit = peer_edit(&parent, &build(&["A", "C"]), 123).unwrap();
        assert_eq!(edit.retained, [0, 2]);
        assert!(peer_edit(&parent, &build(&["C", "A"]), 123).is_none());
        assert!(peer_edit(&parent, &build(&["A", "X"]), 123).is_none());
        let mut labels = vec!["A".into(), "B".into(), "C".into(), "added".into()];
        let row = |ids: Vec<usize>| serde_json::json!({"poll_edit":{"retained":ids}});
        assert_eq!(
            filter_originals(&row(edit.retained), 3, &mut labels).unwrap(),
            [0, 2]
        );
        assert_eq!(labels, ["A", "C", "added"]);
        for invalid in [vec![0], vec![0, 0], vec![2, 1], vec![1, 3]] {
            assert!(retained_indices(&row(invalid), 3).is_err());
        }
    }
    #[test]
    fn poll_question_edit_deadline_and_immutable_options() {
        let poll = |q: u8, end: i64| {
            let mut body = b"\x12\x01Q\x1a\x03\x0a\x01A\x1a\x03\x0a\x01B\x20\x01".to_vec();
            body[2] = q;
            prost::encoding::int64::encode(9, &end, &mut body);
            nested(119, &body)
        };
        let original = poll(b'Q', 2000);
        let edit = poll(b'R', 2000);
        assert_eq!(peer_edit(&original, &edit, 2000).unwrap().name, "R");
        assert!(peer_edit(&original, &edit, 2001).is_none());
        assert!(peer_edit(&original, &poll(b'R', 3000), 2000).is_none());
    }
    fn quiz() -> Vec<u8> {
        b"\x12\x01Q\x1a\x06\x0a\x01A\x12\x01H\x1a\x03\x0a\x01B\x20\x01\x30\x02\x38\x01\x42\x03\x0a\x01B\x48\x7b\x50\x01\x58\x00".to_vec()
    }
    #[test]
    fn plain_text_ballot_versions_and_v4_context_boundary() {
        let plain = b"\x12\x01Q\x1a\x03\x0a\x01A\x1a\x03\x0a\x01B\x20\x01";
        let context = nested(35, &nested(3, &[7; 32]));
        let inner = nested(49, plain);
        let wrapper = nested(1, &inner);
        let build = |tag, body: &[u8]| [nested(tag, body), context.clone()].concat();
        for tag in [49, 60, 64, 93, 111, 119] {
            let raw = build(tag, if tag == 93 { &wrapper } else { plain });
            let parent = extended_vote_parent(&raw).unwrap();
            assert_eq!(parent.options, ["A", "B"]);
            assert_eq!(parent.secret, [7; 32]);
            assert_eq!(parent.selectable_count, 1);
            assert_eq!(parent.end, None);
            assert!(!parent.addable);
        }
        for bad in [
            wrapper.repeat(2),
            nested(1, &inner.repeat(2)),
            nested(1, &build(49, plain)),
            nested(1, &nested(64, plain)),
            nested(1, &nested(93, &wrapper)),
            nested(1, &nested(49, &quiz())),
        ] {
            assert!(extended_vote_parent(&build(93, &bad)).is_none());
        }
        assert!(extended_vote_parent(&nested(93, &wrapper)).is_none());
    }

    #[test]
    fn text_quiz_requires_one_exact_plain_answer_and_visible_voters() {
        let base = b"\x12\x01Q\x1a\x03\x0a\x01A\x1a\x03\x0a\x01B\x20\x01";
        let read = |extra: &[u8]| {
            let body = [base.as_slice(), extra].concat();
            extended_vote_parent(&[nested(119, &body), nested(35, &nested(3, &[7; 32]))].concat())
        };
        let valid = b"\x30\x01\x38\x01\x42\x03\x0a\x01B\x50\x00";
        assert_eq!(read(valid).unwrap().options, ["A", "B"]);
        assert!(read(b"\x30\x01\x38\x00").is_some());
        for bad in [
            b"\x38\x01".as_slice(),
            b"\x42\x03\x0a\x01A",
            b"\x38\x01\x42\x03\x0a\x01b",
            b"\x38\x01\x42\x06\x0a\x01B\x0a\x01A",
            b"\x38\x01\x42\x09\x0a\x01B\x12\x01H\x12\x01H",
            b"\x38\x01\x42\x03\x0a\x01B\x50\x01",
            b"\x38\x01\x42\x03\x0a\x01B\x30\x03",
            b"\x38\x01\x42\x03\x0a\x01B\x58\x01",
            b"\x38\x02",
            b"\x30\x00",
        ] {
            assert!(read(bad).is_none());
        }
        for suffix in [b"\x38\x01".as_slice(), b"\x42\x03\x0a\x01B", b"\x50\x00"] {
            assert!(read(&[valid.as_slice(), suffix].concat()).is_none());
        }
    }

    #[test]
    fn image_vote_uses_exact_utf8_name_independently_of_option_hash() {
        use super::super::super::polls::{option_hash, resolve_options};
        let name = " 🐦 ";
        let hash = nested(2, b"other");
        let label = nested(1, name.as_bytes());
        let read = |choice: &[u8], extra: &[u8]| {
            let body = [
                nested(2, b"Q"),
                nested(3, choice),
                nested(3, &nested(1, b"B")),
                vec![0x20, 1, 0x30, 2],
                extra.to_vec(),
            ]
            .concat();
            extended_vote_parent(&[nested(119, &body), nested(35, &nested(3, &[5; 32]))].concat())
        };
        for choice in [
            label.clone(),
            [hash.clone(), label.clone()].concat(),
            [label.clone(), hash.clone()].concat(),
        ] {
            let parent = read(&choice, &[]).unwrap();
            let hashes = [name, "🐦", "other"].map(|s| option_hash(s).to_vec());
            let (resolved, missing) = resolve_options(&hashes, &parent.options);
            assert_eq!(resolved, [name]);
            assert_eq!(missing, [hex::encode(&hashes[1]), hex::encode(&hashes[2])]);
        }
        assert!(read(&hash, &[]).is_none());
        assert!(read(&label.repeat(2), &[]).is_none());
        assert!(read(&[label.clone(), hash.repeat(2)].concat(), &[]).is_none());
        assert!(read(&label, &[0x58, 1]).is_none());
        assert!(read(&label, &[0x50, 1]).is_none());
    }

    #[test]
    fn timed_ballots_require_plain_options_and_a_unique_secret() {
        let mut raw = b"\x12\x01Q\x1a\x03\x0a\x01A\x1a\x03\x0a\x01B\x20\x01\x48\x00".to_vec();
        let secret = nested(3, &[5; 32]);
        let build = |tag, p: &[u8], s: &[u8]| [nested(tag, p), nested(35, s)].concat();
        for tag in [49, 60, 64, 111, 119] {
            let VoteParent {
                secret: key,
                options: names,
                end,
                ..
            } = extended_vote_parent(&build(tag, &raw, &secret)).unwrap();
            assert_eq!(key, [5; 32]);
            assert_eq!(names, ["A", "B"]);
            assert_eq!(end, Some(0));
        }
        assert!(extended_vote_parent(&build(119, &quiz(), &secret)).is_none());
        assert!(extended_vote_parent(&build(119, &raw, &secret.repeat(2))).is_none());
        assert!(extended_vote_parent(&build(119, &raw, &nested(3, &[5; 31]))).is_none());
        for suffix in [[0x48, 1], [0x50, 1], [0x60, 1], [0x30, 3]] {
            raw.extend(suffix);
            assert!(extended_vote_parent(&build(64, &raw, &secret)).is_none());
            raw.truncate(raw.len() - 2);
        }
    }
    #[test]
    fn saved_poll_edit_uses_creation_answer_and_scoped_original_rows() {
        use crate::model::{
            message::Direction,
            poll_results::{
                PollEditError::*, PollOptionRow, PollOptionSnapshot, PollOptionSource::*,
                PollStoredOption,
            },
        };
        let SyncEvent::NewMessage(mut m) = event(b"fixture", &node(), &nested(119, &quiz())) else {
            panic!()
        };
        assert_eq!(m.check_poll_edit(None, &[], 0), Err(NotCreator));
        m.key.direction = Direction::Outgoing;
        let mut saved: crate::model::message::Message =
            serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        let MessageContent::AndroidPoll { poll, .. } = &saved.content else {
            panic!()
        };
        let mut kept = poll.options.clone();
        kept[0].correct = true;
        kept[1].correct = false;
        assert_eq!(saved.check_poll_edit(None, &kept, 0), Ok(()));
        assert_eq!(
            saved.check_poll_edit(None, &kept[..1], 1),
            Err(RemovesAnswer)
        );
        assert_eq!(
            saved.check_poll_edit(None, &kept[1..], 0),
            Err(TooFewOptions)
        );
        let row = |id, name, hash, source| PollStoredOption {
            id,
            child: None,
            contributor: None,
            digest: None,
            option: PollOptionRow {
                name: Some(name),
                hash,
                source,
                stanza_id: None,
            },
        };
        let mut state = PollOptionSnapshot {
            rows: vec![
                row(55, "A", Some("H"), Original),
                row(3, "C", None, Added(42)),
                row(42, "B", None, Original),
            ],
            ..Default::default()
        };
        assert_eq!(saved.check_poll_edit(Some(&state), &kept[1..], 0), Ok(()));
        assert_eq!(
            saved.check_poll_edit(Some(&state), &kept[..1], 0),
            Err(RemovesAnswer)
        );
        state.rows.swap(0, 2);
        assert_eq!(
            saved.check_poll_edit(Some(&state), &kept, 0),
            Err(SnapshotMismatch)
        );
        state.rows.swap(0, 2);
        state.rows[0].option.hash = None;
        assert_eq!(
            saved.check_poll_edit(Some(&state), &kept, 0),
            Err(SnapshotMismatch)
        );
        state.rows[0].option.hash = Some("H");
        state.rows[0].id = 42;
        assert_eq!(
            saved.check_poll_edit(Some(&state), &kept, 0),
            Err(SnapshotMismatch)
        );
        let MessageContent::AndroidPoll { poll, .. } = &mut saved.content else {
            panic!()
        };
        poll.options[1].correct = false;
        assert_eq!(saved.check_poll_edit(None, &kept, 0), Err(UnknownAnswer));
        saved.content = MessageContent::Poll {
            name: "Q".into(),
            options: vec!["A".into(), "B".into()],
            selectable_count: 1,
        };
        assert_eq!(saved.check_poll_edit(None, &kept, 0), Ok(()));
        assert_eq!(
            saved.check_poll_edit(None, &kept[..1], 0),
            Err(TooFewOptions)
        );
    }

    #[test]
    fn android_polls_versions_quiz_and_private_metadata() {
        for (i, tag) in [49, 60, 64, 93, 111, 119].into_iter().enumerate() {
            let bytes = if tag == 93 {
                nested(93, &nested(1, &nested(49, &quiz())))
            } else {
                nested(tag, &quiz())
            };
            for n in [node(), group_node()] {
                let SyncEvent::NewMessage(m) = event(b"fixture", &n, &bytes) else {
                    panic!("tag {tag}")
                };
                let MessageContent::AndroidPoll { poll, .. } = m.content else {
                    panic!()
                };
                assert_eq!(poll.version as usize, i + 1);
                assert!(poll.images && poll.quiz);
                assert_eq!(poll.options[0].hash.as_deref(), Some("H"));
                assert!(!poll.options[0].correct && poll.options[1].correct);
                assert_eq!(
                    (
                        poll.end_time_ms,
                        poll.hide_participant_name,
                        poll.allow_add_option
                    ),
                    (Some(123), Some(true), Some(false))
                );
                assert_eq!(format!("{poll:?}"), "AndroidPoll([redacted])");
                assert_eq!(
                    serde_json::from_slice::<AndroidPoll>(&serde_json::to_vec(&poll).unwrap())
                        .unwrap(),
                    *poll
                );
            }
            assert!(super::super::super::polls::decode_poll(&bytes).is_none());
            let chat = Jid::parse("67890@lid").unwrap();
            let sent = [nested(1, b"67890@lid"), nested(2, &bytes)].concat();
            let inner =
                super::super::super::own_device::payload(&nested(31, &sent), &chat).unwrap();
            assert!(valid(&inner));
        }
    }
    #[test]
    fn android_polls_reject_invalid_choice_answer_and_wrapper() {
        for case in 0..10 {
            let mut p = Creation::decode(quiz().as_slice()).unwrap();
            match case {
                0 => p.name.clear(),
                1 => {
                    p.options.pop();
                }
                2 => p.options[0].name = "B".into(),
                3 => p.options[0].name = " B ".into(),
                4 => p.answer = None,
                5 => p.answer.as_mut().unwrap().name = "b".into(),
                6 => p.count = None,
                7 => p.count = Some(3),
                8 => p.options[0].name = "😀".repeat(1251),
                _ => {
                    p.context = Some(SharedContext {
                        expiration: Some(1),
                        ..Default::default()
                    })
                }
            }
            assert!(
                !matches!(
                    event(b"fixture", &node(), &nested(119, &p.encode_to_vec())),
                    SyncEvent::NewMessage(_)
                ),
                "case {case}"
            );
        }
        assert!(!valid(&nested(93, &nested(1, &nested(64, &quiz())))));
        assert!(!valid(
            &[nested(111, &quiz()), nested(119, &quiz())].concat()
        ));
    }
}
