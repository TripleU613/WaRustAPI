//! WAS animation and custom properties, Android 2.26.43.72.
use super::{PackArchive, PackMedia};
use std::io::{Cursor, Read};
use zip::ZipArchive;

/// Local animation text and effective metadata. Both can contain private data.
pub struct PackAnimation {
    /// Original UTF-8 animation text, without applying metadata substitutions.
    pub animation_json: String,
    /// Android-style customProps wrapper. Embedded properties are extracted
    /// lexically, so consumers must parse this before treating it as JSON.
    pub metadata: Option<String>,
    /// A nonblank override supplied the metadata instead of the animation.
    pub overridden: bool,
}

impl std::fmt::Debug for PackAnimation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackAnimation([redacted])")
    }
}

impl PackAnimation {
    pub(crate) fn from_installed(bytes: &[u8], limit: u64) -> Option<Self> {
        load(bytes, limit)
    }
    pub(crate) fn blank_label(text: &str) -> bool {
        text.chars().all(blank)
    }
}

impl PackArchive {
    /// Read an already validated WAS sticker at a manifest index. The byte
    /// budget applies independently to the animation and the override.
    /// None indicates an unavailable or non-WAS slot or a load failure.
    pub fn animation(&self, index: usize, was_limit_bytes: u64) -> Option<PackAnimation> {
        if *self.handlers.get(index)? != Some(PackMedia::Was) {
            return None;
        }
        load(self.sticker(index)?, was_limit_bytes)
    }
}

// 9IN.A02 reads the initial entry and up to 20 successors.
const ANIMATION: &str = "animation/animation.json";
pub(super) const OVERRIDE: &str = "animation/animation.json.overridden_metadata";
const LAST_INDEX: usize = 20;

fn read(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str, limit: u64) -> Option<String> {
    let entry = zip.by_name(name).ok()?;
    let size = entry.size();
    // 9IN.A00 reserves another read block before EOF. Rust also refuses
    // incomplete files and locally caps either expanded stream at 8 MiB.
    if !entry.is_file()
        || entry.is_symlink()
        || size > 8 * 1024 * 1024
        || size + super::BLOCK > limit
    {
        return None;
    }
    let mut text = String::new();
    entry.take(size + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 == size).then_some(text)
}

pub(super) use super::super::accessibility::blank;

// 9f1.A00 scans the first matching object anywhere in the input and
// counts literal braces, including those in quoted strings, to depth zero.
pub(super) fn embedded(text: &str) -> Option<String> {
    const KEY: &str = r#""customProps""#;
    for (start, _) in text.match_indices(KEY) {
        let suffix = text[start + KEY.len()..].trim_start();
        let Some(body) = suffix
            .strip_prefix(':')
            .map(str::trim_start)
            .and_then(|s| s.strip_prefix('{'))
        else {
            continue;
        };
        let mut depth = 1;
        let mut end = text.len();
        for (offset, b) in body.bytes().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => continue,
            }
            if depth == 0 {
                end = text.len() - body.len() + offset + 1;
                break;
            }
        }
        return Some(format!("{{{}}}", &text[start..end]));
    }
    None
}

pub(super) fn load(bytes: &[u8], limit: u64) -> Option<PackAnimation> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let order = super::rewrite::stream_order(&mut zip).ok()?;
    let visible = &order[..order.len().min(LAST_INDEX + 1)];
    if !visible.contains(&zip.index_for_name(ANIMATION)?) {
        return None;
    }
    let animation_json = read(&mut zip, ANIMATION, limit)?;
    if animation_json.is_empty() {
        return None;
    }
    let replacement = if zip
        .index_for_name(OVERRIDE)
        .is_some_and(|i| visible.contains(&i))
    {
        read(&mut zip, OVERRIDE, limit)?
    } else {
        String::new()
    };
    // 9Hy.A03 00be..010c wraps a JSONObject or falls back to 9f1.A00.
    // An invalid nonblank override takes the JSONException exit at 0170.
    let overridden = !replacement.chars().all(blank);
    let metadata = if overridden {
        let raw = replacement.trim();
        if !raw.starts_with('{') {
            return None;
        }
        serde_json::from_str::<serde::de::IgnoredAny>(raw).ok()?;
        Some(format!(r#"{{"customProps":{raw}}}"#))
    } else {
        embedded(&animation_json)
    };
    Some(PackAnimation {
        animation_json,
        metadata,
        overridden,
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{archive, pack};
    use super::*;

    const BODY: &[u8] =
        br#"{"metadata":{"customProps" : {"label":"hi","n":{}}},"customProps":{"last":1}}"#;
    #[test]
    fn both_streams_obey_the_entry_window() {
        let names: Vec<_> = (0..21).map(|i| format!("other-{i}")).collect();
        let mut entries: Vec<(&str, &[u8])> = names
            .iter()
            .map(|n| (n.as_str(), b"x".as_slice()))
            .collect();
        entries.push((ANIMATION, BODY));
        assert!(load(&archive(&entries), 16384).is_none());
        entries.remove(0);
        entries.push((OVERRIDE, b"{}"));
        assert!(!load(&archive(&entries), 16384).unwrap().overridden);
        entries.remove(0);
        assert!(load(&archive(&entries), 16384).unwrap().overridden);
    }
    #[test]
    fn blank_override_uses_first_nested_object() {
        for value in ["", " \n\u{a0}\u{1c}"] {
            let data = archive(&[(ANIMATION, BODY), (OVERRIDE, value.as_bytes())]);
            let result = load(&data, 16384).unwrap();
            assert_eq!(
                result.metadata.as_deref(),
                Some(r#"{"customProps" : {"label":"hi","n":{}}}"#)
            );
            assert!(!result.overridden);
            assert_eq!(format!("{result:?}"), "PackAnimation([redacted])");
        }
        assert_eq!(embedded(r#"{"customProps":0}"#), None);
        assert_eq!(
            embedded(r#"{"customProps":0,"customProps":{}}"#).as_deref(),
            Some(r#"{"customProps":{}}"#)
        );
    }
    #[test]
    fn nonblank_override_replaces_instead_of_merging() {
        let mut manifest = pack(&["a.was", "a.was"]);
        manifest.stickers[0].mime_type = "application/was".into();
        let mut hashes = Vec::new();
        for value in [r#"{"color":"red"}"#, r#"{"color":"blue"}"#] {
            let data = archive(&[(OVERRIDE, value.as_bytes()), (ANIMATION, BODY)]);
            let outer = archive(&[("a.was", &data)]);
            let result = manifest.read_archive(&outer, 32, |_, _| true).unwrap();
            let item = result.animation(0, 16384).unwrap();
            assert!(item.overridden);
            assert_eq!(item.animation_json.as_bytes(), BODY);
            assert_eq!(
                item.metadata.unwrap(),
                format!(r#"{{"customProps":{value}}}"#)
            );
            assert!(result.animation(1, 16384).is_none());
            assert!(result.animation(2, 16384).is_none());
            hashes.push(result.content_sha256_base64(0, 16384).unwrap());
        }
        assert_eq!(hashes[0], hashes[1]);
    }
    #[test]
    fn invalid_override_prevents_hash_and_load() {
        for value in ["[1]", r#"{"x":}"#, "null", "{} garbage"] {
            let data = archive(&[(ANIMATION, BODY), (OVERRIDE, value.as_bytes())]);
            assert!(load(&data, 16384).is_none());
            assert!(super::super::content::was(&data, 16384).is_none());
        }
        let data = archive(&[(ANIMATION, b"{}"), (OVERRIDE, b"{\"x\":1}")]);
        assert!(load(&data, 8198).is_none());
        assert!(load(&data, 8199).is_some());
    }
}
