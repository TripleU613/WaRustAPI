//! Android 2.26.43.72 AB7.A03 tray checks and provider source decoding.
use super::{ProviderImport, ProviderMetadata, ProviderPackId, ProviderRow, ProviderWebp};
use crate::{Error, Result};
use image::{ImageFormat, ImageReader, Limits};
use std::{io::Cursor, ops::RangeInclusive};

/// Caller-supplied result for AB7.A03's optional native content review.
/// This library does not run Android's classifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayReview<'a> {
    /// Android 9k7.A0H disabled.
    NotRequested,
    /// Review was requested but unavailable or failed.
    Failed,
    /// KaleidoscopeCheckResult for these bytes.
    Classified {
        /// Native MIME label.
        mime: &'a str,
        /// Native confidence score.
        score: i32,
        /// Native error code.
        error_code: i32,
        /// Whether the error message was non-null.
        has_error: bool,
    },
}

/// Dimensions of a decoded provider tray icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderTray {
    /// Actual bitmap width.
    pub width: u32,
    /// Actual bitmap height.
    pub height: u32,
}
fn invalid() -> Error {
    Error::invalid("provider_sticker", "invalid provider tray icon")
}
fn bad_webp() -> Error {
    Error::invalid("provider_sticker", "invalid provider WebP")
}
impl ProviderTray {
    /// Decode the complete supplied icon, bounded by the AB7.A03 read limit.
    pub fn decode(bytes: &[u8], review: TrayReview<'_>) -> Result<Self> {
        // AB7.A03 reads 0xc801 bytes and rejects a full buffer.
        if bytes.is_empty() || bytes.len() >= 0xc801 {
            return Err(invalid());
        }
        // ABy.<clinit> signatures and AB7.<clinit> non-PNG allowlist.
        let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            ImageFormat::Png
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            ImageFormat::Jpeg
        } else if bytes.starts_with(b"GIF8") {
            ImageFormat::Gif
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            ImageFormat::WebP
        } else {
            return Err(invalid());
        };
        // AB7.A03 02d4..0304 falls back to 8t6.A1V MIME membership.
        match review {
            TrayReview::NotRequested => {}
            TrayReview::Classified {
                mime,
                score,
                error_code,
                has_error,
            } if (!has_error && error_code == 0 && score >= 80)
                || matches!(
                    mime,
                    "image/png" | "image/jpeg" | "image/gif" | "image/webp"
                ) => {}
            _ => return Err(invalid()),
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(512);
        limits.max_image_height = Some(512);
        limits.max_alloc = Some(16 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(|_| invalid())?;
        let (width, height) = (image.width(), image.height());
        // AB7.A03 0360..039c checks axes independently.
        if !(24..=512).contains(&width) || !(24..=512).contains(&height) {
            return Err(invalid());
        }
        Ok(Self { width, height })
    }
}

impl ProviderWebp {
    /// Decode the static image or every animation frame. The source is
    /// measured before metadata insertion, matching AB7.A01 and ABy.A02.
    pub fn decode(bytes: &[u8], animated: bool) -> Result<Self> {
        let limit = if animated { 500 } else { 100 };
        if bytes.len() / 1024 > limit {
            return Err(bad_webp());
        }
        let mut decoder =
            image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|_| bad_webp())?;
        decoder.set_memory_limit(16 * 1024 * 1024);
        if decoder.dimensions() != (512, 512) {
            return Err(bad_webp());
        }
        let mut pixels = vec![0; decoder.output_buffer_size().ok_or_else(bad_webp)?];
        let mut facts = Self {
            bytes: bytes.len() as u64,
            size: [512, 512],
            frames: 1,
            minimum_frame_ms: 0,
            duration_ms: 0,
        };
        if decoder.is_animated() {
            facts.frames = decoder.num_frames();
            if facts.frames == 0 {
                return Err(bad_webp());
            }
            facts.minimum_frame_ms = u32::MAX;
            for _ in 0..facts.frames {
                let ms = decoder.read_frame(&mut pixels).map_err(|_| bad_webp())?;
                facts.minimum_frame_ms = facts.minimum_frame_ms.min(ms);
                facts.duration_ms += u64::from(ms);
                if facts.frames > 1 && (ms < 8 || facts.duration_ms > 10_000) {
                    return Err(bad_webp());
                }
            }
        } else {
            decoder.read_image(&mut pixels).map_err(|_| bad_webp())?;
        }
        facts.check(animated)?;
        Ok(facts)
    }
}

/// Provider cursor row paired with its source WebP. Canonical bytes and
/// their digest remain separate because metadata insertion can change them.
#[derive(Clone, Copy)]
pub struct ProviderMedia<'a> {
    /// Original provider asset.
    pub source: &'a [u8],
    /// Cursor fields. The webp field is always replaced by decoded facts.
    pub row: ProviderRow<'a>,
}
impl std::fmt::Debug for ProviderMedia<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProviderMedia([redacted])")
    }
}
impl<'a> ProviderImport<'a> {
    /// Validate the tray, decode source files and stage the ordered rows.
    /// AB7.A02 discards the returned tray after validating it.
    pub fn prepare_media(
        id: &ProviderPackId,
        metadata: ProviderMetadata<'_>,
        tray: &[u8],
        review: TrayReview<'_>,
        media: &[ProviderMedia<'a>],
        counts: RangeInclusive<usize>,
    ) -> Result<Self> {
        let pack = metadata.resolve(id)?;
        ProviderTray::decode(tray, review)?;
        if media.is_empty() || !counts.contains(&media.len()) {
            return Err(Error::invalid(
                "provider_sticker",
                "provider count outside configured range",
            ));
        }
        let rows = media
            .iter()
            .map(|item| {
                Ok(ProviderRow {
                    webp: Some(ProviderWebp::decode(item.source, pack.animated)?),
                    ..item.row
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Self::prepare(id, metadata, &rows, counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TrayReview::NotRequested;
    use image::DynamicImage;
    fn encode(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(w, h)
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    }
    #[test]
    fn independent_dimensions_and_formats() {
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::WebP,
        ] {
            let bytes = encode(24, 512, format);
            assert_eq!(
                ProviderTray::decode(&bytes, NotRequested).unwrap(),
                ProviderTray {
                    width: 24,
                    height: 512
                }
            );
            assert!(ProviderTray::decode(&bytes[..12], NotRequested).is_err());
        }
        for (w, h) in [(23, 24), (24, 23), (513, 512), (512, 513)] {
            assert!(ProviderTray::decode(&encode(w, h, ImageFormat::Png), NotRequested).is_err());
        }
    }
    #[test]
    fn byte_limit_and_review() {
        let mut bytes = encode(24, 24, ImageFormat::Png);
        bytes.resize(51200, 0);
        assert!(ProviderTray::decode(&bytes, NotRequested).is_ok());
        assert!(ProviderTray::decode(&bytes, TrayReview::Failed).is_err());
        for (mime, score, error_code, has_error, ok) in [
            ("image/png", 0, 1, true, true),
            ("other", 79, 0, false, false),
            ("other", 80, 0, false, true),
            ("other", 80, 1, false, false),
            ("other", 80, 0, true, false),
        ] {
            assert_eq!(
                ProviderTray::decode(
                    &bytes,
                    TrayReview::Classified {
                        mime,
                        score,
                        error_code,
                        has_error
                    }
                )
                .is_ok(),
                ok
            );
        }
        bytes.push(0);
        assert!(ProviderTray::decode(&bytes, NotRequested).is_err());
        for data in [b"BM".as_slice(), b"\0\0\x01\0", b"RIFFxxxx", b""] {
            assert!(ProviderTray::decode(data, NotRequested).is_err());
        }
    }
    fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        out.extend(name);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(0)
        }
    }
    fn animation(times: &[u32]) -> Vec<u8> {
        let frame = encode(512, 512, ImageFormat::WebP);
        let mut body = b"WEBP".to_vec();
        chunk(&mut body, b"VP8X", &[2, 0, 0, 0, 255, 1, 0, 255, 1, 0]);
        chunk(&mut body, b"ANIM", &[0; 6]);
        for ms in times {
            let mut payload = vec![0, 0, 0, 0, 0, 0, 255, 1, 0, 255, 1, 0];
            payload.extend(&ms.to_le_bytes()[..3]);
            payload.push(2);
            payload.extend(&frame[12..]);
            chunk(&mut body, b"ANMF", &payload);
        }
        let mut bytes = Vec::new();
        chunk(&mut bytes, b"RIFF", &body);
        bytes
    }
    #[test]
    fn decoded_frame_boundaries() {
        let bytes = animation(&[8, 9992]);
        let facts = ProviderWebp::decode(&bytes, true).unwrap();
        assert_eq!(
            (facts.frames, facts.minimum_frame_ms, facts.duration_ms),
            (2, 8, 10000)
        );
        assert!(ProviderWebp::decode(&bytes, false).is_err());
        for times in [[7, 9], [8, 9993]] {
            assert!(ProviderWebp::decode(&animation(&times), true).is_err());
        }
    }
    #[test]
    fn media_import_replaces_supplied_facts() {
        let tray = encode(24, 24, ImageFormat::Png);
        let source = encode(512, 512, ImageFormat::WebP);
        let id = ProviderPackId::parse("example demo").unwrap();
        let metadata = ProviderMetadata {
            identifier: "demo",
            app_version: "1",
            name: "name",
            publisher: "publisher",
            icon: "icon.png",
            ..Default::default()
        };
        let row = ProviderRow {
            file_name: "test.webp",
            emoji: None,
            accessibility: None,
            webp: None,
            canonical: &source,
            plaintext_hash: "unused",
            image_part_hash: None,
        };
        let item = ProviderMedia {
            source: &source,
            row,
        };
        let import =
            ProviderImport::prepare_media(&id, metadata, &tray, NotRequested, &[item], 1..=1)
                .unwrap();
        assert_eq!(import.row(0).unwrap().0.webp.unwrap().frames, 1);
        let bad = ProviderMedia {
            source: &tray,
            row: *import.row(0).unwrap().0,
        };
        assert!(
            ProviderImport::prepare_media(&id, metadata, &tray, NotRequested, &[bad], 1..=1)
                .is_err()
        );
        assert!(
            ProviderImport::prepare_media(&id, metadata, &[], NotRequested, &[item], 1..=1)
                .is_err()
        );
    }
}
