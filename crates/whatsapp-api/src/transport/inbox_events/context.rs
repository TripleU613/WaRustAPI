use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};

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
