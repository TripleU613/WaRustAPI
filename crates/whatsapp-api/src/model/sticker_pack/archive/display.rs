//! Android 2.26.43.72 A6o.A01 display metadata from validated stickers.
use super::{PackArchive, PackMedia, animation};
use serde_json::Value;

/// Informational claims from the file, never an indication of trust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickerTrait {
    /// is-first-party-sticker
    FirstParty,
    /// is-from-sticker-maker
    StickerMaker,
    /// is-avatar-sticker
    Avatar,
    /// is-ai-sticker
    Ai,
    /// is-avatar-country-sticker
    AvatarCountry,
    /// is-avatar-instant-sticker
    AvatarInstant,
    /// is-avatar-social-sticker
    AvatarSocial,
    /// is-from-user-created-pack
    UserCreatedPack,
    /// is-text-sticker
    Text,
}

/// Sender-supplied fields. Store links are inert text.
#[derive(Clone, PartialEq, Eq)]
pub struct StickerMetadata {
    /// sticker-pack-id
    pub pack_id: Option<String>,
    /// sticker-pack-name
    pub pack_name: Option<String>,
    /// sticker-pack-publisher
    pub publisher: Option<String>,
    /// android-app-store-link
    pub android_link: Option<String>,
    /// ios-app-store-link
    pub ios_link: Option<String>,
    /// avatar-sticker-template-id
    pub avatar_template: Option<String>,
    /// avatar-sticker-style
    pub avatar_style: Option<String>,
    /// avatar-sticker-revision-id
    pub avatar_revision: Option<String>,
    /// origin-pack-id
    pub origin_pack_id: Option<String>,
    /// File emoji labels, independently of the manifest.
    pub emojis: Vec<String>,
    /// File accessibility text.
    pub accessibility_text: String,
    /// Integer flags equal to one.
    pub traits: Vec<StickerTrait>,
    /// Uninterpreted sticker-maker-source-type.
    pub maker_source: i32,
    /// Uninterpreted premium integer.
    pub premium: i32,
    /// Optional sound-sha256 label, without digest verification.
    pub sound_sha256: Option<String>,
}

impl std::fmt::Debug for StickerMetadata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StickerMetadata([redacted])")
    }
}

impl PackArchive {
    /// Resolve display metadata from a validated local file. Supply a native
    /// WebP extractor returning JSON bytes. WAS uses the nested byte budget.
    /// Unavailable slots and failed parsing yield None.
    pub fn sticker_metadata(
        &self,
        index: usize,
        was_limit_bytes: u64,
        extract_webp: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
    ) -> Option<StickerMetadata> {
        let bytes = self.sticker(index)?;
        // 90t.A00 -> AHF.A01/A06 -> 8uD.A03. Unlike content hashing,
        // the Lottie flag suffices even with a missing WAS MIME type.
        if *self.lottie.get(index)? || *self.handlers.get(index)? == Some(PackMedia::Was) {
            animation::load(bytes, was_limit_bytes)?.effective_metadata()
        } else {
            StickerMetadata::from_webp_metadata(&extract_webp(bytes)?)
        }
    }
}

// 1UO.nextValue increments depth only on entering an array or object.
fn within_depth(value: &Value, left: usize) -> bool {
    match value {
        Value::Array(items) => left > 0 && items.iter().all(|v| within_depth(v, left - 1)),
        Value::Object(items) => left > 0 && items.values().all(|v| within_depth(v, left - 1)),
        _ => true,
    }
}

fn string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

// A6o.A00 and StringUtils.A0D use Java substring with UTF-16 offsets.
pub(super) fn cut(text: &str, limit: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(limit).collect::<Vec<_>>())
}

fn emojis(raw: &Value) -> Vec<String> {
    match raw {
        // A6o.A01 0048..007e checks nonempty length, including spaces.
        Value::Array(items) => items
            .iter()
            .filter(|v| !v.is_null())
            .map(string)
            .filter(|s| !s.is_empty())
            .collect(),
        // 0090..0140 removes one code unit on either end without
        // checking for brackets. Preserve spacing in nonblank labels.
        Value::String(s) => {
            let units = s.encode_utf16().collect::<Vec<_>>();
            if units.len() <= 2 {
                return Vec::new();
            }
            String::from_utf16_lossy(&units[1..units.len() - 1])
                .split(',')
                .filter(|s| !s.chars().all(animation::blank))
                .map(str::to_owned)
                .collect()
        }
        _ => Vec::new(),
    }
}

impl StickerMetadata {
    /// Parse already extracted WebP metadata bytes, excluding image headers.
    pub fn from_webp_metadata(bytes: &[u8]) -> Option<Self> {
        // A6o.A02 and 1sp.A08 pass depth four to 1UO.
        if bytes.len() > 2048 {
            return None;
        }
        let value: Value = serde_json::from_str(&String::from_utf8_lossy(bytes)).ok()?;
        if !within_depth(&value, 4) {
            return None;
        }
        Self::parse(&value)
    }

    pub(super) fn from_wrapper(wrapper: &str) -> Option<Self> {
        // Local limit before building the property tree.
        if wrapper.len() > 64 * 1024 {
            return None;
        }
        let parsed: Value = serde_json::from_str(wrapper).ok()?;
        Self::parse(parsed.get("customProps")?)
    }

    fn parse(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let text = |key: &str, n| obj.get(key).map(|x| cut(&string(x), n));
        let number = |key: &str| match obj.get(key) {
            Some(Value::Number(n)) => n
                .as_i64()
                .map_or_else(|| n.as_f64().unwrap_or_default() as i32, |x| x as i32),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or_default() as i32,
            _ => 0,
        };
        // A6o.A01 017a..0338, 2L9.A1O compares optInt with one.
        let traits = [
            ("is-first-party-sticker", StickerTrait::FirstParty),
            ("is-from-sticker-maker", StickerTrait::StickerMaker),
            ("is-avatar-sticker", StickerTrait::Avatar),
            ("is-ai-sticker", StickerTrait::Ai),
            ("is-avatar-country-sticker", StickerTrait::AvatarCountry),
            ("is-avatar-instant-sticker", StickerTrait::AvatarInstant),
            ("is-avatar-social-sticker", StickerTrait::AvatarSocial),
            ("is-from-user-created-pack", StickerTrait::UserCreatedPack),
            ("is-text-sticker", StickerTrait::Text),
        ]
        .into_iter()
        .filter_map(|(k, t)| (number(k) == 1).then_some(t))
        .collect();
        Some(Self {
            pack_id: text("sticker-pack-id", 256),
            pack_name: text("sticker-pack-name", 256),
            publisher: text("sticker-pack-publisher", 256),
            android_link: text("android-app-store-link", 512),
            ios_link: text("ios-app-store-link", 512),
            avatar_template: text("avatar-sticker-template-id", 256),
            avatar_style: text("avatar-sticker-style", 64),
            avatar_revision: text("avatar-sticker-revision-id", 256),
            origin_pack_id: text("origin-pack-id", 256),
            emojis: emojis(&v["emojis"]),
            accessibility_text: text("accessibility-text", 255).unwrap_or_default(),
            maker_source: number("sticker-maker-source-type"),
            premium: number("premium"),
            traits,
            sound_sha256: obj
                .get("sound-sha256")
                .map(string)
                .filter(|s| s.encode_utf16().count() <= 64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{archive, pack};
    use super::*;
    use serde_json::json;
    #[test]
    fn array_and_string_emoji_rules_are_distinct() {
        let m = StickerMetadata::parse(&json!({"emojis":["",null," ","🕊️","a,b",42]})).unwrap();
        assert_eq!(m.emojis, [" ", "🕊️", "a,b", "42"]);
        let m = StickerMetadata::parse(&json!({"emojis":"[ 🕊️, ,a,b,,]"})).unwrap();
        assert_eq!(m.emojis, [" 🕊️", "a", "b"]);
        assert_eq!(emojis(&json!("xabcx")), ["abc"]);
        assert!(emojis(&json!("[]")).is_empty());
    }
    #[test]
    fn utf16_limits_flags_and_redaction() {
        let m = StickerMetadata::parse(&json!({"sticker-pack-id":"a".repeat(257),
        "accessibility-text":"😀".repeat(128),"android-app-store-link":"b".repeat(513),
        "sound-sha256":"😀".repeat(33),"avatar-sticker-style":"x".repeat(65),
        "premium":-4,"sticker-maker-source-type":"12","is-avatar-sticker":"1",
        "is-first-party-sticker":true,"is-from-user-created-pack":2,"is-text-sticker":1}))
        .unwrap();
        assert_eq!(m.traits, [StickerTrait::Avatar, StickerTrait::Text]);
        assert_eq!((m.premium, m.maker_source), (-4, 12));
        assert_eq!(m.sound_sha256, None);
        assert_eq!(m.accessibility_text.encode_utf16().count(), 255);
        assert!(m.accessibility_text.ends_with('�'));
        assert_eq!(format!("{m:?}"), "StickerMetadata([redacted])");
        assert_eq!(m.pack_id.unwrap().len(), 256);
        assert_eq!(m.android_link.unwrap().len(), 512);
        assert_eq!(m.avatar_style.unwrap().len(), 64);
    }
    #[test]
    fn webp_bytes_and_container_depth() {
        let mut data = br#"{"x":[{"a":[1]}]}"#.to_vec();
        data.resize(2048, b' ');
        assert!(StickerMetadata::from_webp_metadata(&data).is_some());
        data.push(b' ');
        assert!(StickerMetadata::from_webp_metadata(&data).is_none());
        for bad in [r#"{"x":[{"a":[{}]}]}"#, "[]", "{"] {
            assert!(StickerMetadata::from_webp_metadata(bad.as_bytes()).is_none());
        }
    }
    #[test]
    fn dispatch_uses_lottie_or_mime_and_skips_missing_slots() {
        let mut p = pack(&["a.was", "a.was", "a.webp", "missing.webp"]);
        p.stickers[0].lottie = true;
        p.stickers[1].mime_type = "application/was".into();
        let inner = archive(&[
            (
                "animation/animation.json",
                br#"{"customProps":{"premium":1}}"#,
            ),
            (
                "animation/animation.json.overridden_metadata",
                br#"{"premium":2}"#,
            ),
        ]);
        let files = archive(&[("a.was", &inner), ("a.webp", b"fixture")]);
        let a = p.preview_archive(&files, 32, |_, _| true).unwrap();
        for i in 0..2 {
            assert_eq!(
                a.sticker_metadata(i, 16384, |_| panic!()).unwrap().premium,
                2
            );
        }
        assert_eq!(
            a.sticker_metadata(2, 0, |bytes| {
                assert_eq!(bytes, b"fixture");
                Some(br#"{"premium":3}"#.to_vec())
            })
            .unwrap()
            .premium,
            3
        );
        assert!(a.sticker_metadata(3, 0, |_| panic!()).is_none());
    }
}
