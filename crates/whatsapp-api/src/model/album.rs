//! Android 2.26.43.72 loaded album assembly. See docs/protocol/album-links.md.
mod extra;
pub use extra::{
    TeeAlbumCandidate, TeeAlbumFlags, TeeAlbumResult, TeeAlbumSelection, TeeAlbumUpdate,
};
mod composition;
pub use composition::{TeeAlbumComposition, tee_member_ready};
mod callbacks;
pub use callbacks::{AlbumCallbackCount, AlbumCallbacks, AlbumChatState, AlbumCommit};
mod state;
pub use state::{AlbumMember, AlbumRow, AlbumState, StoredAlbum};

use super::ids::{EventCursor, MessageId};
use super::message::{Album, MediaKind, Message, MessageContent, MessageKey};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

/// Latest replacement within one account, generation, chat and author.
/// The caller checks scope before recording. Input order is not significant.
#[derive(Default)]
pub(super) struct AttachmentEdits<'a>(HashMap<&'a MessageId, (EventCursor, &'a MessageContent)>);

impl<'a> AttachmentEdits<'a> {
    pub(super) fn record(
        &mut self,
        id: &'a MessageId,
        cursor: EventCursor,
        content: &'a MessageContent,
    ) {
        let latest = self.0.entry(id).or_insert((cursor, content));
        if latest.0 < cursor {
            *latest = (cursor, content);
        }
    }

    pub(super) fn replacement(
        &self,
        id: &MessageId,
        cursor: EventCursor,
    ) -> Option<&'a MessageContent> {
        self.0
            .get(id)
            .and_then(|&(edit, content)| (edit > cursor).then_some(content))
    }
}

/// Sender declaration for media observed before its album header.
/// This is distinct from an established MediaReference.album relationship.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PendingAlbum {
    /// DiF parent identifier scoped to the enclosing chat and author.
    pub parent_id: MessageId,
    /// Raw optional DiF index, independent of journal order.
    pub message_index: Option<i32>,
}
impl std::fmt::Debug for PendingAlbum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PendingAlbum([redacted])")
    }
}

/// Android 2.26.43.72 MainMessageStore sort ID after successful insertion.
/// Supply the actual inserted row, the optional requested row, 18U.A0l,
/// 18U.A0A flags and the chat JID type. A conflicting row is an error
/// in Android and returns None here.
pub fn android_sort_id(
    inserted: i64,
    requested: Option<i64>,
    mut sort: i64,
    flags: i64,
    chat_type: i32,
) -> Option<i64> {
    // 0xT.A0A 02bc..0314,0358..0394. Explicit IDs must match.
    if inserted < 0 {
        return None;
    }
    if let Some(row) = requested.filter(|r| *r > 0) {
        if row != inserted {
            return None;
        }
        if sort == -1 {
            sort = row;
        }
    }
    // 18U.A0Z preserves values below -1 or flag 0x100000.
    // 18U.A0a delegates the type 21 check to 0Dn.A0a.
    if !(-1..=0).contains(&sort) || flags & 0x100000 != 0 || chat_type == 21 {
        Some(sort)
    } else {
        Some(inserted)
    }
}

/// A borrowed view over already-linked messages from one account.
/// Sender expectations stay separate from observed counts.
pub struct AlbumView<'a> {
    /// The album declaration.
    pub header: &'a Album,
    /// Verified members in stable ascending local order.
    pub members: Vec<&'a Message>,
    /// Distinct verified revoked member keys in first revocation order.
    /// No media references or message bodies are exposed here.
    pub revoked: Vec<&'a MessageKey>,
    /// Distinct image members.
    pub images: usize,
    /// Distinct video members.
    pub videos: usize,
}

impl<'a> AlbumView<'a> {
    /// Apply a scoped deletion to this loaded view. Repeated removals
    /// have no effect. Sender expectations and committed events are unchanged.
    pub fn remove_member(&mut self, key: &MessageKey) -> bool {
        let Some(at) = self
            .members
            .iter()
            .position(|m| m.key.id == key.id && same_author(&m.key, key))
        else {
            return false;
        };
        let MessageContent::Media { reference, .. } = &self.members[at].content else {
            return false;
        };
        let count = match reference.kind {
            MediaKind::Image => &mut self.images,
            MediaKind::Video => &mut self.videos,
            _ => return false,
        };
        *count = count.saturating_sub(1);
        self.members.remove(at);
        true
    }

    /// Assemble a complete local journal snapshot, including removal events.
    /// The supplied header determines account and generation. Events may
    /// arrive in any order. The local cursor orders members when Android
    /// row IDs are unavailable. Later edits hide the original borrowed
    /// content. Partial histories can miss edits and removals.
    pub fn from_journal(
        header: &'a crate::sync::EventEnvelope,
        events: impl IntoIterator<Item = &'a crate::sync::EventEnvelope>,
    ) -> Option<Self> {
        Self::journal_view(header, events, |_, _| false)
    }

    /// Current album members in journal order. Borrow unchanged messages
    /// and clone only members with a supported caption replacement.
    /// Supply the complete journal including all edits and removals.
    pub fn current_members(
        header: &'a crate::sync::EventEnvelope,
        events: impl IntoIterator<Item = &'a crate::sync::EventEnvelope>,
    ) -> Option<Vec<Cow<'a, Message>>> {
        let mut captions = HashMap::new();
        let view = Self::journal_view(header, events, |original, replacement| {
            let MessageContent::Media { reference, .. } = &original.content else {
                return false;
            };
            let MessageContent::Media {
                reference: next,
                caption: Some(text),
                ..
            } = replacement
            else {
                return false;
            };
            // Android 2.26.37.71 CiA.A03 and Cmr.A05 require nonempty captions.
            // 152.A00 keeps the original attachment and copies only the caption.
            if text.is_empty() || reference.kind != next.kind || reference.spoiler || next.spoiler {
                return false;
            }
            captions.insert(&original.key.id, text.as_str());
            true
        })?;
        Some(
            view.members
                .into_iter()
                .map(|member| {
                    let Some(text) = captions.get(&member.key.id) else {
                        return Cow::Borrowed(member);
                    };
                    let mut updated = member.clone();
                    if let MessageContent::Media { caption, .. } = &mut updated.content {
                        *caption = Some((*text).to_owned());
                    }
                    Cow::Owned(updated)
                })
                .collect(),
        )
    }

    fn journal_view(
        header: &'a crate::sync::EventEnvelope,
        events: impl IntoIterator<Item = &'a crate::sync::EventEnvelope>,
        mut apply_edit: impl FnMut(&'a Message, &'a MessageContent) -> bool,
    ) -> Option<Self> {
        use super::message::{MessageChange, MessageUpdate};
        use crate::sync::SyncEvent;
        let SyncEvent::NewMessage(root) = &header.event else {
            return None;
        };
        if !matches!(root.content, MessageContent::Album { .. })
            || root.ephemerality.view_once
            || root.ephemerality.expiration_seconds.is_some()
        {
            return None;
        }
        let mut cleared = None;
        let mut removed = Vec::new();
        let mut edits = AttachmentEdits::default();
        let mut revoked = Vec::new();
        let mut members = Vec::new();
        for row in events {
            if row.account_id != header.account_id
                || row.account_generation != header.account_generation
            {
                continue;
            }
            match &row.event {
                SyncEvent::ChatCleared { chat, .. } if chat == &root.key.chat => {
                    if row.cursor >= header.cursor {
                        return None;
                    }
                    cleared = Some(row.cursor.max(cleared.unwrap_or_default()));
                }
                SyncEvent::MessageUpdated(MessageUpdate {
                    key,
                    change: MessageChange::Edited(content),
                    ..
                }) if same_author(&root.key, key) => edits.record(&key.id, row.cursor, content),
                SyncEvent::MessageDeleted(key) if same_author(&root.key, key) => {
                    removed.push((row.cursor, &key.id))
                }
                SyncEvent::MessageUpdated(MessageUpdate {
                    key,
                    change: MessageChange::Revoked { .. },
                    ..
                }) if same_author(&root.key, key) => revoked.push((row.cursor, key)),
                SyncEvent::NewMessage(m)
                    if same_author(&root.key, &m.key)
                        && belongs(root, m, row.cursor < header.cursor) =>
                {
                    members.push((row.cursor, m))
                }
                _ => {}
            }
        }
        let active = |cursor| cleared.is_none_or(|cut| cursor > cut);
        let tombstones: HashSet<_> = removed
            .into_iter()
            .filter_map(|(cursor, id)| active(cursor).then_some(id))
            .collect();
        revoked.retain(|(cursor, _)| active(*cursor));
        if edits.replacement(&root.key.id, header.cursor).is_some()
            || tombstones.contains(&root.key.id)
            || revoked.iter().any(|(_, key)| key.id == root.key.id)
        {
            return None;
        }
        // Preserve the full unsigned cursor range. Sort before deduplication.
        members.sort_by_key(|&(cursor, _)| cursor);
        let mut superseded = HashSet::new();
        let mut view = Self::collect_members(
            root,
            members.into_iter().filter_map(|(cursor, m)| {
                if !active(cursor) || tombstones.contains(&m.key.id) {
                    return None;
                }
                if let Some(content) = edits.replacement(&m.key.id, cursor)
                    && !apply_edit(m, content)
                {
                    superseded.insert(&m.key.id);
                }
                Some((m, -1))
            }),
        )?;
        // J3t.getRevokedAlbumMessages returns the second list. Only retain
        // keys whose original passed the same checks as an ordinary member.
        // An edit hides stale content without inventing a revocation.
        // Preserve a real revocation even when a caption changed first.
        if !revoked.is_empty() || !superseded.is_empty() {
            revoked.sort_by_key(|(cursor, _)| *cursor);
            let mut known: HashSet<_> = view.members.iter().map(|m| &m.key.id).collect();
            view.revoked = revoked
                .into_iter()
                .filter_map(|(_, key)| known.remove(&key.id).then_some(key))
                .collect();
            view.members.retain(|m| {
                if known.contains(&m.key.id) && !superseded.contains(&m.key.id) {
                    return true;
                }
                if let MessageContent::Media { reference, .. } = &m.content {
                    match reference.kind {
                        MediaKind::Image => view.images -= 1,
                        MediaKind::Video => view.videos -= 1,
                        _ => {}
                    }
                }
                false
            });
        }
        Some(view)
    }

    /// Assemble committed events from one account. Supply Android 18U.A0l
    /// order keys where known. Use -1 for all members to keep input order
    /// when those keys are unavailable. Do not use DiF.messageIndex.
    pub fn assemble(
        header: &'a Message,
        candidates: impl IntoIterator<Item = (&'a Message, i64)>,
    ) -> Option<Self> {
        if header.ephemerality.view_once || header.ephemerality.expiration_seconds.is_some() {
            return None;
        }
        Self::collect_members(
            header,
            candidates
                .into_iter()
                .filter(|(m, _)| same_author(&header.key, &m.key) && belongs(header, m, false)),
        )
    }

    fn collect_members(
        header: &'a Message,
        candidates: impl IntoIterator<Item = (&'a Message, i64)>,
    ) -> Option<Self> {
        let MessageContent::Album { album, .. } = &header.content else {
            return None;
        };
        let mut seen = HashSet::new();
        let mut accepted = Vec::new();
        let mut images = 0;
        let mut videos = 0;
        for (m, order) in candidates {
            let MessageContent::Media { reference, .. } = &m.content else {
                continue;
            };
            if !seen.insert(&m.key.id) {
                continue;
            }
            match reference.kind {
                MediaKind::Image => images += 1,
                MediaKind::Video => videos += 1,
                _ => continue,
            }
            accepted.push((m, order));
        }
        // FZm.Cw8 00ce..010e inserts before the first strictly greater
        // signed long. A stable sort gives identical ties for a loaded batch.
        accepted.sort_by_key(|&(_, order)| order);
        Some(Self {
            revoked: Vec::new(),
            header: album,
            members: accepted.into_iter().map(|(m, _)| m).collect(),
            images,
            videos,
        })
    }
}

impl std::fmt::Debug for AlbumView<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlbumView")
            .field("images", &self.images)
            .field("videos", &self.videos)
            .finish_non_exhaustive()
    }
}

pub(crate) fn belongs(header: &Message, child: &Message, earlier: bool) -> bool {
    let MessageContent::Media { reference, .. } = &child.content else {
        return false;
    };
    // Android 2.26.43.72 FZm.CxT, F3O.A02/A04. Reject GIF playback
    // (type 13) before storing a candidate or counting its revocation.
    let eligible = match reference.kind {
        MediaKind::Image => true,
        MediaKind::Video => !child
            .media_display
            .as_ref()
            .is_some_and(|d| d.gif_playback == Some(true)),
        _ => false,
    };
    if !eligible
        || header.key.id == child.key.id
        || child.ephemerality.view_once
        || child.ephemerality.expiration_seconds.is_some()
    {
        return false;
    }
    if let Some(link) = &reference.album {
        return link.parent_id == header.key.id;
    }
    earlier
        && child
            .pending_album
            .as_ref()
            .is_some_and(|pending| pending.parent_id == header.key.id)
}

// FZm.CxS and 7vc.A00/A01 check chat and author across devices.
pub(crate) fn same_author(a: &MessageKey, b: &MessageKey) -> bool {
    a.chat == b.chat
        && a.direction == b.direction
        && a.sender.as_ref().map(|s| &s.contact) == b.sender.as_ref().map(|s| &s.contact)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn main_store_sort_id_preserves_special_rows() {
        for (sort, expected) in [(-2, -2), (-1, 42), (0, 42), (1, 1), (i64::MAX, i64::MAX)] {
            assert_eq!(android_sort_id(42, None, sort, 0, 0), Some(expected));
        }
        assert_eq!(android_sort_id(42, None, -1, 0x100000, 0), Some(-1));
        assert_eq!(android_sort_id(42, None, 0, 0, 21), Some(0));
        assert_eq!(android_sort_id(42, Some(42), -1, 0, 21), Some(42));
        assert_eq!(android_sort_id(42, Some(42), 3, 0, 0), Some(3));
        assert_eq!(android_sort_id(42, Some(41), -1, 0, 0), None);
        assert_eq!(android_sort_id(-1, None, 42, 0, 0), None);
    }
}
