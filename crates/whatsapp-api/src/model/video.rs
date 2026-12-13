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
