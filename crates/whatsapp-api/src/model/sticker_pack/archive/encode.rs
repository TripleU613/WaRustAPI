//! Android 2.26.43.72 ABC.A02 local sticker metadata serialization.
use super::{StickerMetadata, StickerTrait, display};
use serde::ser::{SerializeMap, Serializer};

impl StickerMetadata {
    /// ABC.A01 recognizes these six maker sources. Unknown values remain
    /// available in maker_source and are preserved when writing metadata.
    pub fn recognized_maker_source(&self) -> Option<i32> {
        (1..=6)
            .contains(&self.maker_source)
            .then_some(self.maker_source)
    }

    /// Encode private metadata as ordered UTF-8 JSON. This does not modify
    /// the image or enforce the WebP reader's separate input limit.
    pub fn metadata_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut bytes = Vec::new();
        let mut serializer = serde_json::Serializer::new(&mut bytes);
        let mut map = serializer.serialize_map(None)?;
        // ABC.A02 0008..0064 uses JSONObject.put directly for nullable
        // pack and link fields. ABC.A00 additionally drops empty strings.
        fn text<M: SerializeMap>(
            out: &mut M,
            key: &str,
            value: Option<&str>,
        ) -> Result<(), M::Error> {
            if let Some(s) = value {
                out.serialize_entry(key, s)?;
            }
            Ok(())
        }
        let nonempty = |s: &Option<String>| s.as_deref().is_some_and(|v| !v.is_empty());
        let flag = |kind| self.traits.contains(&kind).then_some(1);
        text(&mut map, "sticker-pack-id", self.pack_id.as_deref())?;
        text(&mut map, "sticker-pack-name", self.pack_name.as_deref())?;
        text(
            &mut map,
            "sticker-pack-publisher",
            self.publisher.as_deref(),
        )?;
        if !self.accessibility_text.is_empty() {
            // ABC.<init> 0088 limits this field even for constructed records.
            map.serialize_entry(
                "accessibility-text",
                &display::cut(&self.accessibility_text, 255),
            )?;
        }
        text(
            &mut map,
            "android-app-store-link",
            self.android_link.as_deref(),
        )?;
        text(&mut map, "ios-app-store-link", self.ios_link.as_deref())?;
        // 8uA.toString -> A2v.A01 appends the original code points.
        if !self.emojis.is_empty() {
            map.serialize_entry("emojis", &self.emojis)?;
        }
        // ABC.A02 00a8..01ca inserts numeric ones in fixed order.
        use StickerTrait::*;
        for (key, kind) in [
            ("is-first-party-sticker", FirstParty),
            ("is-from-sticker-maker", StickerMaker),
            ("is-avatar-sticker", Avatar),
        ] {
            if let Some(one) = flag(kind) {
                map.serialize_entry(key, &one)?;
            }
        }
        text(
            &mut map,
            "avatar-sticker-template-id",
            self.avatar_template.as_deref(),
        )?;
        if let Some(one) = flag(Ai) {
            map.serialize_entry("is-ai-sticker", &one)?;
        }
        if self.premium != 0 {
            map.serialize_entry("premium", &self.premium)?;
        }
        if let Some(one) = flag(AvatarCountry) {
            map.serialize_entry("is-avatar-country-sticker", &one)?;
        }
        if let Some(one) = flag(AvatarInstant) {
            map.serialize_entry("is-avatar-instant-sticker", &one)?;
        }
        if self.maker_source != 0 {
            map.serialize_entry("sticker-maker-source-type", &self.maker_source)?;
        }
        if let Some(one) = flag(AvatarSocial) {
            map.serialize_entry("is-avatar-social-sticker", &one)?;
        }
        if nonempty(&self.avatar_style) {
            map.serialize_entry("avatar-sticker-style", &self.avatar_style)?;
        }
        if nonempty(&self.avatar_revision) {
            map.serialize_entry("avatar-sticker-revision-id", &self.avatar_revision)?;
        }
        if let Some(one) = flag(UserCreatedPack) {
            map.serialize_entry("is-from-user-created-pack", &one)?;
        }
        if nonempty(&self.origin_pack_id) {
            map.serialize_entry("origin-pack-id", &self.origin_pack_id)?;
        }
        if let Some(one) = flag(Text) {
            map.serialize_entry("is-text-sticker", &one)?;
        }
        if nonempty(&self.sound_sha256) {
            map.serialize_entry("sound-sha256", &self.sound_sha256)?;
        }
        map.end()?;
        // Android JSONStringer also escapes forward slashes (docs/protocol/mex.md).
        if !bytes.contains(&b'/') {
            return Ok(bytes);
        }
        let mut escaped = Vec::with_capacity(bytes.len());
        for b in bytes {
            if b == b'/' {
                escaped.push(b'\\');
            }
            escaped.push(b);
        }
        Ok(escaped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(s: &str) -> StickerMetadata {
        StickerMetadata::from_webp_metadata(s.as_bytes()).unwrap()
    }

    #[test]
    fn writer_preserves_order_emoji_and_android_escaping() {
        let mut item = parse(
            r#"{"is-text-sticker":1,"android-app-store-link":"a/b","sticker-pack-name":"a\n\"b","emojis":["👩‍💻","🌷"],"sticker-pack-id":"","is-first-party-sticker":1,"premium":-1}"#,
        );
        item.traits.reverse();
        item.traits.push(StickerTrait::Text);
        let bytes = item.metadata_bytes().unwrap();
        assert_eq!(bytes,r#"{"sticker-pack-id":"","sticker-pack-name":"a\n\"b","android-app-store-link":"a\/b","emojis":["👩‍💻","🌷"],"is-first-party-sticker":1,"premium":-1,"is-text-sticker":1}"#.as_bytes());
        assert_eq!(
            StickerMetadata::from_webp_metadata(&bytes)
                .unwrap()
                .metadata_bytes()
                .unwrap(),
            bytes
        );
    }

    #[test]
    fn optional_strings_and_empty_values_have_distinct_rules() {
        assert_eq!(parse("{}").metadata_bytes().unwrap(), b"{}");
        let item = parse(
            r#"{"avatar-sticker-style":"","origin-pack-id":"","avatar-sticker-template-id":"","sound-sha256":"","avatar-sticker-revision-id":"","ios-app-store-link":"","is-text-sticker":0,"sticker-maker-source-type":0,"premium":0}"#,
        );
        assert_eq!(
            item.metadata_bytes().unwrap(),
            br#"{"ios-app-store-link":"","avatar-sticker-template-id":""}"#
        );
    }

    #[test]
    fn known_and_unrecognized_maker_values_roundtrip() {
        for value in [-1, 0, 1, 2, 3, 4, 5, 6, 7, i32::MAX] {
            let mut item = parse("{}");
            item.maker_source = value;
            let bytes = item.metadata_bytes().unwrap();
            let decoded = StickerMetadata::from_webp_metadata(&bytes).unwrap();
            assert_eq!(decoded.maker_source, value);
            assert_eq!(
                decoded.recognized_maker_source(),
                match value {
                    1..=6 => Some(value),
                    _ => None,
                }
            );
        }
    }
    #[test]
    fn output_is_not_silently_cut_to_the_reader_budget() {
        let mut item = parse("{}");
        item.accessibility_text = "a".repeat(300);
        item.emojis = vec!["😀".repeat(512)];
        let bytes = item.metadata_bytes().unwrap();
        assert!(StickerMetadata::from_webp_metadata(&bytes).is_none());
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["accessibility-text"], "a".repeat(255));
        assert_eq!(value["emojis"][0], item.emojis[0]);
    }
}
