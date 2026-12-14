//! Voice status play button and audio policy (Android 2.26.43.72).

use super::super::StoredVoice;
use super::{Effect, Playback, StatusSeek};

/// Failure of a local audio operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Audio file or playback I/O failure.
    Io,
    /// Invalid player state.
    IllegalState,
}

/// Audio interface for a single preview. The host owns audio data and the
/// player. Prepare attaches on success and leaves no player on failure.
pub trait Player {
    /// Create a player for the indicated stream and prepare it.
    fn prepare(&mut self, stream: i32) -> Result<(), Failure>;
    /// Seek and start a prepared player.
    fn start_at(&mut self, position_ms: i32) -> Result<(), Failure>;
    /// Read position after pause, returning None when detached.
    fn position_ms(&mut self) -> Option<i32>;
    /// Whether the player is currently attached.
    fn attached(&self) -> bool;
    /// Execute an effect synchronously, including detach on Release.
    fn apply(&mut self, effect: Effect);
}

/// Audio operations resolved from listener effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audio {
    /// Request focus using the shared listener, stream type and gain hint.
    Request(i32, i32),
    /// Abandon focus with the same listener.
    Abandon,
    /// Post the indicated IBS worker case, resolving the manager on that worker.
    Worker(u8),
    /// Display a short zero-volume notice.
    Notice(u32),
}

/// Volume notice state shared by controls using one HNg instance.
#[derive(Default, Debug)]
pub struct AudioPolicy {
    last_notice_ms: i64,
}

impl AudioPolicy {
    /// Resolve Resource, RequestFocus or AbandonFocus. Supply stream 3 volume
    /// or None for no manager, wall time and Android feature 0x359e.
    pub fn resolve(
        &mut self,
        effect: Effect,
        volume: Option<i32>,
        now_ms: i64,
        worker: bool,
    ) -> Option<Audio> {
        match effect {
            // HNg.A04 -> A05 checks stream 3. A03 uses a strict 0x7d0 cutoff.
            Effect::Resource(id)
                if volume == Some(0) && now_ms.wrapping_sub(self.last_notice_ms) > 2000 =>
            {
                self.last_notice_ms = now_ms;
                Some(Audio::Notice(id))
            }
            // HNg.A01/A00 dispatch IBS cases 15/16, or call the manager directly.
            Effect::RequestFocus if worker => Some(Audio::Worker(15)),
            Effect::AbandonFocus if worker => Some(Audio::Worker(16)),
            Effect::RequestFocus if volume.is_some() => Some(Audio::Request(3, 2)),
            Effect::AbandonFocus if volume.is_some() => Some(Audio::Abandon),
            _ => None,
        }
    }
}

impl StatusSeek {
    /// Apply a bound 8zA.A01 button click. I/O failures handled by the
    /// fragment leave playback idle. Uncaught illegal state is returned.
    pub fn press(
        &mut self,
        sdk: i32,
        view: &mut StoredVoice,
        player: &mut impl Player,
    ) -> Result<(), Failure> {
        // 8uM.A06, 00c.A06 and 8uM.A04.
        player.apply(if sdk >= 30 {
            Effect::Haptic(16)
        } else {
            Effect::Vibration(48, 30)
        });
        match self.state {
            Playback::Dragging => return Ok(()),
            Playback::Playing => {
                self.pause(view, player);
                return Ok(());
            }
            Playback::Paused => {
                if player.attached() {
                    player.apply(Effect::Seek(self.position));
                }
                if player.attached() {
                    player.apply(Effect::Resume);
                }
            }
            Playback::Idle => {
                // 8zA.A01 0114..016a logs and rethrows preparation faults.
                // Only IOException reaches the outer null-player fallback.
                if let Err(error) = player.prepare(3) {
                    player.apply(Effect::PreparationFailed);
                    return match error {
                        Failure::Io => Ok(()),
                        Failure::IllegalState => Err(error),
                    };
                }
                match player.start_at(self.position) {
                    Err(Failure::Io) => {
                        // 8zA.A01 01d0..01e8.
                        player.apply(Effect::Notice(0x7f121d55));
                        return Ok(());
                    }
                    result => result?,
                }
            }
        }
        // 8zA.A01 posts the runnable for initial start only.
        player.apply(Effect::Resource(0x7f1239ac));
        if self.state == Playback::Idle {
            player.apply(Effect::PostTick);
        }
        player.apply(Effect::RequestFocus);
        self.state = Playback::Playing;
        player.apply(Effect::State(self.state));
        Ok(())
    }

    /// AeL.A00 also supports a pause initiated outside the play button.
    pub fn pause(&mut self, view: &mut StoredVoice, player: &mut impl Player) {
        if self.state != Playback::Playing {
            return;
        }
        if player.attached() {
            player.apply(Effect::Pause);
        }
        if let Some(position) = player.position_ms() {
            let changed = self.position != position;
            self.position = position;
            player.apply(Effect::Position(position));
            if changed {
                let mut attached = player.attached();
                self.observe(view, &mut attached, &mut |effect| player.apply(effect));
            }
        }
        if player.attached() {
            // The second SZ8.A01 result is discarded. Description uses A08.
            let _ = player.position_ms();
            player.apply(Effect::Describe(self.position));
        }
        self.state = Playback::Paused;
        player.apply(Effect::State(self.state));
        player.apply(Effect::AbandonFocus);
    }
}

#[cfg(test)]
mod tests {
    use super::{Effect::*, *};

    #[derive(Default)]
    struct Fake {
        events: Vec<Effect>,
        prepare_error: Option<Failure>,
        start_error: Option<Failure>,
        position: Option<i32>,
    }
    impl Player for Fake {
        fn prepare(&mut self, stream: i32) -> Result<(), Failure> {
            assert_eq!(stream, 3);
            if let Some(error) = self.prepare_error {
                return Err(error);
            }
            self.position = Some(0);
            Ok(())
        }
        fn start_at(&mut self, p: i32) -> Result<(), Failure> {
            self.position = Some(p);
            self.start_error.map_or(Ok(()), Err)
        }
        fn position_ms(&mut self) -> Option<i32> {
            let old = self.position;
            self.position = old.map(|v| v + 1);
            old
        }
        fn attached(&self) -> bool {
            self.position.is_some()
        }
        fn apply(&mut self, e: Effect) {
            if e == Release {
                self.position = None;
            }
            self.events.push(e);
        }
    }

    #[test]
    fn start_pause_resume_keeps_first_read_and_original_timer() {
        let mut s = StatusSeek::new(1000, 0);
        let mut view = StoredVoice::new(&[4]).unwrap();
        let mut p = Fake::default();
        s.press(30, &mut view, &mut p).unwrap();
        assert_eq!(
            p.events,
            [
                Haptic(16),
                Resource(0x7f1239ac),
                PostTick,
                RequestFocus,
                State(Playback::Playing)
            ]
        );
        p.position = Some(400);
        p.events.clear();
        s.press(29, &mut view, &mut p).unwrap();
        assert_eq!(p.position, Some(402));
        assert_eq!(
            p.events,
            [
                Vibration(48, 30),
                Pause,
                Position(400),
                Describe(400),
                State(Playback::Paused),
                AbandonFocus
            ]
        );
        assert_eq!(view.playback(), 0.4);
        p.events.clear();
        s.press(31, &mut view, &mut p).unwrap();
        assert_eq!(
            p.events,
            [
                Haptic(16),
                Seek(400),
                Resume,
                Resource(0x7f1239ac),
                RequestFocus,
                State(Playback::Playing)
            ]
        );
        s.set_playback(Playback::Dragging);
        p.events.clear();
        s.press(31, &mut view, &mut p).unwrap();
        assert_eq!(p.events, [Haptic(16)]);
    }

    #[test]
    fn failures_do_not_publish_playing() {
        for error in [Failure::IllegalState, Failure::Io] {
            for preparing in [true, false] {
                let mut s = StatusSeek::new(8000, 0);
                let mut view = StoredVoice::new(&[5]).unwrap();
                let mut p = Fake {
                    prepare_error: preparing.then_some(error),
                    start_error: (!preparing).then_some(error),
                    ..Fake::default()
                };
                let result = s.press(35, &mut view, &mut p);
                assert_eq!(
                    result,
                    if error == Failure::Io {
                        Ok(())
                    } else {
                        Err(error)
                    }
                );
                assert_eq!(s.playback(), Playback::Idle);
                let mut expected = vec![Haptic(16)];
                if preparing {
                    expected.push(PreparationFailed);
                } else if error == Failure::Io {
                    expected.push(Notice(0x7f121d55));
                }
                assert_eq!(p.events, expected);
            }
        }
    }

    #[test]
    fn mute_notice_and_focus_are_independent() {
        let mut audio = AudioPolicy::default();
        let check = Resource(0x7f1239ac);
        for (time, volume, shown) in [
            (5000, None, false),
            (5000, Some(1), false),
            (5000, Some(0), true),
            (7000, Some(0), false),
            (7001, Some(0), true),
            (3000, Some(0), false),
        ] {
            assert_eq!(
                audio.resolve(check, volume, time, false),
                shown.then_some(Audio::Notice(0x7f1239ac))
            );
        }
        assert_eq!(audio.resolve(RequestFocus, None, 0, false), None);
        assert_eq!(
            audio.resolve(RequestFocus, Some(0), 0, false),
            Some(Audio::Request(3, 2))
        );
        assert_eq!(
            audio.resolve(AbandonFocus, Some(1), 0, false),
            Some(Audio::Abandon)
        );
        assert_eq!(
            audio.resolve(RequestFocus, None, 0, true),
            Some(Audio::Worker(15))
        );
        assert_eq!(
            audio.resolve(AbandonFocus, None, 0, true),
            Some(Audio::Worker(16))
        );
    }
}
