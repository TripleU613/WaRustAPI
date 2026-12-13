//! Android 2.26.43.72 Cqy file and vCard preview branches.
use super::message_renderers::{android_space, caption_value};
use super::{ReminderFile, ReminderRenderInputs};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Document,
    Pdf,
    Presentation,
    Spreadsheet,
    Audio,
    Video,
    Image,
}

impl Kind {
    // 5iN.A01, with the sets in 5iN.<clinit> and prefixes in 5mp.A00.
    fn mime(raw: &str) -> Option<Self> {
        let mime = raw
            .split(';')
            .next()?
            .trim_matches(android_space)
            .to_ascii_lowercase();
        Some(match mime.as_str() {
            "application/pdf" => Self::Pdf,
            "application/msword"
            | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            | "text/plain"
            | "application/rtf"
            | "text/rtf"
            | "application/vnd.oasis.opendocument.text"
            | "text/html" => Self::Document,
            "application/vnd.ms-excel"
            | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            | "application/vnd.oasis.opendocument.spreadsheet"
            | "text/csv"
            | "application/csv"
            | "text/comma-separated-values" => Self::Spreadsheet,
            "application/vnd.ms-powerpoint"
            | "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            | "application/vnd.oasis.opendocument.presentation" => Self::Presentation,
            "application/zip" => Self::File,
            s if s.starts_with("image") => Self::Image,
            s if s.starts_with("video") => Self::Video,
            s if s.starts_with("audio") => Self::Audio,
            _ => return None,
        })
    }

    // 5mp.A04 checks the APK overrides before Android MimeTypeMap.
    // 5iN.A00 then falls back to the 5aH sets.
    fn extension(ext: &str, platform: Option<&str>) -> Self {
        let lower = ext.to_ascii_lowercase();
        match lower.as_str() {
            "jpg" | "jpeg" | "png" => Self::Image,
            "pdf" => Self::Pdf,
            "doc" | "docx" | "txt" | "rtf" => Self::Document,
            "ppt" | "pptx" => Self::Presentation,
            "xls" | "xlsx" | "csv" => Self::Spreadsheet,
            "opus" | "amr" | "mp3" | "m4a" | "aac" | "wav" | "wma" => Self::Audio,
            "mp4" => Self::Video,
            other => platform.and_then(Self::mime).unwrap_or(match other {
                "ai" | "ico" | "ps" | "psd" | "svg" | "tif" | "tiff" => Self::Image,
                "3g2" | "3gp" | "avi" | "flv" | "h264" | "m4v" | "mkv" | "mov" | "mpg" | "mpeg"
                | "rm" | "vob" => Self::Video,
                "wmv" | "aif" | "cda" | "mpa" | "ogg" | "wlp" => Self::Audio,
                "tex" | "wpd" => Self::Document,
                _ => Self::File,
            }),
        }
    }

    // Cqy.A02 string resources 0x7f12301b..3022.
    fn label(self) -> &'static str {
        match self {
            Self::File => "Sent a file",
            Self::Document => "Sent a document",
            Self::Pdf => "Sent a PDF",
            Self::Presentation => "Sent a presentation",
            Self::Spreadsheet => "Sent a spreadsheet",
            Self::Audio => "Sent an audio file",
            Self::Video => "Sent a video file",
            Self::Image => "Sent an image file",
        }
    }
}

impl ReminderFile<'_> {
    pub(super) fn label(self, input: ReminderRenderInputs<'_>) -> String {
        let name = self.name.unwrap_or_default();
        // Exc.A02 requires both subtype 7 and a positive 8tC.A01.
        if self.subtype == 7 && self.contacts > 0 {
            let name: String = name.chars().take(128).collect();
            let label = match (input.expanded, self.contacts, name.is_empty()) {
                (true, 1, true) => "Sent a contact".into(),
                (true, 1, false) => format!("Sent a contact: {name}"),
                (true, n, _) => format!("Sent {n} contacts"),
                (false, _, false) => name,
                (false, 1, true) => "Contact".into(),
                (false, n, true) => format!("{n} contacts"),
            };
            return format!("👤 {label}");
        }
        let direct = self.caption.filter(|s| !s.is_empty());
        let alternate = input.alternate.filter(|s| !s.is_empty());
        let caption = alternate
            .or(direct)
            .or(input.resolved)
            .filter(|s| !s.is_empty());
        let split = name.rsplit_once('.');
        let suffix = split.filter(|(base, ext)| !base.is_empty() && !ext.is_empty());
        let kind = if input.expanded {
            // Cqy.A00 rejects a disagreement between two nonempty sources.
            let declared = self.mime.and_then(Kind::mime);
            let ext = if declared.is_some() {
                suffix
            } else {
                split.filter(|(_, ext)| !ext.is_empty())
            };
            match (
                declared,
                ext.map(|(_, e)| Kind::extension(e, self.extension_mime)),
            ) {
                (Some(a), Some(b)) if a != b => Kind::File,
                (a, b) => a.or(b).unwrap_or(Kind::File),
            }
        } else {
            Kind::File
        };
        let mut value = if input.expanded {
            let fallback = if kind == Kind::File {
                name
            } else {
                suffix.map_or(name, |(base, _)| base)
            };
            let text = caption.unwrap_or(fallback);
            let label = kind.label();
            let icon = match (self.media_icons, kind) {
                (true, Kind::Image) => "📷",
                (true, Kind::Video) => "🎥",
                (true, Kind::Audio) => "🎵",
                _ => "📄",
            };
            let body = if text.is_empty() {
                label.into()
            } else {
                isolated(label, text)
            };
            caption_value(Some(&body), icon, "", false)
        } else {
            caption_value(caption.or(self.name), "📄", "Document", false)
        };
        // Cqy.A01 0158 returns directly with a caption or override.
        if direct.is_none() && alternate.is_none() {
            if self.units > 0 && (!input.expanded || kind != Kind::File) {
                let unit = match self.mime.unwrap_or_default() {
                    "application/pdf"
                    | "application/msword"
                    | "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
                        "page"
                    }
                    "application/vnd.ms-excel"
                    | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => {
                        "sheet"
                    }
                    "application/vnd.ms-powerpoint"
                    | "application/vnd.openxmlformats-officedocument.presentationml.presentation" => {
                        "slide"
                    }
                    "text/csv" | "application/csv" | "text/comma-separated-values" => "row",
                    _ => "",
                };
                let count = if unit.is_empty() {
                    String::new()
                } else {
                    format!(
                        "{} {unit}{}",
                        self.units,
                        if self.units == 1 { "" } else { "s" }
                    )
                };
                value.push_str(&format!(" ({count})"));
            }
            value.truncate(value.trim_end_matches(android_space).len());
        }
        value
    }
}

// Cqy.A02 00d2..0156 reserves two UTF-16 units for FSI and PDI
// and one more for an ellipsis only when the name overflows.
fn isolated(label: &str, text: &str) -> String {
    let prefix = format!("{label}: ");
    let limit = 1022 - prefix.encode_utf16().count();
    let mut units: Vec<_> = text.encode_utf16().take(limit + 1).collect();
    if units.len() > limit {
        units.truncate(limit - 1);
        units.push(0x2026);
    }
    format!(
        "{prefix}\u{2068}{}\u{2069}",
        String::from_utf16_lossy(&units)
    )
}
