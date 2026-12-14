//! Time-based recording waveform from VoiceVisualizer, Android 2.26.43.72.

use super::{Layout, Segment, Style, content_height, segment};
use std::collections::VecDeque;

/// Recording-only sample queue. Use elapsed milliseconds from one monotonic clock.
/// This model takes amplitude readings from the caller and never opens a microphone.
pub struct Recording {
    samples: VecDeque<f32>,
    last_ms: u64,
    interval_ms: u64,
    active: bool,
}

impl Default for Recording {
    fn default() -> Self {
        // VoiceVisualizer constructor and 8t6.A0x reset A04 to 0xa6 ms.
        Self {
            samples: VecDeque::new(),
            last_ms: 0,
            interval_ms: 166,
            active: false,
        }
    }
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("count", &self.samples.len())
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

impl Recording {
    /// Append a finite level at a nondecreasing time. Returns whether the host
    /// should initiate redraw, or None if the input was rejected.
    pub fn push(&mut self, now_ms: u64, level: f32) -> Option<bool> {
        if !level.is_finite() || now_ms < self.last_ms {
            return None;
        }
        // A04 measures the preceding sample interval, using zero as a sentinel.
        if self.last_ms != 0 {
            self.interval_ms = now_ms - self.last_ms;
        }
        self.last_ms = now_ms;
        self.samples.push_back(level);
        let start = !self.active;
        self.active = true;
        Some(start)
    }

    /// A03 clears the queue and restores initial timing and invalidation state.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Number of readings retained after the most recent draw or append.
    pub fn retained(&self) -> usize {
        self.samples.len()
    }

    /// Replace the caller's drawing buffer with vertical strokes, newest first.
    /// Returns whether onDraw requests another frame. Invalid dimensions or a
    /// time before the last sample return None without changing the buffer.
    pub fn draw(
        &mut self,
        now_ms: u64,
        l: Layout,
        s: Style,
        lines: &mut Vec<Segment>,
    ) -> Option<bool> {
        let h = content_height(l, s)?;
        let elapsed = now_ms.checked_sub(self.last_ms)?;
        lines.clear();
        if self.samples.is_empty() {
            return Some(false);
        }
        let [left, top, right, _] = l.padding;
        // onDraw 0046..006e deliberately allows travel beyond one spacing.
        let phase = if self.last_ms == 0 {
            0.
        } else {
            elapsed as f32 / self.interval_ms as f32
        };
        // A coincident tick produces 0/0. Skip non-finite canvas coordinates
        // while retaining the samples. Positive elapsed / 0 scrolls them out.
        if phase.is_nan() {
            return Some(self.active);
        }
        let shift = phase * s.spacing;
        let end = (l.width - right) as f32 - shift;
        for (i, &sample) in self.samples.iter().rev().enumerate() {
            let offset = i as f32 * s.spacing;
            let x = end - offset;
            if x < left as f32 - s.stroke {
                break;
            }
            // A01 00b2..0148 compares distances before applying the
            // asymmetric A0H (1.8 spacings) and A0G (2 spacings) ramps.
            let distance = offset + shift;
            let remaining = (l.width - left) as f32 - distance;
            let t = if remaining < distance {
                remaining / (1.8 * s.spacing)
            } else {
                distance / (2. * s.spacing)
            };
            lines.push(segment(x, top, h, sample, ease(t.min(1.))));
        }
        // A01 removes the first rejected sample and all older entries.
        self.samples.drain(..self.samples.len() - lines.len());
        Some(self.active)
    }
}

// A01 computes the lower half in float and the upper power in double.
pub(super) fn ease(t: f32) -> f32 {
    if t < 0.5 {
        4. * t * t * t
    } else {
        (1. - f64::from(-2. * t + 2.).powf(3.) / 2.) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: Layout = Layout {
        width: 60,
        height: 104,
        padding: [2, 1, 3, 3],
        thumb_size: 10,
        track_width: 4,
        touch_slop: 4,
        maximum: 100,
        hide_bar: false,
        hide_at_start: false,
    };
    const S: Style = Style {
        spacing: 10.,
        stroke: 2.,
        bubble: 0.,
        outline: 0.,
    };

    #[test]
    fn cadence_and_reset() {
        let mut r = Recording::default();
        let mut lines = Vec::new();
        assert_eq!(r.draw(9, L, S, &mut lines), Some(false));
        assert_eq!(r.push(10, 1.), Some(true));
        r.draw(93, L, S, &mut lines);
        assert_eq!(lines, [[52., 47.875, 54.125]]);
        assert_eq!(r.push(110, 0.5), Some(false));
        r.draw(210, L, S, &mut lines);
        assert_eq!(lines, [[47., 38.5, 63.5], [37., 1., 101.]]);
        r.clear();
        assert_eq!(r.retained(), 0);
        assert_eq!(r.push(300, 1.), Some(true));
        r.draw(466, L, S, &mut lines);
        assert_eq!(lines, [[47., 26., 76.]]);
    }

    #[test]
    fn edge_gain_and_pruning() {
        let mut r = Recording::default();
        for i in 1..=10 {
            r.push(100 * i, 1.);
        }
        let mut lines = Vec::new();
        r.draw(1000, L, S, &mut lines);
        assert_eq!(lines[0], [57., 51., 51.]);
        assert_eq!(lines[2], [37., 1., 101.]);
        assert!(lines[5][2] - lines[5][1] < 40.);
        assert_eq!(r.retained(), 6);
        r.draw(1070, L, S, &mut lines);
        assert_eq!(r.retained(), 6);
        r.draw(1071, L, S, &mut lines);
        assert_eq!(r.retained(), 5);
        assert_eq!(r.draw(1600, L, S, &mut lines), Some(true));
        assert!(lines.is_empty());
        assert_eq!(r.draw(1601, L, S, &mut lines), Some(false));
    }

    #[test]
    fn same_tick_skips_nonfinite_lines() {
        let mut r = Recording::default();
        let mut lines = vec![[1.; 3]];
        r.push(42, 1.);
        r.push(42, 1.);
        r.draw(42, L, S, &mut lines);
        assert!(lines.is_empty());
        assert_eq!(r.retained(), 2);
        r.draw(43, L, S, &mut lines);
        assert_eq!(r.retained(), 0);
    }

    #[test]
    fn rejected_inputs_preserve_history() {
        let mut r = Recording::default();
        let mut lines = vec![[1.; 3]];
        assert_eq!(r.push(7, 0.32), Some(true));
        assert_eq!(r.push(6, 0.9), None);
        assert_eq!(r.push(8, f32::NAN), None);
        assert_eq!(r.draw(6, L, S, &mut lines), None);
        assert_eq!(r.draw(7, L, Style { spacing: 0., ..S }, &mut lines), None);
        assert_eq!(lines, [[1.; 3]]);
        assert_eq!(r.retained(), 1);
        assert!(!format!("{r:?}").contains("0.32"));
    }
}
