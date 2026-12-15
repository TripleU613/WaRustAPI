//! Android 2.26.43.72 TAh.run JPEG path and SZT.A00.
use super::Photo;
use image::{DynamicImage, ImageDecoder, codecs::jpeg::JpegDecoder, imageops};
use std::io::Cursor;

/// Optional Skt target, TAh.A07 decode sampling and TAh.A05 mirror.
#[derive(Debug, Clone, Copy, Default)]
pub struct Capture {
    /// Target aspect ratio and optional minimum decoded dimensions.
    pub target: Option<[u16; 2]>,
    /// Enable target-based sampling before center crop.
    pub sample: bool,
    /// Mirror the capture independently of EXIF.
    pub mirror: bool,
}

impl Capture {
    /// BitmapFactory.Options.inSampleSize for the encoded dimensions.
    pub fn sample_size(self, size: [u16; 2]) -> Result<u16, &'static str> {
        let [width, height] = size;
        if size.contains(&0) {
            return Err("invalid JPEG dimensions");
        }
        let Some(mut t) = self.target else {
            return Ok(1);
        };
        if t.contains(&0) {
            return Err("invalid capture target");
        }
        if !self.sample {
            return Ok(1);
        }
        // TAh 013c..014e aligns the minimum size to the encoded orientation.
        if (i32::from(width) - i32::from(height)).wrapping_mul(i32::from(t[0]) - i32::from(t[1]))
            < 0
        {
            t.swap(0, 1);
        }
        let (mut w, mut h) = (width, height);
        while w / 2 >= t[0] && h / 2 >= t[1] {
            w /= 2;
            h /= 2;
        }
        // TAh 016e divides by retained width, even for odd input sizes.
        Ok(width / w)
    }

    /// Decode a bounded JPEG, crop, orient and encode a quality-100 JPEG.
    pub fn jpeg(self, bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
        if bytes.len() > 32 * 1024 * 1024 {
            return Err("capture exceeds 32 MiB");
        }
        let mut decoder = JpegDecoder::new(Cursor::new(bytes)).map_err(|_| "invalid JPEG")?;
        let (w, h) = decoder.dimensions();
        if u64::from(w) * u64::from(h) > 16 * 1024 * 1024 {
            return Err("capture exceeds 16 Mi pixels");
        }
        let size = [
            u16::try_from(w).map_err(|_| "invalid width")?,
            u16::try_from(h).map_err(|_| "invalid height")?,
        ];
        let sample = self.sample_size(size)?;
        let tag = decoder
            .orientation()
            .map_err(|_| "invalid JPEG orientation")?
            .to_exif();
        // SZT.A00 switch at 012c ignores reflected EXIF components.
        let degrees = match tag {
            3 | 4 => 180,
            5 | 8 => 270,
            6 | 7 => 90,
            _ => 0,
        };
        let mut pixels = DynamicImage::from_decoder(decoder)
            .map_err(|_| "JPEG decode failed")?
            .into_rgb8();
        if sample > 1 {
            // Local approximation of Android's sampled decoder.
            let divisor = u32::from(sample);
            pixels = imageops::resize(
                &pixels,
                w.div_ceil(divisor),
                h.div_ceil(divisor),
                imageops::FilterType::Triangle,
            );
        }
        let photo = Photo {
            size: [pixels.width() as u16, pixels.height() as u16],
            degrees,
            mode: 0,
            requested: None,
            copy_status: None,
        };
        // TAh swaps 90/270 when mirroring before rotation in S8k. Rotating
        // by the original angle then flipping horizontally is equivalent.
        Photo::encode(photo.transform(pixels, self.target, self.mirror)?)
    }
}

#[cfg(test)]
mod tests {
    use super::Capture;
    #[test]
    fn sample_threshold_and_odd_width() {
        let c = Capture {
            target: Some([3, 4]),
            sample: true,
            mirror: false,
        };
        assert_eq!(c.sample_size([16, 12]), Ok(4));
        assert_eq!(c.sample_size([15, 12]), Ok(2));
        let tiny = Capture {
            target: Some([1, 1]),
            ..c
        };
        assert_eq!(tiny.sample_size([7, 7]), Ok(7));
        assert!(
            Capture {
                target: Some([1, 0]),
                ..c
            }
            .sample_size([4, 3])
            .is_err()
        );
    }
    #[test]
    fn capture_reencodes_sampled_center_crop() {
        let bytes = super::Photo::encode(image::RgbImage::new(32, 24)).unwrap();
        for (sample, side) in [(false, 24), (true, 12)] {
            let c = Capture {
                target: Some([10, 10]),
                sample,
                mirror: true,
            };
            let out = image::load_from_memory(&c.jpeg(&bytes).unwrap()).unwrap();
            assert_eq!((out.width(), out.height()), (side, side));
        }
        assert!(Capture::default().jpeg(b"bad").is_err());
    }
}
