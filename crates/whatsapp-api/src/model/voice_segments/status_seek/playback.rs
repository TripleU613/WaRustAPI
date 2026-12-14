//! Voice status progress polling and observed playback changes (Android 2.26.43.72).

use super::super::StoredVoice;
use super::{Effect, Playback, StatusSeek};

/// One read of SZ8.A02 followed by SZ8.A01.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// Player duration in milliseconds.
    pub duration_ms: i32,
    /// Current position, absent when the player detached between reads.
    pub position_ms: Option<i32>,
}

impl Playback {
    /// AJh.Bnu case 27 selects the image resource for the preview button.
    pub fn button_resource(self) -> u32 {
        match self {
            Self::Playing => 0x7f08071a,
            Self::Idle | Self::Paused | Self::Dragging => 0x7f08075d,
        }
    }
}

impl StatusSeek {
    /// State used for the current preview button.
    pub fn playback(&self) -> Playback {
        self.state
    }

    /// Latest duration used to map subsequent seek gestures.
    pub fn duration_ms(&self) -> i32 {
        self.duration
    }

    /// Apply the current observer pair to a newly bound or dragged waveform.
    /// Invalid fractions leave the last valid visual position intact.
    pub fn sync_waveform(&self, view: &mut StoredVoice) {
        view.set_playback(self.position as f32 / self.duration as f32);
    }

    /// Run one scheduled Ajk.run case 49. Supply None for an absent player.
    /// The host executes returned effects in order and owns the callback queue.
    pub fn tick(
        &mut self,
        reading: Option<Reading>,
        view: &mut StoredVoice,
        mut emit: impl FnMut(Effect),
    ) {
        if let Some(Reading {
            duration_ms,
            position_ms,
        }) = reading.filter(|r| r.duration_ms > 0)
        {
            // JW8.A00 observes distinct inputs independently (2QU.A00,
            // R4O.invoke case 0). The first update sees the previous duration.
            let position = position_ms.unwrap_or_default();
            let changed = self.position != position;
            self.position = position;
            emit(Effect::Position(position));
            let mut attached = position_ms.is_some();
            if changed {
                self.observe(view, &mut attached, &mut emit);
            }
            let changed = self.duration != duration_ms;
            self.duration = duration_ms;
            emit(Effect::Duration(duration_ms));
            if changed {
                self.observe(view, &mut attached, &mut emit);
            }
        }
        // Ajk.run 058c..059a is also reached after a null or zero-duration read.
        emit(Effect::PostDelayed(16));
    }

    pub(super) fn observe(
        &mut self,
        view: &mut StoredVoice,
        attached: &mut bool,
        emit: &mut impl FnMut(Effect),
    ) {
        // AJh.Bnu case 28 draws before comparing remaining milliseconds.
        self.sync_waveform(view);
        if self.duration.wrapping_sub(self.position) >= 50 {
            return;
        }
        // AeL.A01 resets position. Distinct observers suppress another
        // identical zero write. Avoid recursive dispatch on sub-50ms clips.
        self.reset(Some(view), attached, emit);
    }

    // AeL.A01 is also used after the waveform observer is removed.
    pub(super) fn reset(
        &mut self,
        view: Option<&mut StoredVoice>,
        attached: &mut bool,
        emit: &mut impl FnMut(Effect),
    ) {
        if *attached {
            emit(Effect::Stop);
            emit(Effect::Release);
            *attached = false;
        }
        self.state = Playback::Idle;
        emit(Effect::State(self.state));
        self.position = 0;
        emit(Effect::Position(0));
        if let Some(view) = view {
            self.sync_waveform(view);
        }
        emit(Effect::AbandonFocus);
    }
}

#[cfg(test)]
mod tests {
    use super::{Effect::*, *};

    fn run(c: &mut StatusSeek, v: &mut StoredVoice, d: i32, p: Option<i32>) -> Vec<Effect> {
        let mut events = Vec::new();
        c.tick(
            Some(Reading {
                duration_ms: d,
                position_ms: p,
            }),
            v,
            |e| events.push(e),
        );
        events
    }

    #[test]
    fn exact_end_boundary_and_cleanup_order() {
        let mut c = StatusSeek::new(1000, 0);
        c.set_playback(Playback::Playing);
        let mut v = StoredVoice::new(&[10]).unwrap();
        assert_eq!(
            run(&mut c, &mut v, 1000, Some(950)),
            [Position(950), Duration(1000), PostDelayed(16)]
        );
        assert_eq!(v.playback(), 0.95);
        assert_eq!(c.playback().button_resource(), 0x7f08071a);
        assert_eq!(
            run(&mut c, &mut v, 1000, Some(951)),
            [
                Position(951),
                Stop,
                Release,
                State(Playback::Idle),
                Position(0),
                AbandonFocus,
                Duration(1000),
                PostDelayed(16)
            ]
        );
        assert_eq!(v.playback(), 0.);
        assert_eq!(c.playback().button_resource(), 0x7f08075d);
        assert_eq!(c.position_ms(), 0);
    }

    #[test]
    fn distinct_inputs_observe_position_first() {
        let mut c = StatusSeek::new(1000, 0);
        let mut v = StoredVoice::new(&[10]).unwrap();
        run(&mut c, &mut v, 1000, Some(300));
        v.set_playback(0.8);
        run(&mut c, &mut v, 1000, Some(300));
        assert_eq!(v.playback(), 0.8);
        run(&mut c, &mut v, 600, Some(300));
        assert_eq!(v.playback(), 0.5);
        assert!(run(&mut c, &mut v, 2000, Some(580)).contains(&Release));
        assert_eq!(c.duration_ms(), 2000);
        assert_eq!(v.playback(), 0.);
    }

    #[test]
    fn missing_or_incomplete_read_still_posts() {
        let mut c = StatusSeek::new(500, 0);
        let mut v = StoredVoice::new(&[10]).unwrap();
        let mut events = Vec::new();
        c.tick(None, &mut v, |e| events.push(e));
        assert_eq!(events, [PostDelayed(16)]);
        assert_eq!(run(&mut c, &mut v, 0, Some(23)), events);
        assert_eq!(
            run(&mut c, &mut v, 500, None),
            [Position(0), Duration(500), PostDelayed(16)]
        );
        assert_eq!(
            run(&mut c, &mut v, 20, Some(9))
                .iter()
                .filter(|&&e| e == Release)
                .count(),
            1
        );
    }
}
