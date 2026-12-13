//! Android 2.26.43.72 processed video declarations.
use serde::{Deserialize, Serialize};

/// Quality labels from EBH.forNumber and the EBH class initializer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, prost::Enumeration)]
#[repr(i32)]
#[serde(rename_all = "snake_case")]
pub enum VideoQuality {
    /// Explicit UNDEFINED.
    Undefined = 0,
    /// LOW.
    Low = 1,
    /// MID.
    Mid = 2,
    /// HIGH.
    High = 3,
}

/// Unverified Dgi display metadata. Does not grant access to media.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoVariant {
    /// Height in pixels.
    pub height: Option<u32>,
    /// Width in pixels.
    pub width: Option<u32>,
    /// Declared byte length.
    pub file_length: Option<u64>,
    /// Declared bitrate.
    pub bitrate: Option<u32>,
    /// Recognized sender quality label.
    pub quality: Option<VideoQuality>,
    /// Ordered capability labels.
    pub capabilities: Vec<String>,
}

impl std::fmt::Debug for VideoVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VideoVariant([redacted])")
    }
}

/// Inert video link candidates from DiM.30 and DiM.33. Private serialization
/// includes the original text. Neither link authorizes a download.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Candidates")]
pub struct VideoLinks(Candidates);

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Candidates {
    metadata: Option<String>,
    dash: Option<String>,
}

impl std::fmt::Debug for VideoLinks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VideoLinks([redacted])")
    }
}

impl TryFrom<Candidates> for VideoLinks {
    type Error = &'static str;
    fn try_from(c: Candidates) -> Result<Self, Self::Error> {
        if (c.metadata.is_none() && c.dash.is_none())
            || c.metadata.as_deref().is_some_and(|s| !valid(s, false))
            || c.dash.as_deref().is_some_and(|s| !valid(s, true))
        {
            return Err("invalid video link candidates");
        }
        Ok(Self(c))
    }
}

impl VideoLinks {
    /// Check each untrusted declaration independently before copying.
    pub fn from_fields(metadata: Option<&str>, dash: Option<&str>) -> Option<Self> {
        let metadata = metadata.filter(|s| valid(s, false)).map(str::to_owned);
        let dash = dash.filter(|s| valid(s, true)).map(str::to_owned);
        (metadata.is_some() || dash.is_some()).then_some(Self(Candidates { metadata, dash }))
    }
    /// Android F1B.A05 03a8..03f2. Unknown flags leave the candidate hidden.
    pub fn metadata(&self, lookup: impl FnOnce(u32) -> Option<bool>) -> Option<&str> {
        self.0
            .metadata
            .as_deref()
            .filter(|_| lookup(0x4483) == Some(true))
    }
    /// F1B.A05 03f2..0460, 18U.A0a, 0Dn.A0a and ELy class initializer.
    pub fn dash_manifest(
        &self,
        chat_jid_type: u32,
        lookup: impl FnOnce(u32) -> Option<bool>,
    ) -> Option<&str> {
        self.0
            .dash
            .as_deref()
            .filter(|_| chat_jid_type == 0x15 && lookup(0x96ce) == Some(true))
    }
}

// F1B.A05 checks the exact scheme only for DASH. Local parser accepts
// unambiguous hierarchical URIs and refuses escaped or credentialed hosts.
fn valid(text: &str, dash: bool) -> bool {
    if text.len() > 4096 || text.bytes().any(|b| b.is_ascii_control() || b == b'\\') {
        return false;
    }
    let rest = if let Some(rest) = text.strip_prefix("//") {
        if dash {
            return false;
        }
        rest
    } else {
        let Some((scheme, rest)) = text.split_once("://") else {
            return false;
        };
        if (dash && scheme != "https")
            || !scheme
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
            || !scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return false;
        }
        rest
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => authority,
    };
    // 5km.A01 and <clinit> 0010..0020, 2LC.A11 and 06K.A07.
    let folded = host.to_lowercase();
    [".whatsapp.net", ".whatsapp.com", ".fbcdn.net"]
        .iter()
        .any(|suffix| {
            folded.strip_suffix(suffix).is_some_and(|prefix| {
                prefix.split('.').all(|part| {
                    (1..=63).contains(&part.len())
                        && !part.starts_with('-')
                        && !part.ends_with('-')
                        && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_video_link_decisions_and_replay() {
        let m = "http://A.b-1.WhatsApp.COM:80/opaque";
        let d = "https://video.fbcdn.net/a?private";
        let links = VideoLinks::from_fields(Some(m), Some(d)).unwrap();
        assert_eq!(links.metadata(|id| Some(id == 0x4483)), Some(m));
        assert_eq!(links.metadata(|_| None), None);
        assert_eq!(links.dash_manifest(20, |_| panic!()), None);
        assert_eq!(links.dash_manifest(21, |_| Some(false)), None);
        assert_eq!(links.dash_manifest(21, |id| Some(id == 0x96ce)), Some(d));
        assert_eq!(format!("{links:?}"), "VideoLinks([redacted])");
        let mut value = serde_json::to_value(&links).unwrap();
        assert_eq!(
            serde_json::from_value::<VideoLinks>(value.clone()).unwrap(),
            links
        );
        value["dash"] = m.into();
        assert!(serde_json::from_value::<VideoLinks>(value).is_err());
    }
    #[test]
    fn video_links_check_complete_host_and_scheme() {
        for u in [
            "//a.whatsapp.net",
            "HTTPS://a.fbcdn.net",
            "http://a.whatsapp.com",
        ] {
            assert!(valid(u, false));
            assert!(!valid(u, true));
        }
        for host in [
            "whatsapp.net",
            "a.whatsapp.net.example",
            "a..whatsapp.net",
            "-a.fbcdn.net",
            "a-.whatsapp.com",
            "a_b.whatsapp.net",
            "x@a.fbcdn.net",
            "a.fbcdn.net.",
            "a.whatsapp.net:bad",
        ] {
            assert!(!valid(&format!("https://{host}/a"), false));
        }
        for n in [63, 64] {
            assert_eq!(
                valid(&format!("https://{}.whatsapp.net", "a".repeat(n)), true),
                n == 63
            );
        }
        let base = "https://x.whatsapp.net/";
        for n in [4096, 4097] {
            assert_eq!(
                valid(&format!("{base}{}", "x".repeat(n - base.len())), true),
                n == 4096
            );
        }
    }
}
