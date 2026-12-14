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

impl ProgressiveImage {
    /// Expected byte length of the three-scan local JPEG, including its end marker.
    /// Android requires at least one more declared scan after the preview.
    pub fn preview_length(&self) -> Option<u64> {
        // Android 2.26.43.72 EH1.A00 00ae..0178 checks four positive lengths
        // and sums only the first three. Parts validates every length on input.
        let [a, b, c, _, ..] = self.lengths() else {
            return None;
        };
        Some(u64::from(*a) + u64::from(*b) + u64::from(*c) + 2)
    }

    /// Check the Android local preview length and trailer. This structural
    /// check alone establishes neither JPEG validity nor authenticity.
    pub fn matches_preview(&self, bytes: &[u8]) -> bool {
        // EH1.A00 0178..01ca compares the last two bytes with 1dr.A02.
        self.preview_length() == Some(bytes.len() as u64) && bytes.ends_with(&[0xff, 0xd9])
    }

    /// Decode an already verified local preview into PNG outside the store.
    /// The caller supplies the complete three-scan file including its end marker.
    /// Returns None for invalid or unsupported input, without fetching data.
    #[cfg(feature = "progressive-render")]
    pub fn preview_png(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        use image::{ImageFormat, ImageReader, Limits};
        use std::io::Cursor;
        // Local resource limits, independent of the Android file predicate.
        if bytes.len() > 8 * 1024 * 1024 || !self.matches_preview(bytes) {
            return None;
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
        reader.limits(limits);
        let image = reader.decode().ok()?;
        let mut output = Cursor::new(Vec::new());
        image.write_to(&mut output, ImageFormat::Png).ok()?;
        Some(output.into_inner())
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    fn declared(lengths: &[u32]) -> ProgressiveImage {
        Parts {
            lengths: lengths.to_vec(),
            sidecar: vec![0; lengths.len() * 10],
            mid_quality_sha256: None,
            mid_quality_encrypted_sha256: None,
        }
        .try_into()
        .unwrap()
    }
    #[test]
    fn requires_four_scans_but_counts_only_three() {
        assert_eq!(declared(&[1, 2]).preview_length(), None);
        assert_eq!(declared(&[1, 2, 3]).preview_length(), None);
        for image in [declared(&[1, 2, 3, 4]), declared(&[1, 2, 3, 9, 11])] {
            assert_eq!(image.preview_length(), Some(8));
            assert!(image.matches_preview(b"123456\xff\xd9"));
            for bad in [
                b"123456\xd9\xff".as_slice(),
                b"12345\xff\xd9",
                b"1234567\xff\xd9",
                b"",
            ] {
                assert!(!image.matches_preview(bad));
            }
        }
        assert_eq!(
            declared(&[i32::MAX as u32 - 3, 1, 1, 1]).preview_length(),
            Some(2147483648)
        );
    }
    #[cfg(feature = "progressive-render")]
    #[test]
    fn decoder_has_separate_format_and_size_checks() {
        use image::{RgbImage, codecs::jpeg::JpegEncoder};
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&RgbImage::new(32, 24))
            .unwrap();
        let meta = declared(&[1, 1, jpeg.len() as u32 - 4, 10]);
        let png = meta.preview_png(&jpeg).unwrap();
        let decoded = image::load_from_memory(&png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (32, 24));
        jpeg[0] = 0;
        assert!(meta.matches_preview(&jpeg));
        assert!(meta.preview_png(&jpeg).is_none());
        jpeg.clear();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&RgbImage::new(4097, 1))
            .unwrap();
        let large = declared(&[1, 1, jpeg.len() as u32 - 4, 10]);
        assert!(large.preview_png(&jpeg).is_none());
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn three_progressive_scans_decode_without_the_fourth_band() {
        // Synthetic grayscale 8x8 block. SOF2, quantization table of ones
        // and single-symbol DC/AC tables encoding zero and end-of-band.
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
        jpeg.extend([1; 64]);
        jpeg.extend([0xff, 0xc2, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        for table in [0, 0x10] {
            jpeg.extend([0xff, 0xc4, 0, 20, table, 1]);
            jpeg.extend([0; 16]);
        }
        let mut lengths = Vec::new();
        let mut offset = 0;
        for (first, last) in [(0, 0), (1, 5), (6, 20)] {
            jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, first, last, 0, 0x7f]);
            lengths.push((jpeg.len() - offset) as u32);
            offset = jpeg.len();
        }
        lengths.push(11); // Remaining AC coefficients 21..63 are absent.
        jpeg.extend([0xff, 0xd9]);
        let png = declared(&lengths).preview_png(&jpeg).unwrap();
        let image = image::load_from_memory(&png).unwrap().to_luma8();
        assert_eq!(image.dimensions(), (8, 8));
        assert_eq!(image.as_raw(), &[128; 64]);
    }
}
