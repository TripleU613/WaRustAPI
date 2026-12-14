//! Android 2.26.43.72 local interactive and album caption sources.
use super::{
    ReminderMentions, message_mask,
    message_renderers::{android_space, caption_value},
};

/// Parts for the base COR.A0L implementation. For a subtype override
/// supply ReminderRenderInputs.resolved instead.
#[derive(Clone, Copy, Default)]
pub struct ReminderInteractiveCaption<'a> {
    /// COR.A0G, normally CVV.A09's CUw.A02.
    pub header: Option<&'a str>,
    /// CVV.A0I.
    pub body: Option<&'a str>,
    /// CVV.A0J.
    pub footer: Option<&'a str>,
}

impl std::fmt::Debug for ReminderInteractiveCaption<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderInteractiveCaption([redacted])")
    }
}

impl ReminderInteractiveCaption<'_> {
    pub(super) fn compose(self) -> String {
        // COR.A04 checks length, including strings of whitespace.
        let mut s = String::new();
        for part in [self.header, self.body, self.footer]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
        {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(part);
        }
        s
    }
}

/// One album child in 18i.A0v order. All data is supplied locally.
#[derive(Clone, Copy, Default)]
pub struct ReminderAlbumItem<'a> {
    /// Child 1eQ.Ase.
    pub text: Option<&'a str>,
    /// The child's own list and local settings for 0Vz.A00.
    pub mentions: Option<ReminderMentions<'a>>,
    /// Child message flags for 27O.A00.
    pub flags: u64,
}

impl std::fmt::Debug for ReminderAlbumItem<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderAlbumItem([redacted])")
    }
}

impl ReminderAlbumItem<'_> {
    pub(super) fn caption(self, mask_spoilers: bool) -> Option<String> {
        // 2J1.B0g 00b2..0126 filters before formatting, then applies
        // 0Vz.A00 and K3b.A00 to the same child, never the album parent.
        let raw = self.text.filter(|s| !s.chars().all(android_space))?;
        let mut units = raw.encode_utf16().collect();
        if let Some(mentions) = self.mentions {
            units = mentions.apply_en(units);
        }
        if message_mask::enabled(self.flags, mask_spoilers) {
            units = message_mask::conceal(units);
        }
        Some(String::from_utf16_lossy(&units))
    }
}

pub(super) fn album(photos: u64, videos: u64, caption: Option<&str>, sent_media: bool) -> String {
    fn quantity(n: u64, unit: &str) -> String {
        format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
    }
    let count = match (photos, videos) {
        (0, 0) => String::new(),
        (0, n) => quantity(n, "video"),
        (n, 0) => quantity(n, "photo"),
        (p, v) => format!("{}, {}", quantity(p, "photo"), quantity(v, "video")),
    };
    // 2J1.B0g 0112 sets the final A00 argument to true when a caption
    // was selected. Only the no-caption path reads CAS.A00 at 007a.
    let count = if (caption.is_some() || sent_media) && !count.is_empty() {
        format!("Sent {count}")
    } else {
        count
    };
    if let Some(s) = caption {
        // 2J1.A00 resource 0x7f123016, then CMU.A02.
        caption_value(Some(&format!("{count}: {s}")), "📷", "", false)
    } else {
        format!("📷 {count}")
    }
}
