//! Voice status playback listener from Android 2.26.43.72.

pub mod button;
pub mod discard;
pub mod lifecycle;
pub mod playback;
use super::super::voice_seek::{Event, Layout, SeekBar, Touch};

/// Preview state published by the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    /// Initial or reset (9Sa).
    Idle,
    /// Paused (9Sb).
    Paused,
    /// Playing (9Sc).
    Playing,
    /// Thumb tracking (9SZ).
    Dragging,
}

/// Host operations in listener order. Times are milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Use View.performHapticFeedback.
    Haptic(i32),
    /// Pass the legacy feedback arguments to the vibration helper.
    Vibration(i32, i64),
    /// Request transient media focus through the host.
    RequestFocus,
    /// Display an Android short notice by resource ID.
    Notice(u32),
    /// Record preparation failure without recording exception text.
    PreparationFailed,
    /// Publish the duration read from the attached player.
    Duration(i32),
    /// Post another poll after this many milliseconds.
    PostDelayed(u64),
    /// Stop audio before releasing the player.
    Stop,
    /// Reset, release and detach the player.
    Release,
    /// Request audio focus cleanup.
    AbandonFocus,
    /// Publish the new playback state.
    State(Playback),
    /// Pause the attached player.
    Pause,
    /// Remove the pending progress runnable.
    RemoveTick,
    /// Publish the current preview position.
    Position(i32),
    /// Localize the time with 8zA.setSeekbarContentDescription (0x7f125273).
    Describe(i32),
    /// Resolve bubble radius and outline width resources in that order.
    Indicator(u32, u32),
    /// Post the progress runnable.
    PostTick,
    /// Seek the attached player.
    Seek(i32),
    /// Restart the attached player.
    Resume,
    /// Apply the HNg.A04 resource.
    Resource(u32),
    /// Keep the drag with the seek bar.
    DisallowParentIntercept,
}

/// Bound status listener. The host supplies player availability at each event.
#[derive(Debug)]
pub struct StatusSeek {
    duration: i32,
    state: Playback,
    previous: Option<Playback>,
    position: i32,
}

impl StatusSeek {
    /// AeL constructor prefers a positive supplied duration, otherwise the
    /// host's ShV.A01 file duration. Both long values narrow to Java int.
    pub fn new(duration_ms: i64, file_ms: i64) -> Self {
        let duration = if duration_ms > 0 {
            duration_ms
        } else {
            file_ms
        };
        Self {
            duration: duration as i32,
            state: Playback::Idle,
            previous: None,
            position: 0,
        }
    }

    /// Synchronize a playback transition reported by the host.
    pub fn set_playback(&mut self, state: Playback) {
        self.state = state;
    }

    /// Last published position.
    pub fn position_ms(&self) -> i32 {
        self.position
    }

    /// AJ6.onProgressChanged reads the bound bar, ignoring the callback value.
    pub fn changed(&mut self, bar: &SeekBar, from_user: bool, emit: impl FnMut(Effect)) {
        self.update(bar.progress, from_user, emit);
    }

    fn update(&mut self, progress: i32, describe: bool, mut emit: impl FnMut(Effect)) {
        // AeL.A02, 3q1.A05, 1U5.A02 and 8t4.A00. Math.round(float)
        // breaks ties toward positive infinity. Widen only after the multiply.
        let raw = progress as f32 / 1000. * self.duration as f32;
        let rounded = (f64::from(raw) + 0.5).floor() as i32;
        self.position = rounded.min(self.duration.wrapping_sub(51)).max(0);
        emit(Effect::Position(self.position));
        if describe {
            emit(Effect::Describe(self.position));
        }
    }

    /// Drive the existing seek bar. AJ6 samples progress before the initial
    /// change and after the final change, including on delayed taps.
    pub fn touch(
        &mut self,
        bar: &mut SeekBar,
        layout: &Layout,
        action: Touch,
        attached: bool,
        mut emit: impl FnMut(Effect),
    ) -> bool {
        let mut progress = bar.progress;
        bar.touch(layout, true, action, |event| match event {
            Event::Start => {
                self.previous = Some(self.state);
                self.state = Playback::Dragging;
                emit(Effect::State(self.state));
                if attached {
                    emit(Effect::Pause);
                }
                emit(Effect::RemoveTick);
                self.update(progress, false, &mut emit);
                // 8zA.setupPreviewProgressIndicatorSizes(true).
                emit(Effect::Indicator(0x7f070fce, 0x7f070fd0));
            }
            Event::Changed(value) => {
                progress = value;
                self.update(value, true, &mut emit);
            }
            Event::Stop => {
                self.update(progress, true, &mut emit);
                self.finish(attached, &mut emit);
            }
            Event::DisallowParentIntercept => emit(Effect::DisallowParentIntercept),
        })
    }

    fn finish(&mut self, attached: bool, mut emit: impl FnMut(Effect)) {
        // AJ6.onStopTrackingTouch 0040..015c. A nested drag falls back to 9Sb.
        let Some(previous) = self.previous.take() else {
            return;
        };
        self.state = match previous {
            Playback::Idle => Playback::Idle,
            Playback::Paused | Playback::Dragging => {
                if attached {
                    emit(Effect::Seek(self.position));
                }
                emit(Effect::PostTick);
                Playback::Paused
            }
            Playback::Playing => {
                emit(Effect::PostTick);
                if attached {
                    emit(Effect::Seek(self.position));
                    emit(Effect::Resume);
                }
                emit(Effect::Resource(0x7f1239ac));
                Playback::Playing
            }
        };
        emit(Effect::State(self.state));
        // 8zA.setupPreviewProgressIndicatorSizes(false).
        emit(Effect::Indicator(0x7f070fcd, 0x7f070fcf));
    }
}

#[cfg(test)]
mod tests {
    use super::{Effect::*, *};
    const L: Layout = Layout {
        width: 1000,
        height: 24,
        padding: [0; 4],
        thumb_size: 8,
        track_width: 2,
        touch_slop: 4,
        maximum: 1000,
        hide_bar: false,
        hide_at_start: false,
    };

    #[test]
    fn playing_tap_reads_before_and_after() {
        let mut controller = StatusSeek::new(1001, 2000);
        controller.set_playback(Playback::Playing);
        let mut bar = SeekBar::default();
        bar.progress = 100;
        let mut events = Vec::new();
        controller.touch(
            &mut bar,
            &L,
            Touch::Down {
                x: 500.,
                delay: true,
            },
            true,
            |e| events.push(e),
        );
        assert!(events.is_empty());
        controller.touch(&mut bar, &L, Touch::Up(500.), true, |e| events.push(e));
        assert_eq!(
            events,
            [
                State(Playback::Dragging),
                Pause,
                RemoveTick,
                Position(100),
                Indicator(0x7f070fce, 0x7f070fd0),
                Position(501),
                Describe(501),
                Position(501),
                Describe(501),
                PostTick,
                Seek(501),
                Resume,
                Resource(0x7f1239ac),
                State(Playback::Playing),
                Indicator(0x7f070fcd, 0x7f070fcf)
            ]
        );
    }

    #[test]
    fn cancellation_uses_current_progress_and_previous_state() {
        for (state, attached, expected) in [
            (Playback::Idle, true, vec![]),
            (Playback::Paused, true, vec![Seek(949), PostTick]),
            (Playback::Dragging, true, vec![Seek(949), PostTick]),
            (Playback::Paused, false, vec![PostTick]),
            (
                Playback::Playing,
                false,
                vec![PostTick, Resource(0x7f1239ac)],
            ),
        ] {
            let mut controller = StatusSeek::new(0, 1000);
            controller.set_playback(state);
            let mut bar = SeekBar::default();
            controller.touch(
                &mut bar,
                &L,
                Touch::Down {
                    x: 1000.,
                    delay: false,
                },
                attached,
                |_| {},
            );
            let mut events = Vec::new();
            controller.touch(&mut bar, &L, Touch::Cancel, attached, |e| events.push(e));
            assert_eq!(&events[..2], &[Position(949), Describe(949)]);
            assert_eq!(&events[2..events.len() - 2], expected);
            assert_eq!(
                events[events.len() - 2],
                State(if state == Playback::Dragging {
                    Playback::Paused
                } else {
                    state
                })
            );
        }
    }

    #[test]
    fn short_clip_and_programmatic_change() {
        let mut bar = SeekBar::default();
        bar.progress = 1000;
        for (duration, expected) in [(0, 0), (50, 0), (51, 0), (52, 1), (30000, 29949)] {
            let mut controller = StatusSeek::new(duration, 0);
            let mut events = Vec::new();
            controller.changed(&bar, false, |e| events.push(e));
            assert_eq!(events, [Position(expected)]);
            assert_eq!(controller.position_ms(), expected);
        }
    }
}
