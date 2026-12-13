//! Android 2.26.43.72 18f.A14. See docs/protocol/android-polls.md.
use super::{AndroidPoll, AndroidPollOption};
use crate::model::{
    album::{AttachmentEdits, same_author},
    message::{Message, MessageChange, MessageContent, MessageUpdate},
};
use crate::sync::{EventEnvelope, SyncEvent};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

impl AndroidPollOption {
    // 7sY.A00: HeE.A05 + StringUtils.A0I twice, 3q6.A0i joins without a separator.
    pub(crate) fn matches_image(&self, digest: &[u8; 32]) -> bool {
        let Some(expected) = &self.hash else {
            return false;
        };
        let file = crate::registration::token::standard_base64_padded(digest);
        let name = hex::encode(Sha256::digest(self.name.as_bytes()));
        let binding = Sha256::new()
            .chain_update(name)
            .chain_update(file)
            .finalize();
        hex::encode(binding) == *expected
    }
}

impl super::PollOptionImage {
    pub(crate) fn belongs_to(&self, parent: &crate::model::MessageId, earlier: bool) -> bool {
        match (&self.parent_id, &self.pending_parent_id) {
            (Some(id), None) => id == parent,
            (None, Some(id)) => earlier && id == parent,
            _ => false,
        }
    }
}

impl AndroidPoll {
    /// First surviving image per option, in original option order, with gaps.
    /// Supply the complete account journal for edits, deletions and clears.
    /// A pending image must precede its parent. No message is rewritten.
    pub fn images_from_journal<'a>(
        header: &EventEnvelope,
        events: impl IntoIterator<Item = &'a EventEnvelope>,
    ) -> Option<Vec<Option<&'a Message>>> {
        let SyncEvent::NewMessage(root) = &header.event else {
            return None;
        };
        let MessageContent::AndroidPoll { poll, .. } = &root.content else {
            return None;
        };
        if !poll.images || poll.end_time_ms.is_some_and(|t| t != 0) || !persistent(root) {
            return None;
        }
        let mut cleared = None;
        let mut removed = Vec::new();
        let mut edits = AttachmentEdits::default();
        let mut children = Vec::new();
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
                SyncEvent::MessageDeleted(key)
                | SyncEvent::MessageUpdated(MessageUpdate {
                    key,
                    change: MessageChange::Revoked { .. },
                    ..
                }) if same_author(&root.key, key) => removed.push((row.cursor, &key.id)),
                SyncEvent::NewMessage(m)
                    if m.key.id != root.key.id
                        && same_author(&root.key, &m.key)
                        && persistent(m) =>
                {
                    let MessageContent::PollOptionImage { image, .. } = &m.content else {
                        continue;
                    };
                    if image.belongs_to(&root.key.id, row.cursor < header.cursor) {
                        children.push((row.cursor, m, image));
                    }
                }
                _ => {}
            }
        }
        let active = |cursor| cleared.is_none_or(|cut| cursor > cut);
        let mut seen: HashSet<_> = removed
            .into_iter()
            .filter_map(|(cursor, id)| active(cursor).then_some(id))
            .collect();
        if edits.replacement(&root.key.id, header.cursor).is_some() || seen.contains(&root.key.id) {
            return None;
        }
        children.sort_by_key(|(cursor, _, _)| *cursor);
        let mut slots = vec![None; poll.options.len()];
        for (cursor, m, image) in children {
            if !active(cursor)
                || !seen.insert(&m.key.id)
                || edits.replacement(&m.key.id, cursor).is_some()
            {
                continue;
            }
            // 18f.A14 0054..00a2 takes the first equal child for each
            // label independently. Multiple labels may use one attachment.
            for (slot, option) in slots.iter_mut().zip(&poll.options) {
                if slot.is_none()
                    && match &image.file_sha256 {
                        Some(hash) => option.matches_image(hash),
                        None => {
                            image.parent_id.is_some()
                                && image.option_name.as_ref() == Some(&option.name)
                        }
                    }
                {
                    *slot = Some(m)
                }
            }
        }
        Some(slots)
    }
}

fn persistent(m: &Message) -> bool {
    !m.ephemerality.view_once && m.ephemerality.expiration_seconds.is_none()
}
