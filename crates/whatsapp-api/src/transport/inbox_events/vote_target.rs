//! Shared Android target and original-revision checks for incoming poll updates.
use super::{
    super::{polls, reactions},
    context,
};
use prost::Message;

fn unique(raw: &[u8], allowed: &[u32]) -> bool {
    crate::signal::direct::payload_fields(raw).is_ok_and(|fields| {
        fields
            .iter()
            .enumerate()
            .all(|(i, n)| allowed.contains(n) && !fields[..i].contains(n))
    })
}

// Android 2.26.43.72 Dea.3 -> DbC.dynamicMethod 0048.
#[derive(Message)]
struct Metadata {
    #[prost(bytes = "vec", optional, tag = "1")]
    name_hash: Option<Vec<u8>>,
    #[prost(string, optional, tag = "2")]
    edit_id: Option<String>,
}

pub(super) struct VoteTarget {
    pub key: reactions::Key,
    pub revision: Revision,
}

// 2.26.37.71 BWH, BZa and BSp.dynamicMethod. Reject merged keys and edits.
pub(super) fn parse(payload: &[u8]) -> Option<VoteTarget> {
    let raw = context::field(payload, 50)?;
    if !unique(raw, &[1, 2, 3, 4])
        || !unique(context::field(raw, 1)?, &[1, 2, 3, 4])
        || !unique(context::field(raw, 2)?, &[1, 2])
    {
        return None;
    }
    let update = polls::Envelope::decode(payload).ok()?.update?;
    // Dji.A01 033e..038a defaults the edit ID to "" for the original.
    // An edited revision needs its own saved name history (Etc.A01).
    let original_hash = match update.metadata.as_deref() {
        None | Some([]) => None,
        Some(bytes) => {
            if !unique(bytes, &[1, 2]) {
                return None;
            }
            let metadata = Metadata::decode(bytes).ok()?;
            if metadata.edit_id.is_some_and(|id| !id.is_empty()) {
                return None;
            }
            Some(metadata.name_hash?.try_into().ok()?)
        }
    };
    Some(VoteTarget {
        key: update.poll_creation_message_key?,
        revision: Revision(original_hash),
    })
}

pub(super) struct Revision(Option<[u8; 32]>);

impl Revision {
    // Dji.AET 01d6..021a uses SHA-256 over UTF-8, as in option_hash.
    pub(super) fn matches_name(&self, name: Option<&str>) -> bool {
        self.0
            .is_none_or(|hash| name.is_some_and(|s| !s.is_empty() && hash == polls::option_hash(s)))
    }
}
