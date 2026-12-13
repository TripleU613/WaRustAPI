//! Android 2.26.43.72 media albums and image polls. See docs/protocol/album-links.md and docs/protocol/android-polls.md.
use super::{MessageContent, Node, WriteTx, collections, parent, poll_creation};
use crate::{
    Result,
    model::{
        ids::MessageId,
        jid::Jid,
        message::{AlbumLink, MediaKind, Message},
    },
};
use prost::Message as _;

// DiW.messageContextInfo -> DiV.messageAssociation -> DiF.dynamicMethod 0046.
#[derive(prost::Message)]
struct Playback {
    // Android DiM.8 drives FOu.CR7 001e..003a and 9JT type 13.
    #[prost(bool, tag = "8")]
    gif: bool,
}
#[derive(prost::Message)]
struct Association {
    #[prost(int32, tag = "1")]
    kind: i32,
    #[prost(message, optional, tag = "2")]
    target: Option<parent::Target>,
    #[prost(int32, optional, tag = "3")]
    index: Option<i32>,
}

fn association(payload: &[u8]) -> Option<Association> {
    let fields = crate::signal::direct::payload_fields(payload).ok()?;
    if !matches!(fields.as_slice(), [3 | 9 | 90, 35] | [35, 3 | 9 | 90]) {
        return None;
    }
    // FZm.CxT accepts images or videos. F3O.A00 maps 13 to gif,
    // which fails F3O.A04. Do not rely on optional display projection.
    if fields.contains(&9)
        && Playback::decode(super::context::field(payload, 9)?)
            .ok()?
            .gif
    {
        return None;
    }
    // Never merge two separate DiF declarations into a synthetic link.
    let outer = super::context::field(payload, 35)?;
    let raw = super::context::field(outer, 10)?;
    super::context::field(raw, 2)?;
    let a = Association::decode(raw).ok()?;
    // 18l.<clinit> 0018 and Ey1.<clinit> 0024 map MEDIA_ALBUM to 1wm.A09.
    // 18l 0092 and Ey1 0078 map MEDIA_POLL (7) to 1wm.A0A.
    (a.kind == if fields.contains(&90) { 7 } else { 1 }).then_some(a)
}

pub(super) fn attach(
    tx: &WriteTx<'_>,
    chat: &Jid,
    actor: &Jid,
    message: &mut Message,
    payload: &[u8],
    own: &[Jid],
    ours: bool,
) -> Result<()> {
    match &message.content {
        MessageContent::Media { reference, .. }
            if matches!(reference.kind, MediaKind::Image | MediaKind::Video) => {}
        MessageContent::PollOptionImage { .. } => {}
        _ => return Ok(()),
    }
    let Some(a) = association(payload) else {
        return Ok(());
    };
    let Some(t) = a.target else { return Ok(()) };
    // Only a sender's own parent in this chat can be associated. Embedded
    // addresses are checks, never selectors for another chat or participant.
    if !t.from_me || t.id.is_empty() || t.id.len() > 128 || t.id == message.key.id.as_str() {
        return Ok(());
    }
    let Ok(parent_id) = MessageId::new(t.id) else {
        return Ok(());
    };
    if let Some(raw) = t.participant.filter(|v| !v.is_empty())
        && Jid::parse(&raw).ok().as_ref() != Some(actor)
    {
        return Ok(());
    }
    if let Some(raw) = t.remote.filter(|v| !v.is_empty()) {
        let Ok(remote) = Jid::parse(&raw) else {
            return Ok(());
        };
        if remote != *chat
            && (ours || chat.is_group() || !own.iter().any(|j| j.to_non_ad() == remote))
        {
            return Ok(());
        }
    }
    let Some(raw) = parent::load(tx, chat, actor, parent_id.as_str(), ours)? else {
        // FZm.ACi requires a saved parent. Keep only the scoped DiF claim
        // for a possible later journal match, never a verified reference.
        if a.kind == 1
            && matches!(message.content, MessageContent::Media { .. })
            && !message.ephemerality.view_once
            && message.ephemerality.expiration_seconds.is_none()
        {
            message.pending_album = Some(Box::new(crate::model::album::PendingAlbum {
                parent_id,
                message_index: a.index,
            }));
        }
        return Ok(());
    };
    let Ok(fields) = crate::signal::direct::payload_fields(&raw) else {
        return Ok(());
    };
    let mut n = Node::new("message")
        .attr("from", chat.clone())
        .attr("id", parent_id.as_str());
    if chat.is_group() {
        n = n.attr("participant", actor.clone())
    }
    match &mut message.content {
        // FZn.ACi requires a saved parent. Do not guess the option from
        // messageIndex, or expose expired or timed parents without a deadline.
        MessageContent::PollOptionImage { image, .. } if a.kind == 7 => {
            if let Some((MessageContent::AndroidPoll { poll, .. }, None)) =
                poll_creation::decode(b"poll", &n, &raw, own)
                && poll.images
                && poll.end_time_ms.is_none_or(|time| time == 0)
            {
                image.option_name = option_name(payload, &poll.options);
                image.parent_id = Some(parent_id);
            }
        }
        // FZm.ACi requires a saved header. FZm.Bfn's index is not a child count.
        MessageContent::Media { reference, .. }
            if a.kind == 1 && matches!(fields.as_slice(), [83] | [83, 35] | [35, 83]) =>
        {
            if matches!(
                collections::decode(b"album", &n, &raw, &fields, own),
                Some((MessageContent::Album { .. }, None))
            ) {
                reference.album = Some(Box::new(AlbumLink {
                    parent_id,
                    message_index: a.index,
                }));
            }
        }
        _ => {}
    }
    Ok(())
}

// 2.26.43.72 18f.A14 compares 7sY.A00 with F1C.A08 for each label.
// An attachment may match multiple labels. Do not invent a single winner.
fn option_name(
    payload: &[u8],
    options: &[crate::model::poll_results::AndroidPollOption],
) -> Option<String> {
    use super::context::{field, unwrap};
    use sha2::{Digest, Sha256};
    // FOs.CR7: DXv.message -> DiW.imageMessage (3). EwA.A03 and DBc.A1K
    // convert DiL.fileSha256 (4) into the padded Base64 used by 1eQ.Asq.
    let image = field(unwrap(payload)?, 3)?;
    let hash: &[u8; 32] = field(image, 4)?.try_into().ok()?;
    let file = crate::registration::token::standard_base64_padded(hash);
    let mut matches = options.iter().filter(|option| {
        let Some(expected) = &option.hash else {
            return false;
        };
        // HeE.A05 + StringUtils.A0I twice, 3q6.A0i joins without a separator.
        let name = hex::encode(Sha256::digest(option.name.as_bytes()));
        let binding = Sha256::new()
            .chain_update(name)
            .chain_update(&file)
            .finalize();
        hex::encode(binding) == *expected
    });
    let first = matches.next()?;
    matches.next().is_none().then(|| first.name.clone())
}

#[cfg(test)]
#[test]
fn poll_image_binding_requires_one_exact_match_and_one_file_hash() {
    use crate::model::poll_results::AndroidPollOption;
    use sha2::{Digest, Sha256};
    fn nested(tag: u32, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        prost::encoding::bytes::encode(tag, &body.to_vec(), &mut out);
        out
    }
    let wrapped = |fields: &[u8]| nested(90, &nested(1, &nested(3, fields)));
    let digest = Sha256::digest(b"synthetic cover");
    let field = nested(4, &digest);
    let payload = wrapped(&field);
    let choice = |name: &str, hash: &str| AndroidPollOption {
        name: name.into(),
        hash: Some(hash.into()),
        correct: false,
    };
    // Independent Python hashlib and base64.b64encode vectors.
    let bird = "d893c3f07aa2254ae3e1e8cc7febcc52875ccc5419e049734ce7f6e837e367c7";
    let options = [choice(" 🐦 ", bird)];
    assert_eq!(option_name(&payload, &options).as_deref(), Some(" 🐦 "));
    assert_eq!(option_name(&payload, &[choice("🐦", bird)]), None);
    assert_eq!(
        option_name(&payload, &[choice(" 🐦 ", &bird.to_uppercase())]),
        None
    );
    let a = choice(
        "A",
        "13b7fdf5c51d781b63d2ea9c0d4fb010067651cb6b0c48874b9cf89f81d1bef8",
    );
    assert_eq!(option_name(&payload, &[a, options[0].clone()]), None);
    for bad in [
        field.repeat(2),
        nested(4, &digest[..31]),
        nested(9, &digest),
        nested(4, &[0; 32]),
    ] {
        assert_eq!(option_name(&wrapped(&bad), &options), None);
    }
}
