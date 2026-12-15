//! Android 2.26.43.72 T13.CKg and TBm.call.
use super::{Handles, Operation, Request, ResultCode, Window};
use serde::Deserialize;

/// Stable T13 constructor fields.
#[derive(Debug, Default, Clone, Copy)]
pub struct Flags {
    /// Initial A0N preview clear setting.
    pub black: bool,
    /// A0G from 0x103e.
    pub flag_103e: bool,
    /// A0L from the inverted local predicate.
    pub remote: bool,
    /// A0K factory flag.
    pub preview: bool,
}

/// Window availability with native call results, in place of a supplied A02 result.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// Stable window ordinal.
    pub id: u32,
    /// Java window type and validity.
    pub window: Window,
    /// Removal detach result.
    pub detach: bool,
    /// eglCreateWindowSurface result.
    pub create: bool,
    /// eglMakeCurrent result.
    pub bind: bool,
    /// T13.A06 from setScaleTypeForVR.
    pub vr: bool,
    /// TBm.call message 8 acceptance. Omission assumes success.
    #[serde(default)]
    pub background_posted: Option<bool>,
    /// None runs inline. Some supplies the A03 handler post result.
    #[serde(default)]
    pub setup_posted: Option<bool>,
    /// CKg post of TB2 case 8. Omission assumes acceptance.
    #[serde(default)]
    pub preview_posted: Option<bool>,
    /// Tbe.init result.
    pub init: bool,
    /// Both detach results for T13.A05 on failure.
    pub cleanup: [bool; 2],
}

impl Handles {
    pub(super) fn setup(&mut self, input: Setup, calls: &mut Vec<Request>) -> ResultCode {
        if self.port_released {
            return ResultCode::Released;
        }
        self.messages.vr.get_or_insert(input.vr);
        let replace = self.counters.registry.replace(input.id);
        calls.push(Request::SetupWindow(input.id, replace));
        // T13.CKg 0048..0058 resets A0P even if A03 refuses the post.
        if input.setup_posted.is_some() {
            calls.push(Request::Post);
        }
        let code = if input.setup_posted == Some(false) {
            -100
        } else if self.configure(input, replace, calls) {
            0
        } else {
            // TBm.call 00ee and 0128 clean up before returning -6.
            self.apply(
                Operation::Cleanup(input.cleanup[0], input.cleanup[1]),
                calls,
            );
            -6
        };
        self.counters
            .finish_window(input.id, code, self.flags, calls);
        // CKg 0084..00aa posts a runnable, without removing older callbacks.
        if code == 0
            && self.flags.preview
            && !self.counters.registry.delegate
            && input.preview_posted.unwrap_or(true)
        {
            self.counters
                .registry
                .pending
                .push_back(super::window_messages::Pending::Preview);
        }
        ResultCode::Setup(code)
    }

    fn configure(&mut self, input: Setup, replace: bool, calls: &mut Vec<Request>) -> bool {
        // TBm 000c..002e removes a replaced window before checking A07.
        if !replace && self.surface && self.initialized == Some(true) {
            return true;
        }
        if self.apply(Operation::Remove(input.detach), calls) != ResultCode::Ok {
            return false;
        }
        if !matches!(input.window, Window::Other)
            && self.apply(Operation::Create(input.window, input.create), calls) != ResultCode::Ok
        {
            return false;
        }
        if self.apply(Operation::Bind(input.bind), calls) != ResultCode::Ok {
            return false;
        }
        // 006e..0098 consumes a pending texture update before the atomic ready transition.
        if self.textures.take_update() {
            calls.push(Request::UpdateTexture);
        }
        if self.initialized.replace(true) != Some(true) {
            // 00aa..00ce passes 0x3d and A0G || A06 to Tbe.init.
            calls.push(Request::InitRenderer(
                61,
                self.flags.flag_103e || self.messages.vr.unwrap_or(input.vr),
            ));
            if !input.init {
                return false;
            }
        }
        // 00f8..011e replaces message 8 and ignores its submission result.
        self.counters.registry.enqueue(
            super::window_messages::Pending::Background,
            input.background_posted.unwrap_or(true),
        );
        calls.push(Request::QueueBackground);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_rebinds_without_reinitializing() {
        let mut state = Handles::default();
        let mut setup = fixture();
        let mut calls = Vec::new();
        assert_eq!(state.setup(setup, &mut calls), ResultCode::Setup(0));
        assert!(calls.contains(&Request::InitRenderer(61, true)));
        setup.init = false;
        calls.clear();
        state.setup(setup, &mut calls);
        assert!(!calls.contains(&Request::Bind));
        setup.id = 2;
        calls.clear();
        state.setup(setup, &mut calls);
        assert_eq!(
            calls,
            [
                Request::SetupWindow(2, true),
                Request::Detach,
                Request::Destroy,
                Request::Create,
                Request::Bind,
                Request::QueueBackground,
                Request::WindowAvailable(true)
            ]
        );
        setup.id = 3;
        setup.bind = false;
        assert_eq!(state.setup(setup, &mut calls), ResultCode::Setup(-6));
        assert!(state.released);
    }

    fn fixture() -> Setup {
        Setup {
            id: 1,
            window: Window::Texture,
            detach: true,
            create: true,
            bind: true,
            vr: true,
            background_posted: None,
            setup_posted: None,
            preview_posted: None,
            init: true,
            cleanup: [true, true],
        }
    }
    #[test]
    fn refused_setup_preserves_window_and_clears_started() {
        let mut state = Handles::default();
        let mut calls = Vec::new();
        state.setup(fixture(), &mut calls);
        state.counters.notify(&mut calls);
        calls.clear();
        let refused = Setup {
            id: 2,
            setup_posted: Some(false),
            ..fixture()
        };
        assert_eq!(state.setup(refused, &mut calls), ResultCode::Setup(-100));
        assert_eq!(
            calls,
            [
                Request::SetupWindow(2, true),
                Request::Post,
                Request::WindowFailure(-100)
            ]
        );
        assert!(!state.counters.started());
        assert_eq!(state.counters.registry.window, Some(1));
        assert!(state.surface);
    }
    #[test]
    fn preview_jobs_are_fifo_and_reuse_the_holder() {
        use super::super::window_messages::Event;
        let mut state = Handles::default();
        state.flags.preview = true;
        let mut calls = Vec::new();
        state.setup(fixture(), &mut calls);
        state.setup(fixture(), &mut calls);
        let dispatch = Event::Dispatch(true, true, true);
        let preview = Event::PreviewTexture(42);
        assert_eq!(
            state.window_message(preview, &mut calls),
            ResultCode::MissingDelivery
        );
        state.window_message(dispatch, &mut calls);
        assert_eq!(
            state.window_message(dispatch, &mut calls),
            ResultCode::MissingDelivery
        );
        calls.clear();
        assert_eq!(state.window_message(preview, &mut calls), ResultCode::Ok);
        assert!(calls.contains(&Request::NewSurfaceTexture(42)));
        calls.clear();
        assert_eq!(state.window_message(preview, &mut calls), ResultCode::Ok);
        assert!(calls.is_empty());
        assert_eq!(
            state.window_message(dispatch, &mut calls),
            ResultCode::NoWindowMessage
        );
    }
}
