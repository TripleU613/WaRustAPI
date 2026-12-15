//! Android 2.26.43.72 T11.A04, TAx.run case 20 and TAr.run.
use super::super::super::egl;
use super::{
    Worker,
    reset::{Egl, Frame},
};
use serde::{Deserialize, Serialize};

/// MX4 constructor observations in driver call order.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Driver {
    display: bool,
    initialized: bool,
    chosen: bool,
    context: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Attempt {
    calls: Vec<egl::Call>,
    outcome: egl::Outcome,
    diagnostic: Option<&'static str>,
}

impl Worker {
    pub(super) fn prepare_context(&mut self) {
        if self.context {
            return;
        }
        let Some(d) = self.inputs.pop_front() else {
            // Existing traces assume normal driver outcomes unless supplied.
            self.context = true;
            return;
        };
        let mut calls = Vec::new();
        let outcome = egl::construct(d.display, d.initialized, d.chosen, d.context, &mut calls);
        self.context = outcome == egl::Outcome::Stored;
        // T11.A04 logs and returns with A04 null. No RQQ cleanup or -5.
        self.attempts.push(Attempt {
            calls,
            outcome,
            diagnostic: (!self.context).then_some("video-port-create-egl-context-failed"),
        });
    }
    pub(super) fn guard_frame(&self, frame: Frame) -> Frame {
        let mut frame = self.binding.guard(frame);
        // A09 rejects absent MX4 and a bind that never acquired a surface.
        if !self.context || (self.binding.bound.is_some() && !self.binding.surface) {
            frame.egl = Egl::Missing;
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Completion};
    use super::*;
    const READY: Driver = Driver {
        display: true,
        initialized: true,
        chosen: true,
        context: true,
    };
    #[test]
    fn skips_callables_and_retries_on_next_prepared_job() {
        let mut w = Worker::default();
        for driver in [
            Driver {
                chosen: false,
                ..READY
            },
            READY,
        ] {
            w.step(Action::Context(driver), false);
        }
        assert!(
            w.step(Action::Create(Completion::Ready(0)), false)
                .contexts
                .is_empty()
        );
        for _ in 0..3 {
            w.clear_started();
        }
        let first = w.step(Action::Drain(false), false);
        assert_eq!(first.contexts[0].outcome, egl::Outcome::Config);
        assert_eq!(first.contexts[0].calls.len(), 3);
        assert!(!w.context);
        assert_eq!(
            w.step(Action::Drain(false), false).contexts[0].outcome,
            egl::Outcome::Stored
        );
        assert!(w.step(Action::Drain(false), false).contexts.is_empty());
    }
    #[test]
    fn failed_context_has_no_teardown() {
        let mut w = Worker::default();
        w.step(
            Action::Context(Driver {
                context: false,
                ..READY
            }),
            false,
        );
        w.clear_started();
        let failed = w.step(Action::Drain(false), false);
        assert_eq!(failed.contexts[0].outcome, egl::Outcome::Context);
        w.schedule_cleanup(true);
        assert!(w.step(Action::Drain(true), true).calls.is_empty());
    }
}
