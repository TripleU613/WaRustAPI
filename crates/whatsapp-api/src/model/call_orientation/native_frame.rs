//! Android 2.26.43.72 T13.renderNativeFrame and TBy.call.
use super::egl_surface::{Request, ResultCode};
use serde::Deserialize;

/// Dispatch observations at T13.A02 and A03.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dispatch {
    /// T13.A0O at entry, separate from MX4 handle release.
    pub port_released: bool,
    /// Current thread equals handler thread.
    pub inline: bool,
    /// Handler.post return value when crossing threads.
    pub posted: bool,
}

/// Native arguments are opaque values and are never dereferenced.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// TBy.A05.
    pub value: i64,
    /// TBy.A00 through A04 in original order.
    pub args: [i32; 5],
    /// T13.A0E readiness.
    pub ready: bool,
    /// eglSwapBuffers result if reached.
    pub swap: bool,
    /// Thread and release state.
    pub dispatch: Dispatch,
}

#[derive(Default)]
pub(super) struct Counters {
    misses: i32,
    started: bool,
    pub(super) registry: super::listeners::Registry,
}

impl Dispatch {
    pub(super) fn accepted(self, gate: bool, calls: &mut Vec<Request>) -> Result<(), i32> {
        // T13.A02 checks A0J and A0O before A03 examines the looper.
        if gate && self.port_released {
            return Err(-8);
        }
        if !self.inline {
            calls.push(Request::Post);
            if !self.posted {
                return Err(-100);
            }
        }
        Ok(())
    }
}

impl Counters {
    pub(super) fn started(&self) -> bool {
        self.started
    }
    pub(super) fn finish_window(
        &mut self,
        id: u32,
        code: i32,
        flags: super::egl_surface::window_setup::Flags,
        calls: &mut Vec<Request>,
    ) {
        self.started = false;
        self.registry
            .finish(id, code, flags.remote, flags.preview, calls);
    }
    pub(super) fn listener(
        &mut self,
        event: super::listeners::Event,
        released: bool,
        calls: &mut Vec<Request>,
    ) {
        self.registry
            .event(event, &mut self.started, released, calls);
    }

    pub(super) fn clear(
        &mut self,
        dispatch: Dispatch,
        gate: bool,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        // clearRendererStarted discards A02's integer result. TC2 case 27 only writes A0P.
        if dispatch.accepted(gate, calls).is_ok() {
            self.started = false;
            calls.push(Request::ClearStarted);
        }
        ResultCode::Ok
    }

    pub(super) fn render(
        &mut self,
        frame: Frame,
        gate: bool,
        surface: bool,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        if let Err(code) = frame.dispatch.accepted(gate, calls) {
            return ResultCode::Frame(code);
        }
        let code = if surface && frame.ready {
            // TBy.call 004a..0060 resets the miss count before the swap.
            calls.push(Request::Render(frame.value, frame.args));
            self.misses = 0;
            calls.push(Request::Swap);
            if frame.swap { 0 } else { -3 }
        } else {
            // TBy.call 002a..0040 compares the incremented Java int against eight.
            self.misses = self.misses.wrapping_add(1);
            if self.misses >= 8 { -6 } else { 0 }
        };
        // T13.renderNativeFrame 0022 tests only the return value.
        if code == 0 {
            self.notify(calls);
        }
        ResultCode::Frame(code)
    }

    pub(super) fn notify(&mut self, calls: &mut Vec<Request>) {
        if !self.started {
            self.started = true;
            calls.push(Request::NotifyStarted);
            self.registry.broadcast(calls);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_without_delivery_can_notify_and_a_failed_swap_resets_misses() {
        let mut state = Counters::default();
        let mut requests = Vec::new();
        let frame = Frame {
            value: 99,
            args: [1, 2, 3, 4, 5],
            ready: true,
            swap: false,
            dispatch: Dispatch {
                inline: true,
                posted: false,
                port_released: false,
            },
        };
        for _ in 0..7 {
            assert_eq!(
                state.render(frame, false, false, &mut requests),
                ResultCode::Frame(0)
            );
        }
        assert_eq!(requests, [Request::NotifyStarted]);
        assert_eq!(
            state.render(frame, false, false, &mut requests),
            ResultCode::Frame(-6)
        );
        assert_eq!(
            state.render(frame, false, true, &mut requests),
            ResultCode::Frame(-3)
        );
        assert_eq!(
            state.render(frame, false, false, &mut requests),
            ResultCode::Frame(0)
        );
        assert_eq!(
            requests,
            [
                Request::NotifyStarted,
                Request::Render(99, [1, 2, 3, 4, 5]),
                Request::Swap
            ]
        );
    }
}
