//! Progressive image metadata from Android DiL, independent of download state.
use serde::{Deserialize, Serialize};

/// Sizing rules for local JPEG previews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewScale {
    /// Preserve the oriented dimensions.
    Original,
    /// Fit the longest edge to this size, rounding both dimensions.
    Fit(u32),
    /// Resize to the target only when either dimension exceeds the threshold.
    Threshold {
        /// Requested longest edge.
        target: u32,
        /// Zero disables resizing.
        threshold: u32,
    },
}

impl PreviewScale {
    /// Compute output dimensions after orientation. Zero dimensions and
    /// outputs above the local 4096 pixel per-axis limit are unsupported.
    pub fn dimensions(self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width == 0 || height == 0 {
            return None;
        }
        let (w, h) = (width as f32, height as f32);
        let (x, y) = match self {
            Self::Original => (width, height),
            // Android 2.26.43.72 1dr.A01 001e..0044 rounds after multiplication.
            Self::Fit(edge) => {
                let ratio = edge as f32 / w.max(h);
                ((w * ratio).round() as u32, (h * ratio).round() as u32)
            }
            // 1dr.A02 0000..001e checks threshold independently of target.
            Self::Threshold { target, threshold }
                if threshold > 0 && width.max(height) > threshold =>
            {
                if target == 0 {
                    return None;
                }
                let ratio = (w / target as f32).max(h / target as f32);
                (((w / ratio) as u32).max(1), ((h / ratio) as u32).max(1))
            }
            Self::Threshold { .. } => (width, height),
        };
        ((1..=4096).contains(&x) && (1..=4096).contains(&y)).then_some((x, y))
    }
}

/// Android 2.26.43.72 1dr.A0H sample multiplier for a requested minimum
/// width and height. Returns None for zero dimensions or multiplier overflow.
pub fn preview_sample_size(source: (u32, u32), minimum: (u32, u32), initial: u32) -> Option<u32> {
    if [source.0, source.1, minimum.0, minimum.1, initial].contains(&0) {
        return None;
    }
    let mut sample = initial;
    let (mut w, mut h) = (source.0.div_ceil(sample), source.1.div_ceil(sample));
    // 1dr.A0H 0014..004c repeatedly halves with ceiling division.
    while w.div_ceil(2) >= minimum.0 && h.div_ceil(2) >= minimum.1 {
        sample = sample.checked_mul(2)?;
        w = w.div_ceil(2);
        h = h.div_ceil(2);
    }
    Some(sample)
}

/// Host-provided edits applied after JPEG orientation and before sizing.
#[cfg(feature = "progressive-render")]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PreviewEdits {
    /// Presence of Android's flip-h parameter.
    pub horizontal: bool,
    /// Presence of Android's flip-v parameter.
    pub vertical: bool,
    /// Clockwise rotation in degrees.
    pub rotation: i32,
}

#[cfg(feature = "progressive-render")]
impl PreviewEdits {
    fn apply(self, mut bitmap: image::DynamicImage) -> Option<image::DynamicImage> {
        use image::{
            DynamicImage, RgbaImage, imageops::interpolate_bilinear, metadata::Orientation,
        };
        // ADt.A04 composes horizontal, vertical, then postRotate.
        if self.horizontal {
            bitmap.apply_orientation(Orientation::FlipHorizontal);
        }
        if self.vertical {
            bitmap.apply_orientation(Orientation::FlipVertical);
        }
        let rotation = self.rotation.rem_euclid(360);
        match rotation {
            0 => return Some(bitmap),
            90 => return Some(bitmap.rotate90()),
            180 => return Some(bitmap.rotate180()),
            270 => return Some(bitmap.rotate270()),
            _ => {}
        }
        // Host approximation of 1dr.A0K's filtered createBitmap matrix.
        let (sin, cos) = (rotation as f64).to_radians().sin_cos();
        let (w, h) = (bitmap.width() as f64, bitmap.height() as f64);
        let width = (cos.abs() * w + sin.abs() * h).round() as u32;
        let height = (sin.abs() * w + cos.abs() * h).round() as u32;
        if width > 4096 || height > 4096 {
            return None;
        }
        let rotated = RgbaImage::from_fn(width, height, |x, y| {
            let dx = x as f64 + 0.5 - width as f64 / 2.;
            let dy = y as f64 + 0.5 - height as f64 / 2.;
            let sx = cos * dx + sin * dy + w / 2.;
            let sy = cos * dy - sin * dx + h / 2.;
            if !(0.0..w).contains(&sx) || !(0.0..h).contains(&sy) {
                return image::Rgba([0; 4]);
            }
            interpolate_bilinear(
                &bitmap,
                (sx - 0.5).clamp(0., w - 1.) as f32,
                (sy - 0.5).clamp(0., h - 1.) as f32,
            )
            .unwrap_or(image::Rgba([0; 4]))
        });
        Some(DynamicImage::ImageRgba8(rotated))
    }
}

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
        self.transformed_preview_png(bytes, 1, PreviewScale::Original)
    }

    /// Decode verified local bytes, apply a caller-selected EXIF orientation
    /// (1 through 8) and then scale. Does not read orientation from the file.
    #[cfg(feature = "progressive-render")]
    pub fn transformed_preview_png(
        &self,
        bytes: &[u8],
        orientation: u8,
        scale: PreviewScale,
    ) -> Option<Vec<u8>> {
        self.render_preview(
            bytes,
            Some(image::metadata::Orientation::from_exif(orientation)?),
            PreviewEdits::default(),
            scale,
        )
    }

    /// Read embedded JPEG orientation, apply host edits, then scale.
    /// Accepts verified local preview bytes under the same limits as preview_png.
    /// Absent orientation uses the original axes. No URI or file is opened.
    #[cfg(feature = "progressive-render")]
    pub fn oriented_preview_png(
        &self,
        bytes: &[u8],
        edits: PreviewEdits,
        scale: PreviewScale,
    ) -> Option<Vec<u8>> {
        self.render_preview(bytes, None, edits, scale)
    }

    #[cfg(feature = "progressive-render")]
    fn render_preview(
        &self,
        bytes: &[u8],
        orientation: Option<image::metadata::Orientation>,
        edits: PreviewEdits,
        scale: PreviewScale,
    ) -> Option<Vec<u8>> {
        use image::{ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType};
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
        reader.limits(limits.clone());
        let mut decoder = reader.into_decoder().ok()?;
        limits.reserve(decoder.total_bytes()).ok()?;
        decoder.set_limits(limits).ok()?;
        // 0jQ.A06 obtains the base transform through ADt.A05 and A03.
        let orientation = match orientation {
            Some(o) => o,
            None => decoder.orientation().ok()?,
        };
        let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
        // 1dr.A0K applies the matrix before delegating to A02.
        image.apply_orientation(orientation);
        let mut image = edits.apply(image)?;
        let (w, h) = scale.dimensions(image.width(), image.height())?;
        if (w, h) != (image.width(), image.height()) {
            image = image.resize_exact(w, h, FilterType::Triangle);
        }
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

    #[test]
    fn scale_threshold_is_distinct_from_target_and_rounding() {
        let scale = PreviewScale::Threshold {
            target: 10,
            threshold: 12,
        };
        assert_eq!(scale.dimensions(12, 11), Some((12, 11)));
        assert_eq!(scale.dimensions(13, 9), Some((10, 6)));
        assert_eq!(PreviewScale::Fit(10).dimensions(13, 9), Some((10, 7)));
        assert_eq!(scale.dimensions(1, 200), Some((1, 10)));
        assert_eq!(PreviewScale::Fit(10).dimensions(1, 200), None);
        assert_eq!(PreviewScale::Fit(5000).dimensions(3, 4), None);
        assert_eq!(
            PreviewScale::Threshold {
                target: 4,
                threshold: 0
            }
            .dimensions(11, 32),
            Some((11, 32))
        );
    }

    #[test]
    fn sampling_stops_when_either_dimension_would_be_too_small() {
        assert_eq!(preview_sample_size((101, 65), (26, 17), 1), Some(4));
        assert_eq!(preview_sample_size((101, 65), (26, 18), 1), Some(2));
        assert_eq!(preview_sample_size((101, 65), (16, 11), 3), Some(6));
        assert_eq!(preview_sample_size((10, 10), (0, 1), 1), None);
        assert_eq!(preview_sample_size((10, 10), (1, 1), 1), None);
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn orientations_apply_before_filtered_scaling() {
        use image::{RgbImage, codecs::jpeg::JpegEncoder};
        let source = RgbImage::from_fn(32, 16, |x, y| image::Rgb([x as u8 * 7, y as u8 * 14, 0]));
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg).encode_image(&source).unwrap();
        let meta = declared(&[1, 1, jpeg.len() as u32 - 4, 10]);
        let render = |o| meta.transformed_preview_png(&jpeg, o, PreviewScale::Fit(16));
        assert!(render(0).is_none() && render(9).is_none());
        for o in 1..=8 {
            let output = image::load_from_memory(&render(o).unwrap())
                .unwrap()
                .to_rgb8();
            assert_eq!(output.dimensions(), if o < 5 { (16, 8) } else { (8, 16) });
            let pixel = output.get_pixel(0, 0);
            assert_eq!(pixel[0] > 100, matches!(o, 2 | 3 | 7 | 8));
            assert_eq!(pixel[1] > 100, matches!(o, 3 | 4 | 6 | 7));
        }
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn embedded_orientation_precedes_edits_and_manual_override() {
        use image::{RgbImage, codecs::jpeg::JpegEncoder};
        let source = RgbImage::from_fn(32, 16, |x, y| image::Rgb([x as u8 * 7, y as u8 * 14, 0]));
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg).encode_image(&source).unwrap();
        let meta = |len: usize| declared(&[1, 1, len as u32 - 4, 10]);
        let scale = PreviewScale::Original;
        let plain = meta(jpeg.len());
        let original = plain.preview_png(&jpeg).unwrap();
        assert_eq!(
            plain
                .oriented_preview_png(&jpeg, PreviewEdits::default(), scale)
                .unwrap(),
            original
        );
        for code in 1..=8 {
            let mut tagged = jpeg.clone();
            let mut app=b"\xff\xe1\x00\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\0\0\0\0\0\0\0\0".to_vec();
            app[28] = code;
            tagged.splice(2..2, app);
            let m = meta(tagged.len());
            assert_eq!(
                m.oriented_preview_png(&tagged, PreviewEdits::default(), scale),
                plain.transformed_preview_png(&jpeg, code, scale)
            );
            assert_eq!(m.preview_png(&tagged).unwrap(), original);
            if code == 6 {
                let edits = PreviewEdits {
                    horizontal: true,
                    vertical: false,
                    rotation: -90,
                };
                assert_eq!(
                    m.oriented_preview_png(&tagged, edits, scale),
                    plain.transformed_preview_png(&jpeg, 4, scale)
                );
            }
        }
        let edits = PreviewEdits {
            rotation: 45,
            ..Default::default()
        };
        let png = plain.oriented_preview_png(&jpeg, edits, scale).unwrap();
        let rotated = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(rotated.dimensions(), (34, 34));
        assert_eq!(rotated.get_pixel(0, 0)[3], 0);
        assert_eq!(rotated.get_pixel(17, 17)[3], 255);
    }
}
