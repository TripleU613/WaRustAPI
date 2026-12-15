//! Android 2.26.43.72 TAr.run RoN branch and Seu.A02.
use super::{
    Request, Worker,
    reset::{Egl, Frame},
};
use crate::model::call_orientation::texture::Transform;

#[derive(Default)]
pub(super) struct State {
    // T12 writes T11.A0G before TAr.A00, even for rejected submissions.
    pub(super) arguments: (usize, [i32; 2]),
    // T11.A02 attempt count and A08 deferred texture update.
    pub(super) progress: Option<(i32, bool)>,
}

impl Worker {
    pub(super) fn draw_texture(&mut self, frame: Frame, turns: [i32; 2], calls: &mut Vec<Request>) {
        let (handle, args) = self.render.arguments;
        let Some(name) = self.cache.name(handle) else {
            return;
        };
        let (count, deferred) = self.render.progress.get_or_insert((0, false));
        *count = count.wrapping_add(1);
        *deferred = true;
        if !frame.initialized || matches!(frame.egl, Egl::Missing) {
            calls.push(Request::TextureNotReady);
        } else if frame.invalidated || !frame.window.valid() {
            calls.push(Request::TextureInvalidated);
        } else if name == 0 {
            calls.push(Request::TextureStale);
        } else {
            // Seu.A02 updates the image and applies the observed holder turns.
            calls.push(Request::UpdateTexture);
            calls.push(Request::RenderTexture(name, args, Transform::new(turns)));
            // TAr.run 00ae clears A08 before T11.A00, including failed swaps.
            *deferred = false;
            if let Egl::Surface(ok) = frame.egl {
                calls.push(Request::Swap);
                if !ok {
                    calls.push(Request::TextureSwapFailed);
                } else if !self.native.started {
                    // T11.A09 is shared with RoO.
                    self.native.started = true;
                    calls.push(Request::EngineStarted);
                }
            } else {
                calls.push(Request::TextureEglReleased);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Completion, Submission, native::Wait, reset::Window};
    use super::*;
    fn frame(ok: bool) -> Frame {
        Frame {
            initialized: true,
            invalidated: false,
            window: Window::Other,
            egl: Egl::Surface(ok),
        }
    }
    #[test]
    fn released_holder_keeps_update_pending() {
        let mut w = Worker::default();
        w.step(Action::Create(Completion::Ready(5)), false);
        w.step(Action::Release(0, Submission::Accepted), false);
        let result = w.step(
            Action::Render(0, [1, 2], Wait::Ready, frame(true), [0, 0]),
            false,
        );
        assert_eq!(result.texture_progress, Some((1, true)));
        assert!(result.calls.ends_with(&[Request::TextureStale]));
    }
    #[test]
    fn failed_swap_clears_deferred_before_shared_first_success() {
        let mut w = Worker::default();
        w.step(Action::Create(Completion::Ready(5)), false);
        let draw = |ok| Action::Render(0, [1, 2], Wait::Ready, frame(ok), [1, 2]);
        let result = w.step(draw(false), false);
        assert_eq!(result.texture_progress, Some((1, false)));
        assert_eq!(
            result.calls,
            [
                Request::UpdateTexture,
                Request::RenderTexture(5, [1, 2], Transform::new([1, 2])),
                Request::Swap,
                Request::TextureSwapFailed
            ]
        );
        assert!(
            w.step(draw(true), false)
                .calls
                .contains(&Request::EngineStarted)
        );
        assert!(
            !w.step(Action::Native(1, [0; 5], Wait::Ready, frame(true)), false)
                .calls
                .contains(&Request::EngineStarted)
        );
    }
}
