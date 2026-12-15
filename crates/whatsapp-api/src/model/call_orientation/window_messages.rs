//! Android 2.26.43.72 RQQ messages 1, 2, 3, 8 and 10 plus TA1 case 1.
use super::{Handles, Request, ResultCode};
use serde::Deserialize;
use std::collections::VecDeque;

/// Explicit render and callback handler turns.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// Run TB2 case 8 with the generated GL texture name if allocation is needed.
    PreviewTexture(i32),
    /// Nullable manager ordinal and message 10 acceptance.
    Manager(Option<u32>, bool),
    /// Run the next TAx callback with explicit handler outcomes.
    Handoff(super::passthrough::Delivery),
    /// Scale type, optional setScaleTypeForVR write, fallback initialization and post acceptance.
    Scale(i32, Option<bool>, bool, bool),
    /// T13.BrE delegates to setCornerRadius. Raw float bits and handler acceptance.
    RadiusBits(u32, bool),
    /// T13.shouldDrawBlackColorPreRender.
    Black(bool),
    /// Dispatch the next window message. Inputs are fallback readiness,
    /// setBackgroundColor result and main-handler post acceptance.
    Dispatch(bool, bool, bool),
    /// Run one accepted TA1 callback.
    Callback,
}

#[derive(Default)]
pub(super) struct Messages {
    pub(super) black: bool,
    pub(super) vr: Option<bool>,
    pub(super) callbacks: VecDeque<Callback>,
}

#[derive(Clone, Copy)]
pub(in crate::model::call_orientation) enum Callback {
    Started,
    Size(i32, i32),
    Manager(Option<u32>),
}
pub(in crate::model::call_orientation) enum Pending {
    Texture,
    Release,
    Preview,
    Manager(Option<u32>),
    Size(i32, i32),
    Scale(i32),
    Radius(u32),
    Background,
}
impl Handles {
    pub(super) fn window_message(&mut self, event: Event, calls: &mut Vec<Request>) -> ResultCode {
        match event {
            Event::PreviewTexture(name) => {
                use super::super::{holder::Action, native_frame::Dispatch};
                let pending = &mut self.counters.registry.pending;
                if !matches!(pending.front(), Some(Pending::Preview)) {
                    return ResultCode::MissingDelivery;
                }
                pending.pop_front();
                // TB2.run 0de6..0df4 is already on the render thread. It discards the holder.
                let dispatch = Dispatch {
                    port_released: self.port_released,
                    inline: true,
                    posted: false,
                };
                self.textures.holder(Action::Create(name, dispatch), calls);
            }
            Event::Scale(value, vr, ready, posted) => {
                // T13.setScaleTypeForVR writes A06 before entering setScaleType.
                if vr.is_some() {
                    self.messages.vr = vr;
                }
                // Both early exits precede removeMessages(2), preserving older work.
                if self.flags.flag_103e || self.messages.vr.unwrap_or(false) {
                    return ResultCode::Scale(0);
                }
                if !self.initialized.unwrap_or(ready) {
                    return ResultCode::Scale(-6);
                }
                calls.push(Request::QueueScale(value));
                self.counters
                    .registry
                    .enqueue(Pending::Scale(value), posted);
                // Unlike the radius setter, setScaleType returns T13.A00's result.
                return ResultCode::Scale(if posted { 0 } else { -100 });
            }
            Event::RadiusBits(bits, posted) => {
                calls.push(Request::QueueRadiusBits(bits));
                // T13.setCornerRadius discards A00's return code, including -100.
                self.counters
                    .registry
                    .enqueue(Pending::Radius(bits), posted);
            }
            Event::Black(value) => self.messages.black = value,
            Event::Manager(id, posted) => {
                calls.push(Request::QueueManager(id));
                self.counters.registry.enqueue(Pending::Manager(id), posted);
            }
            Event::Handoff(input) => return self.handoff(input, calls),
            Event::Callback => match self.messages.callbacks.front().copied() {
                Some(Callback::Manager(_) | Callback::Started) => {
                    return ResultCode::MissingDelivery;
                }
                Some(Callback::Size(w, h)) => {
                    self.messages.callbacks.pop_front();
                    calls.push(Request::WindowSizeCallback(w, h));
                }
                None => {}
            },
            Event::Dispatch(ready, accepted, posted) => {
                let ready = self.initialized.unwrap_or(ready);
                match self.counters.registry.pending.pop_front() {
                    Some(turn @ (Pending::Preview | Pending::Texture | Pending::Release)) => {
                        self.counters.registry.pending.push_front(turn);
                        return ResultCode::MissingDelivery;
                    }
                    Some(Pending::Manager(id)) => {
                        // RQQ 00ba..00d2 posts case 19 even for a null manager.
                        calls.push(Request::PostManager(id));
                        if posted {
                            self.messages.callbacks.push_back(Callback::Manager(id));
                        }
                    }
                    Some(Pending::Scale(value)) => {
                        // RQQ 027c..02c8 checks A07, without repeating the VR gate.
                        if !ready || !self.surface {
                            return ResultCode::WindowNotReady;
                        }
                        calls.push(Request::SetScaleType(value));
                    }
                    Some(Pending::Radius(bits)) => {
                        // RQQ.handleMessage 018a..01b8 checks A07 after unboxing.
                        if !ready || !self.surface {
                            return ResultCode::WindowNotReady;
                        }
                        calls.push(Request::SetRadiusBits(bits));
                    }
                    Some(Pending::Background) => {
                        if !ready {
                            return ResultCode::WindowNotReady;
                        }
                        // T13.<clinit> A0S raw float bits at 0060.
                        calls.push(Request::BackgroundBits([
                            0x3d20a0a1, 0x3d808081, 0x3da0a0a1, 0x3f800000,
                        ]));
                        if !accepted {
                            return ResultCode::BackgroundRejected;
                        }
                    }
                    Some(Pending::Size(w, h)) => {
                        if !ready || !self.surface {
                            return ResultCode::WindowNotReady;
                        }
                        // RQQ 01d4..0200 selects A0Q only before the first frame.
                        // RNG.A1E clears the color buffer. The swap result is discarded.
                        calls.push(Request::ClearWindow(
                            self.messages.black && !self.counters.started(),
                        ));
                        calls.push(Request::Swap);
                        calls.push(Request::SetWindow(0, 0, w, h));
                        calls.push(Request::PostWindowSize(w, h));
                        if posted {
                            self.messages.callbacks.push_back(Callback::Size(w, h));
                        }
                    }
                    None => return ResultCode::NoWindowMessage,
                }
            }
        }
        ResultCode::Ok
    }
}

#[cfg(test)]
mod tests {
    use super::super::Operation;
    use super::*;
    use crate::model::call_orientation::listeners::Event as Listener;
    #[test]
    fn coalescing_moves_new_size_behind_background_and_preserves_posted_dimensions() {
        let mut state = Handles {
            surface: true,
            ..Handles::default()
        };
        let mut calls = Vec::new();
        state.apply(
            Operation::Listener(Listener::Available(1, 0, false, false)),
            &mut calls,
        );
        state.apply(Operation::Listener(Listener::Size(1, 1, 2)), &mut calls);
        state.counters.registry.enqueue(Pending::Background, true);
        state.apply(Operation::Listener(Listener::Size(1, 3, 4)), &mut calls);
        state.apply(Operation::Listener(Listener::Size(2, 5, 6)), &mut calls);
        calls.clear();
        let dispatch = Event::Dispatch(true, false, true);
        assert_eq!(
            state.window_message(dispatch, &mut calls),
            ResultCode::BackgroundRejected
        );
        state.window_message(Event::Black(true), &mut calls);
        state.window_message(dispatch, &mut calls);
        assert!(calls.contains(&Request::ClearWindow(true)));
        state.apply(Operation::Listener(Listener::Size(1, 7, 8)), &mut calls);
        state.window_message(Event::Callback, &mut calls);
        assert_eq!(calls.last(), Some(&Request::WindowSizeCallback(3, 4)));
    }

    #[test]
    fn radius_replacement_reorders_and_failed_repost_drops_previous_value() {
        let mut state = Handles {
            surface: true,
            ..Default::default()
        };
        let mut calls = Vec::new();
        let dispatch = Event::Dispatch(true, true, false);
        for posted in [false, true] {
            state.window_message(Event::RadiusBits(0, true), &mut calls);
            state.counters.registry.enqueue(Pending::Background, true);
            state.window_message(Event::RadiusBits(0x80000000, posted), &mut calls);
            calls.clear();
            state.window_message(dispatch, &mut calls);
            assert!(matches!(calls.as_slice(), [Request::BackgroundBits(_)]));
            calls.clear();
            let result = state.window_message(dispatch, &mut calls);
            if posted {
                assert_eq!(calls, [Request::SetRadiusBits(0x80000000)]);
            } else {
                assert_eq!(result, ResultCode::NoWindowMessage);
            }
        }
        state.surface = false;
        state.window_message(Event::RadiusBits(1, true), &mut calls);
        assert_eq!(
            state.window_message(dispatch, &mut calls),
            ResultCode::WindowNotReady
        );
        assert_eq!(
            state.window_message(dispatch, &mut calls),
            ResultCode::NoWindowMessage
        );
    }

    #[test]
    fn scale_early_returns_preserve_pending_but_rejected_post_removes_it() {
        let mut state = Handles {
            surface: true,
            ..Default::default()
        };
        let mut calls = Vec::new();
        let dispatch = Event::Dispatch(true, true, false);
        let scale = Event::Scale(7, None, true, true);
        for (event, code, delivered) in [
            (Event::Scale(8, Some(true), false, false), 0, true),
            (Event::Scale(8, Some(false), false, false), -6, true),
            (Event::Scale(8, None, true, false), -100, false),
        ] {
            state.window_message(Event::Scale(7, Some(false), true, true), &mut calls);
            assert_eq!(
                state.window_message(event, &mut calls),
                ResultCode::Scale(code)
            );
            calls.clear();
            state.window_message(dispatch, &mut calls);
            assert_eq!(calls.contains(&Request::SetScaleType(7)), delivered);
        }
        state.window_message(scale, &mut calls);
        state.surface = false;
        assert_eq!(
            state.window_message(dispatch, &mut calls),
            ResultCode::WindowNotReady
        );
    }

    #[test]
    fn size_start_and_manager_share_one_fifo_even_during_safe_cleanup() {
        use crate::model::call_orientation::{port_release::Shutdown, texture::Delivery};
        for shutdown in [false, true] {
            let mut state = Handles {
                surface: true,
                safe: true,
                ..Default::default()
            };
            let mut calls = Vec::new();
            state.messages.callbacks.push_back(Callback::Size(80, 90));
            state.apply(Operation::Texture([1, 2], true), &mut calls);
            let frame = Delivery {
                ready: true,
                id: 7,
                turns: [0, 0],
                swap: true,
                posted: true,
            };
            let op = if shutdown {
                Operation::PortRelease(Shutdown {
                    connected: false,
                    holder_posted: false,
                    inline: false,
                    cleanup_posted: true,
                    detach: [true, true],
                    pending: Some(frame),
                })
            } else {
                Operation::DeliverTexture(frame)
            };
            state.apply(op, &mut calls);
            state
                .messages
                .callbacks
                .push_back(Callback::Manager(Some(3)));
            calls.clear();
            assert_eq!(
                state.apply(Operation::TextureStarted, &mut calls),
                ResultCode::MissingDelivery
            );
            assert!(!state.counters.started());
            state.window_message(Event::Callback, &mut calls);
            assert_eq!(
                state.window_message(Event::Callback, &mut calls),
                ResultCode::MissingDelivery
            );
            assert_eq!(
                state.window_message(Event::Handoff(Default::default()), &mut calls),
                ResultCode::MissingDelivery
            );
            state.apply(Operation::TextureStarted, &mut calls);
            assert_eq!(
                calls,
                [Request::WindowSizeCallback(80, 90), Request::NotifyStarted]
            );
            assert_eq!(
                state.apply(Operation::TextureStarted, &mut calls),
                ResultCode::MissingDelivery
            );
            assert_eq!(
                state.window_message(Event::Handoff(Default::default()), &mut calls),
                ResultCode::Ok
            );
            assert!(state.messages.callbacks.is_empty());
        }
    }
}
