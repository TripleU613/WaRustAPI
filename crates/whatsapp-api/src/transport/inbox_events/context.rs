use super::MessageContent;
use crate::model::message::SelectedText;
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};

// Borrow at most limit length-delimited fields without copying their bodies.
pub(super) fn repeated(mut raw: &[u8], tag: u32, limit: usize) -> Option<Vec<&[u8]>> {
    let mut values = Vec::new();
    while !raw.is_empty() && values.len() < limit {
        let (n, w) = decode_key(&mut raw).ok()?;
        if n != tag {
            skip_field(w, n, &mut raw, DecodeContext::default()).ok()?;
            continue;
        }
        if w != WireType::LengthDelimited {
            return None;
        }
        let len = usize::try_from(decode_varint(&mut raw).ok()?).ok()?;
        let (item, rest) = raw.split_at_checked(len)?;
        values.push(item);
        raw = rest;
    }
    Some(values)
}

// Borrow only the requested submessage. Reject duplicate values rather
// than combining unrelated snapshots or copying embedded attachment keys.
pub(super) fn field(mut bytes: &[u8], wanted: u32) -> Option<&[u8]> {
    let mut found = None;
    while !bytes.is_empty() {
        let (tag, wire) = decode_key(&mut bytes).ok()?;
        if tag != wanted {
            skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
            continue;
        }
        if found.is_some() || wire != WireType::LengthDelimited {
            return None;
        }
        let len = usize::try_from(decode_varint(&mut bytes).ok()?).ok()?;
        let (slice, rest) = bytes.split_at_checked(len)?;
        found = Some(slice);
        bytes = rest;
    }
    found
}

// DiW permits the message context alongside a single root.
pub(super) fn root(bytes: &[u8]) -> Option<u32> {
    match crate::signal::direct::payload_fields(bytes)
        .ok()?
        .as_slice()
    {
        [n] | [35, n] | [n, 35] => Some(*n),
        _ => None,
    }
}
pub(super) fn unwrap(bytes: &[u8]) -> Option<&[u8]> {
    let wrapper = field(bytes, root(bytes)?)?;
    if crate::signal::direct::payload_fields(wrapper)
        .ok()?
        .as_slice()
        != [1]
    {
        return None;
    }
    field(wrapper, 1)
}

pub(super) fn outer<'a>(payload: &'a [u8], content: &MessageContent) -> Option<&'a [u8]> {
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

// Android 2.26.43.72 F2g.A05 2330..23c4: DiB.1 identifies the target
// of DiB.3. Require one ID matching the resolved reference and one body.
pub(super) fn snapshot<'a>(ctx: &'a [u8], content: &MessageContent) -> Option<&'a [u8]> {
    let target = content.snapshot_target()?;
    if field(ctx, 1)? != target.key.id.as_str().as_bytes() {
        return None;
    }
    field(ctx, 3)
}

// Android 2.26.43.72 DiB.75 -> DXq.1, F2g.A05 29a4..29ee.
// TextUtils.isEmpty permits whitespace. Never follow a quoted message.
pub(super) fn selection(raw: &[u8]) -> Option<Box<SelectedText>> {
    let text = std::str::from_utf8(field(field(raw, 75)?, 1)?).ok()?;
    (!text.is_empty()).then(|| Box::new(SelectedText(text.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::super::{
        SyncEvent, event,
        tests::{group_node, node},
    };
    use super::*;
    fn nested(tag: u32, b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &b.to_vec(), &mut out);
        out
    }
    fn reply(context: &[u8]) -> Vec<u8> {
        nested(6, &[b"\x0a\x01X".as_slice(), &nested(17, context)].concat())
    }
    #[test]
    fn selected_text_keeps_reply_target_and_private_json() {
        for sender in [node(), group_node()] {
            for fragment in ["  ", "Γεια 🐝\n"] {
                let raw = reply(
                    &[
                        b"\x0a\x01R".as_slice(),
                        &nested(75, &nested(1, fragment.as_bytes())),
                    ]
                    .concat(),
                );
                let SyncEvent::NewMessage(m) = event(b"fixture", &sender, &raw) else {
                    panic!()
                };
                let selected = m.selected_text.as_ref().unwrap();
                assert_eq!(selected.0, fragment);
                assert_eq!(format!("{selected:?}"), "SelectedText([redacted])");
                let MessageContent::Text { quoted, .. } = &m.content else {
                    panic!()
                };
                assert_eq!(quoted.as_ref().unwrap().key.id.as_str(), "R");
                type Saved = crate::model::message::Message;
                let mut json = serde_json::to_value(&m).unwrap();
                assert_eq!(json["selected_text"], fragment);
                assert_eq!(serde_json::from_value::<Saved>(json.clone()).unwrap(), m);
                json.as_object_mut().unwrap().remove("selected_text");
                assert!(
                    serde_json::from_value::<Saved>(json)
                        .unwrap()
                        .selected_text
                        .is_none()
                );
            }
        }
    }
    #[test]
    fn selected_text_isolated_from_quotes_and_spoilers() {
        let selection_bytes = b"\xda\x04\x03\x0a\x01S";
        assert_eq!(selection(selection_bytes).unwrap().0, "S");
        for ctx in [
            nested(75, b""),
            nested(75, b"\x0a\x00"),
            nested(75, b"\x0a\x01\xff"),
            nested(75, b"\x0a\x02X"),
            nested(75, b"\x0a\x01A\x0a\x01B"),
            selection_bytes.repeat(2),
            [b"\x0a\x01R".as_slice(), &nested(3, &reply(selection_bytes))].concat(),
            [selection_bytes.as_slice(), b"\xc8\x04\x01"].concat(),
        ] {
            let SyncEvent::NewMessage(m) = event(b"fixture", &node(), &reply(&ctx)) else {
                panic!()
            };
            assert!(m.selected_text.is_none());
        }
    }
}
