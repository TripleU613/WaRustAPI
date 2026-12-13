//! Progressive image metadata from Android DiL, independent of download state.
use serde::{Deserialize, Serialize};

/// Sender declarations accepted by the Android scan parser. No bytes are authenticated here.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Parts")]
pub struct ProgressiveImage(Parts);

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Parts {
    lengths: Vec<u32>,
    sidecar: Vec<u8>,
    mid_quality_sha256: Option<[u8; 32]>,
    mid_quality_encrypted_sha256: Option<[u8; 32]>,
}

impl TryFrom<Parts> for ProgressiveImage {
    type Error = &'static str;
    fn try_from(parts: Parts) -> Result<Self, Self::Error> {
        // 2.26.43.72 EwA.A03 01b4..01f8 uses integer division, not
        // length equality. The collection may end in up to nine spare bytes.
        if !(2..=20).contains(&parts.lengths.len())
            || parts.sidecar.len() / 10 != parts.lengths.len()
            || parts.lengths.contains(&0)
            || parts.lengths.iter().copied().map(u64::from).sum::<u64>() > i32::MAX as u64
        {
            return Err("invalid progressive scan metadata");
        }
        Ok(Self(parts))
    }
}
impl ProgressiveImage {
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn new(
        lengths: Vec<u32>,
        sidecar: &[u8],
        plain: Option<[u8; 32]>,
        encrypted: Option<[u8; 32]>,
    ) -> Option<Self> {
        if sidecar.len() > 209 {
            return None;
        }
        Parts {
            lengths,
            sidecar: sidecar.into(),
            mid_quality_sha256: plain,
            mid_quality_encrypted_sha256: encrypted,
        }
        .try_into()
        .ok()
    }
    /// Positive scan lengths in wire order.
    pub fn lengths(&self) -> &[u32] {
        &self.0.lengths
    }
    /// Complete sender-provided sidecar, including any trailing bytes.
    pub fn sidecar(&self) -> &[u8] {
        &self.0.sidecar
    }
    /// First scan length and ten-byte prefix, as projected by EwA.A03 at 0264.
    pub fn first_scan(&self) -> (u32, &[u8; 10]) {
        let (prefix, _) = self
            .0
            .sidecar
            .split_first_chunk()
            .expect("validated sidecar has at least twenty bytes");
        (self.0.lengths[0], prefix)
    }
    /// Optional declared SHA-256 digests of the medium-quality plaintext and ciphertext.
    pub fn mid_quality_hashes(&self) -> (Option<&[u8; 32]>, Option<&[u8; 32]>) {
        (
            self.0.mid_quality_sha256.as_ref(),
            self.0.mid_quality_encrypted_sha256.as_ref(),
        )
    }
}
impl std::fmt::Debug for ProgressiveImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProgressiveImage([redacted])")
    }
}
