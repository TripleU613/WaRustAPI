//! Conversation audio preview geometry from Android 2.26.43.72.

/// Path commands in view pixels, including the initial zero-length segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Start a new path.
    MoveTo(f32, f32),
    /// Extend the path with a straight segment.
    LineTo(f32, f32),
}

/// Project a caller-owned visualizer buffer inside an already padded rectangle
/// [left, top, right, bottom]. Empty buffers yield no commands. No allocation,
/// audio capture or message-field interpretation is performed here.
pub fn preview_path(samples: &[u8], bounds: [i32; 4]) -> impl Iterator<Item = Command> + '_ {
    let [left, top, right, bottom] = bounds;
    let width = right.wrapping_sub(left);
    // WaveformVisualizerView.onDraw and 3q0.A01 use float division even for odd heights.
    let half = bottom.wrapping_sub(top) as f32 / 2.0;
    let center = top as f32 + half;
    // onDraw 009e..0122: add 128 then narrow to a signed byte.
    let y = move |sample: u8| (f32::from(sample) - 128.0) * half * 0.55 / 128.0 + center;
    let start = samples.first().map(|&b| Command::MoveTo(left as f32, y(b)));
    // The Android loop begins at zero and stops before length - 1.
    let span = samples.len().saturating_sub(1);
    start
        .into_iter()
        .chain(samples[..span].iter().enumerate().map(move |(i, &b)| {
            let x = left as f32 + width.wrapping_mul(i as i32) as f32 / span as f32;
            Command::LineTo(x, y(b))
        }))
}

/// The fallback array is shared across players in IX7.A1N. Keep one instance
/// per preview environment and an independent tick counter per player.
pub struct FallbackWaveform([u8; 128]);
impl std::fmt::Debug for FallbackWaveform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FallbackWaveform").finish_non_exhaustive()
    }
}

impl Default for FallbackWaveform {
    fn default() -> Self {
        // IeF.handleMessage 0162..01e8, Android 2.26.43.72. Preserve double
        // operation order before truncating the translated sample to a byte.
        Self(std::array::from_fn(|i| {
            let angle = i as f64 * std::f64::consts::PI;
            let carrier = (32.0 * angle / 128.0).sin();
            let envelope = (4.0 * angle / 128.0).sin().abs();
            (carrier * envelope * (angle / 128.0).sin().abs() * 64.0 + 128.0) as u8
        }))
    }
}

impl FallbackWaveform {
    /// Forward a Visualizer callback unchanged or advance the synthetic preview
    /// on a fallback tick. Use zero as the initial player tick count.
    pub fn frame<'a>(&'a mut self, ticks: &mut i32, captured: Option<&'a [u8]>) -> &'a [u8] {
        if let Some(samples) = captured {
            return samples;
        }
        // IeF.handleMessage 014c..0158 and 01e8..020a. Flip the existing
        // buffer in place on every fourth fallback tick, including overflow.
        *ticks = ticks.wrapping_add(1);
        if *ticks % 4 == 0 {
            for sample in &mut self.0 {
                *sample = sample.wrapping_neg();
            }
        }
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Command::*, preview_path};

    #[test]
    fn padded_path_repeats_first_and_omits_last() {
        assert_eq!(
            preview_path(&[0, 128, 255, 1], [7, 3, 67, 43]).collect::<Vec<_>>(),
            [
                MoveTo(7., 12.),
                LineTo(7., 12.),
                LineTo(27., 23.),
                LineTo(47., 33.914_063)
            ]
        );
    }

    #[test]
    fn short_buffers_and_odd_height() {
        assert_eq!(preview_path(&[], [0; 4]).next(), None);
        assert_eq!(
            preview_path(&[128], [2, 1, 3, 6]).collect::<Vec<_>>(),
            [MoveTo(2., 3.5)]
        );
        assert_eq!(preview_path(&[128, 0], [0; 4]).count(), 2);
    }

    #[test]
    fn every_byte_matches_signed_android_conversion() {
        for b in 0..=u8::MAX {
            let signed = (b as i8).wrapping_add(i8::MIN);
            let expected = f32::from(signed) * 0.55 + 128.0;
            assert_eq!(
                preview_path(&[b], [0, 0, 100, 256]).next(),
                Some(MoveTo(0., expected))
            );
        }
    }
    #[test]
    fn captured_audio_passes_through_without_advancing_fallback() {
        let mut source = super::FallbackWaveform::default();
        let mut ticks = 3;
        let capture = [0, 128, 255];
        assert!(std::ptr::eq(
            source.frame(&mut ticks, Some(&capture)),
            capture.as_slice()
        ));
        assert_eq!(ticks, 3);
        let frame = source.frame(&mut ticks, None);
        assert_eq!(frame[6], 134);
        assert_eq!(preview_path(frame, [0, 0, 127, 10]).count(), 128);
    }

    #[test]
    fn shared_buffer_inverts_on_each_players_fourth_tick() {
        let mut source = super::FallbackWaveform::default();
        let mut first = 0;
        let mut second = 0;
        let original = source.frame(&mut first, None).to_vec();
        assert_eq!(
            &original[..16],
            &[
                128, 128, 128, 128, 128, 125, 122, 123, 128, 135, 140, 138, 128, 114, 106, 111
            ]
        );
        for _ in 2..=3 {
            assert_eq!(source.frame(&mut first, None), original);
        }
        let flipped: Vec<_> = original.iter().map(|b| b.wrapping_neg()).collect();
        assert_eq!(source.frame(&mut first, None), flipped);
        for _ in 1..=3 {
            assert_eq!(source.frame(&mut second, None), flipped);
        }
        assert_eq!(source.frame(&mut second, None), original);
        first = i32::MAX;
        assert_eq!(source.frame(&mut first, None), flipped);
        assert_eq!(first, i32::MIN);
    }
}
