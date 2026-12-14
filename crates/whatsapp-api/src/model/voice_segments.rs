//! Stored voice-note segments for Android 2.26.43.72 AudioPlayerView.

pub mod cadence;
pub mod composer;
pub mod controls;
pub mod duration;
pub mod level;
pub mod missing;
pub mod recording;
pub mod status_preview;
pub mod status_seek;

use super::voice_seek::{Drawing, Layout, SeekBar};

/// Parent width policy for a measured visualizer.
#[derive(Debug, Clone, Copy)]
pub enum Width {
    /// Use the parent's size.
    Exact,
    /// Cap desired width at the parent's size.
    AtMost,
    /// Keep desired width.
    Free,
}

/// Resolved VoiceVisualizer paint dimensions in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// Distance between adjacent segment centers.
    pub spacing: f32,
    /// Width of each round-capped stroke.
    pub stroke: f32,
    /// Filled playback bubble radius. Zero disables the bubble.
    pub bubble: f32,
    /// Additional radius of the outline.
    pub outline: f32,
}

/// A round-capped vertical line as [x, top, bottom].
pub type Segment = [f32; 3];

/// Local drawing plan. Draw the lines once, then repaint within the played
/// clip before drawing the optional bubble and the separate seek thumb.
pub struct Frame {
    /// Measured width in pixels.
    pub width: i32,
    /// Segment centers and vertical limits from right to left.
    pub lines: Vec<Segment>,
    /// Played clip in left, top, right, bottom order.
    pub played: Option<[f32; 4]>,
    /// Center x, center y, fill radius and outline radius.
    pub bubble: Option<[f32; 4]>,
    /// Overlay after AudioPlayerView hides the ordinary tracks.
    pub seek: Drawing,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width)
            .field("segments", &self.lines.len())
            .finish_non_exhaustive()
    }
}

/// Source samples, current display list and playback fraction. Retain across
/// measures to preserve the one-spacing tolerance in VoiceVisualizer.onMeasure.
pub struct StoredVoice {
    source: Vec<f32>,
    display: Vec<f32>,
    fraction: f32,
    down: f32,
    dragging: bool,
}

impl std::fmt::Debug for StoredVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredVoice")
            .field("count", &self.source.len())
            .finish_non_exhaustive()
    }
}

impl StoredVoice {
    /// Decode a borrowed field 19 without adding its values to the event journal.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        // Etl.A00 accepts 1..=192. Akq.invoke case 34 reads signed bytes.
        if !(1..=192).contains(&bytes.len()) {
            return None;
        }
        let source: Vec<_> = bytes.iter().map(|&b| f32::from(b as i8) / 100.).collect();
        Some(Self::from_levels(source))
    }

    fn from_levels(source: Vec<f32>) -> Self {
        Self {
            display: source.clone(),
            source,
            fraction: 0.,
            down: 0.,
            dragging: false,
        }
    }

    /// Measure the waveform and overlay using the same outer bounds. Returns
    /// None for invalid dimensions or more than 100,000 requested segments.
    pub fn frame(&mut self, bar: &SeekBar, l: Layout, mode: Width, s: Style) -> Option<Frame> {
        self.render(
            bar,
            l,
            mode,
            s,
            Some(bar.progress as f32 / l.maximum as f32),
        )
    }

    /// Draw the current waveform position after direct touch or accessibility input.
    /// The separate seek overlay retains its own player position.
    pub fn current_frame(
        &mut self,
        bar: &SeekBar,
        l: Layout,
        mode: Width,
        s: Style,
    ) -> Option<Frame> {
        self.render(bar, l, mode, s, None)
    }

    fn render(
        &mut self,
        bar: &SeekBar,
        mut l: Layout,
        mode: Width,
        s: Style,
        position: Option<f32>,
    ) -> Option<Frame> {
        let [left, top, right, _] = l.padding;
        let h = content_height(l, s)?;
        let desired = |n: usize| (n as f32 * s.spacing) as i32;
        // VoiceVisualizer.onMeasure and 3q1.A07 compare integer widths.
        if (1..100_000).contains(&l.width)
            && (desired(self.display.len()) - l.width).abs() as f32 > s.spacing
        {
            let count = (l.width as f32 / s.spacing).floor() as usize;
            if count > 100_000 {
                return None;
            }
            self.display = resample(&self.source, count);
        }
        let want = desired(self.display.len());
        let width = match mode {
            Width::Exact => l.width,
            Width::AtMost => want.min(l.width),
            Width::Free => want,
        };
        let available = width.checked_sub(left)?.checked_sub(right)?;
        if let Some(fraction) = position {
            self.set_playback(fraction);
        }
        let p = self.fraction;
        let mut lines = Vec::new();
        // A01 begins one spacing inside the right edge for stored samples.
        let end = (width - right) as f32 - s.spacing;
        for (i, &sample) in self.display.iter().rev().enumerate() {
            let x = end - s.spacing * i as f32;
            if x < left as f32 - s.stroke {
                break;
            }
            lines.push(segment(x, top, h, sample, 1.));
        }
        let visible = !self.display.is_empty();
        let played = (visible && p > 0.).then_some([
            left as f32 - s.spacing,
            0.,
            available as f32 * p + left as f32,
            l.height as f32,
        ]);
        let half = s.stroke / 2.;
        let bubble = (visible && s.bubble != 0.).then_some([
            (available as f32 - half) * p + (left as f32 - half),
            l.height as f32 / 2.,
            s.bubble,
            s.bubble + s.outline,
        ]);
        // AudioPlayerView.A02 suppresses the tracks but keeps the seek thumb.
        l.width = width;
        l.hide_bar = true;
        Some(Frame {
            width,
            lines,
            played,
            bubble,
            seek: bar.draw(&l),
        })
    }
}
fn content_height(l: Layout, s: Style) -> Option<i32> {
    let [left, top, right, bottom] = l.padding;
    if [l.width, l.height, left, top, right, bottom]
        .iter()
        .any(|&v| v < 0)
        || ![s.spacing, s.stroke, s.bubble, s.outline]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
        || s.spacing == 0.
    {
        return None;
    }
    let h = l.height.checked_sub(top)?.checked_sub(bottom)?;
    if h < 0 {
        return None;
    }
    Some(h)
}

// VoiceVisualizer.A02 floors the sample at 0x3bc49ba6 before applying
// the recording edge fade. Stored segments have full gain.
fn segment(x: f32, top: i32, height: i32, sample: f32, gain: f32) -> Segment {
    let length = sample.max(0.006) * height as f32 * gain;
    let y = (height as f32 - length) / 2. + top as f32;
    [x, y, y + length]
}
// Android 2.26.43.72, LX/9fZ.A00. Keep the order of float operations.
fn resample(source: &[f32], count: usize) -> Vec<f32> {
    let n = source.len();
    if count == n {
        return source.to_vec();
    }
    if count == 0 {
        return Vec::new();
    }
    if n == 0 {
        return vec![0.; count];
    }
    let mut result = Vec::with_capacity(count);
    if count > n {
        let step = if n == 1 {
            0.
        } else {
            1. / (1. + (count - n) as f32 / (n - 1) as f32)
        };
        for i in 0..count - 1 {
            let at = i as f32 * step;
            let lo = at as usize;
            let hi = at.ceil() as usize;
            result.push(source[lo] + (source[hi] - source[lo]) * (at - lo as f32));
        }
        result.push(source[n - 1]);
    } else {
        let ratio = count as f32 / n as f32;
        let (mut total, mut weight, mut used) = (0., 0., 0);
        for &value in source {
            total += value;
            used += 1;
            weight += ratio;
            if weight >= 1. {
                result.push(total / used as f32);
                weight -= 1.;
                total = 0.;
                used = 0;
            }
        }
        if used > 0 {
            result.push(total / used as f32);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    const STYLE: Style = Style {
        spacing: 10.,
        stroke: 2.,
        bubble: 4.,
        outline: 1.,
    };
    const VIEW: Layout = Layout {
        width: 40,
        height: 24,
        padding: [2, 1, 2, 3],
        thumb_size: 10,
        track_width: 4,
        touch_slop: 3,
        maximum: 100,
        hide_bar: false,
        hide_at_start: false,
    };

    #[test]
    fn signed_samples_and_limits() {
        assert!(StoredVoice::new(&[]).is_none());
        assert!(StoredVoice::new(&[1; 193]).is_none());
        assert!(StoredVoice::new(&[1; 192]).is_some());
        let v = StoredVoice::new(&[0, 100, 127, 128, 255]).unwrap();
        assert_eq!(v.source, [0., 1., 1.27, -1.28, -0.01]);
        assert!(!format!("{v:?}").contains("1.27"));
    }

    #[test]
    fn direct_input_survives_redraw_until_player_sync() {
        let mut v = StoredVoice::new(&[1, 2, 3, 4]).unwrap();
        let bar = SeekBar::default();
        v.accessibility(0x1000, Some(1000), |_| {});
        let drawn = v.current_frame(&bar, VIEW, Width::Exact, STYLE).unwrap();
        assert_eq!(drawn.played.unwrap()[2], 36. * 0.05 + 2.);
        assert!(
            v.frame(&bar, VIEW, Width::Exact, STYLE)
                .unwrap()
                .played
                .is_none()
        );
    }

    #[test]
    fn played_clip_and_overlay() {
        let mut v = StoredVoice::new(&[255, 100, 50, 25]).unwrap();
        let mut bar = SeekBar::default();
        bar.progress = 50;
        let f = v.frame(&bar, VIEW, Width::Exact, STYLE).unwrap();
        assert_eq!(f.lines, [[28., 8.5, 13.5], [18., 6., 16.], [8., 1., 21.]]);
        assert_eq!(f.played, Some([-8., 0., 20., 24.]));
        assert_eq!(f.bubble, Some([18.5, 12., 4., 5.]));
        assert_eq!(f.seek.thumb, Some([20, 11, 5]));
        assert!(f.seek.background.is_none() && f.seek.progress.is_none());
        bar.progress = 0;
        let f = v
            .frame(&bar, Layout { maximum: 0, ..VIEW }, Width::Exact, STYLE)
            .unwrap();
        assert_eq!(f.played, Some([-8., 0., 20., 24.]));
    }

    #[test]
    fn minimum_height_and_hidden_bubble() {
        let mut v = StoredVoice::new(&[255; 4]).unwrap();
        let f = v
            .frame(
                &SeekBar::default(),
                VIEW,
                Width::Exact,
                Style {
                    bubble: 0.,
                    ..STYLE
                },
            )
            .unwrap();
        assert_eq!(f.lines[0], [28., 10.94, f32::from_bits(0x4130_f5c2)]);
        assert!(f.bubble.is_none() && f.played.is_none());
    }

    #[test]
    fn resize_uses_original_and_one_spacing_tolerance() {
        let mut v = StoredVoice::new(&[0, 100, 100, 0]).unwrap();
        let bar = SeekBar::default();
        let mut measure = |width, mode| {
            v.frame(&bar, Layout { width, ..VIEW }, mode, STYLE)
                .unwrap()
                .width
        };
        assert_eq!(measure(30, Width::Free), 40);
        assert_eq!(measure(30, Width::AtMost), 30);
        assert_eq!(measure(20, Width::Exact), 20);
        assert_eq!(measure(40, Width::Free), 40);
        assert_eq!(v.display, v.source);
        assert!(
            v.frame(
                &bar,
                VIEW,
                Width::Free,
                Style {
                    spacing: 0.00001,
                    ..STYLE
                }
            )
            .is_none()
        );
    }

    #[test]
    fn segment_interpolation_and_averaging() {
        assert_eq!(resample(&[1.], 4), [1.; 4]);
        assert_eq!(resample(&[0., 1., 0.], 5), [0., 0.5, 1., 0.5, 0.]);
        assert_eq!(resample(&[0., 1., 2., 3., 4.], 2), [1., 3.5]);
        assert_eq!(resample(&[], 2), [0., 0.]);
        assert!(resample(&[1.], 0).is_empty());
    }
}
