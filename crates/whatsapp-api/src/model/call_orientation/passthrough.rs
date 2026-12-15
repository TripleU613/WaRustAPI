//! Android 2.26.43.72 TAx.run case 19 and RQQ message 10.
use super::super::listeners::Event;
use super::{Handles, Request, ResultCode, window_messages::Callback, window_setup::Setup};
use serde::Deserialize;

/// Main-thread observations for one posted manager change.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Delivery {
    /// Fallback A0E when setup has not established readiness.
    pub ready: bool,
    /// A03 accepted the validity query.
    pub checked: bool,
    /// A02 accepted TC2 case 25.
    pub removed: bool,
    /// EGL detach succeeded.
    pub detach: bool,
    /// CKg input for a null manager with a surviving window.
    pub restore: Option<Setup>,
    /// Message 1 submission after CKg.
    pub resized: bool,
}

impl Handles {
    pub(super) fn handoff(&mut self, input: Delivery, calls: &mut Vec<Request>) -> ResultCode {
        let Some(Callback::Manager(id)) = self.messages.callbacks.front().copied() else {
            return ResultCode::MissingDelivery;
        };
        let registry = &mut self.counters.registry;
        // TAx 0908..0918 compares references before touching the EGL surface.
        if self.port_released || (registry.manager == id && registry.delegate == id.is_some()) {
            self.messages.callbacks.pop_front();
            return ResultCode::Ok;
        }
        let window = registry.window;
        let (w, h) = registry.dimensions;
        if id.is_none() && window.is_some() && input.restore.map(|s| s.id) != window {
            return ResultCode::MissingDelivery;
        }
        // TAx 0920 invokes hasValidSurface on attach. Restoration enters CKg.
        // Leave the callback intact until the earlier render turns are supplied.
        let waits = if id.is_some() {
            input.checked
        } else {
            window.is_some() && input.restore.is_some_and(|s| s.setup_posted == Some(true))
        };
        if waits && !registry.pending.is_empty() {
            return ResultCode::MissingDelivery;
        }
        self.messages.callbacks.pop_front();
        registry.manager = id;
        registry.delegate = id.is_some();
        calls.push(Request::SetManager(id));
        if id.is_some() {
            // TAx runs on the main handler. Both calls cross to the render handler.
            let removal = super::surface_queries::Removal {
                ready: input.ready,
                inline: false,
                checked: input.checked,
                removed: input.removed,
                detach: input.detach,
            };
            match self.remove_valid_surface(removal, calls) {
                Err(code) => return code,
                Ok(true) => {
                    if let Some(key) = window {
                        calls.push(Request::DelegateSize(key, w, h));
                    }
                }
                Ok(false) => {}
            }
            // 0928 jumps to A04 even when hasValidSurface returned false.
            self.counters.notify(calls);
        } else if let Some(setup) = input.restore.filter(|_| window.is_some()) {
            // TAx 0986..099a reuses the live weak referent and cached size.
            self.setup(setup, calls);
            self.counters
                .listener(Event::SizePost(setup.id, w, h, input.resized), false, calls);
        }
        ResultCode::Ok
    }
}

#[cfg(test)]
mod tests {
    use super::super::Operation;
    use super::super::window_messages::Event as Message;
    use super::*;
    #[test]
    fn posted_manager_uses_current_dimensions_and_preserves_callback_order() {
        let mut state = Handles {
            surface: true,
            ..Default::default()
        };
        let mut calls = Vec::new();
        state.apply(
            Operation::Listener(Event::Available(1, 0, false, false)),
            &mut calls,
        );
        for id in [3, 4] {
            state.apply(
                Operation::WindowMessage(Message::Manager(Some(id), true)),
                &mut calls,
            );
        }
        state.apply(
            Operation::WindowMessage(Message::Dispatch(false, false, true)),
            &mut calls,
        );
        state.apply(
            Operation::Listener(Event::SizePost(1, 23, 42, false)),
            &mut calls,
        );
        assert_eq!(
            state.apply(Operation::WindowMessage(Message::Callback), &mut calls),
            ResultCode::MissingDelivery
        );
        calls.clear();
        state.handoff(
            Delivery {
                ready: true,
                checked: true,
                removed: true,
                detach: true,
                ..Default::default()
            },
            &mut calls,
        );
        assert_eq!(
            calls,
            [
                Request::SetManager(Some(4)),
                Request::Post,
                Request::Post,
                Request::Detach,
                Request::Destroy,
                Request::DelegateSize(1, 23, 42),
                Request::NotifyStarted
            ]
        );
        assert!(!state.surface);
    }
    #[test]
    fn release_and_same_manager_skip_callbacks() {
        let mut state = Handles::default();
        let mut calls = Vec::new();
        for id in [Some(1), Some(1), None] {
            state.port_released = id.is_none();
            state.messages.callbacks.push_back(Callback::Manager(id));
            state.handoff(Delivery::default(), &mut calls);
        }
        assert_eq!(
            calls,
            [
                Request::SetManager(Some(1)),
                Request::Post,
                Request::NotifyStarted
            ]
        );
    }

    #[test]
    fn deferred_handoff_preserves_identity_until_render_work_finishes() {
        let mut state = Handles::default();
        let mut calls = Vec::new();
        state
            .messages
            .callbacks
            .push_back(Callback::Manager(Some(8)));
        state.apply(Operation::Texture([1, 2], true), &mut calls);
        let input = Delivery {
            checked: true,
            ..Default::default()
        };
        assert_eq!(
            state.handoff(input, &mut calls),
            ResultCode::MissingDelivery
        );
        assert!(calls.is_empty());
        assert!(!state.counters.registry.delegate);
        state.apply(Operation::Texture([1, 2], false), &mut calls);
        assert_eq!(state.handoff(input, &mut calls), ResultCode::Ok);
        assert_eq!(state.counters.registry.manager, Some(8));
        assert!(state.messages.callbacks.is_empty());
    }
}
