//! Android 2.26.43.72 DiL.dynamicMethod and EwA.A03 0160..0282.
use crate::model::progressive::ProgressiveImage;
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};

fn bytes<'a>(raw: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = usize::try_from(decode_varint(raw).ok()?).ok()?;
    let (value, rest) = raw.split_at_checked(len)?;
    *raw = rest;
    Some(value)
}
fn push(raw: &mut &[u8], lengths: &mut Vec<u32>) -> Option<()> {
    if lengths.len() == 20 {
        return None;
    }
    lengths.push(u32::try_from(decode_varint(raw).ok()?).ok()?);
    Some(())
}
pub(super) fn decode(mut raw: &[u8]) -> Option<ProgressiveImage> {
    let mut lengths = Vec::new();
    let (mut sidecar, mut plain, mut encrypted) = (None, None, None);
    // Borrow all byte fields until the complete shape is known. In
    // particular, a large packed list must not allocate one element per byte.
    while !raw.is_empty() {
        let (tag, wire) = decode_key(&mut raw).ok()?;
        match (tag, wire) {
            (21, WireType::LengthDelimited) => sidecar = Some(bytes(&mut raw)?),
            (22, WireType::Varint) => push(&mut raw, &mut lengths)?,
            (22, WireType::LengthDelimited) => {
                let mut packed = bytes(&mut raw)?;
                while !packed.is_empty() {
                    push(&mut packed, &mut lengths)?
                }
            }
            // EwA.A03 020c..0264 admits each digest independently.
            (23, WireType::LengthDelimited) => plain = bytes(&mut raw)?.try_into().ok(),
            (24, WireType::LengthDelimited) => encrypted = bytes(&mut raw)?.try_into().ok(),
            _ => skip_field(wire, tag, &mut raw, DecodeContext::default()).ok()?,
        }
    }
    ProgressiveImage::new(lengths, sidecar?, plain, encrypted)
}

#[cfg(test)]
mod tests {
    use super::super::tests::nested;
    use super::*;
    fn fixture(lengths: &[u32], size: usize) -> Vec<u8> {
        let mut packed = Vec::new();
        for &v in lengths {
            prost::encoding::encode_varint(u64::from(v), &mut packed)
        }
        [nested(21, &vec![8; size]), nested(22, &packed)].concat()
    }
    #[test]
    fn progressive_scan_boundaries() {
        for (values, size, ok) in [
            (&[1][..], 10, false),
            (&[1, 2], 19, false),
            (&[1, 2], 20, true),
            (&[1, 2], 29, true),
            (&[1, 2], 30, false),
            (&[1; 20], 209, true),
            (&[1; 21], 210, false),
            (&[1, 0], 20, false),
            (&[i32::MAX as u32 - 1, 1], 20, true),
            (&[i32::MAX as u32, 1], 20, false),
            (&[u32::MAX, 2], 20, false),
        ] {
            assert_eq!(decode(&fixture(values, size)).is_some(), ok);
        }
        assert!(decode(&nested(22, &[1, 2])).is_none());
        assert!(decode(&nested(21, &[1; 20])).is_none());
        assert!(decode(&[fixture(&[1, 2], 20), nested(22, &[0x80])].concat()).is_none());
        assert!(decode(&[nested(18, &[1; 10]), vec![0x98, 1, 1]].concat()).is_none());
    }
    #[test]
    fn progressive_scan_digests_and_replay() {
        let mut data = fixture(&[2, 3], 29);
        data.extend(nested(23, &[1; 31]));
        data.extend(nested(24, &[2; 32]));
        let s = decode(&data).unwrap();
        assert_eq!(s.mid_quality_hashes(), (None, Some(&[2; 32])));
        assert_eq!(s.sidecar().len(), 29);
        assert_eq!(format!("{s:?}"), "ProgressiveImage([redacted])");
        let mut json = serde_json::to_value(&s).unwrap();
        assert_eq!(
            serde_json::from_value::<ProgressiveImage>(json.clone()).unwrap(),
            s
        );
        json["lengths"] = serde_json::json!([1, 0]);
        assert!(serde_json::from_value::<ProgressiveImage>(json).is_err());
        data.extend(nested(23, &[1; 32]));
        data.extend(nested(24, &[2; 33]));
        assert_eq!(
            decode(&data).unwrap().mid_quality_hashes(),
            (Some(&[1; 32]), None)
        );
    }
}
