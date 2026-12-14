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

/// Source rectangle in unrotated bitmap coordinates, with exclusive right and bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewCrop {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Exclusive right edge.
    pub right: i32,
    /// Exclusive bottom edge.
    pub bottom: i32,
}

/// Android region decode and destination sizing decisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropPlan {
    /// Clipped source rectangle.
    pub source: PreviewCrop,
    /// Power-of-two decoder sample size.
    pub sample: u32,
    /// Output width and height derived from the requested rectangle.
    pub output: (u32, u32),
}

impl PreviewCrop {
    /// Plan a crop against the source dimensions. Zero disables the edge cap.
    /// Rejects empty, disjoint, overflowing or unsupported output rectangles.
    pub fn plan(self, source: (u32, u32), max_edge: u32) -> Option<CropPlan> {
        let (w, h) = (i32::try_from(source.0).ok()?, i32::try_from(source.1).ok()?);
        // Android 2.26.43.72 1dr.A04 intersects a copy before decodeRegion.
        let clipped = Self {
            left: self.left.max(0),
            top: self.top.max(0),
            right: self.right.min(w),
            bottom: self.bottom.min(h),
        };
        if clipped.left >= clipped.right || clipped.top >= clipped.bottom {
            return None;
        }
        let mut rect = self;
        let mut sample = 1u32;
        // CropBakeManager.A00 0078..00ac halves each original signed edge
        // independently, so odd offsets affect the destination aspect ratio.
        let (mut width, mut height) = loop {
            let x = rect.right.checked_sub(rect.left)? as u32;
            let y = rect.bottom.checked_sub(rect.top)? as u32;
            if max_edge == 0 || x.max(y) / 2 <= max_edge {
                break (x, y);
            }
            sample = sample.checked_mul(2)?;
            rect.left /= 2;
            rect.top /= 2;
            rect.right /= 2;
            rect.bottom /= 2;
        };
        // 0114..0132 caps the long edge with integer aspect-ratio arithmetic.
        if max_edge > 0 && width.max(height) > max_edge {
            if width > height {
                height = height.checked_mul(max_edge)? / width;
                width = max_edge;
            } else {
                width = width.checked_mul(max_edge)? / height;
                height = max_edge;
            }
        }
        if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
            return None;
        }
        Some(CropPlan {
            source: clipped,
            sample,
            output: (width, height),
        })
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
            None,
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
        self.render_preview(bytes, None, None, edits, scale)
    }

    /// Crop verified local preview bytes in raw source coordinates, before
    /// embedded orientation. The host decodes the full bounded source first.
    /// A zero max_edge keeps the requested size. No metadata edits are applied.
    #[cfg(feature = "progressive-render")]
    pub fn cropped_preview_png(
        &self,
        bytes: &[u8],
        crop: PreviewCrop,
        max_edge: u32,
    ) -> Option<Vec<u8>> {
        self.render_preview(
            bytes,
            Some(image::metadata::Orientation::NoTransforms),
            Some((crop, max_edge)),
            PreviewEdits::default(),
            PreviewScale::Original,
        )
    }

    #[cfg(feature = "progressive-render")]
    fn render_preview(
        &self,
        bytes: &[u8],
        orientation: Option<image::metadata::Orientation>,
        crop: Option<(PreviewCrop, u32)>,
        edits: PreviewEdits,
        scale: PreviewScale,
    ) -> Option<Vec<u8>> {
        let bitmap = self.preview_bitmap(bytes, orientation, crop, edits, scale)?;
        Self::encode_png(&bitmap)
    }

    /// Render a square PNG from verified local JPEG bytes after embedded
    /// orientation. Radius is in output pixels. Negative values select a circle.
    /// The edge must be in 1..=4096.
    #[cfg(feature = "progressive-render")]
    pub fn rounded_preview_png(&self, bytes: &[u8], edge: u32, radius: f32) -> Option<Vec<u8>> {
        if !(1..=4096).contains(&edge) || !radius.is_finite() {
            return None;
        }
        let source = self.preview_bitmap(
            bytes,
            None,
            None,
            PreviewEdits::default(),
            PreviewScale::Original,
        )?;
        let result = rounded_thumbnail(source, edge, radius);
        Self::encode_png(&result)
    }

    #[cfg(feature = "progressive-render")]
    fn preview_bitmap(
        &self,
        bytes: &[u8],
        orientation: Option<image::metadata::Orientation>,
        crop: Option<(PreviewCrop, u32)>,
        edits: PreviewEdits,
        scale: PreviewScale,
    ) -> Option<image::DynamicImage> {
        use image::ImageFormat;
        // Local resource limits, independent of the Android file predicate.
        if bytes.len() > 8 * 1024 * 1024 || !self.matches_preview(bytes) {
            return None;
        }
        Self::decode_bitmap(bytes, ImageFormat::Jpeg, orientation, crop, edits, scale)
    }

    #[cfg(feature = "progressive-render")]
    fn decode_bitmap(
        bytes: &[u8],
        format: image::ImageFormat,
        orientation: Option<image::metadata::Orientation>,
        crop: Option<(PreviewCrop, u32)>,
        edits: PreviewEdits,
        scale: PreviewScale,
    ) -> Option<image::DynamicImage> {
        use image::{ImageDecoder, ImageReader, Limits, imageops::FilterType};
        use std::io::Cursor;
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(limits.clone());
        let mut decoder = reader.into_decoder().ok()?;
        limits.reserve(decoder.total_bytes()).ok()?;
        decoder.set_limits(limits).ok()?;
        // 0jQ.A06 obtains the base transform through ADt.A05 and A03.
        let orientation = match orientation {
            Some(o) => o,
            None => decoder.orientation().ok()?,
        };
        let plan = match crop {
            Some((rect, limit)) => Some(rect.plan(decoder.dimensions(), limit)?),
            None => None,
        };
        let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
        if let Some(plan) = plan {
            let r = plan.source;
            image = image.crop_imm(
                r.left as u32,
                r.top as u32,
                (r.right - r.left) as u32,
                (r.bottom - r.top) as u32,
            );
            if (image.width(), image.height()) != plan.output {
                image = image.resize_exact(plan.output.0, plan.output.1, FilterType::Triangle);
            }
        }
        // 1dr.A0K applies the matrix before delegating to A02.
        image.apply_orientation(orientation);
        let mut image = edits.apply(image)?;
        let (w, h) = scale.dimensions(image.width(), image.height())?;
        if (w, h) != (image.width(), image.height()) {
            image = resize_preview(image, w, h);
        }
        Some(image)
    }

    #[cfg(feature = "progressive-render")]
    fn encode_png(image: &image::DynamicImage) -> Option<Vec<u8>> {
        use image::ImageFormat;
        use std::io::Cursor;
        let mut output = Cursor::new(Vec::new());
        image.write_to(&mut output, ImageFormat::Png).ok()?;
        Some(output.into_inner())
    }
}

#[cfg(feature = "progressive-render")]
impl super::message::LocationThumbnail {
    fn bitmap(&self, scale: PreviewScale) -> Option<image::DynamicImage> {
        // Android 2.26.43.72 E2EThumbnailValidator.A02 admits JPEG and PNG
        // signatures. Keep the original 64 KiB input limit and decode on demand.
        let bytes = self.as_bytes();
        let format = if bytes.starts_with(b"\xff\xd8\xff") {
            image::ImageFormat::Jpeg
        } else {
            image::ImageFormat::Png
        };
        ProgressiveImage::decode_bitmap(bytes, format, None, None, PreviewEdits::default(), scale)
    }

    /// Decode an inline JPEG or PNG outside the store, honoring orientation
    /// and sizing limits. Invalid data returns None and leaves the bytes intact.
    pub fn preview_png(&self, scale: PreviewScale) -> Option<Vec<u8>> {
        ProgressiveImage::encode_png(&self.bitmap(scale)?)
    }

    /// Center and mask an inline preview. A negative radius selects a circle.
    pub fn rounded_preview_png(&self, edge: u32, radius: f32) -> Option<Vec<u8>> {
        if !(1..=4096).contains(&edge) || !radius.is_finite() {
            return None;
        }
        let source = self.bitmap(PreviewScale::Original)?;
        ProgressiveImage::encode_png(&rounded_thumbnail(source, edge, radius))
    }
}

#[cfg(feature = "progressive-render")]
fn resize_preview(image: image::DynamicImage, w: u32, h: u32) -> image::DynamicImage {
    use image::{DynamicImage, imageops::FilterType};
    if (image.width(), image.height()) == (w, h) {
        return image;
    }
    if !image.color().has_alpha() {
        return image.resize_exact(w, h, FilterType::Triangle);
    }
    // Filter premultiplied channels to avoid hidden RGB bleeding into edges.
    let mut pixels = image.into_rgba8();
    for p in pixels.pixels_mut() {
        let a = u16::from(p[3]);
        for v in &mut p.0[..3] {
            *v = ((u16::from(*v) * a + 127) / 255) as u8;
        }
    }
    let mut resized = image::imageops::resize(&pixels, w, h, FilterType::Triangle);
    for p in resized.pixels_mut() {
        let a = u16::from(p[3]);
        if a == 0 {
            p.0 = [0; 4];
            continue;
        }
        for v in &mut p.0[..3] {
            *v = ((u16::from(*v) * 255 + a / 2) / a).min(255) as u8;
        }
    }
    DynamicImage::ImageRgba8(resized)
}

#[cfg(feature = "progressive-render")]
fn rounded_thumbnail(source: image::DynamicImage, edge: u32, radius: f32) -> image::DynamicImage {
    use image::DynamicImage;
    // Android 2.26.43.72 1dr.A00 0036..006e and 00da..00f8 remove
    // equal integer margins. An odd difference leaves one extra source pixel.
    let (w, h) = (source.width(), source.height());
    let x = w.saturating_sub(h) / 2;
    let y = h.saturating_sub(w) / 2;
    let cropped = source.crop_imm(x, y, w - 2 * x, h - 2 * y);
    drop(source);
    let mut pixels = resize_preview(cropped, edge, edge).into_rgba8();
    // 1dr.A00 00a4..00d8 draws a round rect or a 360 degree arc, then SRC_IN.
    let half = edge as f64 / 2.;
    let r = if radius < 0. {
        half
    } else {
        (radius as f64).min(half)
    };
    // Integrate horizontal coverage over subpixel rows in the top-left
    // corner, mirroring the mask onto the other corners.
    const ROWS: u32 = 32;
    for row in 0..r.ceil() as u32 {
        let mut cut = [0.; ROWS as usize];
        for (i, inset) in cut.iter_mut().enumerate() {
            let y = row as f64 + (i as f64 + 0.5) / ROWS as f64;
            let dy = (r - y.min(edge as f64 - y)).max(0.);
            *inset = r - (r * r - dy * dy).max(0.).sqrt();
        }
        for col in 0..cut[0].ceil() as u32 {
            let coverage = if col as f64 + 1. <= cut[ROWS as usize - 1] {
                0.
            } else {
                cut.iter()
                    .map(|inset| {
                        let left = (*inset).max(col as f64);
                        let right = (edge as f64 - inset).min(col as f64 + 1.);
                        (right - left).max(0.)
                    })
                    .sum::<f64>()
                    / ROWS as f64
            };
            let right = edge - 1 - col;
            let bottom = edge - 1 - row;
            // Mirror coverage only. Each PNG pixel has its own source alpha.
            for (x, y, unique) in [
                (col, row, true),
                (right, row, right != col),
                (col, bottom, row != bottom),
                (right, bottom, right != col && row != bottom),
            ] {
                if !unique {
                    continue;
                }
                let p = pixels.get_pixel_mut(x, y);
                p[3] = (p[3] as f64 * coverage).round() as u8;
                if p[3] == 0 {
                    *p = image::Rgba([0; 4]);
                }
            }
        }
    }
    DynamicImage::ImageRgba8(pixels)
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

    #[test]
    fn crop_plan_keeps_requested_size_separate_from_intersection() {
        let rect = PreviewCrop {
            left: -3,
            top: 2,
            right: 17,
            bottom: 12,
        };
        let p = rect.plan((16, 10), 0).unwrap();
        assert_eq!(
            p.source,
            PreviewCrop {
                left: 0,
                top: 2,
                right: 16,
                bottom: 10
            }
        );
        assert_eq!(p.output, (20, 10));
        assert_eq!(p.sample, 1);
        let p = rect.plan((16, 10), 4).unwrap();
        assert_eq!(p.sample, 2);
        assert_eq!(p.output, (4, 2));
        for bad in [
            PreviewCrop { left: 17, ..rect },
            PreviewCrop { top: 10, ..rect },
            PreviewCrop { right: 0, ..rect },
            PreviewCrop {
                left: i32::MIN,
                ..rect
            },
        ] {
            assert!(bad.plan((16, 10), 0).is_none());
        }
    }

    #[test]
    fn crop_sampling_uses_strict_half_threshold_and_signed_edges() {
        let rect = PreviewCrop {
            left: 1,
            top: 1,
            right: 22,
            bottom: 12,
        };
        assert_eq!(rect.plan((30, 20), 10).unwrap().sample, 1);
        let p = rect.plan((30, 20), 5).unwrap();
        assert_eq!(p.sample, 2);
        assert_eq!(p.output, (5, 2));
        assert!(
            PreviewCrop { bottom: 2, ..rect }
                .plan((30, 20), 2)
                .is_none()
        );
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn cropped_pixels_use_exclusive_source_edges() {
        use image::{RgbImage, codecs::jpeg::JpegEncoder};
        let source = RgbImage::from_fn(32, 16, |x, y| image::Rgb([x as u8 * 7, y as u8 * 14, 0]));
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg).encode_image(&source).unwrap();
        let meta = declared(&[1, 1, jpeg.len() as u32 - 4, 10]);
        let rect = PreviewCrop {
            left: 3,
            top: 2,
            right: 21,
            bottom: 14,
        };
        let png = meta.cropped_preview_png(&jpeg, rect, 0).unwrap();
        let expected = image::load_from_memory(&jpeg)
            .unwrap()
            .crop_imm(3, 2, 18, 12);
        assert_eq!(
            image::load_from_memory(&png).unwrap().to_rgb8(),
            expected.to_rgb8()
        );
        assert!(
            meta.cropped_preview_png(&jpeg, PreviewCrop { top: 20, ..rect }, 0)
                .is_none()
        );
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn odd_crop_margins_keep_the_extra_pixel() {
        use image::{DynamicImage, RgbImage, imageops::FilterType};
        for (w, h, x, y, cw, ch) in [
            (9, 4, 2, 0, 5, 4),
            (4, 9, 0, 2, 4, 5),
            (5, 4, 0, 0, 5, 4),
            (4, 5, 0, 0, 4, 5),
            (5, 5, 0, 0, 5, 5),
        ] {
            let source = DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([x as u8 * 25, y as u8 * 25, 0])
            }));
            let expected = source
                .crop_imm(x, y, cw, ch)
                .resize_exact(7, 7, FilterType::Triangle);
            assert_eq!(
                rounded_thumbnail(source, 7, 0.).to_rgba8(),
                expected.to_rgba8()
            );
        }
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn circle_and_rounded_masks_preserve_center_and_symmetry() {
        use image::{DynamicImage, RgbImage};
        let source = DynamicImage::ImageRgb8(RgbImage::new(20, 20));
        for edge in [1, 2, 7, 16, 33] {
            let circle = rounded_thumbnail(source.clone(), edge, -1.).to_rgba8();
            assert_eq!(
                circle,
                rounded_thumbnail(source.clone(), edge, 100.).to_rgba8()
            );
            let area = circle.pixels().map(|p| p[3] as f64 / 255.).sum::<f64>();
            assert!((area - std::f64::consts::PI * (edge as f64 / 2.).powi(2)).abs() < 0.2);
            for (x, y, p) in circle.enumerate_pixels() {
                assert_eq!(p, circle.get_pixel(edge - 1 - x, edge - 1 - y));
            }
        }
        let rounded = rounded_thumbnail(source, 20, 5.).to_rgba8();
        assert_eq!(rounded.get_pixel(0, 0)[3], 0);
        assert_eq!(rounded.get_pixel(5, 0)[3], 255);
        assert_eq!(rounded.get_pixel(10, 10)[3], 255);
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn inline_validation_stays_separate_from_decoding() {
        use crate::model::message::LocationThumbnail;
        use bytes::Bytes;
        for input in [b"\xff\xd8\xff".as_slice(), b"\x89PNG\r\n\x1a\n"] {
            let thumb = LocationThumbnail::try_from(Bytes::copy_from_slice(input)).unwrap();
            assert!(thumb.preview_png(PreviewScale::Original).is_none());
            assert!(thumb.rounded_preview_png(12, -1.).is_none());
            assert_eq!(thumb.as_bytes(), input);
        }
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn inline_mask_uses_each_pixels_alpha_once() {
        use crate::model::message::LocationThumbnail;
        use bytes::Bytes;
        let pixels = image::RgbaImage::from_fn(3, 3, |x, y| {
            image::Rgba([90, 0, 0, (20 + x * 30 + y * 60) as u8])
        });
        let raw =
            ProgressiveImage::encode_png(&image::DynamicImage::ImageRgba8(pixels.clone())).unwrap();
        let thumb = LocationThumbnail::try_from(Bytes::from(raw)).unwrap();
        let result = image::load_from_memory(&thumb.rounded_preview_png(3, -1.).unwrap())
            .unwrap()
            .to_rgba8();
        let mask = rounded_thumbnail(image::DynamicImage::new_rgb8(3, 3), 3, -1.).to_rgba8();
        for (x, y, pixel) in pixels.enumerate_pixels() {
            let expected = (pixel[3] as f32 * mask.get_pixel(x, y)[3] as f32 / 255.).round() as u8;
            assert!(result.get_pixel(x, y)[3].abs_diff(expected) <= 1);
        }
    }

    #[cfg(feature = "progressive-render")]
    #[test]
    fn transparent_colors_do_not_bleed_into_resized_inline_previews() {
        let pixels = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 0]).unwrap();
        let image = resize_preview(image::DynamicImage::ImageRgba8(pixels), 1, 1).to_rgba8();
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 128]);
    }
}
