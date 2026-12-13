//! Android 2.26.43.72 F2g.A05 1286..14b6. See docs/protocol/forwarding.md.
use super::{
    MessageContent,
    context::{field, root, unwrap},
};
use crate::model::{
    jid::{Jid, Server},
    message::{ChannelContent, FeatureEligibilities, ForwardOrigin, ForwardedChannel, Forwarding},
};
use prost::Message;

// DiB.dynamicMethod. Borrow optional attribution records separately.
#[derive(Message)]
struct Flags {
    #[prost(uint32, tag = "21")]
    score: u32,
    #[prost(bool, tag = "22")]
    forwarded: bool,
    #[prost(int32, tag = "67")]
    origin: i32,
}
// 9A7.dynamicMethod
#[derive(Message)]
struct Channel {
    #[prost(string, tag = "1")]
    jid: String,
    #[prost(int32, optional, tag = "2")]
    id: Option<i32>,
    #[prost(string, tag = "3")]
    name: String,
    #[prost(int32, optional, tag = "4")]
    kind: Option<i32>,
    #[prost(string, optional, tag = "5")]
    accessibility_text: Option<String>,
    #[prost(string, optional, tag = "6")]
    profile_name: Option<String>,
}
fn channel(raw: &[u8]) -> Option<ForwardedChannel> {
    let c = Channel::decode(raw).ok()?;
    let id = Jid::parse(&c.jid).ok()?;
    if id.server != Server::Newsletter
        || id.is_ad()
        || id.user.is_empty()
        || !id.user.bytes().all(|b| b.is_ascii_digit())
        || c.name.chars().count() > 100
        || c.profile_name
            .as_deref()
            .is_some_and(|s| s.chars().count() > 100)
    {
        return None;
    }
    Some(ForwardedChannel {
        jid: id.to_string(),
        server_message_id: c.id.unwrap_or(-1),
        name: c.name,
        profile_name: c.profile_name,
        accessibility_text: c.accessibility_text,
        // 9b8.<clinit> and F2g.A05 fallback
        kind: c.kind.map(|v| match v {
            2 => ChannelContent::UpdateCard,
            3 => ChannelContent::LinkCard,
            _ => ChannelContent::Update,
        }),
    })
}
fn user(raw: &[u8], outer: u32, inner: u32) -> Option<String> {
    let id = Jid::parse(std::str::from_utf8(field(field(raw, outer)?, inner)?).ok()?).ok()?;
    id.is_user_like().then(|| id.to_non_ad().to_string())
}
// 99u.dynamicMethod. Tag 3 is unused in 2.26.43.72.
#[derive(Message)]
struct Features {
    #[prost(bool, optional, tag = "1")]
    cannot_be_reacted_to: Option<bool>,
    #[prost(bool, optional, tag = "2")]
    cannot_be_ranked: Option<bool>,
    #[prost(bool, optional, tag = "4")]
    can_be_reshared: Option<bool>,
    #[prost(bool, optional, tag = "5")]
    can_receive_multi_react: Option<bool>,
}
fn metadata(raw: &[u8], flags: &Flags) -> Option<Box<Forwarding>> {
    if !flags.forwarded {
        return None;
    }
    Some(Box::new(Forwarding {
        // Android reads the uint32 as a signed Java int.
        score: (flags.score as i32).max(1),
        // 9bL.forNumber
        origin: match flags.origin {
            1 => ForwardOrigin::Chat,
            2 => ForwardOrigin::Status,
            3 => ForwardOrigin::Channels,
            4 => ForwardOrigin::MetaAi,
            5 => ForwardOrigin::Ugc,
            _ => ForwardOrigin::Unknown,
        },
        // DiB, BNs and Dcr.dynamicMethod
        channel: field(raw, 43).and_then(channel),
        business_owner: user(raw, 44, 1),
        bot: user(raw, 56, 2),
    }))
}
type ContextLabels = (Option<Box<Forwarding>>, Option<Box<FeatureEligibilities>>);

pub(super) fn decode(payload: &[u8], content: &MessageContent) -> ContextLabels {
    context(payload, content).map(labels).unwrap_or_default()
}

fn labels(raw: &[u8]) -> ContextLabels {
    let Ok(flags) = Flags::decode(raw) else {
        return Default::default();
    };
    // DiB.49 is independent of DiB.22. F2g.A05 267c..2730 overwrites
    // the base score with max(0, signed score) only for a true reshare bit.
    let features = field(raw, 49)
        .and_then(|v| Features::decode(v).ok())
        .map(|f| {
            Box::new(FeatureEligibilities {
                cannot_be_reacted_to: f.cannot_be_reacted_to,
                cannot_be_ranked: f.cannot_be_ranked,
                can_be_reshared: f.can_be_reshared,
                can_receive_multi_react: f.can_receive_multi_react,
                reshare_score: (f.can_be_reshared == Some(true))
                    .then_some((flags.score as i32).max(0)),
            })
        });
    (metadata(raw, &flags), features)
}

fn context<'a>(payload: &'a [u8], content: &MessageContent) -> Option<&'a [u8]> {
    if matches!(content, MessageContent::Spoiler(_)) {
        return None;
    }
    // DiW roots and DXv envelopes as in the corresponding inbox decoders.
    // Read only the outer message's own context, never its reply target.
    let payload = match root(payload)? {
        53 | 74 | 85 | 90 | 93 | 101 | 106 => unwrap(payload)?,
        _ => payload,
    };
    let tag = root(payload)?;
    let context = match tag {
        3..=9 | 13 | 18 | 26 | 30 | 38 | 66 | 83 | 122 => 17,
        28 => 7,
        42 | 36 => 8,
        75 | 54 | 136 => 1,
        78 => 6,
        113 => 5,
        45 | 48 => 15,
        86 => 11,
        25 | 88 | 115 => 3,
        49 | 60 | 64 | 111 | 119 => 5,
        _ => return None,
    };
    field(field(payload, tag)?, context)
}

#[cfg(test)]
mod tests {
    use super::super::{SyncEvent, event, tests::node};
    use super::*;
    fn nested(tag: u32, b: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
        out
    }
    #[test]
    fn forwarding_feature_overrides() {
        // DiB.49 -> 99u.1/2/4/5. Explicit false is distinct from omission.
        let active = b"\x8a\x03\x08\x08\x00\x10\x01\x20\x01\x28\x01";
        let forwarded = b"\xb0\x01\x01";
        for (flag, score, expected) in [
            (forwarded.as_slice(), &[][..], 0),
            (forwarded, b"\xa8\x01\xff\xff\xff\xff\x0f", 0),
            (b"", b"\xa8\x01\x07", 7),
        ] {
            let ctx = [flag, score, active].concat();
            let raw = nested(6, &[b"\x0a\x01X".as_slice(), &nested(17, &ctx)].concat());
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &raw) else {
                panic!()
            };
            let m: crate::model::message::Message =
                serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
            assert_eq!(m.forwarding.is_some(), !flag.is_empty());
            assert_eq!(m.effective_forwarding_score(), Some(expected));
            let f = m.feature_eligibilities.unwrap();
            assert_eq!(f.cannot_be_reacted_to, Some(false));
            assert_eq!(f.cannot_be_ranked, Some(true));
            assert_eq!(f.can_receive_multi_react, Some(true));
        }
        let (base, f) = labels(b"\xb0\x01\x01\x8a\x03\x02\x20\x00");
        assert_eq!(base.unwrap().score, 1);
        let f = f.unwrap();
        assert_eq!(f.reshare_score, None);
        assert_eq!(f.can_be_reshared, Some(false));
        assert_eq!(f.cannot_be_ranked, None);
        let (base, f) = labels(b"\xb0\x01\x01\x8a\x03\x01\x20");
        assert!(base.is_some() && f.is_none());
    }
    #[test]
    fn forwarding_text_replay() {
        let raw = b"\x32\x0f\x0a\x01X\x8a\x01\x09\xa8\x01\x05\xb0\x01\x01\x98\x04\x02";
        let SyncEvent::NewMessage(m) = event(b"fixture", &node(), raw) else {
            panic!()
        };
        let f = m.forwarding.as_ref().unwrap();
        assert_eq!((f.score, f.origin), (5, ForwardOrigin::Status));
        let mut json = serde_json::to_value(&m).unwrap();
        type Saved = crate::model::message::Message;
        assert_eq!(serde_json::from_value::<Saved>(json.clone()).unwrap(), m);
        json.as_object_mut().unwrap().remove("forwarding");
        assert!(
            serde_json::from_value::<Saved>(json)
                .unwrap()
                .forwarding
                .is_none()
        );
        let quoted = nested(6, &nested(17, &nested(3, raw)));
        assert!(decode(&quoted, &m.content).0.is_none());
    }
    #[test]
    fn forwarding_flags_and_attribution() {
        assert!(labels(b"\xa8\x01\x05").0.is_none());
        assert!(labels(b"\xa8\x01\x05\xb0\x01\x00").0.is_none());
        let mut raw = Flags {
            score: u32::MAX,
            forwarded: true,
            origin: 99,
        }
        .encode_to_vec();
        raw.extend(nested(44, &nested(1, b"1@lid")));
        raw.extend(nested(56, &nested(2, b"2@lid")));
        let mut c = Channel {
            jid: "123@newsletter".into(),
            kind: Some(3),
            name: "a".repeat(100),
            ..Default::default()
        };
        for valid in [true, false] {
            let f = labels(&[raw.as_slice(), &nested(43, &c.encode_to_vec())].concat())
                .0
                .unwrap();
            assert_eq!(format!("{f:?}"), "Forwarding([redacted])");
            assert_eq!((f.score, f.origin), (1, ForwardOrigin::Unknown));
            assert_eq!(f.business_owner.as_deref(), Some("1@lid"));
            assert_eq!(f.bot.as_deref(), Some("2@lid"));
            assert_eq!(
                f.channel.map(|v| (v.server_message_id, v.kind)),
                valid.then_some((-1, Some(ChannelContent::LinkCard)))
            );
            c.name.push('a');
        }
    }
}
