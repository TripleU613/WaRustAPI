//! Android 2.26.43.72 loaded album assembly. See docs/protocol/album-links.md.
use super::message::{Album, MediaKind, Message, MessageContent};
use std::collections::HashSet;

/// A borrowed view over already-linked messages from one account.
/// Sender expectations stay separate from observed counts.
pub struct AlbumView<'a> {
    /// The album declaration.
    pub header: &'a Album,
    /// Verified members in stable ascending local order.
    pub members: Vec<&'a Message>,
    /// Distinct image members.
    pub images: usize,
    /// Distinct video members.
    pub videos: usize,
}

impl<'a> AlbumView<'a> {
    /// Assemble committed events from one account. Supply Android 18U.A0l
    /// order keys where known. Use -1 for all members to keep input order
    /// when those keys are unavailable. Do not use DiF.messageIndex.
    pub fn assemble(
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
            // FZm.CxS and 7vc.A00/A01 check chat and author. Compare
            // user identities across devices without inferring aliases.
            if m.key.chat != header.key.chat
                || m.key.direction != header.key.direction
                || m.key.sender.as_ref().map(|s| &s.contact)
                    != header.key.sender.as_ref().map(|s| &s.contact)
                || m.key.id == header.key.id
            {
                continue;
            }
            let MessageContent::Media { reference, .. } = &m.content else {
                continue;
            };
            if !reference
                .album
                .as_ref()
                .is_some_and(|link| link.parent_id == header.key.id)
            {
                continue;
            }
            // FZm.CxT, F3O.A02/A04. GIF playback is type 13.
            match reference.kind {
                MediaKind::Image if seen.insert(&m.key.id) => images += 1,
                MediaKind::Video
                    if !m
                        .media_display
                        .as_ref()
                        .is_some_and(|d| d.gif_playback == Some(true))
                        && seen.insert(&m.key.id) =>
                {
                    videos += 1
                }
                _ => continue,
            }
            accepted.push((m, order));
        }
        // FZm.Cw8 00ce..010e inserts before the first strictly greater
        // signed long. A stable sort gives identical ties for a loaded batch.
        accepted.sort_by_key(|&(_, order)| order);
        Some(Self {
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
