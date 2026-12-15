//! Android 2.26.43.72 T13 surface checks and TC2.call cases 26 and 29.
use super::super::native_frame::Dispatch;
use super::{Handles, Request, ResultCode};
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
impl Handles {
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
}
