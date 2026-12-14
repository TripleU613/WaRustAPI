//! Android 2.26.43.72 8uD.A05, applied to a fresh manifest slot.
use super::{PackAnimation, PackArchive, PackMedia, StickerMetadata, StickerTrait, animation};

impl PackAnimation {
    /// ABT.A08 reads customProps from 9zN.A00 even with an override.
    pub fn original_metadata(&self) -> Option<StickerMetadata> {
        StickerMetadata::from_wrapper(&animation::embedded(&self.animation_json)?)
    }

    /// ABT.A09 uses the effective wrapper from 9zN.A01.
    pub fn effective_metadata(&self) -> Option<StickerMetadata> {
        StickerMetadata::from_wrapper(self.metadata.as_deref()?)
    }
}

/// Local display projection. Sender flags do not grant entitlements.
#[derive(Clone, PartialEq, Eq)]
pub struct StickerDisplay {
    /// Manifest or file emoji label after the refresh.
    pub emoji_label: String,
    /// Resolved accessibility text.
    pub accessibility_text: String,
    /// The projected AHF.A04 flag. WAS uses the original custom properties.
    pub premium: bool,
    /// Only the AI and avatar flags copied by 8uD.A05.
    pub traits: Vec<StickerTrait>,
    /// Optional avatar template from effective metadata.
    pub avatar_template: Option<String>,
}
impl std::fmt::Debug for StickerDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StickerDisplay([redacted])")
    }
}

impl PackArchive {
    /// Apply one refresh to the original labels at a manifest index. Pass
    /// attached metadata for the same slot, or None for a fresh file read.
    /// Missing preview files retain their labels. Only invalid indices return
    /// None. The extractor is used for fresh non-Lottie slots only.
    pub fn display_properties(
        &self,
        index: usize,
        attached: Option<&StickerMetadata>,
        was_limit_bytes: u64,
        extract_webp: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Option<StickerDisplay> {
        self.resolve_display(index, attached, was_limit_bytes, extract_webp)
            .map(|(display, _)| display)
    }

    pub(super) fn resolve_display(
        &self,
        index: usize,
        attached: Option<&StickerMetadata>,
        was_limit_bytes: u64,
        extract_webp: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Option<(StickerDisplay, Option<StickerMetadata>)> {
        let (emoji, accessibility) = self.labels.get(index)?;
        let was = self.lottie[index] || self.handlers[index] == Some(PackMedia::Was);
        let animation = if was {
            self.sticker(index)
                .and_then(|b| animation::load(b, was_limit_bytes))
        } else {
            None
        };
        let original = animation
            .as_ref()
            .and_then(PackAnimation::original_metadata);
        let fresh = if attached.is_some() {
            None
        } else if was {
            animation
                .as_ref()
                .and_then(PackAnimation::effective_metadata)
        } else {
            self.sticker_metadata(index, was_limit_bytes, extract_webp)
        };
        let current = attached.or(fresh.as_ref());
        // 8uD.A05 0042..006e and 017a..01a6. The initial premium
        // field is zero in 90t.A00. Only the literal integer one sets it.
        let premium = if was { original.as_ref() } else { current }.is_some_and(|m| m.premium == 1);
        let mut out = StickerDisplay {
            emoji_label: emoji.clone(),
            accessibility_text: accessibility.clone(),
            premium,
            traits: Vec::new(),
            avatar_template: None,
        };
        if let Some(m) = current {
            // Attached metadata fills empty slots. Newly extracted metadata
            // replaces labels, except for blank accessibility text.
            let use_text = if attached.is_some() {
                accessibility.is_empty() && !m.accessibility_text.is_empty()
            } else {
                !m.accessibility_text.chars().all(animation::blank)
            };
            if use_text {
                out.accessibility_text.clone_from(&m.accessibility_text);
            }
            if (attached.is_none() || emoji.is_empty()) && !m.emojis.is_empty() {
                // ABj.A00 joins file code points with spaces.
                out.emoji_label = m.emojis.join(" ");
            }
            use StickerTrait::*;
            out.traits = [Avatar, Ai, AvatarCountry, AvatarInstant, AvatarSocial]
                .into_iter()
                .filter(|flag| m.traits.contains(flag))
                .collect();
            out.avatar_template.clone_from(&m.avatar_template);
        }
        Some((out, fresh))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{archive, pack};
    use super::*;
    const LABELS:&[u8]=br#"{"emojis":["x","y"],"accessibility-text":"file","premium":1,"is-first-party-sticker":1,"is-ai-sticker":1,"is-avatar-sticker":1,"avatar-sticker-template-id":"a"}"#;

    #[test]
    fn attached_and_fresh_have_different_precedence() {
        let mut p = pack(&["a.webp", "a.webp", "missing.webp"]);
        p.stickers[0].emojis = vec!["one".into(), "two".into()];
        p.stickers[0].accessibility_label = "manifest".into();
        let a = p
            .preview_archive(&archive(&[("a.webp", b"bytes")]), 16, |_, _| true)
            .unwrap();
        let m = StickerMetadata::from_webp_metadata(LABELS).unwrap();
        let attached = a.display_properties(0, Some(&m), 0, |_| panic!()).unwrap();
        assert_eq!(attached.emoji_label, "one, two");
        assert_eq!(attached.accessibility_text, "manifest");
        let fresh = a
            .display_properties(0, None, 0, |_| Some(LABELS.to_vec()))
            .unwrap();
        assert_eq!(fresh.emoji_label, "x y");
        assert_eq!(fresh.accessibility_text, "file");
        assert!(fresh.premium);
        assert_eq!(fresh.traits, [StickerTrait::Avatar, StickerTrait::Ai]);
        assert_eq!(fresh.avatar_template.as_deref(), Some("a"));
        assert_eq!(format!("{fresh:?}"), "StickerDisplay([redacted])");
        assert_eq!(
            a.display_properties(1, Some(&m), 0, |_| panic!()).unwrap(),
            fresh
        );
        assert!(
            !a.display_properties(2, None, 0, |_| panic!())
                .unwrap()
                .premium
        );
        assert!(a.display_properties(3, None, 0, |_| panic!()).is_none());
    }
    #[test]
    fn blank_is_not_empty_for_attached_text() {
        let p = pack(&["a.webp"]);
        let a = p
            .read_archive(&archive(&[("a.webp", b"x")]), 16, |_, _| true)
            .unwrap();
        let bytes = br#"{"accessibility-text":"  ","premium":2}"#;
        let m = StickerMetadata::from_webp_metadata(bytes).unwrap();
        let cached = a.display_properties(0, Some(&m), 0, |_| panic!()).unwrap();
        assert_eq!(cached.accessibility_text, "  ");
        assert!(!cached.premium);
        let fresh = a
            .display_properties(0, None, 0, |_| Some(bytes.to_vec()))
            .unwrap();
        assert_eq!(fresh.accessibility_text, "");
    }
    #[test]
    fn was_premium_uses_original_while_labels_use_override() {
        for (original, override_code) in [(0, 1), (1, 0), (2, 1)] {
            let body = format!(r#"{{"customProps":{{"premium":{original}}}}}"#);
            let replacement = format!(r#"{{"premium":{override_code},"emojis":["override"]}}"#);
            let inner = archive(&[
                ("animation/animation.json", body.as_bytes()),
                (animation::OVERRIDE, replacement.as_bytes()),
            ]);
            let mut p = pack(&["a.was", "a.was"]);
            p.stickers[0].mime_type = "application/was".into();
            p.stickers[1].lottie = true;
            let a = p
                .read_archive(&archive(&[("a.was", &inner)]), 32, |_, _| true)
                .unwrap();
            let animation = a.animation(0, 16384).unwrap();
            assert_eq!(animation.original_metadata().unwrap().premium, original);
            let effective = animation.effective_metadata().unwrap();
            assert_eq!(effective.premium, override_code);
            for i in 0..2 {
                for attached in [None, Some(&effective)] {
                    let display = a
                        .display_properties(i, attached, 16384, |_| panic!())
                        .unwrap();
                    assert_eq!(display.premium, original == 1);
                    assert_eq!(display.emoji_label, "override");
                }
            }
        }
    }
}
