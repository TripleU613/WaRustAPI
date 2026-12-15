//! Android 2.26.43.72 TCz.invoke case 11 on the primary GL worker.
use super::Request;
use serde::Deserialize;

/// T11.A07 object observed when drawing.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Window {
    /// Null reference.
    Missing,
    /// Surface.isValid result.
    Surface(bool),
    /// SDK level and SurfaceTexture.isReleased result.
    Texture(i32, bool),
    /// Other non-null Java object.
    Other,
}

impl Window {
    pub(super) fn valid(self) -> bool {
        match self {
            Self::Missing => false,
            Self::Other => true,
            Self::Surface(valid) => valid,
            // T11.A0B calls SAG.A00 only from SDK 26 (00c.A02).
            Self::Texture(sdk, released) => sdk < 26 || !released,
        }
    }
}

/// T11.A04 state after worker preparation.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Egl {
    /// Null MX4 or EGL_NO_SURFACE.
    Missing,
    /// Surface present but MX4.A01 detects missing display, context or config.
    Released,
    /// Present and usable, with observed eglSwapBuffers result.
    Surface(bool),
}

/// Worker observations after TAx.run calls T11.A04.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Frame {
    pub(super) initialized: bool,
    pub(super) egl: Egl,
    pub(super) invalidated: bool,
    pub(super) window: Window,
}

impl Frame {
    pub(super) fn draw(self, calls: &mut Vec<Request>) {
        // T11.A09 checks EGL surface and A0I before T11.A08 checks A0K and A07.
        if !self.initialized || matches!(self.egl, Egl::Missing) {
            calls.push(Request::ResetNotReady);
        } else if self.invalidated || !self.window.valid() {
            calls.push(Request::ResetInvalidated);
        } else {
            // T11.<clinit> A0P = [0,0,0,1]. RNG.A1E clears GL_COLOR_BUFFER_BIT.
            calls.push(Request::ClearWindow(true));
            if let Egl::Surface(ok) = self.egl {
                calls.push(Request::Swap);
                // T11.A00 maps false to -3. A08 ignores the return.
                calls.push(Request::ResetSwapResult(if ok { 0 } else { -3 }));
            } else {
                calls.push(Request::ResetEglReleased);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Submission, Worker};
    use super::*;
    fn reset(window: Window) -> Action {
        Action::Reset(
            Submission::Accepted,
            Frame {
                initialized: true,
                egl: Egl::Surface(false),
                invalidated: false,
                window,
            },
        )
    }
    #[test]
    fn worker_checks_sdk_and_discards_failed_swap() {
        let mut w = Worker::default();
        for sdk in [25, 26] {
            let submission = w.step(reset(Window::Texture(sdk, true)), false);
            assert_eq!(submission.reset_code, Some(0));
            assert!(submission.calls.is_empty());
        }
        assert_eq!(
            w.step(Action::Drain(false), false).calls,
            [
                Request::ClearWindow(true),
                Request::Swap,
                Request::ResetSwapResult(-3)
            ]
        );
        assert_eq!(
            w.step(Action::Drain(false), false).calls,
            [Request::ResetInvalidated]
        );
    }
    #[test]
    fn release_before_or_after_submission_suppresses_draw() {
        let mut w = Worker::default();
        let action = reset(Window::Other);
        assert_eq!(w.step(action, true).reset_code, Some(0));
        assert_eq!(w.step(action, false).pending, 1);
        let out = w.step(Action::Drain(false), true);
        assert!(out.calls.is_empty());
        assert_eq!(out.pending, 0);
    }
}
