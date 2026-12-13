//! APK 2.26.43.72 FPt.CR7 and FPt.A00. See docs/protocol/poll-results.md.
use super::{MessageContent, Node, SharedContext, buttons};
use crate::model::{
    jid::Jid,
    poll_results::{PollResult, PollSnapshot},
};
use prost::Message;

// DiW.pollResultSnapshotMessage and pollResultSnapshotMessageV3.
#[derive(Message)]
struct Envelope {
    #[prost(message, optional, tag = "88")]
    legacy: Option<Snapshot>,
    #[prost(message, optional, tag = "115")]
    v3: Option<Snapshot>,
}
// DeZ.dynamicMethod 0058.
#[derive(Message)]
struct Snapshot {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(message, repeated, tag = "2")]
    rows: Vec<Row>,
    #[prost(message, optional, tag = "3")]
    context: Option<SharedContext>,
    #[prost(int32, optional, tag = "4")]
    kind: Option<i32>,
}
// DbB.dynamicMethod 0048. FPt.A00 011a substitutes zero if missing.
#[derive(Message)]
struct Row {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(int64, tag = "2")]
    votes: i64,
}

pub(super) fn decode(
    key: &[u8],
    node: &Node,
    payload: &[u8],
    fields: &[u32],
    own: &[Jid],
) -> Option<(MessageContent, Option<u32>)> {
    if payload.len() > 65536 || !matches!(fields, [88 | 115] | [35, 88 | 115] | [88 | 115, 35]) {
        return None;
    }
    let e = Envelope::decode(payload).ok()?;
    let v3 = e.v3.is_some();
    let s = e.v3.or(e.legacy)?;
    // FPt.A00 uses Java String.length and caps setting 0x580 at 12.
    // Use the upper bound for ordinary messages without a runtime setting.
    if !(1..=5000).contains(&s.name.encode_utf16().count()) || !(2..=12).contains(&s.rows.len()) {
        return None;
    }
    let (quoted, expiry) = buttons::contexts(key, node, own, s.context, None)?;
    let mut options = Vec::with_capacity(s.rows.len());
    for row in s.rows {
        if !(1..=2500).contains(&row.name.encode_utf16().count()) {
            return None;
        }
        options.push(PollResult {
            name: row.name,
            votes: row.votes,
        });
    }
    // DwQ defaults to POLL. Only FPt.CR7's V3 branch maps E9n.QUIZ.
    let snapshot = Box::new(PollSnapshot {
        name: s.name,
        options,
        v3,
        quiz: v3 && s.kind == Some(1),
        type_code: s.kind,
    });
    Some((MessageContent::PollSnapshot { snapshot, quoted }, expiry))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn project(n: &Node, raw: &[u8]) -> Option<Box<PollSnapshot>> {
        let SyncEvent::NewMessage(m) = event(b"fixture", n, raw) else {
            return None;
        };
        let MessageContent::PollSnapshot { snapshot, .. } = m.content else {
            return None;
        };
        Some(snapshot)
    }
    #[test]
    fn poll_results_wire_versions_missing_count_and_redaction() {
        for n in [node(), group_node()] {
            for (tag, v3) in [([0xc2, 5], false), ([0x9a, 7], true)] {
                for code in [0, 1, 99] {
                    let mut raw = tag.to_vec();
                    raw.extend(b"\x11\x0a\x01Q\x12\x03\x0a\x01A\x12\x05\x0a\x01B\x10\x07\x20");
                    raw.push(code);
                    let s = project(&n, &raw).unwrap();
                    assert_eq!(
                        (s.v3, s.quiz, s.type_code),
                        (v3, v3 && code == 1, Some(code.into()))
                    );
                    assert_eq!((s.options[0].name.as_str(), s.options[0].votes), ("A", 0));
                    assert_eq!((s.options[1].name.as_str(), s.options[1].votes), ("B", 7));
                    assert_eq!(format!("{s:?}"), "PollSnapshot([redacted])");
                    assert_eq!(format!("{:?}", s.options[0]), "PollResult([redacted])");
                    assert_eq!(
                        serde_json::from_slice::<PollSnapshot>(&serde_json::to_vec(&s).unwrap())
                            .unwrap(),
                        *s
                    );
                }
            }
        }
    }
    fn fixture(count: usize) -> Snapshot {
        Snapshot {
            name: "😀".repeat(2500),
            rows: (0..count)
                .map(|_| Row {
                    name: "A".into(),
                    votes: -1,
                })
                .collect(),
            ..Default::default()
        }
    }
    fn raw(s: Snapshot) -> Vec<u8> {
        Envelope {
            legacy: Some(s),
            v3: None,
        }
        .encode_to_vec()
    }
    #[test]
    fn poll_results_android_length_and_count_bounds() {
        for count in [0, 1, 2, 12, 13] {
            let mut s = fixture(count);
            if let Some(r) = s.rows.first_mut() {
                r.name = "😀".repeat(1250);
            }
            let result = project(&node(), &raw(s));
            assert_eq!(result.is_some(), (2..=12).contains(&count));
            if let Some(result) = result {
                assert_eq!(result.options[0].votes, -1);
            }
        }
        for case in 0..5 {
            let mut s = fixture(2);
            match case {
                0 => s.name.push('x'),
                1 => s.name.clear(),
                2 => s.rows[0].name.clear(),
                3 => s.rows[0].name = "x".repeat(2501),
                _ => {
                    s.context = Some(SharedContext {
                        expiration: Some(1),
                        ..Default::default()
                    })
                }
            }
            assert!(project(&node(), &raw(s)).is_none());
        }
        let mut mixed = raw(fixture(2));
        mixed.extend(b"\x9a\x07\x00");
        assert!(project(&node(), &mixed).is_none());
    }
}
