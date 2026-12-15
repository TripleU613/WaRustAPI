//! Android 2.26.43.72 T13 surface checks and TC2.call cases 26 and 29.
use super::super::native_frame::Dispatch;
use super::{Handles, Operation, Request, ResultCode};
use serde::Deserialize;

/// A supplied A0E value is used only until setup or cleanup establishes it.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Query {
    /// hasValidSurface with fallback A0E and dispatch observations.
    Valid(bool, Dispatch),
    /// readyToNotify with fallback A0E and dispatch observations.
    Ready(bool, Dispatch),
    /// usesRenderEngine on T13.
    UsesRenderEngine,
    /// resetBlackScreen with fallback A0E, swap outcome and dispatch observations.
    ResetBlack(bool, bool, Dispatch),
}
/// T13 validity and removal calls on the same caller thread.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Removal {
    /// Initial A0E if unknown.
    pub ready: bool,
    /// Caller is the render thread.
    pub inline: bool,
    /// Validity post accepted.
    pub checked: bool,
    /// Removal post accepted.
    pub removed: bool,
    /// MX4.A03 eglMakeCurrent outcome.
    pub detach: bool,
}
impl Handles {
    /// Both TC2 cases 25 and 28 reach T13.A06. The caller ignores A02's
    /// integer return but a detach exception interrupts the sequence.
    pub(super) fn remove_valid_surface(
        &mut self,
        input: Removal,
        calls: &mut Vec<Request>,
    ) -> Result<bool, ResultCode> {
        let mut dispatch = Dispatch {
            port_released: self.port_released,
            inline: input.inline,
            posted: input.checked,
        };
        if self.surface_query(Query::Valid(input.ready, dispatch), calls)
            != ResultCode::Answer(true)
        {
            return Ok(false);
        }
        dispatch.posted = input.removed;
        if dispatch.accepted(self.gate, calls).is_ok() {
            let result = self.apply(Operation::Remove(input.detach), calls);
            if result != ResultCode::Ok {
                return Err(result);
            }
        }
        Ok(true)
    }

    pub(super) fn surface_destroyed(
        &mut self,
        id: u32,
        input: Removal,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        let registry = &mut self.counters.registry;
        if self.port_released || registry.window != Some(id) {
            return ResultCode::Ok;
        }
        // T13.onSurfaceDestroyed 0028..0032 zeros dimensions before dispatch.
        registry.dimensions = (0, 0);
        if !registry.delegate
            && let Err(code) = self.remove_valid_surface(input, calls)
        {
            return code;
        }
        // The synchronous removal above replaces the listener-only RemoveWindow request.
        self.counters.listener(
            super::super::listeners::Event::Destroy(id, false, self.flags.remote),
            false,
            calls,
        );
        ResultCode::Ok
    }

    pub(super) fn surface_query(&self, query: Query, calls: &mut Vec<Request>) -> ResultCode {
        let (ready, mut dispatch) = match query {
            Query::UsesRenderEngine => return ResultCode::Answer(false),
            Query::Valid(ready, d) | Query::Ready(ready, d) | Query::ResetBlack(ready, _, d) => {
                (ready, d)
            }
        };
        dispatch.port_released |= self.port_released;
        dispatch.posted &= !self.port_released;
        let accepted = dispatch.accepted(self.gate, calls);
        // TC2 01e4 and 0054 both consult A07 after handler dispatch.
        let valid = self.surface && self.initialized.unwrap_or(ready);
        if let Query::ResetBlack(_, swap, _) = query {
            if let Err(code) = accepted {
                return ResultCode::ResetBlack(code);
            }
            if !valid {
                return ResultCode::ResetBlack(-6);
            }
            // TC2 case 29 always uses opaque A0Q. T13.A01 propagates swap failure.
            calls.extend([Request::ClearWindow(true), Request::Swap]);
            return ResultCode::ResetBlack(if swap { 0 } else { -3 });
        }
        // readyToNotify checks A0J && A0O before even considering A04.
        // A03's false default on a rejected post still allows the delegate.
        let delegate = matches!(query, Query::Ready(..)) && self.counters.registry.delegate;
        ResultCode::Answer(match accepted {
            Ok(()) => valid || delegate,
            Err(-8) => false,
            Err(_) => delegate,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delegate_can_recover_a_rejected_post_but_not_a_guarded_release() {
        let mut state = Handles {
            gate: true,
            ..Default::default()
        };
        state.counters.registry.delegate = true;
        let d = Dispatch {
            port_released: false,
            inline: false,
            posted: false,
        };
        let mut calls = Vec::new();
        assert_eq!(
            state.surface_query(Query::Valid(true, d), &mut calls),
            ResultCode::Answer(false)
        );
        assert_eq!(
            state.surface_query(Query::Ready(true, d), &mut calls),
            ResultCode::Answer(true)
        );
        assert_eq!(calls, [Request::Post, Request::Post]);
        state.port_released = true;
        calls.clear();
        assert_eq!(
            state.surface_query(Query::Ready(true, d), &mut calls),
            ResultCode::Answer(false)
        );
        assert_eq!(
            state.surface_query(Query::ResetBlack(true, true, d), &mut calls),
            ResultCode::ResetBlack(-8)
        );
        assert!(calls.is_empty());
    }
    #[test]
    fn reset_uses_computed_readiness_and_returns_swap_failure() {
        let state = Handles {
            surface: true,
            initialized: Some(true),
            ..Default::default()
        };
        let d = Dispatch {
            port_released: false,
            inline: true,
            posted: false,
        };
        let mut calls = Vec::new();
        assert_eq!(
            state.surface_query(Query::ResetBlack(false, false, d), &mut calls),
            ResultCode::ResetBlack(-3)
        );
        assert_eq!(calls, [Request::ClearWindow(true), Request::Swap]);
    }

    #[test]
    fn rejected_removal_clears_reference_but_detach_exception_keeps_it() {
        use super::super::super::listeners::Event;
        for removed in [false, true] {
            let mut state = Handles {
                surface: true,
                initialized: Some(true),
                ..Default::default()
            };
            let mut calls = Vec::new();
            state.apply(
                Operation::Listener(Event::Available(7, 0, false, false)),
                &mut calls,
            );
            state.apply(Operation::Listener(Event::Size(7, 80, 90)), &mut calls);
            calls.clear();
            let input = Removal {
                ready: false,
                inline: false,
                checked: true,
                removed,
                detach: false,
            };
            state.surface_destroyed(8, input, &mut calls);
            assert!(calls.is_empty());
            assert_eq!(state.counters.registry.dimensions, (80, 90));
            let result = state.surface_destroyed(7, input, &mut calls);
            assert_eq!(state.counters.registry.dimensions, (0, 0));
            assert!(state.surface);
            if removed {
                assert_eq!(result, ResultCode::CurrentFailed);
                assert_eq!(state.counters.registry.window, Some(7));
                assert_eq!(calls, [Request::Post, Request::Post, Request::Detach]);
            } else {
                assert_eq!(result, ResultCode::Ok);
                assert_eq!(state.counters.registry.window, None);
                assert_eq!(
                    calls,
                    [
                        Request::Post,
                        Request::Post,
                        Request::WindowAvailable(false)
                    ]
                );
            }
        }
    }
    #[test]
    fn destroyed_surface_is_no_longer_valid() {
        use super::super::super::listeners::Event;
        let mut state = Handles {
            surface: true,
            initialized: Some(true),
            ..Default::default()
        };
        let mut calls = Vec::new();
        state.apply(
            Operation::Listener(Event::Available(2, 0, false, false)),
            &mut calls,
        );
        calls.clear();
        let input = Removal {
            ready: false,
            inline: true,
            checked: false,
            removed: false,
            detach: true,
        };
        state.surface_destroyed(2, input, &mut calls);
        assert_eq!(
            calls,
            [
                Request::Detach,
                Request::Destroy,
                Request::WindowAvailable(false)
            ]
        );
        assert!(!state.surface);
        assert_eq!(state.initialized, Some(true));
    }
}
