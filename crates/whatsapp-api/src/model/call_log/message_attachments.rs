//! Android 2.26.43.72 local attachment and event reminder renderers.
use super::message_renderers::{android_space, caption_value};
use super::{ReminderDetail, ReminderRenderInputs};
use unicode_segmentation::UnicodeSegmentation;

/// The lookup result in 2J0.B0g. No message lookup happens during formatting.
#[derive(Clone, Copy)]
pub enum ReminderPin<'a> {
    /// 1ad.A0g result with 0x722c off or a non-25u input.
    Legacy(Option<&'a str>),
    /// Unavailable or hidden target.
    Generic,
    /// Target selected by key, row or matching 13X timestamp.
    Target {
        /// 18U.A0i.
        kind: i32,
        /// Only supply A0m for a 1e2 row.
        text: Option<&'a str>,
        /// 0Fy.A0b or DDx.A0C suppression.
        suppressed: bool,
    },
}

/// Resolved 6Et media source in branch order.
#[derive(Clone, Copy)]
pub enum ReminderMedia<'a> {
    /// 5R0.A01 with either 0x6bf3 or 0x6adb set.
    Warning,
    /// EYv.A00 selected the local text for 5ZX.A00.
    Lines(&'a str),
    /// No 5Rb, or a 5Rb without a media type.
    Plain(Option<&'a str>),
    /// Typed 5Rb. Unknown ordinals delegate.
    Typed {
        /// 4Yr ordinal, photo through document.
        ordinal: u8,
        /// Null uses the resource. Empty is an explicit value.
        caption: Option<&'a str>,
    },
}

/// Local file metadata for Cqy.A01. Absent options represent Android nulls.
#[derive(Clone, Copy, Default)]
pub struct ReminderFile<'a> {
    /// 1eQ.At0 filename or contact name.
    pub name: Option<&'a str>,
    /// Original 1eQ.Asz media type.
    pub mime: Option<&'a str>,
    /// Resolved Android extension MIME, when available from 5mp.A04.
    pub extension_mime: Option<&'a str>,
    /// 18U.A05, including 7 for a contact attachment.
    pub subtype: i32,
    /// 8tC.A01 contact count.
    pub contacts: u32,
    /// 9JR.A00 page, slide, sheet or row count.
    pub units: u32,
    /// 9JR.A12 caption. The local A0W override is in ReminderRenderInputs.
    pub caption: Option<&'a str>,
    /// EN3.A05 selects media-specific file icons.
    pub media_icons: bool,
}

macro_rules! private_debug{
 ($($t:ident),*)=>{$(impl std::fmt::Debug for $t<'_>{
 fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str(concat!(stringify!($t),"([redacted])"))}
 })*}
}
private_debug!(ReminderFile, ReminderPin, ReminderMedia);

impl ReminderDetail<'_> {
    pub(super) fn attachment(self, owner: &str, input: ReminderRenderInputs<'_>) -> Option<String> {
        let detail = match self {
            Self::AudioSource(source) if owner == "Adl" => source.resolve(input.expanded),
            other => other,
        };
        Some(match (owner, detail) {
            ("2J0", Self::Pin(pin)) => pin.label(input.round_pin),
            ("6Et", Self::Media(media)) => media.label()?,
            (
                "2In",
                Self::Event {
                    created,
                    title,
                    date,
                    time,
                },
            ) => {
                // 02X.A00 selects 1ac.A00 case 0, 0178..0202, then 02bc.
                let verb = if created {
                    "Created an event"
                } else {
                    "Invited you to an event"
                };
                caption_value(
                    Some(&format!("{verb}: {title} on {date} at {time}")),
                    "🗓",
                    "",
                    false,
                )
            }
            (
                "Adl",
                Self::Audio {
                    voice,
                    transcript,
                    limit,
                },
            ) => {
                // Adl.A00 0046..007a, 0110..0120. Compact mode always uses 51b0.
                let icon = if voice { "🎤" } else { "🎵" };
                let label = match (input.expanded, voice) {
                    (false, _) => "Voice message",
                    (true, true) => "Sent a voice message",
                    (true, false) => "Sent an audio file",
                };
                let mut s = format!("{icon} {label}");
                if let Some(d) = input.media_duration(true) {
                    s.push_str(&format!(" ({d})"));
                }
                if let Some(t) = transcript.filter(|s| !s.is_empty()) {
                    s.push_str(": ");
                    // StringUtils.A0H uses BreakIterator and probes one past the limit.
                    if let Some((end, _)) = (limit > 0)
                        .then(|| t.grapheme_indices(true).nth(limit))
                        .flatten()
                    {
                        s.push_str(&t[..end]);
                        s.push('…');
                    } else {
                        s.push_str(t);
                    }
                }
                s
            }
            (
                "2J1",
                Self::Album {
                    photos,
                    videos,
                    captions,
                },
            ) => {
                // 2J1.B0g only loads captions in expanded mode. CAS.A00 independently
                // selects sent counts in 2J1.A00. Compact counts come from 2AV.A00.
                let count = match (photos, videos) {
                    (0, 0) => String::new(),
                    (0, n) => quantity(n, "video"),
                    (n, 0) => quantity(n, "photo"),
                    (p, v) => format!("{}, {}", quantity(p, "photo"), quantity(v, "video")),
                };
                let count = if input.sent_media && !count.is_empty() {
                    format!("Sent {count}")
                } else {
                    count
                };
                if input.expanded
                    && let Some(s) = captions
                        .iter()
                        .flatten()
                        .find(|s| !s.chars().all(android_space))
                {
                    caption_value(Some(&format!("{count}: {s}")), "📷", "", false)
                } else {
                    format!("📷 {count}")
                }
            }
            ("Cqy", Self::File(file)) => file.label(input),
            _ => return None,
        })
    }
}
fn quantity(n: u64, unit: &str) -> String {
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

impl ReminderPin<'_> {
    fn label(self, icon: bool) -> String {
        // 2J0.B0g generic branch at 00b0. F3O.A05/A06 exclude view-once kinds.
        let label = match self {
            Self::Legacy(value) => return value.unwrap_or_default().into(),
            Self::Target {
                kind: 66,
                suppressed: false,
                ..
            } => "Pinned a poll".into(),
            Self::Target {
                kind: 92,
                suppressed: false,
                ..
            } => "Pinned an event".into(),
            Self::Target {
                kind,
                text: Some(s),
                suppressed: false,
            } if !matches!(kind, 42 | 43 | 78 | 82) && !s.chars().all(android_space) => {
                format!("Pinned \"{s}\"")
            }
            _ => "Pinned a message".into(),
        };
        if icon { format!("📌 {label}") } else { label }
    }
}

impl ReminderMedia<'_> {
    fn label(self) -> Option<String> {
        Some(match self{
 Self::Warning=>"WhatsApp can't verify the security of this media. Only download if you trust the sender.".into(),
 Self::Plain(s)=>s.unwrap_or_default().into(),
 Self::Lines(s)=>{
 // 5ZX.A00 removes blank lines at either edge and joins with LF.
 let normalized=s.replace("\r\n","\n").replace('\r',"\n");
 let mut lines=normalized.split('\n').skip_while(|s|s.chars().all(android_space)).collect::<Vec<_>>();
 while lines.last().is_some_and(|s|s.chars().all(android_space)){lines.pop();}
 lines.join("\n")
 }
 Self::Typed{ordinal,caption}=>{
 // 4Yr.<clinit>, 6Et.B0g 0140..01b6 and 5mF.A00.
 let (icon,label)=*[
 ("📷","Photo"),("🎥","Video"),("🎤","Voice message"),("🎵","Audio"),("📄","Document")
 ].get(usize::from(ordinal))?;
 format!("{icon} {}",caption.unwrap_or(label))
 }
 })
    }
}
