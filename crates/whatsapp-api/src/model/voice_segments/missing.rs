//! Android 2.26.43.72 recorder input changes and voice status visualization.

use super::{Layout, Segment, Style, content_height, level::Poll, recording::ease, segment};

/// Android view visibility operations. Unchanged leaves existing layout alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Show the view.
    Visible,
    /// Hide it and preserve space.
    Invisible,
    /// Remove its layout space.
    Gone,
    /// This callback does not touch the view.
    Unchanged,
}

/// Host animation instructions for the input indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pulse {
    /// Animate opacity from zero to one, repeating in reverse indefinitely.
    Start {
        /// Duration of each direction, in milliseconds.
        duration_ms: u64,
    },
    /// Cancel and discard the animation.
    Cancel,
}

/// Changes to the recorder's views. Preview and recording visibility are
/// independent in voice status. Both refer to waveform views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    /// Missing-input indicator.
    pub indicator: Visibility,
    /// Indicator animation.
    pub pulse: Pulse,
    /// Current recording waveform.
    pub recording: Visibility,
    /// Playback waveform.
    pub preview: Visibility,
    /// Voice status text view.
    pub text: Visibility,
    /// Playback button and its associated view.
    pub playback: Visibility,
    /// Voice status seek bar.
    pub seek: Visibility,
    /// Start the decelerating preview transition and reset the seek
    /// description to zero when this duration is present.
    pub preview_transition_ms: Option<u64>,
}

impl Update {
    fn change(missing: bool) -> Self {
        use Visibility::*;
        // Ahi.Co1 and 8xT.<init>: 0x3e8 ms, repeat mode 2, count -1.
        Self {
            indicator: if missing { Visible } else { Gone },
            pulse: if missing {
                Pulse::Start { duration_ms: 1000 }
            } else {
                Pulse::Cancel
            },
            recording: Unchanged,
            preview: Unchanged,
            text: Unchanged,
            playback: Unchanged,
            seek: Unchanged,
            preview_transition_ms: None,
        }
    }

    /// Ahi.Co1/ANg chat branch. Ordinary polls leave the layout intact.
    pub fn chat(poll: Poll) -> Option<Self> {
        let missing = poll.missing?;
        let visibility = if missing {
            Visibility::Gone
        } else {
            Visibility::Visible
        };
        Some(Self {
            recording: visibility,
            preview: visibility,
            ..Self::change(missing)
        })
    }
}

/// Recording panel state. Its fixed slots fill left to right, independently
/// of the scrolling direct-message waveform.
pub struct Status {
    levels: Vec<f32>,
    last: u64,
    interval: u64,
    animating: bool,
}

impl Default for Status {
    fn default() -> Self {
        // VoiceStatusComposerFragment.CP7 restores the 0x2ee ms interval.
        Self {
            levels: Vec::new(),
            last: 0,
            interval: 750,
            animating: false,
        }
    }
}

impl std::fmt::Debug for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Status")
            .field("recorded", &self.levels.len())
            .finish_non_exhaustive()
    }
}

/// Paint the leading active lines with A07 and remaining slots with A08.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paint {
    /// Active strokes, including the first unfilled slot.
    pub active: usize,
    /// Schedule another frame.
    pub redraw: bool,
}

impl Status {
    /// Apply the callback using the recording flag at dispatch time.
    /// Drop the callback if its owning status composer has gone away.
    pub fn update(&mut self, poll: Poll, recording: bool) -> Option<Update> {
        use Visibility::*;
        let missing = poll.missing?;
        let mut out = Update::change(missing);
        out.text = Visible;
        out.recording = Invisible;
        out.preview = Invisible;
        out.playback = Invisible;
        if !missing {
            if recording {
                // BKd resets the list without restarting the timing clock.
                self.levels.clear();
                out.recording = Visible;
            } else {
                // BKc uses a 0xc8 ms decelerating transition.
                out.text = Invisible;
                out.preview = Visible;
                out.playback = Visible;
                out.seek = Visible;
                out.preview_transition_ms = Some(200);
            }
        }
        Some(out)
    }

    /// Ai7.run appends the next amplitude. Returns whether to start redraw.
    pub fn push(&mut self, now_ms: u64, level: f32) -> Option<bool> {
        if now_ms < self.last || !level.is_finite() {
            return None;
        }
        if self.last != 0 {
            self.interval = now_ms - self.last;
        }
        self.last = now_ms;
        self.levels.push(level);
        let start = !self.animating;
        self.animating = true;
        Some(start)
    }

    /// getTotalSegmentsCount uses right padding only. Reject allocations
    /// above 100000 slots locally.
    pub fn slots(l: Layout, s: Style) -> Option<usize> {
        content_height(l, s)?;
        let width = (l.width - l.padding[2]) as f32;
        let count = ((width - s.stroke) / s.spacing).floor() as i32;
        (count < 100_000).then(|| count.saturating_add(1).max(0) as usize)
    }

    /// Replace lines using elapsed milliseconds. Only the last stored
    /// amplitude grows. Empty slots display the minimum stroke.
    pub fn draw(
        &mut self,
        now_ms: u64,
        l: Layout,
        s: Style,
        lines: &mut Vec<Segment>,
    ) -> Option<Paint> {
        let elapsed = now_ms.checked_sub(self.last)?;
        let h = content_height(l, s)?;
        let count = Self::slots(l, s)?;
        // VoiceStatusRecordingVisualizer.onDraw stops strictly past 1.0.
        let mut phase = if self.last == 0 || (elapsed == 0 && self.interval == 0) {
            0.
        } else {
            elapsed as f32 / self.interval as f32
        };
        if phase > 1. {
            phase = 1.;
            self.animating = false;
        }
        lines.clear();
        for i in 0..count {
            let x = s.stroke / 2. + s.spacing * i as f32;
            let level = self.levels.get(i).copied().unwrap_or(0.);
            let gain = if i + 1 == self.levels.len() {
                ease(phase)
            } else {
                1.
            };
            lines.push(segment(x, l.padding[1], h, level, gain));
        }
        Some(Paint {
            active: count.min(self.levels.len() + 1),
            redraw: self.animating,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::level::{Latest, Meter};
    use super::{Visibility::*, *};

    const VIEW: Layout = Layout {
        width: 49,
        height: 104,
        padding: [20, 1, 5, 3],
        thumb_size: 8,
        track_width: 2,
        touch_slop: 2,
        maximum: 100,
        hide_bar: false,
        hide_at_start: false,
    };
    const STYLE: Style = Style {
        stroke: 4.,
        spacing: 10.,
        bubble: 0.,
        outline: 0.,
    };

    #[test]
    fn meter_drives_chat_and_status() {
        let mut meter = Meter::default();
        let slot = Latest::default();
        let mut status = Status::default();
        for time in [100, 1100] {
            let poll = meter.poll(time, Some(-1), &slot);
            assert!(Update::chat(poll).is_none());
            assert!(status.update(poll, true).is_none());
        }
        let loss = meter.poll(1150, Some(-1), &slot);
        let chat = Update::chat(loss).unwrap();
        assert_eq!(
            (chat.recording, chat.preview, chat.indicator),
            (Gone, Gone, Visible)
        );
        assert_eq!(chat.pulse, Pulse::Start { duration_ms: 1000 });
        let state = status.update(loss, true).unwrap();
        assert_eq!(
            (state.recording, state.preview, state.playback, state.seek),
            (Invisible, Invisible, Invisible, Unchanged)
        );
        let recovery = meter.poll(1200, Some(0), &slot);
        let chat = Update::chat(recovery).unwrap();
        assert_eq!(
            (chat.recording, chat.preview, chat.indicator),
            (Visible, Visible, Gone)
        );
        assert_eq!(chat.pulse, Pulse::Cancel);
        let state = status.update(recovery, false).unwrap();
        assert_eq!(
            (
                state.recording,
                state.preview,
                state.text,
                state.playback,
                state.seek
            ),
            (Invisible, Visible, Invisible, Visible, Visible)
        );
        assert_eq!(state.preview_transition_ms, Some(200));
    }

    #[test]
    fn active_recovery_clears_only_levels() {
        let mut status = Status::default();
        status.push(100, 0.8);
        let update = status
            .update(
                Poll {
                    missing: Some(false),
                    byte: None,
                },
                true,
            )
            .unwrap();
        assert_eq!(
            (update.recording, update.preview, update.text),
            (Visible, Invisible, Visible)
        );
        assert!(status.levels.is_empty());
        assert_eq!(status.push(300, 1.), Some(false));
        assert_eq!(status.interval, 200);
    }

    #[test]
    fn fixed_slots_and_strict_end_time() {
        let mut status = Status::default();
        let mut lines = vec![];
        let p = status.draw(1, VIEW, STYLE, &mut lines).unwrap();
        assert_eq!(
            p,
            Paint {
                active: 1,
                redraw: false
            }
        );
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0][0], 2.);
        assert_eq!(lines[4][0], 42.);
        assert_eq!(status.push(10, 1.), Some(true));
        let p = status.draw(385, VIEW, STYLE, &mut lines).unwrap();
        assert_eq!(
            p,
            Paint {
                active: 2,
                redraw: true
            }
        );
        assert_eq!(lines[0], [2., 26., 76.]);
        assert!(status.draw(760, VIEW, STYLE, &mut lines).unwrap().redraw);
        assert!(!status.draw(761, VIEW, STYLE, &mut lines).unwrap().redraw);
        assert_eq!(status.push(810, 0.5), Some(true));
        status.draw(1010, VIEW, STYLE, &mut lines);
        assert_eq!(lines[0], [2., 1., 101.]);
        assert_eq!(lines[1], [12., 49.4375, 52.5625]);
    }

    #[test]
    fn same_clock_and_narrow_views() {
        let mut status = Status::default();
        let mut lines = vec![];
        status.push(123, 0.5);
        status.push(123, 0.25);
        assert!(status.draw(123, VIEW, STYLE, &mut lines).unwrap().redraw);
        assert_eq!(lines[1], [12., 51., 51.]);
        assert!(!status.draw(124, VIEW, STYLE, &mut lines).unwrap().redraw);
        assert_eq!(Status::slots(Layout { width: 7, ..VIEW }, STYLE), Some(0));
        assert_eq!(
            Status::slots(
                VIEW,
                Style {
                    spacing: 0.0001,
                    ..STYLE
                }
            ),
            None
        );
    }
}
