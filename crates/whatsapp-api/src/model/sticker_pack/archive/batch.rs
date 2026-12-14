//! Android 2.26.43.72 ABM.A04 and 8uD.A06 local list refresh.
use super::{PackArchive, StickerDisplay, StickerMetadata};

/// An ordered view tied to one immutable archive. Metadata is retained
/// per manifest position until this view is dropped.
pub struct PackDisplay<'a> {
    archive: &'a PackArchive,
    slots: Vec<(StickerDisplay, Option<StickerMetadata>)>,
}

impl std::fmt::Debug for PackDisplay<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackDisplay([redacted])")
    }
}

impl PackArchive {
    /// Start with manifest labels and no attached file metadata. Call
    /// refresh to load available sticker properties.
    pub fn display_batch(&self) -> PackDisplay<'_> {
        PackDisplay {
            archive: self,
            slots: self
                .labels
                .iter()
                .map(|(emoji, text)| {
                    (
                        StickerDisplay {
                            emoji_label: emoji.clone(),
                            accessibility_text: text.clone(),
                            premium: false,
                            traits: Vec::new(),
                            avatar_template: None,
                        },
                        None,
                    )
                })
                .collect(),
        }
    }
}

impl PackDisplay<'_> {
    /// Read only available slots without metadata, in manifest order.
    /// Return the number of newly populated slots. Unsuccessful reads
    /// remain eligible on the next explicit call. No files are opened.
    pub fn refresh(
        &mut self,
        was_limit_bytes: u64,
        mut extract_webp: impl FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> usize {
        let mut count = 0;
        for (index, slot) in self.slots.iter_mut().enumerate() {
            // 8uD.A06 002a..0046 skips A07 != null and absent/empty A0E.
            if slot.1.is_some() || self.archive.sticker(index).is_none() {
                continue;
            }
            if let Some((display, Some(metadata))) =
                self.archive
                    .resolve_display(index, None, was_limit_bytes, &mut extract_webp)
            {
                *slot = (display, Some(metadata));
                count += 1;
            }
        }
        count
    }

    /// ABK.A03 retains list order, including slots with no local media.
    pub fn entries(
        &self,
    ) -> impl ExactSizeIterator<Item = (&StickerDisplay, Option<&StickerMetadata>)> {
        self.slots
            .iter()
            .map(|(display, metadata)| (display, metadata.as_ref()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        animation,
        tests::{archive, pack},
    };

    #[test]
    fn descriptions_follow_metadata_refresh_without_losing_missing_entries() {
        let mut p = pack(&["a.webp", "missing.webp"]);
        p.stickers[0].accessibility_label = "short".into();
        p.stickers[0].emojis = vec!["a".into(), "b".into()];
        p.stickers[1].accessibility_label = "unavailable".into();
        let archive = p
            .preview_archive(&archive(&[("a.webp", b"a")]), 32, |_, _| true)
            .unwrap();
        let mut list = archive.display_batch();
        let labels =
            |l: &super::PackDisplay<'_>| l.descriptions().map(|d| d.english()).collect::<Vec<_>>();
        assert_eq!(
            labels(&list),
            ["Sticker with a, b", "Sticker - unavailable"]
        );
        assert_eq!(
            list.refresh(0, |_| Some(
                br#"{"accessibility-text":"a green pear"}"#.to_vec()
            )),
            1
        );
        assert_eq!(
            labels(&list),
            ["Sticker - a green pear", "Sticker - unavailable"]
        );
    }

    #[test]
    fn retries_only_unresolved_files_and_keeps_manifest_positions() {
        let mut p = pack(&["a.webp", "missing.webp", "a.webp", "b.webp"]);
        p.stickers[1].accessibility_label = "unavailable".into();
        p.stickers[2].accessibility_label = "original".into();
        let a = p
            .preview_archive(
                &archive(&[("b.webp", b"b"), ("a.webp", b"a")]),
                32,
                |_, _| true,
            )
            .unwrap();
        let mut list = a.display_batch();
        assert_eq!(format!("{list:?}"), "PackDisplay([redacted])");
        assert_eq!(list.entries().len(), 4);
        let mut calls = Vec::new();
        assert_eq!(
            list.refresh(0, |bytes| {
                calls.push(bytes[0]);
                match calls.len() {
                    1 => Some(br#"{"accessibility-text":"first"}"#.to_vec()),
                    2 => Some(b"invalid".to_vec()),
                    _ => Some(b"{}".to_vec()),
                }
            }),
            2
        );
        assert_eq!(calls, b"aab");
        let snapshot: Vec<_> = list
            .entries()
            .map(|(s, m)| (s.accessibility_text.as_str(), m.is_some()))
            .collect();
        assert_eq!(
            snapshot,
            [
                ("first", true),
                ("unavailable", false),
                ("original", false),
                ("", true)
            ]
        );
        assert_eq!(
            list.refresh(0, |bytes| {
                assert_eq!(bytes, b"a");
                Some(br#"{"accessibility-text":"second"}"#.to_vec())
            }),
            1
        );
        assert_eq!(list.refresh(0, |_| panic!()), 0);
        assert_eq!(
            list.entries().nth(2).unwrap().0.accessibility_text,
            "second"
        );
        assert_eq!(list.entries().next().unwrap().0.accessibility_text, "first");
        assert!(a.display_batch().entries().all(|(_, m)| m.is_none()));
    }

    #[test]
    fn was_refresh_reuses_original_premium_and_effective_labels() {
        let mut p = pack(&["a.was"]);
        p.stickers[0].lottie = true;
        let inner = archive(&[
            (
                "animation/animation.json",
                br#"{"customProps":{"premium":1}}"#,
            ),
            (animation::OVERRIDE, br#"{"emojis":["a","b"],"premium":2}"#),
        ]);
        let a = p
            .read_archive(&archive(&[("a.was", &inner)]), 32, |_, _| true)
            .unwrap();
        let mut list = a.display_batch();
        assert_eq!(list.refresh(0, |_| panic!()), 0);
        assert_eq!(list.refresh(16384, |_| panic!()), 1);
        assert_eq!(list.refresh(0, |_| panic!()), 0);
        let (display, metadata) = list.entries().next().unwrap();
        assert_eq!(display.emoji_label, "a b");
        assert!(display.premium);
        assert_eq!(metadata.unwrap().premium, 2);
    }

    #[test]
    fn empty_list_is_a_noop() {
        let a = pack(&[])
            .read_archive(&archive(&[]), 16, |_, _| panic!())
            .unwrap();
        let mut list = a.display_batch();
        assert_eq!(list.refresh(0, |_| panic!()), 0);
        assert_eq!(list.entries().len(), 0);
    }
}
