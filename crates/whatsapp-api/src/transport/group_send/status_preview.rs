//! Offline Android 2.26.43.72 FWj.AEV text preview projection.
use super::invalid;
use crate::model::status_notification::{
    PreviewKind, PreviewLayout, StatusInviteGroupType, StatusPreview,
};
use crate::transport::{
    inbox_events::status_preview::matcher::first_for_status, quotes::TextStyle,
};
use prost::Message;
use prost::encoding::{WireType, encode_key, encode_varint, encoded_len_varint, key_len};
use zeroize::Zeroizing;

/// Borrowed private upload data, independent of redacted journal metadata.
/// Hashes are already decoded. Nonpositive dimensions and times are omitted.
pub struct StatusPreviewUpload<'a> {
    /// Nonempty original direct path.
    pub direct_path: &'a str,
    /// SHA-256 of plaintext.
    pub sha256: &'a [u8; 32],
    /// Optional SHA-256 of ciphertext.
    pub encrypted_sha256: Option<&'a [u8; 32]>,
    /// Optional raw media key.
    pub media_key: Option<&'a [u8; 32]>,
    /// Milliseconds before Android's whole-second conversion.
    pub key_timestamp_ms: i64,
    /// Pixel height.
    pub height: i32,
    /// Pixel width.
    pub width: i32,
}

impl std::fmt::Debug for StatusPreviewUpload<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusPreviewUpload([redacted])")
    }
}

/// Private encoded payload. Wipes its buffer on drop.
pub struct StatusPreviewPayload(Zeroizing<Vec<u8>>);
impl StatusPreviewPayload {
    /// Contains private upload material. Keep out of logs and event projections.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}
impl std::fmt::Debug for StatusPreviewPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StatusPreviewPayload([redacted])")
    }
}

// Di6.19..25 and DgQ.1..7. Use the same traversal for sizing and
// writing so private bytes go directly into a single pre-sized buffer.
impl StatusPreviewUpload<'_> {
    fn fields(&self, first: u32, mut out: Option<&mut Vec<u8>>) -> usize {
        let mut len = 0;
        // FWj.AEV 017a..01f2 and 03bc..0434, DBg.A08 and DBe.A0B.
        for (tag, bytes) in [
            (first, Some(self.direct_path.as_bytes())),
            (first + 1, Some(self.sha256.as_slice())),
            (first + 2, self.encrypted_sha256.map(|h| h.as_slice())),
            (first + 3, self.media_key.map(|k| k.as_slice())),
        ] {
            if let Some(bytes) = bytes {
                len += delimited_len(tag, bytes.len());
                if let Some(buf) = out.as_deref_mut() {
                    header(tag, bytes.len(), buf);
                    buf.extend_from_slice(bytes);
                }
            }
        }
        // FWj.AEV 01f2..0260 and 0434..04a6 test positivity BEFORE division.
        for (tag, value, scale) in [
            (first + 4, self.key_timestamp_ms, 1000),
            (first + 5, i64::from(self.height), 1),
            (first + 6, i64::from(self.width), 1),
        ] {
            if value > 0 {
                let n = (value / scale) as u64;
                len += key_len(tag) + encoded_len_varint(n);
                if let Some(buf) = out.as_deref_mut() {
                    encode_key(tag, WireType::Varint, buf);
                    encode_varint(n, buf);
                }
            }
        }
        len
    }
}

fn delimited_len(tag: u32, len: usize) -> usize {
    key_len(tag) + encoded_len_varint(len as u64) + len
}
fn header(tag: u32, len: usize, buf: &mut Vec<u8>) {
    encode_key(tag, WireType::LengthDelimited, buf);
    encode_varint(len as u64, buf);
}

/// Encode an offline text-status preview with explicit Android style.
/// No upload, audience selection or transmission. Reject a card for a
/// different link and remote descriptors that cannot be reconstructed.
pub fn status_preview_payload(
    text: &str,
    style: &TextStyle,
    preview: &StatusPreview,
) -> crate::Result<Vec<u8>> {
    encode(text, style, preview, None, None)
}

/// Encode a private status with independently supplied thumbnail and favicon.
/// Supply a preview without journal image projections. Does not upload or send.
pub fn status_preview_with_uploads(
    text: &str,
    style: &TextStyle,
    preview: &StatusPreview,
    thumbnail: Option<&StatusPreviewUpload<'_>>,
    favicon: Option<&StatusPreviewUpload<'_>>,
) -> crate::Result<StatusPreviewPayload> {
    encode(text, style, preview, thumbnail, favicon)
        .map(|v| StatusPreviewPayload(Zeroizing::new(v)))
}

fn encode(
    text: &str,
    style: &TextStyle,
    preview: &StatusPreview,
    remote: Option<&StatusPreviewUpload<'_>>,
    favicon: Option<&StatusPreviewUpload<'_>>,
) -> crate::Result<Vec<u8>> {
    for image in [remote, favicon].into_iter().flatten() {
        if image.direct_path.is_empty() || image.direct_path.len() > 65536 {
            return Err(invalid("invalid status preview upload path"));
        }
    }
    if text.is_empty() || text.len() > 4096 {
        return Err(invalid("a status text is 1..=4096 bytes"));
    }
    if preview.remote_thumbnail.is_some() || preview.favicon.is_some() {
        return Err(invalid(
            "remote preview metadata cannot reconstruct an upload",
        ));
    }
    let (Some(text_argb), Some(background_argb), Some(font)) =
        (style.text_argb, style.background_argb, style.font)
    else {
        return Err(invalid("status preview requires both colors and a font"));
    };
    let matched = first_for_status(text);
    let link = preview.link.as_ref();
    if link.is_some_and(|l| Some(l.matched_text.as_str()) != matched) {
        return Err(invalid("status card does not match the first link"));
    }
    // Di6.dynamicMethod and FWj.AEV 0036..00e0, 0260..0316.
    #[derive(Message)]
    struct Extended {
        #[prost(string, optional, tag = "1")]
        text: Option<String>,
        #[prost(string, optional, tag = "2")]
        matched: Option<String>,
        #[prost(string, optional, tag = "5")]
        description: Option<String>,
        #[prost(string, optional, tag = "6")]
        title: Option<String>,
        #[prost(fixed32, optional, tag = "7")]
        text_argb: Option<u32>,
        #[prost(fixed32, optional, tag = "8")]
        background_argb: Option<u32>,
        #[prost(int32, optional, tag = "9")]
        font: Option<i32>,
        #[prost(int32, optional, tag = "10")]
        kind: Option<i32>,
        #[prost(bytes = "vec", optional, tag = "16")]
        thumbnail: Option<Vec<u8>>,
    }
    // FWj.AEV 0506..0562 skips layout zero. DiW.130 wraps DYC.1.
    #[derive(Message)]
    struct Layout {
        #[prost(int32, tag = "1")]
        style: i32,
    }
    let layout = match preview.layout {
        None | Some(PreviewLayout::Auto) => None,
        Some(PreviewLayout::Compact) => Some(Layout { style: 1 }),
        Some(PreviewLayout::Full) => Some(Layout { style: 2 }),
        Some(PreviewLayout::Immersive) => Some(Layout { style: 3 }),
    };
    // FWj.A06/A07 maps, EBD/EBp numeric values and DW5.A01/A02.
    let kind = match link.and_then(|l| l.kind).unwrap_or(PreviewKind::None) {
        PreviewKind::None => 0,
        PreviewKind::Video => 1,
        PreviewKind::Placeholder => 4,
        PreviewKind::Image => 5,
        PreviewKind::PaymentLinks => 6,
        PreviewKind::Profile => 7,
    };
    let invite = match link
        .and_then(|l| l.invite_group_type)
        .unwrap_or(StatusInviteGroupType::Default)
    {
        StatusInviteGroupType::Default => 0,
        StatusInviteGroupType::Parent => 1,
        StatusInviteGroupType::Sub => 2,
        StatusInviteGroupType::DefaultSub => 3,
    };
    let title = link
        .and_then(|l| l.title.as_deref())
        .filter(|s| !s.is_empty());
    let description = link
        .and_then(|l| l.description.as_deref())
        .filter(|s| !s.is_empty());
    let thumbnail = link
        .and_then(|l| l.thumbnail.as_ref())
        .map(|t| t.as_bytes());
    if title.is_some_and(|s| s.len() > 65536) || description.is_some_and(|s| s.len() > 65536) {
        return Err(invalid("status card exceeds local limit"));
    }
    let extended = Extended {
        text: Some(text.into()),
        matched: matched.map(str::to_owned),
        description: description.map(str::to_owned),
        title: title.map(str::to_owned),
        text_argb: Some(text_argb),
        background_argb: Some(background_argb),
        font: Some(font as i32),
        kind: Some(kind),
        thumbnail: thumbnail.map(<[u8]>::to_vec),
    };
    // Di6.29 sits between the flat thumbnail fields and Di6.33 favicon.
    // DiW.6 and DiW.130 retain their ascending order.
    use prost::encoding::{int32, message};
    let icon_len = favicon.map(|i| i.fields(1, None));
    let ext_len = extended.encoded_len()
        + remote.map_or(0, |i| i.fields(19, None))
        + int32::encoded_len(29, &invite)
        + icon_len.map_or(0, |n| delimited_len(33, n));
    let len =
        delimited_len(6, ext_len) + layout.as_ref().map_or(0, |l| message::encoded_len(130, l));
    if len > 65536 {
        return Err(invalid("status preview exceeds journal limit"));
    }
    let mut out = Vec::with_capacity(len);
    header(6, ext_len, &mut out);
    extended.encode_raw(&mut out);
    if let Some(image) = remote {
        image.fields(19, Some(&mut out));
    }
    int32::encode(29, &invite, &mut out);
    if let (Some(image), Some(n)) = (favicon, icon_len) {
        header(33, n, &mut out);
        image.fields(1, Some(&mut out));
    }
    if let Some(l) = layout {
        message::encode(130, &l, &mut out);
    }
    debug_assert_eq!(out.len(), len);
    Ok(out)
}
