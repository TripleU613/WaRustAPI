//! Android 2.26.43.72 T11.Ca9, CuK and CuL.
use super::{
    Request, Task, Worker,
    bind::State,
    reset::{Egl, Frame, Window},
};
use serde::Deserialize;

/// Submission and wait outcome for removal.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Executor was already shut down at entry.
    Shutdown,
    /// Submission rejected after the invalidation write.
    Rejected,
    /// CuK posts without waiting.
    Async,
    /// CuL completed on the worker.
    Ready,
    /// Caller timed out before execution.
    Timeout,
    /// Caller interrupted before execution.
    Interrupted,
    /// Future cancelled before execution.
    Cancelled,
    /// Execution failed before removal.
    ExecutionFailure,
}

/// Window, SjQ.A06 and swap observations on the worker.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Draw {
    window: Window,
    black: bool,
    swap: bool,
}

impl State {
    // CuK and CuL set A0K immediately. Only a successful bind clears it.
    pub(super) fn guard(&self, mut frame: Frame) -> Frame {
        if self.invalidated {
            frame.invalidated = true;
            if !self.surface {
                frame.egl = Egl::Missing;
            }
        }
        frame
    }
}

impl Worker {
    pub(super) fn remove_surface(
        &mut self,
        id: u32,
        mode: Mode,
        calls: &mut Vec<Request>,
    ) -> Option<u32> {
        if matches!(mode, Mode::Shutdown) {
            return None;
        }
        self.binding.invalidated = true;
        self.binding.desired = None;
        match mode {
            Mode::Rejected | Mode::Shutdown => return None,
            Mode::Async => {
                self.tasks.push_back(Task::Unbind(id, false));
                return None;
            }
            Mode::Timeout | Mode::Interrupted => self.tasks.push_back(Task::Unbind(id, true)),
            Mode::Ready => {
                // Jobs posted by older tasks run after this already-submitted callable.
                for _ in 0..self.tasks.len() {
                    self.run_one(false, calls);
                }
                self.unbind(id, calls);
            }
            Mode::Cancelled | Mode::ExecutionFailure => {}
        }
        // T11.A01 Future.get(0x1388, MILLISECONDS).
        Some(5000)
    }

    pub(super) fn unbind(&mut self, id: u32, calls: &mut Vec<Request>) {
        // TD3.invoke cases 18 and 19 compare A07, not A0N.
        if self.binding.bound == Some(id) {
            self.detach(calls);
            self.binding.size = [0, 0];
            self.binding.bound = None;
            calls.push(Request::EngineUnbound(id));
        }
    }

    pub(super) fn resize(&mut self, id: u32, size: [i32; 2], draw: Draw, calls: &mut Vec<Request>) {
        let state = &mut self.binding;
        // TDj.invoke compares identity, T11.A09 readiness and dimensions in order.
        if state.bound != Some(id) || !state.surface || !state.initialized || state.size == size {
            return;
        }
        state.size = size;
        if !self.native.started {
            // A0P is opaque, A0Q transparent. A08 ignores A00's swap result.
            if state.invalidated || !draw.window.valid() {
                calls.push(Request::ResetInvalidated);
            } else {
                calls.extend([
                    Request::ClearWindow(self.settings.map_or(draw.black, |s| s.black)),
                    Request::Swap,
                    Request::ResetSwapResult(if draw.swap { 0 } else { -3 }),
                ]);
            }
        }
        let [w, h] = size;
        calls.extend([Request::SetWindow(0, 0, w, h), Request::EngineSize(w, h)]);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Submission};
    use super::*;
    fn bound() -> Worker {
        let mut w = Worker::default();
        w.binding.bound = Some(1);
        w.binding.surface = true;
        w.binding.initialized = true;
        w
    }
    #[test]
    fn mismatch_invalidates_draw_but_preserves_window() {
        let mut w = bound();
        let out = w.step(Action::Unbind(2, Mode::Ready), false);
        assert_eq!(out.wait_limit_ms, Some(5000));
        assert!(out.calls.is_empty());
        let resize = Action::Resize(
            1,
            [0, -1],
            Submission::Accepted,
            Draw {
                window: Window::Surface(true),
                black: true,
                swap: true,
            },
        );
        w.step(resize, false);
        assert_eq!(
            w.step(Action::Drain(false), false).calls,
            [
                Request::ResetInvalidated,
                Request::SetWindow(0, 0, 0, -1),
                Request::EngineSize(0, -1)
            ]
        );
        w.step(resize, false);
        assert!(w.step(Action::Drain(false), false).calls.is_empty());
    }
    #[test]
    fn synchronous_timeout_keeps_callable_while_async_rechecks_shutdown() {
        let mut w = bound();
        w.step(Action::Unbind(1, Mode::Async), false);
        w.step(Action::Unbind(1, Mode::Timeout), false);
        assert!(w.step(Action::Drain(true), false).calls.is_empty());
        assert_eq!(
            w.step(Action::Drain(true), false).calls,
            [Request::Detach, Request::Destroy, Request::EngineUnbound(1)]
        );
        assert!(w.binding.initialized);
    }
}
