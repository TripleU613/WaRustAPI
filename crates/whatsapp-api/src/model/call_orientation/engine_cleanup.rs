//! Android 2.26.43.72 T12.release and TB2.run case 10.
use super::{Request, Task, Worker};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Rejected,
    Queued,
    Complete,
}

impl Worker {
    pub(in super::super) fn cleaned(&self) -> bool {
        self.cleanup == Some(Status::Complete)
    }

    pub(in super::super) fn schedule_cleanup(&mut self, accepted: bool) {
        // T12.release wins A0J only once, including when execute rejects TB2.
        if self.cleanup.is_some() {
            return;
        }
        self.binding.invalidated = true;
        self.cleanup = Some(if accepted {
            self.tasks.push_back(Task::Cleanup);
            Status::Queued
        } else {
            Status::Rejected
        });
    }

    pub(super) fn cleanup(&mut self, calls: &mut Vec<Request>) {
        // TB2 0d7e..0dbc clears A06 then releases Tbe only on true -> false.
        if let Some(handle) = self.cache.cached_handle() {
            self.cache.dispose(handle, calls);
        }
        if std::mem::take(&mut self.binding.initialized) {
            calls.push(Request::ReleaseRenderer);
        }
        // T11.A05 drops an attached surface. MX4.A05 then calls A06 (now
        // no surface), A03 (detach again), and tears down the context.
        self.detach(calls);
        if std::mem::take(&mut self.context) {
            calls.extend([
                Request::Detach,
                Request::DestroyContext,
                Request::ReleaseThread,
                Request::Terminate,
            ]);
        }
        self.cleanup = Some(Status::Complete);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Completion};
    use super::*;
    #[test]
    fn cleanup_follows_late_create_and_skips_closed_jobs() {
        let mut w = Worker::default();
        w.clear_started();
        w.step(Action::Create(Completion::Timeout(17)), false);
        w.schedule_cleanup(true);
        w.schedule_cleanup(true);
        let drain = Action::Drain(true);
        assert_eq!(w.step(drain, true).pending, 2);
        assert_eq!(w.step(drain, true).cached, Some(0));
        let result = w.step(drain, true);
        assert_eq!(
            result.calls,
            [Request::ReleaseSurfaceTexture, Request::DeleteTexture(17)]
        );
        assert_eq!(result.cached, None);
        assert_eq!(result.cleanup, Some(Status::Complete));
        assert_eq!(result.pending, 0);
    }
    #[test]
    fn attached_surface_is_destroyed_once_before_context_teardown() {
        let mut w = Worker {
            context: true,
            ..Worker::default()
        };
        w.binding.initialized = true;
        w.binding.surface = true;
        w.schedule_cleanup(true);
        assert_eq!(
            w.step(Action::Drain(true), true).calls,
            [
                Request::ReleaseRenderer,
                Request::Detach,
                Request::Destroy,
                Request::Detach,
                Request::DestroyContext,
                Request::ReleaseThread,
                Request::Terminate
            ]
        );
        assert!(!w.binding.initialized && !w.binding.surface && !w.context);
    }
    #[test]
    fn rejected_cleanup_is_not_resubmitted() {
        let mut w = Worker::default();
        w.step(Action::Create(Completion::Ready(8)), false);
        w.schedule_cleanup(false);
        w.schedule_cleanup(true);
        let out = w.step(Action::Drain(true), true);
        assert_eq!(out.cleanup, Some(Status::Rejected));
        assert_eq!(out.cached, Some(0));
        assert!(out.calls.is_empty());
    }
}
