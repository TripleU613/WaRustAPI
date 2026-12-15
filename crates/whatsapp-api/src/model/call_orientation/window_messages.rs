//! Android 2.26.43.72 RQQ messages 1 and 8 plus TA1 case 1.
use super::{Handles, Request, ResultCode};
use serde::Deserialize;
use std::collections::VecDeque;

/// Explicit render and callback handler turns.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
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
    pub(super) background: bool,
    pub(super) black: bool,
    pub(super) callbacks: VecDeque<(i32, i32)>,
}

impl Handles {
    pub(super) fn window_message(&mut self, event: Event, calls: &mut Vec<Request>) -> ResultCode {
        match event {
            Event::Black(value) => self.messages.black = value,
            Event::Callback => {
                if let Some((w, h)) = self.messages.callbacks.pop_front() {
                    // TA1.run 03d8..03f2 retains both posted arguments.
                    calls.push(Request::WindowSizeCallback(w, h));
                }
            }
            Event::Dispatch(ready, accepted, posted) => {
                let ready = self.initialized.unwrap_or(ready);
                let registry = &mut self.counters.registry;
                // Each message type replaces only its own predecessor. A new
                // background goes behind an older size and vice versa.
                if self.messages.background && !registry.size_first {
                    self.messages.background = false;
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
                } else if let Some((w, h)) = registry.size.take() {
                    registry.size_first = false;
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
                        self.messages.callbacks.push_back((w, h));
                    }
                } else {
                    return ResultCode::NoWindowMessage;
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
        state.messages.background = true;
        state.counters.registry.size_first = true;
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
}
