//! Android 2.26.43.72 T11.ADm and A06, TD3.invoke cases 23 and 22.
use super::{Request, Task, Worker, reset::Window};
use serde::Deserialize;

/// Observed driver boundary for one attempt after the initial validity check.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Driver {
    Lost,
    CreateFailed,
    BindFailed,
    InitFailed,
    Ready,
}

/// Values observed when T11.A06 executes.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Attempt {
    pub(in super::super) window: Window,
    driver: Driver,
    #[serde(default)]
    pub(super) size: [i32; 2],
    scale: Option<i32>,
    prewarm: Option<i32>,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) desired: Option<u32>,
    pub(super) invalidated: bool,
    pub(super) bound: Option<u32>,
    pub(super) size: [i32; 2],
    pub(super) initialized: bool,
    pub(super) surface: bool,
}

impl Worker {
    pub(super) fn bind(
        &mut self,
        id: u32,
        a: Attempt,
        retry: Option<Attempt>,
        first: bool,
        calls: &mut Vec<Request>,
    ) {
        // A0N can change after submission. An obsolete task must not detach A07.
        if self.binding.desired != Some(id) || !a.window.valid() {
            return;
        }
        if self.binding.bound.is_some_and(|old| old != id) {
            self.detach(calls);
            self.binding.bound = None;
        }
        if !self.create_window(a, calls) {
            if first {
                calls.push(Request::RetryBind);
                if let Some(next) = retry {
                    self.tasks.push_back(Task::Bind(id, next, None, false));
                }
            }
            return;
        }
        self.binding.bound = Some(id);
        self.binding.invalidated = false;
        self.native.started = false;
        self.render.progress = Some((0, false));
        // A06 01e8..025a queries EGL_WIDTH and EGL_HEIGHT, ignoring zero sizes.
        let [w, h] = a.size;
        let changed = self.context && w > 0 && h > 0 && a.size != self.binding.size;
        if changed {
            self.binding.size = a.size;
            calls.push(Request::SetWindow(0, 0, w, h));
        }
        if let Some(name) = a.prewarm
            && !self.cache.has_cached()
        {
            self.cache.acquire(name, calls);
        }
        calls.push(Request::EngineBound(id));
        if changed {
            calls.push(Request::EngineSize(w, h));
        }
    }

    pub(super) fn detach(&mut self, calls: &mut Vec<Request>) {
        // T11.A05: MX4.A03 before A06.
        if std::mem::take(&mut self.binding.surface) {
            calls.extend([Request::Detach, Request::Destroy]);
        }
    }

    fn create_window(&mut self, a: Attempt, calls: &mut Vec<Request>) -> bool {
        // T11.A06 checks validity again after detaching the old surface.
        if matches!(a.driver, Driver::Lost)
            || self.binding.surface
            || matches!(a.window, Window::Other)
        {
            return false;
        }
        // A06 00aa and 00d6 skip MX4 calls on null but still reach Tbe.init.
        if self.context {
            calls.push(Request::Create);
            if matches!(a.driver, Driver::CreateFailed) {
                return false;
            }
            self.binding.surface = true;
            calls.push(Request::Bind);
            if matches!(a.driver, Driver::BindFailed) {
                return false;
            }
        }
        if let Some((_, pending)) = &mut self.render.progress
            && std::mem::take(pending)
            && self.cache.has_cached()
        {
            calls.push(Request::UpdateTexture);
        }
        if !self.binding.initialized {
            // T11.A06 013a: 0x3d and SjQ.A01 (zero for null settings).
            calls.push(Request::EngineInit(
                61,
                self.settings.map(|s| s.scale).or(a.scale).unwrap_or(0),
            ));
            if matches!(a.driver, Driver::InitFailed) {
                calls.push(Request::ReleaseRenderer);
                self.detach(calls);
                return false;
            }
            self.binding.initialized = true;
            // T11.<clinit> A0R, raw binary32 array at 0x74.
            calls.push(Request::BackgroundBits([
                0x3d20a0a1, 0x3d808081, 0x3da0a0a1, 0x3f800000,
            ]));
            if self.settings.is_some() || a.scale.is_some() {
                calls.push(Request::ReplaySettings);
                self.replay_settings(calls);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Submission};
    use super::*;
    fn attempt(driver: Driver) -> Attempt {
        Attempt {
            window: Window::Surface(true),
            driver,
            size: [320, 240],
            scale: Some(2),
            prewarm: Some(7),
        }
    }
    fn submit(w: &mut Worker, id: u32, d: Driver) {
        w.step(
            Action::Bind(
                id,
                Submission::Accepted,
                attempt(d),
                Some(attempt(Driver::Ready)),
            ),
            false,
        );
    }
    #[test]
    fn failed_init_releases_before_retry_and_success_prewarm() {
        let mut w = Worker::default();
        submit(&mut w, 1, Driver::InitFailed);
        let out = w.step(Action::Drain(false), false);
        assert_eq!(
            out.calls,
            [
                Request::Create,
                Request::Bind,
                Request::EngineInit(61, 2),
                Request::ReleaseRenderer,
                Request::Detach,
                Request::Destroy,
                Request::RetryBind
            ]
        );
        let out = w.step(Action::Drain(false), false);
        assert_eq!(out.cached, Some(0));
        assert!(
            out.calls
                .ends_with(&[Request::EngineBound(1), Request::EngineSize(320, 240)])
        );
    }
    #[test]
    fn stale_job_skips_and_replacement_reuses_renderer() {
        let mut w = Worker::default();
        submit(&mut w, 1, Driver::Ready);
        submit(&mut w, 2, Driver::Ready);
        assert!(w.step(Action::Drain(false), false).calls.is_empty());
        w.step(Action::Drain(false), false);
        submit(&mut w, 3, Driver::Ready);
        assert_eq!(
            w.step(Action::Drain(false), false).calls,
            [
                Request::Detach,
                Request::Destroy,
                Request::Create,
                Request::Bind,
                Request::EngineBound(3)
            ]
        );
    }
}
