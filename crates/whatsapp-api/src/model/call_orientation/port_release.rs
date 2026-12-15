//! Android 2.26.43.72 T13.release, TC2 case 31 and RQQ messages 6 and 7.
use super::{
    egl_surface::{Request, ResultCode},
    texture::{Delivery, Queue},
};
use serde::Deserialize;

/// Snapshot at release. The enclosing factory supplies the A0F queue policy.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shutdown {
    /// A08 before release.
    pub connected: bool,
    /// Whether the release message was accepted.
    pub holder_posted: bool,
    /// Calling from the handler thread.
    pub inline: bool,
    /// Whether the cleanup callable was accepted when off-thread.
    pub cleanup_posted: bool,
    /// Results of A03 and the nested A05 detach.
    pub detach: [bool; 2],
    /// Required when a retained frame precedes a posted cleanup.
    pub pending: Option<Delivery>,
}

impl Shutdown {
    pub(super) fn prepare(
        self,
        safe: bool,
        queue: &mut Queue,
        surface: bool,
        callbacks: &mut std::collections::VecDeque<super::egl_surface::window_messages::Callback>,
        calls: &mut Vec<Request>,
    ) -> bool {
        calls.push(Request::ClearListeners);
        if self.connected {
            calls.push(Request::Disconnect);
        }
        // T13.release 002c..0062: replace message 7 even after setting A0O.
        if !safe {
            calls.push(Request::ClearMessages);
            queue.cancel_frame();
        }
        queue.release_cached(self.holder_posted);
        calls.push(Request::QueueRelease(self.holder_posted));
        if self.inline {
            return true;
        }
        calls.push(Request::Post);
        if !self.cleanup_posted {
            return false;
        }
        // A03 waits for TC2. Earlier accepted work on the same handler runs first.
        if let Some(input) = self.pending {
            let result = queue.deliver(input, surface, callbacks, calls);
            if let ResultCode::TextureDiagnostic(code) = result {
                calls.push(Request::PendingDiagnostic(code));
            }
        }
        queue.drain_release(calls);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_orientation::{
        egl_surface::{Operation, project},
        holder::Action,
        native_frame::Dispatch,
    };
    #[test]
    fn off_thread_release_drains_cached_holder_before_renderer() {
        let dispatch = Dispatch {
            inline: true,
            posted: false,
            port_released: false,
        };
        let shutdown = Shutdown {
            connected: true,
            holder_posted: true,
            inline: false,
            cleanup_posted: true,
            detach: [true, true],
            pending: None,
        };
        let steps = project(
            &[
                Operation::Holder(Action::Create(17, dispatch)),
                Operation::PortRelease(shutdown),
                Operation::Holder(Action::Create(18, dispatch)),
            ],
            true,
            false,
            Default::default(),
        );
        assert_eq!(
            steps[1].requests,
            [
                Request::ClearListeners,
                Request::Disconnect,
                Request::ClearMessages,
                Request::QueueRelease(true),
                Request::Post,
                Request::ReleaseSurfaceTexture,
                Request::DeleteTexture(17),
                Request::ReleaseRenderer,
                Request::Detach,
                Request::Detach,
                Request::DestroyContext,
                Request::ReleaseThread,
                Request::Terminate,
                Request::Quit(false)
            ]
        );
        assert!(steps[1].released);
        assert_eq!(steps[2].result, ResultCode::Holder(None));
    }
}
