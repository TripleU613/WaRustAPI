//! VoiceVisualizer input and player callback ordering, Android 2.26.43.72.

use super::StoredVoice;

/// Resolved horizontal view geometry in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// Window-relative origin.
    pub window_x: i32,
    /// Measured width.
    pub width: i32,
    /// Left and right padding.
    pub padding: [i32; 2],
    /// Android view scaleX.
    pub scale: f32,
}

impl Bounds {
    /// VoiceVisualizer.A00 scales only the denominator. A zero span at the
    /// origin produces NaN, ignored by setPlaybackPercentage.
    pub fn fraction(self, raw_x: f32) -> f32 {
        let [left, right] = self.padding;
        let start = self.window_x.wrapping_add(left);
        let span = self.width.wrapping_sub(left.wrapping_add(right));
        let value = ((raw_x - start as f32) / (span as f32 * self.scale)).clamp(0., 1.);
        // Math.max(value, +0.0f) in A00 also replaces negative zero.
        if value == 0. { 0. } else { value }
    }
}

/// Masked motion action. Coordinates are raw screen x positions.
#[derive(Clone, Copy, Debug)]
pub enum Motion {
    /// Remember the initial fraction.
    Down(f32),
    /// Test drag threshold or update the target.
    Move(f32),
    /// Release without sampling the final coordinate.
    Up,
    /// End active tracking.
    Cancel,
    /// Remaining actions.
    Other,
}

/// How the host should dispatch the event after applying any callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatch {
    /// Use the parent implementation.
    Delegate,
    /// Return true.
    Consumed,
    /// Return false, even if a finish callback was emitted.
    Unconsumed,
}

/// Listener callbacks in their original order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Callback {
    /// SoZ.A0Q resets the pending position.
    Begin,
    /// SoZ.A0Z stages this integer player position.
    Target(i32),
    /// SoZ.A0R applies a pending position if present.
    Finish,
    /// Format the fraction as a localized percentage before announcing.
    Announce(f64),
}

/// VoiceVisualizer.onInitializeAccessibilityNodeInfo advertises both scroll
/// actions under android.widget.SeekBar when enabled.
pub fn accessibility_actions(enabled: bool) -> Option<[i32; 2]> {
    enabled.then_some([0x1000, 0x2000])
}

impl StoredVoice {
    /// Current fraction, including a drag that has yet to issue a target.
    pub fn playback(&self) -> f32 {
        self.fraction
    }

    /// VoiceVisualizer.setPlaybackPercentage retains the last valid fraction.
    pub fn set_playback(&mut self, fraction: f32) {
        if (0.0..=1.0).contains(&fraction) {
            self.fraction = fraction;
        }
    }

    /// Process direct waveform input. A missing listener delegates to Android.
    /// Supply the attached player's duration in its native position units.
    pub fn motion(
        &mut self,
        bounds: Bounds,
        event: Motion,
        duration: Option<i64>,
        mut emit: impl FnMut(Callback),
    ) -> Dispatch {
        let Some(duration) = duration else {
            return Dispatch::Delegate;
        };
        match event {
            Motion::Down(x) => self.down = bounds.fraction(x),
            Motion::Move(x) => {
                let p = bounds.fraction(x);
                if self.dragging {
                    self.set_playback(p);
                    emit(Callback::Target((duration as f32 * p) as i32));
                } else if (p - self.down).abs() >= 0.015 {
                    // onTouchEvent 0054..0074 starts tracking without A0Z.
                    self.dragging = true;
                    self.set_playback(p);
                    emit(Callback::Begin);
                }
            }
            Motion::Up | Motion::Cancel => {
                if self.dragging {
                    self.dragging = false;
                    emit(Callback::Finish);
                }
                return Dispatch::Unconsumed;
            }
            Motion::Other => return Dispatch::Unconsumed,
        }
        Dispatch::Consumed
    }

    /// Dispatch an Android accessibility action. Known scroll actions are
    /// consumed even without a listener.
    pub fn accessibility(
        &mut self,
        action: i32,
        duration: Option<i64>,
        mut emit: impl FnMut(Callback),
    ) -> Dispatch {
        // performAccessibilityAction uses 0x3d4ccccd in both directions.
        let p = match action {
            0x1000 => (self.fraction + 0.05).min(1.),
            0x2000 => (self.fraction - 0.05).max(0.),
            _ => return Dispatch::Delegate,
        };
        if let Some(duration) = duration {
            self.set_playback(p);
            emit(Callback::Begin);
            emit(Callback::Target((duration as f32 * p) as i32));
            emit(Callback::Finish);
            emit(Callback::Announce(f64::from(p)));
        }
        Dispatch::Consumed
    }
}

#[cfg(test)]
mod tests {
    use super::{Callback::*, Dispatch::*, Motion::*, *};

    const VIEW: Bounds = Bounds {
        window_x: 20,
        width: 130,
        padding: [10, 20],
        scale: 2.,
    };

    #[test]
    fn threshold_is_inclusive_and_first_move_only_starts() {
        let mut v = StoredVoice::new(&[10]).unwrap();
        let mut out = vec![];
        for event in [Down(30.), Move(32.99), Move(33.)] {
            assert_eq!(v.motion(VIEW, event, Some(3001), |e| out.push(e)), Consumed);
        }
        assert_eq!(v.playback(), 0.015);
        assert_eq!(out, [Begin]);
        v.motion(VIEW, Move(130.), Some(3001), |e| out.push(e));
        assert_eq!(
            v.motion(VIEW, Cancel, Some(3001), |e| out.push(e)),
            Unconsumed
        );
        assert_eq!(v.motion(VIEW, Up, Some(3001), |_| panic!()), Unconsumed);
        assert_eq!(out, [Begin, Target(1500), Finish]);
    }

    #[test]
    fn tap_and_no_listener() {
        let mut v = StoredVoice::new(&[1]).unwrap();
        v.set_playback(0.25);
        assert_eq!(v.motion(VIEW, Down(180.), None, |_| panic!()), Delegate);
        for event in [Down(180.), Up, Other] {
            v.motion(VIEW, event, Some(100), |_| panic!());
        }
        assert_eq!(v.playback(), 0.25);
        assert_eq!(v.accessibility(0x1000, None, |_| panic!()), Consumed);
        assert_eq!(v.accessibility(1, Some(100), |_| panic!()), Delegate);
        assert_eq!(v.playback(), 0.25);
    }

    #[test]
    fn accessibility_callbacks_clamp_at_both_ends() {
        assert_eq!(accessibility_actions(false), None);
        let [next, prev] = accessibility_actions(true).unwrap();
        let mut v = StoredVoice::new(&[1]).unwrap();
        for (start, action, p) in [
            (0., prev, 0.),
            (0., next, 0.05),
            (0.99, next, 1.),
            (1., prev, 0.95),
        ] {
            v.set_playback(start);
            let mut events = vec![];
            assert_eq!(
                v.accessibility(action, Some(1000), |e| events.push(e)),
                Consumed
            );
            assert_eq!(
                events,
                [
                    Begin,
                    Target((1000. * p) as i32),
                    Finish,
                    Announce(f64::from(p))
                ]
            );
            assert_eq!(v.playback(), p);
        }
    }

    #[test]
    fn bounds_and_invalid_progress() {
        let mut v = StoredVoice::new(&[5]).unwrap();
        v.set_playback(0.75);
        for p in [-0.01, 1.1, Bounds { scale: 0., ..VIEW }.fraction(30.)] {
            v.set_playback(p);
        }
        assert_eq!(v.playback(), 0.75);
        assert_eq!(VIEW.fraction(0.), 0.);
        assert_eq!(VIEW.fraction(500.), 1.);
        assert_eq!(Bounds { scale: -1., ..VIEW }.fraction(30.).to_bits(), 0);
        assert_eq!(Bounds { scale: -1., ..VIEW }.fraction(-20.), 0.5);
    }
}
