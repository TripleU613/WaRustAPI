//! Android 2.26.43.72 camera preview pixels. See call-log.md.

// Sqv.onPixelCopyFinished overwrites a failed copy with opaque dark gray.
pub(super) const FALLBACK: u32 = 0xff44_4444;
// LiteCameraView.A04 passes 0x64 to Bitmap.compress.
pub(super) const QUALITY: u8 = 100;

pub(super) fn mirror(mode: i32, requested: Option<bool>) -> bool {
    // TAV.run case 1 compares SPI.A03 with Boolean.TRUE only in RXI mode 1.
    mode == 1 && requested == Some(true)
}

#[cfg(feature = "photo-render")]
pub use render::Photo;

#[cfg(feature = "photo-render")]
mod render {
    use super::{FALLBACK, QUALITY, mirror};
    use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};

    /// Offline opaque RGB24 preview. Positive rotation is clockwise.
    #[derive(Clone, Copy, Debug)]
    pub struct Photo {
        /// Input dimensions before the controller runs.
        pub size: [u16; 2],
        /// RXK.A00 in degrees, restricted to quarter turns.
        pub degrees: i32,
        /// RXI.A00 camera mode.
        pub mode: i32,
        /// SPI.A03 mirror preference.
        pub requested: Option<bool>,
        /// Sqv callback status, absent for a direct bitmap.
        pub copy_status: Option<i32>,
    }

    impl Photo {
        /// Required packed RGB byte count. Rejects empty frames and frames over 16 Mi pixels.
        pub fn input_len(self) -> Result<usize, &'static str> {
            let [w, h] = self.size.map(usize::from);
            if self.degrees % 90 != 0 {
                return Err("rotation must be a multiple of 90 degrees");
            }
            if !(1..=16 * 1024 * 1024).contains(&(w * h)) {
                return Err("invalid preview dimensions");
            }
            Ok(w * h * 3)
        }

        fn pixels(self, mut rgb: Vec<u8>) -> Result<RgbImage, &'static str> {
            if rgb.len() != self.input_len()? {
                return Err("expected exactly width * height * 3 RGB bytes");
            }
            if self.copy_status.is_some_and(|s| s != 0) {
                let color = FALLBACK.to_be_bytes();
                for pixel in rgb.as_chunks_mut::<3>().0 {
                    pixel.copy_from_slice(&color[1..]);
                }
            }
            let [w, h] = self.size.map(u32::from);
            let input = RgbImage::from_raw(w, h, rgb).ok_or("invalid preview buffer")?;
            // TAV.run 0ede and 0eee use separate S8k.A00 calls, rotation first.
            let mut output = match self.degrees.rem_euclid(360) {
                90 => imageops::rotate90(&input),
                180 => imageops::rotate180(&input),
                270 => imageops::rotate270(&input),
                _ => input,
            };
            if mirror(self.mode, self.requested) {
                imageops::flip_horizontal_in_place(&mut output);
            }
            Ok(output)
        }

        /// Apply preview processing and encode a JPEG. Android codec bytes may differ.
        pub fn jpeg(self, rgb: Vec<u8>) -> Result<Vec<u8>, &'static str> {
            let image = self.pixels(rgb)?;
            let mut bytes = Vec::new();
            JpegEncoder::new_with_quality(&mut bytes, QUALITY)
                .encode_image(&image)
                .map_err(|_| "could not encode preview JPEG")?;
            Ok(bytes)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::Photo;
        const FRAME: Photo = Photo {
            size: [3, 2],
            degrees: 90,
            mode: 1,
            requested: Some(true),
            copy_status: None,
        };
        #[test]
        fn rotate_before_horizontal_mirror() {
            let rgb = (1..=6).flat_map(|v| [v; 3]).collect();
            let out = FRAME.pixels(rgb).unwrap();
            assert_eq!(out.dimensions(), (2, 3));
            assert_eq!(
                out.pixels().map(|p| p[0]).collect::<Vec<_>>(),
                [1, 4, 2, 5, 3, 6]
            );
        }
        #[test]
        fn failed_copy_overwrites_pixels_before_encoding() {
            let bytes = Photo {
                copy_status: Some(-1),
                ..FRAME
            }
            .jpeg(vec![255; 18])
            .unwrap();
            let out = image::load_from_memory(&bytes).unwrap().to_rgb8();
            assert_eq!(out.dimensions(), (2, 3));
            assert!(out.as_raw().iter().all(|v| v.abs_diff(68) <= 1));
        }
        #[test]
        fn invalid_input_fails_before_encoding() {
            assert!(FRAME.jpeg(vec![0; 19]).is_err());
            assert!(
                Photo {
                    degrees: 45,
                    ..FRAME
                }
                .input_len()
                .is_err()
            );
            assert!(
                Photo {
                    size: [65535; 2],
                    ..FRAME
                }
                .input_len()
                .is_err()
            );
        }
    }
}
