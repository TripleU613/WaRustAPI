//! Android 2.26.43.72 FZm.CwC and CwD. See docs/protocol/album-links.md.
use std::collections::HashMap;
use std::hash::Hash;

/// One Ej6 or Ej7 entry, independent of stored album counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlbumCallbackCount {
    /// Parent 18U.A0k.
    pub parent_row: i64,
    /// Ej6/Ej7.A00, incremented only for child type 1.
    pub images: i64,
    /// Ej6/Ej7.A01, incremented only for child type 3.
    pub videos: i64,
}

/// Per-account observer state. K is the full chat identity.
/// The maps can have different histories before a callback.
pub struct AlbumCallbacks<K> {
    /// DDv.A00 in first-seen parent order within each chat.
    pub first: HashMap<K, Vec<AlbumCallbackCount>>,
    /// IaT.A01 in first-seen parent order within each chat.
    pub second: HashMap<K, Vec<AlbumCallbackCount>>,
}

impl<K> Default for AlbumCallbacks<K> {
    fn default() -> Self {
        Self {
            first: HashMap::new(),
            second: HashMap::new(),
        }
    }
}

impl<K> std::fmt::Debug for AlbumCallbacks<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AlbumCallbacks([redacted])")
    }
}

/// Side effects requested by FZm.CwC for an 18i parent, in call order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlbumCommit {
    /// Request 0G2.A0E on the album.
    pub dispatch: bool,
    /// Request 0a2.A09(-1) on the album.
    pub update: bool,
    /// 0UG.A0P notification code.
    pub notification: i32,
}

/// Supplied Android 0fy state for the parent chat.
#[derive(Debug, Default, Clone, Copy)]
pub struct AlbumChatState {
    /// 0fy.A03.
    pub active: bool,
    /// A01 is present and 09W.A00 finds equal nullable chat IDs.
    pub matches_parent: bool,
    /// Result of 0KC.A0M.
    pub a0m: bool,
}

impl AlbumChatState {
    /// Evaluate 0fy.A01, accepting no provider separately from a null chat.
    pub fn from_provider<K: PartialEq>(
        active: bool,
        provider: Option<Option<&K>>,
        parent: Option<&K>,
        a0m: bool,
    ) -> Self {
        Self {
            active,
            matches_parent: provider.is_some_and(|chat| chat == parent),
            a0m,
        }
    }
}

impl<K: Clone + Eq + Hash> AlbumCallbacks<K> {
    /// Replay CwC on an album. Supply the child chat, 1dW.A02 and
    /// 18U.A0i (None for a non-1eQ child). Repeated callbacks count again.
    pub fn commit(
        &mut self,
        parent_row: i64,
        child_chat: Option<&K>,
        key_bit: bool,
        media_kind: Option<i32>,
        chat: AlbumChatState,
        force: bool,
    ) -> AlbumCommit {
        if !key_bit && let (Some(key), Some(kind)) = (child_chat, media_kind) {
            // FZm.CwC searches the two lists independently by parent row.
            for map in [&mut self.first, &mut self.second] {
                let entries = map.entry(key.clone()).or_default();
                let index = entries
                    .iter()
                    .position(|e| e.parent_row == parent_row)
                    .unwrap_or_else(|| {
                        entries.push(AlbumCallbackCount {
                            parent_row,
                            ..Default::default()
                        });
                        entries.len() - 1
                    });
                let entry = &mut entries[index];
                match kind {
                    1 => entry.images = entry.images.wrapping_add(1),
                    3 => entry.videos = entry.videos.wrapping_add(1),
                    _ => {}
                }
            }
        }
        // FZm.CwC 01c6..021a skips A0E when 0fy.A01 returns true.
        AlbumCommit {
            dispatch: media_kind.is_some() && (!chat.active || !chat.matches_parent || chat.a0m),
            update: force,
            notification: 45,
        }
    }
}

impl super::AlbumState {
    /// FZm.CwD parent notification for supplied child A0o bits and
    /// property 0x3c7f. The callback leaves both lists unchanged.
    pub fn refresh_notification(child_flags: i64, suppressed: bool) -> Option<i32> {
        // 0006..0052 tests four separate 18U.A0g masks.
        const ANY: i64 = 0x80000 | 0x20000000 | 0x10000000000 | 0x800000;
        (!suppressed && child_flags & ANY != 0).then_some(-1)
    }
}

#[cfg(test)]
mod tests {
    use super::super::AlbumState;
    use super::*;
    #[test]
    fn observer_counts_are_per_chat_per_parent_and_independent() {
        let mut state = AlbumCallbacks::default();
        let chat = AlbumChatState::default();
        state.first.insert(
            1,
            vec![AlbumCallbackCount {
                parent_row: 9,
                images: i64::MAX,
                videos: 5,
            }],
        );
        for kind in [1, 3, 3, 25] {
            assert_eq!(
                state.commit(9, Some(&1), false, Some(kind), chat, false),
                AlbumCommit {
                    dispatch: true,
                    update: false,
                    notification: 45
                }
            );
        }
        state.commit(7, Some(&1), false, Some(28), chat, false);
        state.commit(9, Some(&2), false, Some(1), chat, false);
        assert_eq!(state.first[&1][0].images, i64::MIN);
        assert_eq!(state.first[&1][0].videos, 7);
        assert_eq!(
            state.second[&1][0],
            AlbumCallbackCount {
                parent_row: 9,
                images: 1,
                videos: 2
            }
        );
        assert_eq!(
            state.second[&1][1],
            AlbumCallbackCount {
                parent_row: 7,
                ..Default::default()
            }
        );
        assert_eq!(state.first[&2][0].images, 1);
        assert_eq!(state.second[&2], state.first[&2]);
    }
    #[test]
    fn parent_updates_do_not_require_counter_changes() {
        let mut state = AlbumCallbacks::<i32>::default();
        let same = AlbumChatState::from_provider::<i32>(true, Some(None), None, false);
        assert!(!state.commit(1, None, false, Some(1), same, false).dispatch);
        for chat in [
            AlbumChatState::from_provider::<i32>(true, None, None, false),
            AlbumChatState::from_provider(true, Some(Some(&1)), Some(&2), false),
            AlbumChatState { a0m: true, ..same },
            AlbumChatState {
                active: false,
                ..same
            },
        ] {
            assert!(
                state
                    .commit(1, Some(&1), true, Some(1), chat, false)
                    .dispatch
            );
        }
        assert_eq!(
            state.commit(1, Some(&1), false, None, AlbumChatState::default(), true),
            AlbumCommit {
                dispatch: false,
                update: true,
                notification: 45
            }
        );
        assert!(state.first.is_empty() && state.second.is_empty());
        for bit in 0..64 {
            let expected = matches!(bit, 19 | 23 | 29 | 40).then_some(-1);
            assert_eq!(
                AlbumState::refresh_notification(1_i64 << bit, false),
                expected
            );
            assert_eq!(AlbumState::refresh_notification(1_i64 << bit, true), None);
        }
        assert_eq!(AlbumState::refresh_notification(-1, false), Some(-1));
    }
}
