//! Voice-status draft exit and discard callbacks from Android 2.26.43.72.

use super::super::StoredVoice;
use super::{StatusSeek, button::Player};

/// Source of the exit request, retained until the user answers the warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// VoiceStatusComposerFragment.Bki.
    Back,
    /// AHv.onClick or 8yp.A06.
    Close,
}

/// Local playback and recorder bindings at confirmation time.
#[derive(Debug, Default, Clone, Copy)]
pub struct Bindings {
    /// AZc state tag is 02X.A0N or A15.
    pub reset_animation: bool,
    /// Composer activity available for A5f and its follow-up.
    pub activity: bool,
    /// AeJ.A0C indicates a registered listener.
    pub listening: bool,
    /// Recorder worker present, with the value indicating handler availability.
    pub recorder: Option<bool>,
    /// Recorder holds a wake lock.
    pub wake_lock: bool,
}

/// Operations to apply in callback order. The host owns the Android UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Show message, negative and positive resource IDs for mode 2.
    Warn(u32, u32, u32),
    /// Dismiss the warning.
    Dismiss,
    /// Reset the recorder animation with the ACS.A04 argument.
    ResetAnimation(i32),
    /// Recreate the recorder view and restore the composer tool.
    Rebuild,
    /// Restore activity controls and schedule Ajk case 28 after this delay.
    RestoreActivity(u64),
    /// Hide mentions and detach the preview controller.
    DetachPreview,
    /// Unregister the recording listener.
    Unregister,
    /// Post Ajo case 19 with discard enabled.
    StopAndDiscard,
    /// Clear the recorder and abandon its audio focus.
    ReleaseRecorder,
    /// Release the recorder wake lock.
    ReleaseWakeLock,
    /// Clear the pending visualization list and AeJ.A0D.
    ClearPending,
    /// Finish the activity if present.
    Finish,
}

/// Host-owned file slots. A queued cleanup may outlive this composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// AeJ.A09.
    Audio,
    /// AeJ.A0A.
    Visualization,
}

/// Deliver UI operations and transfer file ownership to a background queue.
pub trait Host<T> {
    /// Apply one local action.
    fn apply(&mut self, action: Action);
    /// Enqueue Ajk case 39 for this file only. An absent file counts as success.
    fn enqueue(&mut self, slot: Slot, file: T);
}

/// Single draft. File handles need neither Clone nor Debug.
pub struct Draft<T> {
    audio: Option<T>,
    visualization: Option<T>,
    pending: Option<Exit>,
    finished: bool,
}

impl<T> std::fmt::Debug for Draft<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Draft")
            .field("pending", &self.pending)
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}

impl<T> Draft<T> {
    /// Bind current draft file handles. File existence is checked by the worker.
    pub fn new(audio: Option<T>, visualization: Option<T>) -> Self {
        Self {
            audio,
            visualization,
            pending: None,
            finished: false,
        }
    }

    /// Whether the audio file slot is populated.
    pub fn has_audio(&self) -> bool {
        self.audio.is_some()
    }

    /// Return false to delegate Back. Supply a pause callback for the bound
    /// preview, or an empty callback if no controller exists.
    pub fn request(&mut self, exit: Exit, host: &mut impl Host<T>, pause: impl FnOnce()) -> bool {
        if self.finished || self.pending.is_some() {
            return true;
        }
        // VoiceStatusComposerFragment.A0I checks the audio reference alone.
        if !self.has_audio() {
            if exit == Exit::Back {
                return false;
            }
            self.finished = true;
            host.apply(Action::Finish);
        } else {
            self.pending = Some(exit);
            // DiscardWarningDialogFragment.A2F mode 2. Show before AeL.A00.
            host.apply(Action::Warn(0x7f125289, 0x7f125718, 0x7f124a7f));
            pause();
        }
        true
    }

    /// Apply AEo.onClick case 8. Keep the paused player and both handles.
    pub fn cancel(&mut self, host: &mut impl Host<T>) {
        if self.pending.take().is_some() {
            host.apply(Action::Dismiss);
        }
    }

    /// AEs.onClick routes a mode-2 Back to CC1 and Close to BwQ.
    /// Ignore duplicate callbacks. Neither route waits on file deletion.
    pub fn confirm(&mut self, bindings: Bindings, host: &mut impl Host<T>) {
        let Some(exit) = self.pending.take() else {
            return;
        };
        host.apply(Action::Dismiss);
        self.discard(exit, bindings, host);
    }

    pub(super) fn remove_preview(&mut self, bindings: Bindings, host: &mut impl Host<T>) {
        if !self.finished && self.has_audio() {
            self.pending = None;
            self.discard(Exit::Back, bindings, host);
        }
    }

    pub(super) fn unlink_visualization(&mut self) -> Option<T> {
        self.visualization.take()
    }

    fn discard(&mut self, exit: Exit, bindings: Bindings, host: &mut impl Host<T>) {
        match exit {
            Exit::Back => {
                // AeJ.A05 calls A0D then A0A, which posts Ajk case 28.
                if bindings.reset_animation {
                    host.apply(Action::ResetAnimation(300));
                }
                host.apply(Action::Rebuild);
                if bindings.activity {
                    host.apply(Action::RestoreActivity(100));
                }
                host.apply(Action::DetachPreview);
            }
            Exit::Close => {
                // AeJ.A04(true) skips focus and wake cleanup without a worker.
                if bindings.listening {
                    host.apply(Action::Unregister);
                }
                if let Some(handler) = bindings.recorder {
                    if handler {
                        host.apply(Action::StopAndDiscard);
                    }
                    host.apply(Action::ReleaseRecorder);
                    if bindings.wake_lock {
                        host.apply(Action::ReleaseWakeLock);
                    }
                }
            }
        }
        host.apply(Action::ClearPending);
        if let Some(file) = self.audio.take() {
            host.enqueue(Slot::Audio, file);
        }
        if let Some(file) = self.visualization.take() {
            host.enqueue(Slot::Visualization, file);
        }
        if exit == Exit::Close {
            self.finished = true;
            host.apply(Action::Finish);
        }
    }
}

impl StatusSeek {
    /// Request dismissal with the bound preview. Cancellation leaves audio paused.
    pub fn request_exit<T>(
        &mut self,
        draft: &mut Draft<T>,
        exit: Exit,
        view: &mut StoredVoice,
        player: &mut impl Player,
        host: &mut impl Host<T>,
    ) -> bool {
        draft.request(exit, host, || self.pause(view, player))
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, *};
    #[derive(Default)]
    struct Log(Vec<Action>, Vec<(Slot, u32)>);
    impl Host<u32> for Log {
        fn apply(&mut self, a: Action) {
            self.0.push(a);
        }
        fn enqueue(&mut self, slot: Slot, file: u32) {
            assert_eq!(self.0.last(), Some(&ClearPending));
            self.1.push((slot, file));
        }
    }

    #[test]
    fn visualization_alone_does_not_prompt() {
        let mut d = Draft::new(None, Some(9));
        let mut h = Log::default();
        assert!(!d.request(Exit::Back, &mut h, || panic!()));
        assert!(d.request(Exit::Close, &mut h, || panic!()));
        d.confirm(Bindings::default(), &mut h);
        assert_eq!(h.0, [Finish]);
        assert!(h.1.is_empty());
    }

    #[test]
    fn cancellation_keeps_handles_and_back_rebuilds_once() {
        let mut d = Draft::new(Some(401), Some(402));
        let mut h = Log::default();
        let mut paused = 0;
        d.request(Exit::Close, &mut h, || paused += 1);
        d.cancel(&mut h);
        d.confirm(Bindings::default(), &mut h);
        assert_eq!(paused, 1);
        assert!(d.has_audio());
        assert!(h.1.is_empty());
        assert!(!format!("{d:?}").contains("401"));
        h.0.clear();
        d.request(Exit::Back, &mut h, || paused += 1);
        d.request(Exit::Close, &mut h, || panic!());
        d.confirm(
            Bindings {
                reset_animation: true,
                activity: true,
                ..Bindings::default()
            },
            &mut h,
        );
        d.confirm(Bindings::default(), &mut h);
        assert_eq!(paused, 2);
        assert!(!d.has_audio());
        assert_eq!(
            h.0,
            [
                Warn(0x7f125289, 0x7f125718, 0x7f124a7f),
                Dismiss,
                ResetAnimation(300),
                Rebuild,
                RestoreActivity(100),
                DetachPreview,
                ClearPending
            ]
        );
        assert_eq!(h.1, [(Slot::Audio, 401), (Slot::Visualization, 402)]);
        assert!(!d.request(Exit::Back, &mut h, || panic!()));
    }

    #[test]
    fn close_worker_branches_and_one_shot_cleanup() {
        for recorder in [None, Some(false), Some(true)] {
            let mut d = Draft::new(Some(8), None);
            let mut h = Log::default();
            d.request(Exit::Close, &mut h, || {});
            let b = Bindings {
                recorder,
                wake_lock: true,
                listening: true,
                ..Bindings::default()
            };
            d.confirm(b, &mut h);
            d.confirm(b, &mut h);
            assert_eq!(h.0.contains(&StopAndDiscard), recorder == Some(true));
            assert_eq!(h.0.contains(&ReleaseWakeLock), recorder.is_some());
            assert_eq!(h.0.contains(&ReleaseRecorder), recorder.is_some());
            assert_eq!(h.0[2], Unregister);
            assert_eq!(h.0.last(), Some(&Finish));
            assert_eq!(h.1, [(Slot::Audio, 8)]);
        }
    }
    #[test]
    fn bound_preview_stays_paused_after_cancel() {
        use super::super::{Effect, Playback, button::Failure};
        struct Preview(Vec<Effect>);
        impl Player for Preview {
            fn prepare(&mut self, _: i32) -> Result<(), Failure> {
                panic!()
            }
            fn start_at(&mut self, _: i32) -> Result<(), Failure> {
                panic!()
            }
            fn position_ms(&mut self) -> Option<i32> {
                Some(250)
            }
            fn attached(&self) -> bool {
                true
            }
            fn apply(&mut self, e: Effect) {
                self.0.push(e);
            }
        }
        let mut s = StatusSeek::new(1000, 0);
        s.set_playback(Playback::Playing);
        let mut d = Draft::new(Some(1), None);
        let mut h = Log::default();
        let mut p = Preview(Vec::new());
        let mut v = StoredVoice::new(&[5]).unwrap();
        assert!(s.request_exit(&mut d, Exit::Back, &mut v, &mut p, &mut h));
        d.cancel(&mut h);
        assert_eq!(s.playback(), Playback::Paused);
        assert_eq!(v.playback(), 0.25);
        assert_eq!(
            p.0,
            [
                Effect::Pause,
                Effect::Position(250),
                Effect::Describe(250),
                Effect::State(Playback::Paused),
                Effect::AbandonFocus
            ]
        );
        assert!(d.has_audio());
    }
}
