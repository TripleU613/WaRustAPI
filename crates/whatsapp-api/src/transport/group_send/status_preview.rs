//! Offline Android 2.26.43.72 FWj.AEV text preview projection.
use super::invalid;
use crate::model::status_notification::{
    PreviewKind, PreviewLayout, StatusInviteGroupType, StatusPreview,
};
use crate::transport::{
    inbox_events::status_preview::matcher::first_for_status, quotes::TextStyle,
};
use prost::Message;

/// Encode an offline text-status preview with explicit Android style.
/// No upload, audience selection or transmission. Reject a card for a
/// different link and remote descriptors that cannot be reconstructed.
pub fn status_preview_payload(
    text: &str,
    style: &TextStyle,
    preview: &StatusPreview,
) -> crate::Result<Vec<u8>> {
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
        #[prost(int32, optional, tag = "29")]
        invite: Option<i32>,
    }
    // FWj.AEV 0506..0562 skips layout zero. DiW.130 wraps DYC.1.
    #[derive(Message)]
    struct Layout {
        #[prost(int32, tag = "1")]
        style: i32,
    }
    #[derive(Message)]
    struct Envelope {
        #[prost(message, optional, tag = "6")]
        extended: Option<Extended>,
        #[prost(message, optional, tag = "130")]
        layout: Option<Layout>,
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
    let envelope = Envelope {
        extended: Some(Extended {
            text: Some(text.into()),
            matched: matched.map(str::to_owned),
            description: description.map(str::to_owned),
            title: title.map(str::to_owned),
            text_argb: Some(text_argb),
            background_argb: Some(background_argb),
            font: Some(font as i32),
            kind: Some(kind),
            thumbnail: thumbnail.map(<[u8]>::to_vec),
            invite: Some(invite),
        }),
        layout,
    };
    if envelope.encoded_len() > 65536 {
        return Err(invalid("status preview exceeds journal limit"));
    }
    Ok(envelope.encode_to_vec())
}
