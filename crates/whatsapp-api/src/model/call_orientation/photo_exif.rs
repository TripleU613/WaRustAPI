//! Android 2.26.43.72 Sp9.onPictureTaken, Pl6 and Sf4.A01.
use image::{ImageDecoder, codecs::jpeg::JpegDecoder};
use serde::Serialize;
use std::io::Cursor;

/// Optional Camera1 values written to Sp9.A06 after scheduling the first callback.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Camera1 {
    /// Sf5.A0a, exposure seconds multiplied by 10^9 and truncated.
    pub exposure_ns: Option<i64>,
    /// Sf5.A0i, PhotographicSensitivity.
    pub sensitivity: Option<u16>,
    /// Sf5.A0V, ApertureValue.
    pub aperture: Option<f32>,
    /// Sf5.A0c, FocalLength.
    pub focal_length: Option<f32>,
    /// Sf5.A0W, WhiteBalance.
    pub white_balance: Option<u16>,
}

struct Tiff<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl Tiff<'_> {
    fn short(&self, p: usize) -> Option<u16> {
        let b = self.bytes.get(p..)?.get(..2)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }
    fn long(&self, p: usize) -> Option<u32> {
        let b = self.bytes.get(p..)?.get(..4)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }
    fn offset(&self, p: usize) -> Option<usize> {
        let pos = self.long(p)? as usize;
        (pos >= 8 && pos < self.bytes.len()).then_some(pos)
    }
    fn rational(&self, p: usize) -> Option<f64> {
        let start = self.offset(p)?;
        let numerator = self.long(start)?;
        let denominator = self.long(start.checked_add(4)?)?;
        (denominator != 0).then(|| f64::from(numerator) / f64::from(denominator))
    }
    fn read(&self) -> Option<Camera1> {
        if self.short(2)? != 42 {
            return None;
        }
        let root = self.offset(4)?;
        let mut out = Camera1::default();
        let mut exif = None;
        // Pl6.<clinit> lists the Exif IFD pointer and the five capture tags.
        // Visit only the root and one Exif subdirectory, never follow cycles.
        for depth in 0..2 {
            let start = if depth == 0 {
                root
            } else if let Some(sub) = exif {
                sub
            } else {
                break;
            };
            let count = usize::from(self.short(start)?);
            let entries = start.checked_add(2)?;
            self.bytes.get(entries..)?.get(..count * 12)?;
            for index in 0..count {
                let p = entries + 12 * index;
                if self.long(p + 4)? != 1 {
                    continue;
                }
                let value = p + 8;
                match (self.short(p)?, self.short(p + 2)?) {
                    (0x8769, 4) if depth == 0 => exif = self.offset(value),
                    (0x829a, 5) => {
                        out.exposure_ns = self.rational(value).map(|v| (v * 1_000_000_000.0) as i64)
                    }
                    (0x8827, 3) => out.sensitivity = self.short(value),
                    (0x9202, 5) => out.aperture = self.rational(value).map(|v| v as f32),
                    (0x920a, 5) => out.focal_length = self.rational(value).map(|v| v as f32),
                    (0xa403, 3) => out.white_balance = self.short(value),
                    _ => {}
                }
            }
        }
        Some(out)
    }
}

impl Camera1 {
    /// Read scalar SHORT and unsigned RATIONAL tags without decoding pixels.
    pub fn from_jpeg(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > 32 * 1024 * 1024 {
            return Err("capture exceeds 32 MiB");
        }
        let mut decoder = JpegDecoder::new(Cursor::new(bytes)).map_err(|_| "invalid JPEG")?;
        let Some(data) = decoder.exif_metadata().map_err(|_| "invalid EXIF")? else {
            return Ok(Self::default());
        };
        Self::from_tiff(&data).ok_or("invalid TIFF directory")
    }

    fn from_tiff(bytes: &[u8]) -> Option<Self> {
        let little = match bytes.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        Tiff { bytes, little }.read()
    }
}

#[cfg(test)]
mod tests {
    use super::Camera1;
    #[test]
    fn exposure_truncates_and_zero_denominator_is_absent() {
        let mut data =
            *b"II*\0\x08\0\0\0\x01\0\x9a\x82\x05\0\x01\0\0\0\x1a\0\0\0\0\0\0\0\x01\0\0\0\x03\0\0\0";
        assert_eq!(
            Camera1::from_tiff(&data).unwrap().exposure_ns,
            Some(333_333_333)
        );
        data[30] = 0;
        assert_eq!(Camera1::from_tiff(&data), Some(Camera1::default()));
        for end in 0..22 {
            assert!(Camera1::from_tiff(&data[..end]).is_none());
        }
    }

    #[test]
    fn big_endian_subdirectory_reads_inline_short() {
        let data=b"MM\0*\0\0\0\x08\0\x01\x87\x69\0\x04\0\0\0\x01\0\0\0\x1a\0\0\0\0\0\x01\x88\x27\0\x03\0\0\0\x01\x01\x90\0\0";
        assert_eq!(Camera1::from_tiff(data).unwrap().sensitivity, Some(400));
    }
}
