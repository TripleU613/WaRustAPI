//! Recorder level sampling and visualization files, Android 2.26.43.72.

use super::{StoredVoice, recording::Recording};
use std::sync::atomic::{AtomicU32, Ordering};

/// RQS.handleMessage and RQR.handleMessage schedule separate 50 ms ticks.
pub const POLL_MS: u64 = 50;
/// 9In.A0i accepts exactly 0x40 points for AQa.
pub const MESSAGE_POINTS: usize = 64;

/// T8c.AWR converts a nonnegative short to a normalized level and a
/// visualization byte. Negative readings mean no usable amplitude.
pub fn convert(raw: i16) -> Option<(f32, u8)> {
    if raw < 0 {
        return None;
    }
    // 0098..00c2: log in double, then narrow before clamping. Zero maps
    // through negative infinity to silence. 018e..019c truncates the byte.
    let value =
        ((f64::from(raw).ln() * 0.25 - f64::from_bits(0x3ff9_4a8c_2000_0000)) as f32).clamp(0., 1.);
    Some((value, (100. * value) as u8))
}

/// Side effects of a recorder poll. Storage is supplied by the caller.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Poll {
    /// Byte to append to the visualization file, when writable.
    pub byte: Option<u8>,
    /// Change in sustained missing-input status.
    pub missing: Option<bool>,
}

impl std::fmt::Debug for Poll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Poll")
            .field("has_byte", &self.byte.is_some())
            .field("missing", &self.missing)
            .finish()
    }
}

/// Captured counters from SPG. Inspect only within the caller's local session.
#[derive(Default, Debug)]
pub struct Meter {
    /// Number of nonnegative samples.
    pub readings: u64,
    /// Samples below 1000 in raw units.
    pub quiet: u64,
    /// Sum of the original readings.
    pub sum: u64,
    nonzero: bool,
    below_max: bool,
    missing_since: u64,
    warned: bool,
}

impl Meter {
    /// Whether every normalized reading is zero, or None before the first.
    pub fn silent(&self) -> Option<bool> {
        (self.readings != 0).then_some(!self.nonzero)
    }
    /// Whether every normalized reading is one, or None before the first.
    pub fn saturated(&self) -> Option<bool> {
        (self.readings != 0).then_some(!self.below_max)
    }

    /// Poll an active recorder. Pass None when stopped or released. Publish
    /// before returning the byte so failed storage cannot suppress display.
    pub fn poll(&mut self, now_ms: u64, raw: Option<i16>, slot: &Latest) -> Poll {
        let (result, level) = self.read(now_ms, raw);
        slot.publish(level);
        result
    }

    pub(super) fn read(&mut self, now_ms: u64, raw: Option<i16>) -> (Poll, Option<f32>) {
        let mut result = Poll {
            byte: None,
            missing: None,
        };
        let Some(raw) = raw else {
            return (result, None);
        };
        let value = convert(raw);
        if let Some((level, byte)) = value {
            self.missing_since = 0;
            if self.warned {
                self.warned = false;
                result.missing = Some(false);
            }
            self.readings += 1;
            self.sum += raw as u64;
            self.quiet += u64::from(raw < 1000);
            self.nonzero |= level != 0.;
            self.below_max |= level != 1.;
            result.byte = Some(byte);
        } else {
            // AWR 011a..0168 posts once strictly after 1000 ms.
            if self.missing_since == 0 {
                self.missing_since = now_ms;
            }
            if !self.warned && now_ms.saturating_sub(self.missing_since) > 1000 {
                self.warned = true;
                result.missing = Some(true);
            }
        }
        (result, value.map(|v| v.0))
    }
}

/// One pending UI reading. TCq.invoke case 10 consumes it with getAndSet.
/// Values are originally floats, so one spare NaN represents the native
/// double sentinel (raw bits 1) without losing any valid float levels.
pub struct Latest(AtomicU32);
impl Default for Latest {
    fn default() -> Self {
        Self(AtomicU32::new(Self::EMPTY))
    }
}
impl std::fmt::Debug for Latest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Latest").finish_non_exhaustive()
    }
}

/// RQR.handleMessage distinguishes an empty slot from unavailable input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// A previous tick consumed the slot.
    Empty,
    /// The recorder returned -1.
    Unavailable,
    /// A level was appended. The flag requests the initial redraw.
    Appended(bool),
    /// The host supplied a timestamp earlier than the last drawn sample.
    InvalidTime,
}

impl Latest {
    const EMPTY: u32 = f32::NAN.to_bits();
    fn publish(&self, value: Option<f32>) {
        self.0
            .store(value.unwrap_or(-1.).to_bits(), Ordering::SeqCst);
    }
    /// Consume the latest published level once and update the recording view.
    pub fn display(&self, now_ms: u64, view: &mut Recording) -> Display {
        let bits = self.0.swap(Self::EMPTY, Ordering::SeqCst);
        if bits == Self::EMPTY {
            return Display::Empty;
        }
        let level = f32::from_bits(bits);
        if level < 0. {
            return Display::Unavailable;
        }
        view.push(now_ms, level)
            .map_or(Display::InvalidTime, Display::Appended)
    }
}

/// A9K.A01 reads signed bytes until -1 and caps positive levels at 0.99.
pub fn file_levels(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes
        .iter()
        .take_while(|&&v| v != 255)
        .map(|&v| f32::from((v as i8).min(99)) / 100.)
}

// A9K.A00 skips relative to the expected cursor. Reading EOF yields zero
// without advancing the real file position. Keep both positions for short files.
fn points(bytes: &[u8], count: usize) -> Vec<u8> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut cursor = 0i64;
    let mut expected = 0i64;
    let mut read = |index: i64| -> Option<u8> {
        cursor = cursor.checked_add(index - expected)?;
        let offset = usize::try_from(cursor).ok()?;
        expected = index + 1;
        if let Some(&byte) = bytes.get(offset) {
            cursor += 1;
            Some(byte.min(99))
        } else {
            Some(0)
        }
    };
    // A9K.A02 always adds both endpoints. Interior positions use length/count.
    let mut result = Vec::with_capacity(count);
    let step = bytes.len() as f32 / count as f32;
    result.push(read(0).unwrap_or(0));
    for i in 1..count.saturating_sub(1) {
        let x = i as f32 * step;
        let lo = x.floor() as i64;
        let hi = x.ceil() as i64;
        let Some(a) = read(lo) else {
            return result;
        };
        let b = if lo == hi {
            a
        } else if let Some(b) = read(hi) {
            b
        } else {
            return result;
        };
        let a = f32::from(a);
        result.push((a + (f32::from(b) - a) * (x - lo as f32)) as u8);
    }
    if let Some(last) = read(bytes.len() as i64 - 1) {
        result.push(last);
    }
    result
}

/// TA9.run substitutes 43 points for zero and divides each byte by 100.
pub fn preview(bytes: &[u8], requested: u16) -> Vec<f32> {
    points(
        bytes,
        if requested == 0 {
            43
        } else {
            usize::from(requested)
        },
    )
    .into_iter()
    .map(|v| f32::from(v) / 100.)
    .collect()
}

/// Generate the 64 stored bytes only when 9In.A0i would accept the result.
pub fn message_waveform(bytes: &[u8]) -> Option<[u8; MESSAGE_POINTS]> {
    points(bytes, MESSAGE_POINTS).try_into().ok()
}

impl StoredVoice {
    /// Build a local display from a recorder visualization file.
    pub fn from_recording(bytes: &[u8]) -> Option<Self> {
        Self::new(&message_waveform(bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logarithmic_levels_and_stats() {
        assert_eq!(convert(-1), None);
        assert_eq!(convert(0), Some((0., 0)));
        assert_eq!(convert(1000), Some((0.146_238_77, 14)));
        assert_eq!(convert(i16::MAX), Some((1., 100)));
        let mut m = Meter::default();
        let slot = Latest::default();
        assert_eq!(m.silent(), None);
        m.poll(1, Some(0), &slot);
        assert_eq!(m.silent(), Some(true));
        for raw in [999, 1000, 10000] {
            m.poll(50, Some(raw), &slot);
        }
        assert_eq!((m.readings, m.quiet, m.sum), (4, 2, 11999));
        assert_eq!((m.silent(), m.saturated()), (Some(false), Some(false)));
    }
    #[test]
    fn absent_input_edges() {
        let mut m = Meter::default();
        let slot = Latest::default();
        for t in [0, 50, 1050] {
            assert_eq!(m.poll(t, Some(-1), &slot).missing, None);
        }
        assert_eq!(m.poll(1051, Some(-1), &slot).missing, Some(true));
        assert_eq!(m.poll(1100, Some(-1), &slot).missing, None);
        assert_eq!(m.poll(1150, None, &slot).missing, None);
        assert_eq!(m.poll(1200, Some(0), &slot).missing, Some(false));
        assert_eq!(m.readings, 1);
    }
    #[test]
    fn one_slot_consumes_latest_only() {
        let mut m = Meter::default();
        let mut view = Recording::default();
        let slot = Latest::default();
        assert_eq!(slot.display(0, &mut view), Display::Empty);
        m.poll(1, Some(500), &slot);
        m.poll(2, None, &slot);
        assert_eq!(slot.display(3, &mut view), Display::Unavailable);
        m.poll(4, Some(1000), &slot);
        m.poll(5, Some(10000), &slot);
        assert_eq!(slot.display(6, &mut view), Display::Appended(true));
        assert_eq!(slot.display(7, &mut view), Display::Empty);
        assert_eq!(view.retained(), 1);
        assert_eq!(m.readings, 3);
    }
    #[test]
    fn endpoints_short_reads_and_fractional_positions() {
        assert!(message_waveform(&[]).is_none());
        assert!(message_waveform(&[50]).is_none());
        assert_eq!(points(&[0, 40, 80, 100, 20], 4), [0, 50, 89, 20]);
        assert_eq!(points(&[0, 100, 63], 3), [0, 99, 63]);
        assert_eq!(preview(&[100; 100], 0), [0.99; 43]);
        assert_eq!(
            file_levels(&[100, 128, 255, 1]).collect::<Vec<_>>(),
            [0.99, -1.28]
        );
    }
    #[test]
    fn recorder_to_stored_voice() {
        let mut m = Meter::default();
        let slot = Latest::default();
        let bytes: Vec<_> = (1..=128)
            .filter_map(|i| m.poll(i * POLL_MS, Some(i16::MAX), &slot).byte)
            .collect();
        assert_eq!(m.saturated(), Some(true));
        assert_eq!(bytes, [100; 128]);
        assert_eq!(message_waveform(&bytes), Some([99; 64]));
        assert_eq!(
            StoredVoice::from_recording(&bytes).unwrap().source,
            [0.99; 64]
        );
    }
}
