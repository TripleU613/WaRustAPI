//! Android 2.26.43.72 status reply image content descriptions.

// 0Cf.A0q -> 0Fv.A01 checks Java whitespace or space characters.
pub(super) fn blank(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || matches!(c, '\u{1c}'..='\u{1f}')
}

/// Selected screen-reader wording. Match on the variant to localize it.
#[derive(Clone, PartialEq, Eq)]
pub enum StickerDescription {
    /// No usable description, emoji or attribution.
    Generic,
    /// Accessibility text longer than five Java UTF-16 units.
    Text(String),
    /// Emoji sequence, retaining spacing and duplicates.
    WithEmoji(String),
    /// Nonblank pack name or publisher.
    FromPack(String),
}

impl std::fmt::Debug for StickerDescription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StickerDescription([redacted])")
    }
}

impl StickerDescription {
    /// Apply A3c.A00 to resolved AHF fields and attached ABC metadata.
    /// Pass None when no file emoji array exists. An explicitly present
    /// empty array joins to an empty string and suppresses the record emoji.
    pub fn resolve(
        record_text: &str,
        record_emoji: &str,
        file_text: &str,
        file_emojis: Option<&[String]>,
        pack_name: Option<&str>,
        publisher: Option<&str>,
    ) -> Self {
        // 000a..0072 chooses the first nonempty text before testing length.
        let text = if record_text.is_empty() {
            file_text
        } else {
            record_text
        };
        if text.encode_utf16().nth(5).is_some() {
            return Self::Text(text.to_owned());
        }
        // 0072..00b8, ABj.A00 and 2LD.A0g. Only a null array falls back.
        if let Some(labels) = file_emojis {
            let joined = labels.join(" ");
            if !joined.is_empty() {
                return Self::WithEmoji(joined);
            }
        } else if !record_emoji.is_empty() {
            return Self::WithEmoji(record_emoji.to_owned());
        }
        // 00b8..010a tests blankness only for attribution.
        for label in [pack_name, publisher].into_iter().flatten() {
            if !label.chars().all(blank) {
                return Self::FromPack(label.to_owned());
            }
        }
        Self::Generic
    }

    /// Default English resource values from Android 2.26.43.72.
    pub fn english(&self) -> String {
        // A3c.A00 uses 0x7f124866 for generic and text, 0x7f124867
        // for emoji and 0x7f124868 for both attribution branches.
        match self {
            Self::Generic => "Sticker".to_owned(),
            Self::Text(value) => format!("Sticker - {value}"),
            Self::WithEmoji(value) => format!("Sticker with {value}"),
            Self::FromPack(value) => format!("Sticker from {value}"),
        }
    }
}

#[cfg(feature = "sticker-archives")]
impl super::StickerDisplay {
    /// Resolve spoken text using the metadata attached to this display entry.
    pub fn description(&self, metadata: Option<&super::StickerMetadata>) -> StickerDescription {
        StickerDescription::resolve(
            &self.accessibility_text,
            &self.emoji_label,
            metadata.map_or("", |m| m.accessibility_text.as_str()),
            // A6o.A01 maps empty parsed arrays to null.
            metadata
                .map(|m| m.emojis.as_slice())
                .filter(|v| !v.is_empty()),
            metadata.and_then(|m| m.pack_name.as_deref()),
            metadata.and_then(|m| m.publisher.as_deref()),
        )
    }
}

#[cfg(feature = "sticker-archives")]
impl super::PackDisplay<'_> {
    /// One description per manifest position, including unavailable files.
    pub fn descriptions(&self) -> impl ExactSizeIterator<Item = StickerDescription> + '_ {
        self.entries()
            .map(|(display, metadata)| display.description(metadata))
    }
}

#[cfg(test)]
mod tests {
    use super::StickerDescription as Label;

    #[test]
    fn java_length_and_nonempty_record_precedence() {
        let resolve =
            |text| Label::resolve(text, "x", "a longer label", None, None, None).english();
        assert_eq!(resolve(""), "Sticker - a longer label");
        assert_eq!(resolve("😀abc"), "Sticker with x");
        assert_eq!(resolve("😀abcd"), "Sticker - 😀abcd");
        assert_eq!(resolve("     "), "Sticker with x");
        assert_eq!(resolve("      "), "Sticker -       ");
        assert_eq!(resolve("e\u{301}abcd"), "Sticker - e\u{301}abcd");
    }

    #[test]
    fn file_emoji_array_masks_record_even_when_empty() {
        let labels = ["🍐".to_owned(), "🍐".to_owned()];
        let resolve = |file| Label::resolve("", "record", "", file, Some("pack"), None).english();
        assert_eq!(resolve(None), "Sticker with record");
        assert_eq!(resolve(Some(&labels)), "Sticker with 🍐 🍐");
        assert_eq!(resolve(Some(&[])), "Sticker from pack");
        assert_eq!(resolve(Some(&[String::new()])), "Sticker from pack");
    }

    #[test]
    fn java_blank_attribution_and_redaction() {
        let resolve = |name, publisher| Label::resolve("", "", "", None, name, publisher);
        assert_eq!(
            resolve(Some("\u{a0}\u{1c}"), Some(" creator ")).english(),
            "Sticker from  creator "
        );
        assert_eq!(
            resolve(Some("\u{85}"), Some("other")).english(),
            "Sticker from \u{85}"
        );
        assert_eq!(resolve(None, Some("\t")).english(), "Sticker");
        assert_eq!(
            format!("{:?}", resolve(Some("private"), None)),
            "StickerDescription([redacted])"
        );
    }
}
