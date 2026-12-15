//! Android 2.26.43.72 T12.renderNativeFrame and TAr.run (RoO branch).
use super::{
    Request,
    reset::{Egl, Frame},
};
use serde::Deserialize;

/// TAr.A00 observed execution and wait outcome.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wait {
    /// Worker reached the rendering branch.
    Ready,
    /// A0A blocked submission.
    Shutdown,
    /// Executor refused the task.
    Rejected,
    /// Worker saw shutdown on entry.
    Closed,
    /// Deadline elapsed before execution.
    Timeout,
    /// Caller interrupted before execution.
    Interrupted,
}

#[derive(Default)]
pub(super) struct State {
    // T12 writes the same T11.A0F (RoO) before each A00 call.
    pub(super) arguments: (i64, [i32; 5]),
    pub(super) started: bool,
    misses: i32,
}

impl State {
    pub(super) fn draw(&mut self, frame: Frame, calls: &mut Vec<Request>) -> i32 {
        let code = if !frame.initialized || matches!(frame.egl, Egl::Missing) {
            // TAr.run 0110..0126 increments T11.A01 before comparing with eight.
            self.misses = self.misses.wrapping_add(1);
            if self.misses < 8 { 0 } else { -6 }
        } else if frame.invalidated || !frame.window.valid() {
            -6
        } else {
            // RoO A05, A00, A01, A04, A02, A03 preserve T12 argument order.
            calls.push(Request::Render(self.arguments.0, self.arguments.1));
            self.misses = 0;
            if let Egl::Surface(ok) = frame.egl {
                calls.push(Request::Swap);
                if ok {
                    if !self.started {
                        self.started = true;
                        calls.push(Request::EngineStarted);
                    }
                    0
                } else {
                    -3
                }
            } else {
                // MX4.A01 throws before the A06 write. TAr still unparks the caller.
                calls.push(Request::NativeEglReleased);
                -8
            }
        };
        calls.push(Request::NativeResult(code));
        code
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Worker, reset::Window};
    use super::*;
    fn native(egl: Egl, wait: Wait, arg: i64) -> Action {
        Action::Native(
            arg,
            [1, 2, 3, 4, 5],
            wait,
            Frame {
                initialized: true,
                egl,
                invalidated: false,
                window: Window::Other,
            },
        )
    }
    #[test]
    fn grace_period_resets_on_render_before_swap() {
        let mut w = Worker::default();
        let missing = native(Egl::Missing, Wait::Ready, 1);
        for _ in 0..7 {
            assert_eq!(w.step(missing, false).native_code, Some(0));
        }
        assert_eq!(w.step(missing, false).native_code, Some(-6));
        assert_eq!(
            w.step(native(Egl::Surface(false), Wait::Ready, 2), false)
                .native_code,
            Some(-3)
        );
        assert_eq!(w.step(missing, false).native_code, Some(0));
    }
    #[test]
    fn queued_task_reads_reused_arguments_and_clear_rearms_callback() {
        let mut w = Worker::default();
        let draw = native(Egl::Surface(true), Wait::Ready, 2);
        assert_eq!(
            w.step(native(Egl::Surface(true), Wait::Timeout, 1), false)
                .native_code,
            Some(-8)
        );
        w.step(native(Egl::Missing, Wait::Rejected, 2), false);
        assert_eq!(
            w.step(Action::Drain(false), false).calls,
            [
                Request::Render(2, [1, 2, 3, 4, 5]),
                Request::Swap,
                Request::EngineStarted,
                Request::NativeResult(0)
            ]
        );
        assert!(!w.step(draw, false).calls.contains(&Request::EngineStarted));
        w.clear_started();
        assert!(w.step(draw, false).calls.contains(&Request::EngineStarted));
    }
}
