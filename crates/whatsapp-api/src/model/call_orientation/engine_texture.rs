//! Android 2.26.43.72 T12.A05 primary engine and T11.A06 texture cache.
use super::super::{egl_surface::Request, holder::Holders};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
/// T11.A06 worker-side surface binding.
#[path = "engine_bind.rs"]
pub mod bind;
#[path = "engine_cleanup.rs"]
mod cleanup;
/// Lazy EGL construction on T11.
#[path = "engine_context.rs"]
pub mod context;
/// Native frame submissions on the same primary worker.
#[path = "engine_native.rs"]
pub mod native;
/// Worker-side black-screen reset conditions.
#[path = "engine_reset.rs"]
pub mod reset;
#[path = "engine_settings.rs"]
mod settings;
/// Primary surface resize and removal.
#[path = "engine_unbind.rs"]
pub mod unbind;

/// Observations at submission or at the GL worker.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Supply driver observations for the next MX4 construction.
    Context(context::Driver),
    /// T11.Ca9 target, size, submission and draw observations.
    Resize(u32, [i32; 2], Submission, unbind::Draw),
    /// T11.CuK or CuL with the target surface.
    Unbind(u32, unbind::Mode),
    /// T11.ADm target, submission, initial observations and accepted retry if any.
    Bind(u32, Submission, bind::Attempt, Option<bind::Attempt>),
    /// T12.renderTexture holder, arguments, wait, worker snapshot and Seu turns.
    Render(usize, [i32; 2], native::Wait, reset::Frame, [i32; 2]),
    /// T12.renderNativeFrame arguments, wait outcome and worker state.
    Native(i64, [i32; 5], native::Wait, reset::Frame),
    /// T12.resetBlackScreen with a worker-time snapshot.
    Reset(Submission, reset::Frame),
    /// Synchronous call with observed executor outcome.
    Create(Completion),
    /// Zero-based holder ordinal and submission result.
    Release(usize, Submission),
    /// Deliver one outstanding task, with observed executor shutdown flag.
    Drain(bool),
}

/// T11.A07 executor status.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Submission {
    /// Executor already shut down.
    Shutdown,
    /// Rejected by execute.
    Rejected,
    /// Accepted for later execution.
    Accepted,
}

/// T11.A01 outcome. GL names are used only on cache misses.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Completion {
    /// Executor already shut down.
    Shutdown,
    /// Rejected by submit.
    Rejected,
    /// Future completed.
    Ready(i32),
    /// Timeout before the worker ran.
    Timeout(i32),
    /// Interrupted before the worker ran.
    Interrupted(i32),
    /// No successful worker result observed.
    ExecutionFailure,
    /// Cancelled before execution.
    Cancelled,
}

#[path = "engine_render.rs"]
mod render;

enum Task {
    Cleanup,
    Settings(super::State),
    Resize(u32, [i32; 2], unbind::Draw),
    Unbind(u32, bool),
    Bind(u32, bind::Attempt, Option<bind::Attempt>, bool),
    Render(reset::Frame, [i32; 2]),
    Native(reset::Frame),
    Clear,
    Reset(reset::Frame),
    Release(usize),
    Acquire(i32),
}

#[derive(Default)]
pub(super) struct Worker {
    context: bool,
    inputs: VecDeque<context::Driver>,
    attempts: Vec<context::Attempt>,
    cleanup: Option<cleanup::Status>,
    settings: Option<super::State>,
    binding: bind::State,
    render: render::State,
    native: native::State,
    cache: Holders,
    tasks: VecDeque<Task>,
}

/// Observable effects. A null returned handle also covers void operations.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    contexts: Vec<context::Attempt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cleanup: Option<cleanup::Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    texture_progress: Option<(i32, bool)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reset_code: Option<i32>,
    wait_limit_ms: Option<u32>,
    returned: Option<usize>,
    cached: Option<usize>,
    pending: usize,
    pub(super) calls: Vec<Request>,
}

impl Worker {
    pub(super) fn clear_started(&mut self) {
        self.tasks.push_back(Task::Clear);
    }
    fn run_one(&mut self, closed: bool, calls: &mut Vec<Request>) -> Option<i32> {
        let next = self.tasks.pop_front();
        // TAx case 20 and TAr.run prepare MX4 via T11.A04. TC2.call does not.
        if !closed
            && !matches!(
                next,
                None | Some(Task::Acquire(_) | Task::Unbind(_, true) | Task::Cleanup)
            )
        {
            self.prepare_context();
        }
        match next {
            Some(Task::Cleanup) => self.cleanup(calls),
            Some(Task::Settings(state)) if !closed => self.apply_settings(state, calls),
            Some(Task::Resize(id, size, draw)) if !closed => self.resize(id, size, draw, calls),
            Some(Task::Unbind(id, sync)) if sync || !closed => self.unbind(id, calls),
            Some(Task::Bind(id, attempt, retry, first)) if !closed => {
                self.bind(id, attempt, retry, first, calls)
            }
            Some(Task::Render(frame, turns)) if !closed => {
                self.draw_texture(self.guard_frame(frame), turns, calls)
            }
            Some(Task::Clear) if !closed => self.native.started = false,
            Some(Task::Native(frame)) if !closed => {
                return Some(self.native.draw(self.guard_frame(frame), calls));
            }
            Some(Task::Reset(frame)) if !closed => self.guard_frame(frame).draw(calls),
            // TC2.call case 32 invokes TCz directly, without TAx's second check.
            Some(Task::Acquire(id)) => {
                self.cache.acquire(id, calls);
            }
            // TAx.run case 20 rechecks A0A. TD3.invoke case 20 compares objects.
            Some(Task::Release(h)) if !closed && self.cache.cached_handle() == Some(h) => {
                self.cache.dispose(h, calls);
            }
            _ => {}
        }
        None
    }
    // TAr.A00 uses the same deadline and completion flag for both reusable tasks.
    fn dispatch(
        &mut self,
        task: Task,
        wait: native::Wait,
        released: bool,
        calls: &mut Vec<Request>,
        code: &mut Option<i32>,
    ) -> Option<u32> {
        use native::Wait;
        if released || matches!(wait, Wait::Rejected | Wait::Shutdown) {
            return None;
        }
        if matches!(wait, Wait::Timeout | Wait::Interrupted) {
            self.tasks.push_back(task);
        } else {
            for _ in 0..self.tasks.len() {
                self.run_one(false, calls);
            }
            if matches!(wait, Wait::Ready) {
                self.tasks.push_front(task);
                *code = self.run_one(false, calls);
            }
        }
        Some(5000)
    }
    pub(super) fn step(&mut self, action: Action, released: bool) -> Outcome {
        let mut calls = Vec::new();
        let mut wait_limit_ms = None;
        let mut returned = None;
        let mut native_code = None;
        match action {
            Action::Context(driver) => {
                if !released && !self.context {
                    self.inputs.push_back(driver);
                }
            }
            Action::Bind(id, submission, attempt, retry) => {
                if !released && !matches!(submission, Submission::Shutdown) {
                    self.binding.desired = Some(id);
                    if matches!(submission, Submission::Accepted) {
                        self.tasks.push_back(Task::Bind(id, attempt, retry, true));
                    }
                }
            }
            Action::Native(pointer, args, wait, frame) => {
                self.native.arguments = (pointer, args);
                native_code = Some(-8);
                wait_limit_ms = self.dispatch(
                    Task::Native(frame),
                    wait,
                    released,
                    &mut calls,
                    &mut native_code,
                );
            }
            Action::Render(handle, args, wait, frame, turns) => {
                self.render.arguments = (handle, args);
                wait_limit_ms = self.dispatch(
                    Task::Render(frame, turns),
                    wait,
                    released,
                    &mut calls,
                    &mut native_code,
                );
            }
            Action::Drain(shutdown) => {
                self.run_one(released || shutdown, &mut calls);
            }
            _ if released => {}
            Action::Resize(id, size, Submission::Accepted, draw) => {
                self.tasks.push_back(Task::Resize(id, size, draw))
            }
            Action::Resize(..) => {}
            Action::Unbind(id, mode) => wait_limit_ms = self.remove_surface(id, mode, &mut calls),
            Action::Reset(Submission::Accepted, frame) => self.tasks.push_back(Task::Reset(frame)),
            Action::Reset(..) => {}
            Action::Release(h, Submission::Accepted) => {
                if self.cache.name(h).is_some() {
                    self.tasks.push_back(Task::Release(h));
                }
            }
            Action::Release(..) | Action::Create(Completion::Rejected | Completion::Shutdown) => {}
            Action::Create(completion) => {
                // T11.A01 Future.get(0x1388, MILLISECONDS) does not cancel on timeout.
                wait_limit_ms = Some(5000);
                match completion {
                    Completion::Ready(id) => {
                        // A completed synchronous submission follows earlier worker jobs.
                        for _ in 0..self.tasks.len() {
                            self.run_one(false, &mut calls);
                        }
                        // TCz.invoke case 12 reuses A06, otherwise stores Seu.A00.
                        returned = self.cache.acquire(id, &mut calls);
                    }
                    Completion::Timeout(id) | Completion::Interrupted(id) => {
                        self.tasks.push_back(Task::Acquire(id))
                    }
                    _ => {}
                }
            }
        }
        Outcome {
            contexts: std::mem::take(&mut self.attempts),
            cleanup: self.cleanup,
            texture_progress: self.render.progress,
            native_code,
            // T12.resetBlackScreen returns zero even when A07 skips submission.
            reset_code: matches!(action, Action::Reset(..)).then_some(0),
            wait_limit_ms,
            returned,
            cached: self.cache.cached_handle(),
            pending: self.tasks.len(),
            calls,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_release_cannot_delete_recycled_gl_name() {
        let mut w = Worker::default();
        let create = Action::Create(Completion::Ready(7));
        let release = Action::Release(0, Submission::Accepted);
        assert_eq!(w.step(create, false).returned, Some(0));
        assert_eq!(w.step(release, false).pending, 1);
        let replacement = w.step(create, false);
        assert_eq!(replacement.returned, Some(1));
        assert!(
            replacement
                .calls
                .starts_with(&[Request::ReleaseSurfaceTexture, Request::DeleteTexture(7)])
        );
        w.step(release, false);
        let stale = w.step(Action::Drain(false), false);
        assert_eq!(stale.cached, Some(1));
        assert!(stale.calls.is_empty());
    }
    #[test]
    fn late_create_survives_timeout_but_release_rechecks_shutdown() {
        let mut w = Worker::default();
        let late = w.step(Action::Create(Completion::Timeout(9)), false);
        assert_eq!(
            (late.wait_limit_ms, late.returned, late.pending),
            (Some(5000), None, 1)
        );
        assert_eq!(w.step(Action::Drain(false), false).cached, Some(0));
        assert!(
            w.step(Action::Create(Completion::Ready(5)), false)
                .calls
                .is_empty()
        );
        w.step(Action::Release(0, Submission::Accepted), false);
        assert_eq!(w.step(Action::Drain(false), true).cached, Some(0));
    }
}
