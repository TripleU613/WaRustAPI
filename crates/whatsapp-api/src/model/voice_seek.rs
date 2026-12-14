//! VoiceNoteSeekBar geometry and pointer handling from Android 2.26.43.72.

/// Resolved view properties in pixels. Padding order is left, top, right, bottom.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// Full width.
    pub width: i32,
    /// Full height.
    pub height: i32,
    /// Insets in pixels.
    pub padding: [i32; 4],
    /// Unpressed thumb diameter.
    pub thumb_size: i32,
    /// Requested track thickness.
    pub track_width: i32,
    /// Horizontal drag threshold.
    pub touch_slop: i32,
    /// Nonnegative upper bound.
    pub maximum: i32,
    /// Suppress both track rectangles.
    pub hide_bar: bool,
    /// Suppress foreground and thumb at zero.
    pub hide_at_start: bool,
}

/// Paint in order. Track bounds are left, top, right, bottom and corner
/// radii are half the resulting height. Use the progress color for the thumb.
#[derive(Debug, PartialEq)]
pub struct Drawing {
    /// Full view track.
    pub background: Option<[i32; 4]>,
    /// Played portion.
    pub progress: Option<[i32; 4]>,
    /// Center x, center y and radius.
    pub thumb: Option<[i32; 3]>,
}

/// Only Down needs the ancestor delay policy.
#[derive(Debug, Clone, Copy)]
pub enum Touch {
    /// Initial contact.
    Down {
        /// Horizontal position.
        x: f32,
        /// Whether an ancestor delays the pressed state.
        delay: bool,
    },
    /// Horizontal movement.
    Move(f32),
    /// Release at a coordinate.
    Up(f32),
    /// Abandon the gesture.
    Cancel,
    /// Unrecognized action.
    Other,
}

/// Listener notifications in dispatch order.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Tracking began.
    Start,
    /// User selected a position.
    Changed(i32),
    /// Tracking ended.
    Stop,
    /// Ask the parent to leave the drag with this control.
    DisallowParentIntercept,
}

/// Retain one instance for the lifetime of the view.
#[derive(Default, Debug)]
pub struct SeekBar {
    /// Current position within the configured range.
    pub progress: i32,
    tracking: bool,
    down_x: f32,
}

impl Layout {
    /// Desired size on each axis before applying parent constraints (onMeasure).
    pub fn desired_size(&self) -> i32 {
        self.thumb_size.wrapping_mul(2)
    }

    // VoiceNoteSeekBar.A01 truncates before testing padded endpoints.
    fn position(&self, x: f32) -> i32 {
        let [left, _, right, _] = self.padding;
        let end = self.width.wrapping_sub(right);
        let x = x as i32;
        let fraction = if x < left {
            0.0
        } else if x > end {
            1.0
        } else {
            x.wrapping_sub(left) as f32 / end.wrapping_sub(left) as f32
        };
        (fraction * self.maximum as f32) as i32
    }
}

impl SeekBar {
    /// Dispatch one motion event. Returns false for disabled controls.
    pub fn touch(
        &mut self,
        layout: &Layout,
        enabled: bool,
        action: Touch,
        mut emit: impl FnMut(Event),
    ) -> bool {
        if !enabled {
            return false;
        }
        // onTouchEvent 0050..0166: a delayed tap starts and stops on release.
        let (x, release) = match action {
            Touch::Down { x, delay: true } => {
                self.down_x = x;
                return true;
            }
            Touch::Move(x)
                if !self.tracking && (x - self.down_x).abs() <= layout.touch_slop as f32 =>
            {
                return true;
            }
            Touch::Down { x, .. } | Touch::Move(x) => (x, false),
            Touch::Up(x) => (x, true),
            Touch::Cancel => {
                if self.tracking {
                    self.tracking = false;
                    emit(Event::Stop);
                }
                return true;
            }
            Touch::Other => return true,
        };
        let starting = !self.tracking;
        if starting {
            self.tracking = true;
            emit(Event::Start);
        }
        self.progress = layout.position(x);
        emit(Event::Changed(self.progress));
        if release {
            self.tracking = false;
            emit(Event::Stop);
        } else if starting {
            emit(Event::DisallowParentIntercept);
        }
        true
    }

    /// Compute the view's rounded tracks and thumb using resolved pixel sizes.
    pub fn draw(&self, l: &Layout) -> Drawing {
        let [left, top, right, bottom] = l.padding;
        let width = l.width.wrapping_sub(left).wrapping_sub(right);
        let height = l.height.wrapping_sub(top).wrapping_sub(bottom);
        // onDraw 0026..0094: scale in float, truncate then add padding.
        let fraction = if l.maximum > 0 {
            self.progress as f32 / l.maximum as f32
        } else {
            0.0
        };
        let x = left.wrapping_add((fraction * width as f32) as i32);
        let y = top.wrapping_add(height / 2);
        let radius = if self.tracking {
            l.thumb_size.wrapping_mul(3) / 4
        } else {
            l.thumb_size / 2
        };
        let half = l.track_width / 2;
        let track = |a, b| [a, y.wrapping_sub(half), b, y.wrapping_add(half)];
        // 009c..015a: hiding both rectangles can still leave the circle.
        let visible = !(l.hide_at_start && self.progress == 0);
        Drawing {
            background: (!l.hide_bar).then(|| track(0, l.width)),
            progress: (!l.hide_bar && visible).then(|| track(left, x)),
            thumb: visible.then_some([x, y, radius]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Event::*, Touch::*, *};
    const VIEW: Layout = Layout {
        width: 130,
        height: 32,
        padding: [10, 3, 20, 4],
        thumb_size: 11,
        track_width: 5,
        touch_slop: 4,
        maximum: 200,
        hide_at_start: true,
        hide_bar: false,
    };

    #[test]
    fn padded_geometry_and_visibility() {
        let mut bar = SeekBar::default();
        assert_eq!(VIEW.desired_size(), 22);
        assert_eq!(
            bar.draw(&VIEW),
            Drawing {
                background: Some([0, 13, 130, 17]),
                progress: None,
                thumb: None
            }
        );
        bar.progress = 77;
        assert_eq!(bar.draw(&VIEW).progress, Some([10, 13, 48, 17]));
        assert_eq!(
            bar.draw(&Layout {
                hide_bar: true,
                ..VIEW
            }),
            Drawing {
                background: None,
                progress: None,
                thumb: Some([48, 15, 5])
            }
        );
    }

    #[test]
    fn delayed_drag_crosses_threshold_then_cancels() {
        let mut bar = SeekBar::default();
        let mut events = vec![];
        for action in [
            Down {
                x: 40.,
                delay: true,
            },
            Move(36.),
        ] {
            assert!(bar.touch(&VIEW, true, action, |e| events.push(e)));
        }
        assert!(events.is_empty());
        bar.touch(&VIEW, true, Move(35.9), |e| events.push(e));
        assert_eq!(bar.draw(&VIEW).thumb, Some([35, 15, 8]));
        bar.touch(&VIEW, true, Move(150.), |e| events.push(e));
        bar.touch(&VIEW, true, Cancel, |e| events.push(e));
        assert_eq!(
            events,
            [
                Start,
                Changed(50),
                DisallowParentIntercept,
                Changed(200),
                Stop
            ]
        );
        assert_eq!(bar.draw(&VIEW).thumb, Some([110, 15, 5]));
    }

    #[test]
    fn tap_and_drag_emit_different_notifications() {
        let mut bar = SeekBar::default();
        let mut events = vec![];
        assert!(!bar.touch(&VIEW, false, Up(70.), |_| panic!()));
        for action in [
            Down {
                x: 20.,
                delay: true,
            },
            Up(60.8),
            Down {
                x: 0.,
                delay: false,
            },
            Up(110.),
        ] {
            bar.touch(&VIEW, true, action, |e| events.push(e));
        }
        assert_eq!(
            events,
            [
                Start,
                Changed(100),
                Stop,
                Start,
                Changed(0),
                DisallowParentIntercept,
                Changed(200),
                Stop
            ]
        );
    }

    #[test]
    fn zero_span_and_zero_maximum() {
        let collapsed = Layout { width: 30, ..VIEW };
        assert_eq!(collapsed.position(10.), 0);
        assert_eq!(collapsed.position(11.), 200);
        let empty = Layout {
            maximum: 0,
            hide_at_start: false,
            ..VIEW
        };
        assert_eq!(SeekBar::default().draw(&empty).thumb, Some([10, 15, 5]));
    }
}
