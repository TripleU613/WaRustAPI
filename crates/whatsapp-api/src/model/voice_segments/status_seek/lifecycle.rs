//! Recorder window callbacks and preview disposal in Android 2.26.43.72.

use super::super::{StoredVoice, cadence::Cadence};
use super::{
    Effect, StatusSeek,
    button::Player,
    discard::{Bindings, Draft, Host},
};
use std::sync::{Arc, Weak};

/// The two independent 9IY jobs launched by AeJ.A07.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// Measured preview (A06).
    Preview,
    /// Draft waveform bytes (A05).
    Saved,
}

/// Single completion token. A detached or replaced job cannot publish.
#[derive(Debug)]
pub struct Completion(Job, Weak<()>);

/// Operations for the view host in Android callback order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Add the global layout listener to the live observer.
    Listen,
    /// Stop the avatar loader.
    StopAvatar,
    /// Clear the recorder's weak callback.
    ClearRecorder,
    /// Unregister the listener if installed.
    Unregister,
    /// Post Ajo case 19 with discard disabled.
    StopKeepingFiles,
    /// Detach recorder and abandon recorder focus.
    ReleaseRecorder,
    /// Release the wake lock.
    ReleaseWakeLock,
    /// Clear the weak callback then cancel with interruption requested.
    Cancel(Job),
    /// Drop the preview-to-recorder link.
    Unlink,
    /// Remove state and progress observers, in that order.
    RemoveObservers,
    /// Remove the global layout listener.
    Unlisten,
}

/// AeJ bindings for a recorder with an optional active worker.
pub struct Recording<'a, T> {
    /// Current file references.
    pub draft: &'a mut Draft<T>,
    /// Local sample and countdown scheduler.
    pub cadence: &'a mut Cadence,
    /// Listener, worker and wake-lock state.
    pub bindings: Bindings,
    /// Whether AeJ.A08 points to a preview.
    pub linked: bool,
}

impl<T> std::fmt::Debug for Recording<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("bindings", &self.bindings)
            .field("linked", &self.linked)
            .finish_non_exhaustive()
    }
}

/// Per-view state. Start a new attachment before registering its jobs.
#[derive(Debug, Default)]
pub struct Window {
    attached: bool,
    jobs: [Option<Arc<()>>; 2],
}

impl Window {
    /// 8zA.onAttachedToWindow registers only on a live observer.
    pub fn attach(&mut self, alive: bool, mut emit: impl FnMut(Action)) {
        if !self.attached {
            self.attached = true;
            if alive {
                emit(Action::Listen);
            }
        }
    }

    /// Reserve one of the two callbacks. Duplicate in-flight jobs are ignored.
    pub fn begin(&mut self, job: Job) -> Option<Completion> {
        let slot = &mut self.jobs[job as usize];
        if !self.attached || slot.is_some() {
            return None;
        }
        let owner = slot.insert(Arc::new(()));
        Some(Completion(job, Arc::downgrade(owner)))
    }

    /// Accept a result only on the view and job that launched it.
    pub fn complete(&mut self, token: Completion) -> bool {
        let slot = &mut self.jobs[token.0 as usize];
        if slot
            .as_ref()
            .is_some_and(|current| Weak::ptr_eq(&token.1, &Arc::downgrade(current)))
        {
            *slot = None;
            return true;
        }
        false
    }

    /// Detach independently bound recorder and playback controllers. Return
    /// the visualization handle without queueing deletion. Audio stays bound.
    pub fn detach<T>(
        &mut self,
        alive: bool,
        recording: Option<Recording<'_, T>>,
        playback: Option<&mut StatusSeek>,
        player: &mut impl Player,
        mut emit: impl FnMut(Action),
    ) -> Option<T> {
        if !std::mem::take(&mut self.attached) {
            return None;
        }
        emit(Action::StopAvatar);
        let mut visualization = None;
        // 8zA.onDetachedFromWindow 0010..0092 and AeJ.A04(false).
        if let Some(r) = recording {
            let b = r.bindings;
            if b.recorder.is_some() {
                emit(Action::ClearRecorder);
            }
            if b.listening {
                emit(Action::Unregister);
            }
            if let Some(handler) = b.recorder {
                if handler {
                    emit(Action::StopKeepingFiles);
                }
                r.cadence.stop();
                emit(Action::ReleaseRecorder);
                if b.wake_lock {
                    emit(Action::ReleaseWakeLock);
                }
            }
            for job in [Job::Preview, Job::Saved] {
                if self.jobs[job as usize].take().is_some() {
                    emit(Action::Cancel(job));
                }
            }
            if r.linked {
                emit(Action::Unlink);
            }
            visualization = r.draft.unlink_visualization();
        }
        self.jobs = [None, None];
        // A09 is checked independently, after A07. Remove observers before reset.
        if let Some(seek) = playback {
            emit(Action::RemoveObservers);
            player.apply(Effect::RemoveTick);
            seek.reset(None, &mut player.attached(), &mut |e| player.apply(e));
        }
        if alive {
            emit(Action::Unlisten);
        }
        visualization
    }
}

impl StatusSeek {
    /// AHv.onClick case 31 calls 8zA.A02 directly for a bound preview.
    /// Pass None when AeL has no recorder link.
    pub fn delete_button<T>(
        &mut self,
        sdk: i32,
        view: &mut StoredVoice,
        player: &mut impl Player,
        draft: Option<&mut Draft<T>>,
        bindings: Bindings,
        host: &mut impl Host<T>,
    ) {
        // 8uM.A07 uses feedback 17 from SDK 30 and A04 on older devices.
        player.apply(if sdk >= 30 {
            Effect::Haptic(17)
        } else {
            Effect::Vibration(48, 30)
        });
        if let Some(d) = draft {
            d.remove_preview(bindings, host);
        }
        self.reset(Some(view), &mut player.attached(), &mut |e| player.apply(e));
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        composer::{Display, Recorder},
        missing::Status,
        status_preview::StatusPreview,
    };
    use super::super::{
        Playback,
        button::Failure,
        discard::{Action as Ui, Exit, Slot},
    };
    use super::*;

    #[derive(Default)]
    struct Local(Vec<Effect>, Vec<Slot>, Vec<Ui>);
    impl Player for Local {
        fn prepare(&mut self, _: i32) -> Result<(), Failure> {
            panic!()
        }
        fn start_at(&mut self, _: i32) -> Result<(), Failure> {
            panic!()
        }
        fn position_ms(&mut self) -> Option<i32> {
            None
        }
        fn attached(&self) -> bool {
            !self.0.contains(&Effect::Release)
        }
        fn apply(&mut self, e: Effect) {
            self.0.push(e);
        }
    }
    impl Host<u8> for Local {
        fn apply(&mut self, a: Ui) {
            self.2.push(a);
        }
        fn enqueue(&mut self, s: Slot, _: u8) {
            self.1.push(s);
        }
    }

    #[test]
    fn detach_stops_timer_preserves_audio_and_invalidates_results() {
        use Action::*;
        let mut w = Window::default();
        let mut events = vec![];
        w.attach(true, |a| events.push(a));
        let old = w.begin(Job::Preview).unwrap();
        assert!(w.begin(Job::Preview).is_none());
        let saved = w.begin(Job::Saved).unwrap();
        let mut draft = Draft::new(Some(1u8), Some(2));
        let mut cadence = Cadence::new(30);
        let mut slot = None;
        Recorder::rebuild(&mut slot, true, Display::new(1., false).unwrap(), 0);
        let view = slot.unwrap();
        let preview = view
            .preview(&StatusPreview::recorded(Some(&[8])), 180, 48, 4)
            .unwrap();
        cadence.measure(0, preview.drawing, view.style);
        cadence.start(0, &mut Status::default());
        assert!(cadence.next_due().is_some());
        let r = Recording {
            draft: &mut draft,
            cadence: &mut cadence,
            bindings: Bindings {
                listening: true,
                recorder: Some(true),
                wake_lock: true,
                ..Bindings::default()
            },
            linked: true,
        };
        let mut seek = StatusSeek::new(5000, 0);
        seek.set_playback(Playback::Playing);
        let mut player = Local::default();
        assert_eq!(
            w.detach(true, Some(r), Some(&mut seek), &mut player, |a| events
                .push(a)),
            Some(2)
        );
        assert_eq!(
            events,
            [
                Listen,
                StopAvatar,
                ClearRecorder,
                Unregister,
                StopKeepingFiles,
                ReleaseRecorder,
                ReleaseWakeLock,
                Cancel(Job::Preview),
                Cancel(Job::Saved),
                Unlink,
                RemoveObservers,
                Unlisten
            ]
        );
        assert_eq!(
            player.0,
            [
                Effect::RemoveTick,
                Effect::Stop,
                Effect::Release,
                Effect::State(Playback::Idle),
                Effect::Position(0),
                Effect::AbandonFocus
            ]
        );
        assert!(cadence.next_due().is_none());
        assert!(draft.has_audio());
        assert!(w.begin(Job::Saved).is_none());
        w.attach(false, |_| panic!());
        let fresh = w.begin(Job::Preview).unwrap();
        assert!(!w.complete(old));
        assert!(!w.complete(saved));
        assert!(w.complete(fresh));
        draft.request(Exit::Close, &mut player, || {});
        draft.confirm(Bindings::default(), &mut player);
        assert_eq!(player.1, [Slot::Audio]);
    }

    #[test]
    fn independent_controllers_and_dead_observer() {
        let mut w = Window::default();
        w.attach(false, |_| panic!());
        let mut actions = vec![];
        let mut p = Local::default();
        let mut seek = StatusSeek::new(8000, 0);
        w.detach::<u8>(false, None, Some(&mut seek), &mut p, |a| actions.push(a));
        assert_eq!(actions, [Action::StopAvatar, Action::RemoveObservers]);
        w.detach::<u8>(true, None, None, &mut p, |_| panic!());
        assert_eq!(p.0.first(), Some(&Effect::RemoveTick));
    }

    #[test]
    fn explicit_delete_rebuilds_without_exit_dialog() {
        let mut seek = StatusSeek::new(8000, 0);
        let mut p = Local::default();
        let mut host = Local::default();
        let mut view = StoredVoice::new(&[9]).unwrap();
        view.set_playback(0.75);
        let mut draft = Draft::new(Some(1u8), Some(2));
        seek.delete_button(
            30,
            &mut view,
            &mut p,
            Some(&mut draft),
            Bindings::default(),
            &mut host,
        );
        assert_eq!(host.2, [Ui::Rebuild, Ui::DetachPreview, Ui::ClearPending]);
        assert_eq!(host.1, [Slot::Audio, Slot::Visualization]);
        assert_eq!(p.0[0], Effect::Haptic(17));
        assert_eq!(view.playback(), 0.);
        assert!(!draft.has_audio());
    }
}
