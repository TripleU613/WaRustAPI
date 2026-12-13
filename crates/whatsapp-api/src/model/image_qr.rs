//! Android 2.26.43.72 DiL.34 and EwA.A03 0526..059c.
use serde::{Deserialize, Serialize};

/// Private QR text. Serialization preserves the candidate, including gated
/// values. Use the Android decision before exposing it to a display surface.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct ImageQr(String);

/// Local journal limit, measured in UTF-8 bytes.
const MAX_BYTES: usize = 4096;

impl TryFrom<String> for ImageQr {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !(1..=MAX_BYTES).contains(&value.len()) {
            return Err("invalid image QR length");
        }
        Ok(Self(value))
    }
}
impl std::fmt::Debug for ImageQr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ImageQr([redacted])")
    }
}

impl ImageQr {
    /// Borrow only a bounded candidate before copying it into private storage.
    pub fn from_bytes(raw: &[u8]) -> Option<Self> {
        if raw.len() > MAX_BYTES {
            return None;
        }
        Self::try_from(std::str::from_utf8(raw).ok()?.to_owned()).ok()
    }

    /// Feature ID queried by EwA.A03. The Pix branch skips the query.
    pub fn required_feature(&self) -> Option<u32> {
        // 0536..055c uses case-sensitive startsWith, not URI parsing.
        if self.0.starts_with("upi://pay") {
            Some(0x4c0a)
        } else if self.0.starts_with("000201") && self.0.to_lowercase().contains("br.gov.bcb.pix") {
            // 058e jumps directly to the A0l store at 055c.
            None
        } else {
            // 059a jumps to the shared flag lookup at 0550.
            Some(0x878c)
        }
    }

    /// Return original untrusted text when the relevant Android feature is
    /// enabled or no flag is required. Unknown features stay hidden.
    pub fn display_text(&self, lookup: impl FnOnce(u32) -> Option<bool>) -> Option<&str> {
        match self.required_feature() {
            Some(id) if lookup(id) != Some(true) => None,
            _ => Some(&self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_android_prefixes_and_flag_selection() {
        for (text, id) in [
            ("upi://pay", 0x4c0a),
            ("upi://payment", 0x4c0a),
            ("UPI://pay", 0x878c),
            (" upi://pay", 0x878c),
            ("000201", 0x878c),
            ("000202br.gov.bcb.pix", 0x878c),
            ("br.gov.bcb.pix", 0x878c),
            (" ", 0x878c),
        ] {
            let qr = ImageQr::from_bytes(text.as_bytes()).unwrap();
            assert_eq!(qr.required_feature(), Some(id));
            assert_eq!(qr.display_text(|_| None), None);
            assert_eq!(qr.display_text(|_| Some(false)), None);
            assert_eq!(qr.display_text(|n| Some(n == id)), Some(text));
        }
        let pix = "000201xBR.GoV.BCB.PiXy";
        let qr = ImageQr::from_bytes(pix.as_bytes()).unwrap();
        assert_eq!(
            qr.display_text(|_| panic!("unexpected feature lookup")),
            Some(pix)
        );
        assert_eq!(format!("{qr:?}"), "ImageQr([redacted])");
    }
    #[test]
    fn private_replay_enforces_byte_limit() {
        for text in [String::new(), "é".repeat(2049)] {
            assert!(ImageQr::from_bytes(text.as_bytes()).is_none());
            assert!(serde_json::from_value::<ImageQr>(serde_json::json!(text)).is_err());
        }
        assert!(ImageQr::from_bytes(&[255]).is_none());
        let qr = ImageQr::from_bytes("é".repeat(2048).as_bytes()).unwrap();
        let stored = serde_json::to_value(&qr).unwrap();
        assert_eq!(serde_json::from_value::<ImageQr>(stored).unwrap(), qr);
    }
}
