//! Android 2.26.43.72 18f.A14. See docs/protocol/android-polls.md.
use super::{AndroidPoll, AndroidPollOption, PollOptionImage};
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

impl PollOptionImage {
    pub(crate) fn belongs_to(&self, parent: &crate::model::MessageId, earlier: bool) -> bool {
        match (&self.parent_id, &self.pending_parent_id) {
            (Some(id), None) => id == parent,
            (None, Some(id)) => earlier && id == parent,
            _ => false,
        }
    }
}

impl AndroidPoll {
    fn bind_image<'a>(
        &self,
        slots: &mut [Option<&'a Message>],
        m: &'a Message,
        image: &PollOptionImage,
    ) {
        // 18f.A14 0054..00a2 takes the first equal child for each
        // label independently. Multiple labels may use one attachment.
        for (slot, option) in slots.iter_mut().zip(&self.options) {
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

    /// Reproduce an Android image poll load followed by optional additions.
    /// Supply current linked rows from one account with signed Android sort IDs.
    /// Ties preserve supplied order. Additions come in callback order.
    /// For historical events, use images_from_journal to handle removals.
    pub fn images_from_android_rows<'a>(
        header: &Message,
        loaded: impl IntoIterator<Item = (&'a Message, i64)>,
        additions: impl IntoIterator<Item = &'a Message>,
    ) -> Option<Vec<Option<&'a Message>>> {
        let MessageContent::AndroidPoll { poll, .. } = &header.content else {
            return None;
        };
        if !poll.images || poll.end_time_ms.is_some_and(|t| t != 0) || !persistent(header) {
            return None;
        }
        // Android 2.26.43.72 8QM.BbA 004c..00b2 iterates 0y7.AW6's
        // available_message_view cursor in ascending message.sort_id order.
        let mut rows: Vec<_> = loaded.into_iter().collect();
        rows.sort_by_key(|&(_, sort_id)| sort_id);
        let mut slots = vec![None; poll.options.len()];
        let eligible = |m: &Message| {
            matches!(&m.content, MessageContent::PollOptionImage{image,..} if image.belongs_to(&header.key.id,false))
                && m.key.id != header.key.id
                && same_author(&header.key, &m.key)
                && persistent(m)
        };
        for (m, _) in rows {
            if eligible(m)
                && let MessageContent::PollOptionImage { image, .. } = &m.content
            {
                poll.bind_image(&mut slots, m, image);
            }
        }
        // FZn.Cw8 0038..005c copies 18f.A13's non-null winners in option
        // order before appending. A shared image may now win another slot.
        for added in additions {
            if !eligible(added) {
                continue;
            }
            let previous = std::mem::replace(&mut slots, vec![None; poll.options.len()]);
            for m in previous.into_iter().flatten().chain(std::iter::once(added)) {
                if let MessageContent::PollOptionImage { image, .. } = &m.content {
                    poll.bind_image(&mut slots, m, image);
                }
            }
        }
        Some(slots)
    }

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
            poll.bind_image(&mut slots, m, image);
        }
        Some(slots)
    }
}

fn persistent(m: &Message) -> bool {
    !m.ephemerality.view_once && m.ephemerality.expiration_seconds.is_none()
}

/// Offline state for one Android 18f parent. Use complete message keys
/// for K. The outer None means unloaded, inner None means unmatched.
pub struct PollImageState<K> {
    /// Raw nullable 18U.A0M.
    pub status: Option<i32>,
    /// Current winners in label order, as returned by images_from_android_rows.
    pub winners: Option<Vec<Option<K>>>,
}

/// Android 2.26.43.72 MediaPollAssociationProvider callbacks for one parent.
pub enum PollImageCallback<'a, K> {
    /// FZn.Cw7 on the associated parent.
    Remove,
    /// FZn.CwC, with the caller's notification override.
    Commit {
        /// Request the parent update even without a status change.
        force: bool,
    },
    /// FZn.CwD checks the supplied child's full key against current winners.
    Refresh(&'a K),
}

/// Ordered local effects. No persistence or observer is invoked here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PollImageEffects {
    /// 0a2.A09(-1), then 0UG.A0P(45) and A0L when a chat is available.
    pub update_parent: bool,
    /// A later 0UG.A0P(-1) after clearing loaded data.
    pub invalidated: bool,
}

impl<K> std::fmt::Debug for PollImageState<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollImageState([redacted])")
    }
}

impl<K> std::fmt::Debug for PollImageCallback<'_, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollImageCallback([redacted])")
    }
}

impl<K: PartialEq> PollImageState<K> {
    /// Apply a callback to an Android poll. Supply the raw signed association
    /// count (None for an empty cursor), never a count of matched labels.
    /// Set image_child for a 1g4 child. Remove ignores both inputs.
    pub fn apply(
        &mut self,
        poll: &AndroidPoll,
        callback: PollImageCallback<'_, K>,
        image_child: bool,
        associations: Option<i32>,
    ) -> PollImageEffects {
        if matches!(callback, PollImageCallback::Remove) {
            // FZn.Cw7 -> B20.A1A writes 100, leaving the cache alone.
            self.status = Some(100);
            return PollImageEffects::default();
        }
        // FZn.A00 only skips an explicit zero. DBc.A1J writes zero.
        let completed = image_child
            && self.status != Some(0)
            && usize::try_from(associations.unwrap_or_default())
                .is_ok_and(|n| n >= poll.options.len());
        if completed {
            self.status = Some(0);
        }
        let update_parent =
            completed || matches!(callback, PollImageCallback::Commit { force: true });
        // FZn.CwD runs this independently, even after A00 returned false.
        let invalidated = matches!(callback, PollImageCallback::Refresh(key) if self.winners.as_ref().is_some_and(|slots| !slots.iter().flatten().any(|k| k==key)));
        if invalidated {
            self.winners = None;
        }
        PollImageEffects {
            update_parent,
            invalidated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PollImageCallback::{Commit, Refresh, Remove};

    #[test]
    fn association_counts_and_loaded_winners_are_independent() {
        let poll = AndroidPoll {
            version: 1,
            name: "?".into(),
            options: ["a", "b"]
                .map(|name| AndroidPollOption {
                    name: name.into(),
                    hash: None,
                    correct: false,
                })
                .to_vec(),
            selectable_count: 1,
            images: true,
            quiz: false,
            end_time_ms: None,
            hide_participant_name: None,
            allow_add_option: None,
        };
        let mut state = PollImageState {
            status: None,
            winners: Some(vec![Some(1), None]),
        };
        let quiet = PollImageEffects::default();
        for count in [None, Some(-1), Some(1)] {
            assert_eq!(state.apply(&poll, Refresh(&1), true, count), quiet);
        }
        assert_eq!(state.apply(&poll, Refresh(&1), false, Some(2)), quiet);
        assert_eq!(state.status, None);
        let both = state.apply(&poll, Refresh(&2), true, Some(2));
        assert!(both.update_parent && both.invalidated);
        assert_eq!(state.status, Some(0));
        assert!(state.winners.is_none());
        assert_eq!(state.apply(&poll, Refresh(&2), true, Some(3)), quiet);
        state.winners = Some(vec![]);
        let missing = state.apply(&poll, Refresh(&2), false, None);
        assert!(!missing.update_parent && missing.invalidated);
        assert!(
            state
                .apply(&poll, Commit { force: true }, false, None)
                .update_parent
        );
        state.winners = Some(vec![Some(1), Some(1)]);
        assert_eq!(state.apply(&poll, Remove, true, Some(3)), quiet);
        assert_eq!(state.status, Some(100));
        assert!(
            state
                .apply(&poll, Commit { force: false }, true, Some(3))
                .update_parent
        );
        assert_eq!(state.status, Some(0));
        assert_eq!(state.winners, Some(vec![Some(1), Some(1)]));
    }
}
