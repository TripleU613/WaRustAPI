//! Android 2.26.43.72 MX4 and T13 surface transitions after RQQ message 4.
use super::holder::Action;
use serde::{Deserialize, Serialize};
use window_messages::Pending;

/// Video enhancement setters and brightness measurements.
#[path = "enhancement.rs"]
pub mod enhancement;
/// Passthrough callback delivery.
#[path = "passthrough.rs"]
pub mod passthrough;
/// Synchronous surface checks and black-screen reset.
#[path = "surface_queries.rs"]
pub mod surface_queries;
/// Render handler messages and dimension callbacks.
#[path = "window_messages.rs"]
pub mod window_messages;
/// Window availability and renderer initialization.
#[path = "window_setup.rs"]
pub mod window_setup;

/// Window argument supplied to MX4.A02.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Window {
    /// Surface.isValid() result.
    Surface(bool),
    /// SurfaceTexture bypasses the Surface validity check.
    Texture,
    /// Unsupported Java object.
    Other,
}

/// Each entry represents one separate invocation. Booleans supply driver results.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    /// T13.onSurfaceDestroyed with observed handler and EGL results.
    SurfaceDestroyed(u32, surface_queries::Removal),
    /// T13 setter, fallback initialization and dispatch.
    Enhance(enhancement::Setting, bool, super::native_frame::Dispatch),
    /// Direct T13 getter with supplied native measurement.
    Measure(enhancement::Measurement),
    /// T13 synchronous surface operation.
    SurfaceQuery(surface_queries::Query),
    /// Window handler event.
    WindowMessage(window_messages::Event),
    /// T13.CKg with computed setup result.
    Setup(window_setup::Setup),
    /// T13 listener and surface callbacks.
    Listener(super::listeners::Event),
    /// T13.release including the handler shutdown decision.
    PortRelease(super::port_release::Shutdown),
    /// External texture ownership operations.
    Holder(Action),
    /// Replace message 6 with two arguments and a sendMessage result.
    Texture([i32; 2], bool),
    /// Dispatch pending message 6.
    DeliverTexture(super::texture::Delivery),
    /// Run one accepted TB2(9) callback.
    TextureStarted,
    /// T13.renderNativeFrame.
    Frame(super::native_frame::Frame),
    /// T13.clearRendererStarted.
    ClearStarted(super::native_frame::Dispatch),
    /// Window and whether eglCreateWindowSurface returned a surface.
    Create(Window, bool),
    /// MX4.A04 with eglMakeCurrent result.
    Bind(bool),
    /// MX4.A03 with eglMakeCurrent result.
    Detach(bool),
    /// T13.A01 with eglSwapBuffers result.
    Swap(bool),
    /// MX4.A06.
    Destroy,
    /// T13.A06 with detach result.
    Remove(bool),
    /// MX4.A05 with detach result.
    Release(bool),
    /// T13.A05 with first and second detach results.
    Cleanup(bool, bool),
}

/// Ordered native requests.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// T0z notification after matching surface removal.
    EngineUnbound(u32),
    /// T11.A06 requests its one retry.
    RetryBind,
    /// Tbe.init with SjQ.A01.
    EngineInit(i32, i32),
    /// T11.A03 replays the current settings.
    ReplaySettings,
    /// T0y notification.
    EngineBound(u32),
    /// T0w notification after a changed positive size.
    EngineSize(i32, i32),
    /// TAr.run skipped a texture frame before Seu.A02.
    TextureNotReady,
    /// A0K or A0B rejected the current texture window.
    TextureInvalidated,
    /// Seu.A02 found a released texture name.
    TextureStale,
    /// MX4.A01 failed after the OES draw.
    TextureEglReleased,
    /// TAr.run logged an unsuccessful texture swap.
    TextureSwapFailed,
    /// RoO.A06 after a TAr worker invocation.
    NativeResult(i32),
    /// T11.A0L receives T0x on the first successful swap.
    EngineStarted,
    /// MX4.A01 rejected the swap after rendering.
    NativeEglReleased,
    /// T11.A09 skipped the queued reset before drawing.
    ResetNotReady,
    /// T11.A08 rejected the current window.
    ResetInvalidated,
    /// MX4.A01 failed after clearing, before swap.
    ResetEglReleased,
    /// T11.A00 result discarded by A08.
    ResetSwapResult(i32),
    /// T13 attempts to enqueue message 10.
    QueueManager(Option<u32>),
    /// RQQ posts TAx case 19.
    PostManager(Option<u32>),
    /// TAx writes A04.
    SetManager(Option<u32>),
    /// Forwarded renderer setting.
    Enhance(enhancement::Setting),
    /// Direct renderer getter.
    Measure(enhancement::Metric),
    /// T13 attempts to post message 2.
    QueueScale(i32),
    /// Tbe.setScaleType argument.
    SetScaleType(i32),
    /// T13.setCornerRadius attempts message 3 with this float payload.
    QueueRadiusBits(u32),
    /// Tbe.setCornerRadius receives the unboxed float.
    SetRadiusBits(u32),
    /// RGBA float bits passed to setBackgroundColor.
    BackgroundBits([u32; 4]),
    /// True for opaque black, false for transparent black.
    ClearWindow(bool),
    /// Renderer origin and dimensions.
    SetWindow(i32, i32, i32, i32),
    /// TA1 post attempt.
    PostWindowSize(i32, i32),
    /// TZl.CPj invocation.
    WindowSizeCallback(i32, i32),
    /// Update a cached SurfaceTexture after deferred delivery.
    UpdateTexture,
    /// Tbe.init arguments.
    InitRenderer(i32, bool),
    /// Replace background-color message 8.
    QueueBackground,
    /// Immediate CCg for a newly submitted listener ordinal.
    Immediate(u32),
    /// Count of CCg targets at first notification.
    Broadcast(usize),
    /// Surface ordinal and forced replacement flag.
    SetupWindow(u32, bool),
    /// Nonzero A02 result.
    WindowFailure(i32),
    /// BqG.
    WindowConnected,
    /// COJ.
    WindowResumed,
    /// COI.
    WindowPaused,
    /// CKf.
    WindowAvailable(bool),
    /// Post TB2 case 8.
    PostTextureCreation,
    /// Invoke TC2 case 28.
    RemoveWindow,
    /// Notify the delegate of destruction.
    DelegateDestroy(u32),
    /// Notify delegate of new dimensions.
    DelegateSize(u32, i32, i32),
    /// Replace pending message 1.
    QueueSize(i32, i32),
    /// Clear A0I.
    ClearListeners,
    /// Notify BtJ of disconnection.
    Disconnect,
    /// Cancel renderer handler callbacks and messages.
    ClearMessages,
    /// Replacement message 7 acceptance.
    QueueRelease(bool),
    /// Retained message 6 logged a failure.
    PendingDiagnostic(i32),
    /// True for quitSafely, false for quit.
    Quit(bool),
    /// MPV.A00 and Klu.A1F parameters.
    GenerateTexture {
        /// GL texture target.
        target: u32,
        /// Minification and magnification filter.
        filter: u32,
        /// S and T wrap mode.
        wrap: u32,
    },
    /// SurfaceTexture constructor argument.
    NewSurfaceTexture(i32),
    /// SurfaceTexture.release.
    ReleaseSurfaceTexture,
    /// glDeleteTextures with one name.
    DeleteTexture(i32),
    /// OES texture name, arguments and transform.
    RenderTexture(i32, [i32; 2], super::texture::Transform),
    /// Post the render-start callback.
    PostStarted,
    /// Attempt to post the callable.
    Post,
    /// Forwarded long and five integers.
    Render(i64, [i32; 5]),
    /// A04 entered the listener notification branch.
    NotifyStarted,
    /// TC2 cleared A0P.
    ClearStarted,
    /// eglCreateWindowSurface with EGL_NONE.
    Create,
    /// Make the window current.
    Bind,
    /// Clear current surfaces and context.
    Detach,
    /// eglSwapBuffers.
    Swap,
    /// eglDestroySurface.
    Destroy,
    /// Renderer release and A0E clear.
    ReleaseRenderer,
    /// eglDestroyContext.
    DestroyContext,
    /// eglReleaseThread.
    ReleaseThread,
    /// eglTerminate.
    Terminate,
}

/// Result of one invocation.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultCode {
    /// T13.useLanczosFilter status.
    Lanczos(i32),
    /// Raw float result of a brightness getter.
    FloatBits(u32),
    /// Renderer counter.
    Count(i32),
    /// T13.getBrightnessStats always returns null.
    NullStats,
    /// Boolean return of a T13 query.
    Answer(bool),
    /// T13.resetBlackScreen return code.
    ResetBlack(i32),
    /// T13.setScaleType return value.
    Scale(i32),
    /// RQQ logged -6.
    WindowNotReady,
    /// Renderer declined the background.
    BackgroundRejected,
    /// No pending message 1, 2, 3, 8 or 10.
    NoWindowMessage,
    /// TBm.call result.
    Setup(i32),
    /// Queued window work or a missing frame snapshot prevents shutdown projection.
    MissingDelivery,
    /// Holder ordinal or null.
    Holder(Option<usize>),
    /// Input referenced an unallocated object.
    UnknownHolder,
    /// Logged texture diagnostic. The Java method returns void.
    TextureDiagnostic(i32),
    /// No pending message 6.
    NoTexture,
    /// T13.renderNativeFrame return value.
    Frame(i32),
    /// Returned normally.
    Ok,
    /// Window argument type rejected.
    Unsupported,
    /// MX4.A01 rejected released object.
    Released,
    /// Duplicate window.
    Exists,
    /// Surface.isValid returned false.
    Invalid,
    /// EGL_NO_SURFACE on creation.
    CreateFailed,
    /// No window for bind or swap.
    Missing,
    /// eglMakeCurrent returned false.
    CurrentFailed,
    /// T13.A01 integer result.
    Swap(i32),
}

/// Effects and stored handles after one call.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    /// Requests attempted before returning or throwing.
    pub requests: Vec<Request>,
    /// First failure or result.
    pub result: ResultCode,
    /// MX4.A03 differs from EGL_NO_SURFACE.
    pub surface: bool,
    /// MX4.A05 cleared context, display and config.
    pub released: bool,
}

#[derive(Default)]
struct Handles {
    messages: window_messages::Messages,
    flags: window_setup::Flags,
    initialized: Option<bool>,
    safe: bool,
    port_released: bool,
    textures: super::texture::Queue,
    counters: super::native_frame::Counters,
    gate: bool,
    surface: bool,
    released: bool,
}

impl Handles {
    fn destroy(&mut self, calls: &mut Vec<Request>) {
        // MX4.A06 ignores the driver's boolean before clearing the field.
        if std::mem::take(&mut self.surface) {
            calls.push(Request::Destroy);
        }
    }

    fn release(&mut self, calls: &mut Vec<Request>, ok: bool) -> ResultCode {
        if self.released {
            return ResultCode::Released;
        }
        // MX4.A05 calls A06 and A03 in that order.
        self.destroy(calls);
        calls.push(Request::Detach);
        if !ok {
            return ResultCode::CurrentFailed;
        }
        calls.extend([
            Request::DestroyContext,
            Request::ReleaseThread,
            Request::Terminate,
        ]);
        self.released = true;
        ResultCode::Ok
    }

    fn shutdown(
        &mut self,
        mut input: super::port_release::Shutdown,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        if self.safe
            && !input.inline
            && input.cleanup_posted
            && (self
                .counters
                .registry
                .pending
                .iter()
                .any(|turn| !matches!(turn, Pending::Texture | Pending::Release))
                || (self.textures.has_frame() && input.pending.is_none()))
        {
            return ResultCode::MissingDelivery;
        }
        if let Some(pending) = &mut input.pending {
            pending.ready = self.initialized.unwrap_or(pending.ready);
        }
        self.port_released = true;
        input.connected = self.counters.registry.clear(input.connected);
        let mut result = ResultCode::Ok;
        // T13.release replaces message 7 behind any retained message 6.
        // Posted cleanup drains both. Inline or refused cleanup leaves safe turns queued.
        self.counters
            .registry
            .enqueue(Pending::Release, input.holder_posted);
        if input.prepare(
            self.safe,
            &mut self.textures,
            self.surface,
            &mut self.messages.callbacks,
            calls,
        ) {
            if !input.inline {
                self.counters.registry.pending.clear();
            }
            result = self.apply(Operation::Cleanup(input.detach[0], input.detach[1]), calls);
        }
        // T13.release 0082..0098 quits even when the callable post failed.
        calls.push(Request::Quit(self.safe));
        if !self.safe {
            self.counters.registry.pending.clear();
            self.textures.release_cached(false);
        }
        result
    }

    // T13.A03 runs inline or waits for TB6 case 47. A successful cross-thread
    // call cannot return before earlier render messages receive their turns.
    fn waits_for_render(&self, op: Operation) -> bool {
        use surface_queries::Query;
        let registry = &self.counters.registry;
        if self.port_released || registry.pending.is_empty() {
            return false;
        }
        let d = match op {
            Operation::Setup(input) => return input.setup_posted == Some(true),
            Operation::SurfaceDestroyed(id, input) => {
                return registry.window == Some(id)
                    && !registry.delegate
                    && !input.inline
                    && input.checked;
            }
            Operation::Holder(Action::Create(_, d)) => {
                return !d.port_released && !d.inline && d.posted;
            }
            Operation::Enhance(_, _, d)
            | Operation::ClearStarted(d)
            | Operation::SurfaceQuery(
                Query::Valid(_, d) | Query::Ready(_, d) | Query::ResetBlack(_, _, d),
            ) => d,
            Operation::Frame(frame) => frame.dispatch,
            // Manager delivery checks identity before deciding whether to post.
            // Shutdown handles cancellation and retained frames separately.
            _ => return false,
        };
        !d.inline && d.posted && !(self.gate && d.port_released)
    }

    fn apply(&mut self, op: Operation, calls: &mut Vec<Request>) -> ResultCode {
        if self.waits_for_render(op) {
            return ResultCode::MissingDelivery;
        }
        use ResultCode as R;
        match op {
            Operation::Enhance(setting, ready, dispatch) => {
                return self.enhance(setting, ready, dispatch, calls);
            }
            Operation::Measure(value) => return value.read(calls),
            Operation::SurfaceDestroyed(id, input) => {
                return self.surface_destroyed(id, input, calls);
            }
            Operation::SurfaceQuery(query) => return self.surface_query(query, calls),
            Operation::WindowMessage(event) => return self.window_message(event, calls),
            Operation::Setup(input) => return self.setup(input, calls),
            Operation::Listener(event) => self.counters.listener(event, self.port_released, calls),
            Operation::PortRelease(input) => return self.shutdown(input, calls),
            Operation::Holder(Action::Create(..)) if self.port_released => {
                return R::Holder(None);
            }
            Operation::Holder(Action::Release(..)) if self.port_released => {
                return R::Ok;
            }
            Operation::Texture(..) | Operation::Holder(Action::Submit(..))
                if self.port_released =>
            {
                self.counters.registry.enqueue(Pending::Texture, false);
                return self.textures.submit([0, 0], false);
            }
            Operation::Holder(action) => {
                let registry = &mut self.counters.registry;
                if matches!(action, Action::Drain) {
                    match registry.pending.front() {
                        Some(Pending::Release) => {
                            registry.pending.pop_front();
                        }
                        Some(_) => return R::MissingDelivery,
                        None => {}
                    }
                }
                let result = self.textures.holder(action, calls);
                // Invalid trace handles never reach either Android setter.
                if result != R::UnknownHolder {
                    match action {
                        Action::Release(_, false, posted) => {
                            registry.enqueue(Pending::Release, posted)
                        }
                        Action::Submit(_, _, posted) => registry.enqueue(Pending::Texture, posted),
                        _ => {}
                    }
                }
                return result;
            }
            Operation::Texture(args, accepted) => {
                self.counters.registry.enqueue(Pending::Texture, accepted);
                return self.textures.submit(args, accepted);
            }
            Operation::DeliverTexture(mut input) => {
                let pending = &mut self.counters.registry.pending;
                match pending.front() {
                    Some(Pending::Texture) => {
                        pending.pop_front();
                    }
                    Some(_) => return R::MissingDelivery,
                    None => return R::NoTexture,
                }
                input.ready = self.initialized.unwrap_or(input.ready);
                return self.textures.deliver(
                    input,
                    self.surface,
                    &mut self.messages.callbacks,
                    calls,
                );
            }
            Operation::TextureStarted => match self.messages.callbacks.front() {
                Some(window_messages::Callback::Started) => {
                    // TB2.run 0dd6..0de4 invokes A04 only on the main turn.
                    self.messages.callbacks.pop_front();
                    self.counters.notify(calls);
                }
                Some(_) => return R::MissingDelivery,
                None => {}
            },
            Operation::Frame(mut frame) => {
                frame.ready = self.initialized.unwrap_or(frame.ready);
                frame.dispatch.port_released |= self.port_released;
                frame.dispatch.posted &= !self.port_released;
                return self.counters.render(frame, self.gate, self.surface, calls);
            }
            Operation::ClearStarted(mut dispatch) => {
                dispatch.port_released |= self.port_released;
                dispatch.posted &= !self.port_released;
                return self.counters.clear(dispatch, self.gate, calls);
            }
            // MX4.A02 0000..0052 checks type, object, duplicate and validity in order.
            Operation::Create(Window::Other, _) => return R::Unsupported,
            Operation::Create(..) | Operation::Bind(_) | Operation::Swap(_) if self.released => {
                return R::Released;
            }
            Operation::Create(_, _) if self.surface => return R::Exists,
            Operation::Create(Window::Surface(false), _) => return R::Invalid,
            Operation::Create(_, ok) => {
                calls.push(Request::Create);
                self.surface = ok;
                if !ok {
                    return R::CreateFailed;
                }
            }
            Operation::Bind(_) | Operation::Swap(_) if !self.surface => return R::Missing,
            Operation::Swap(ok) => {
                calls.push(Request::Swap);
                // T13.A01 002c..0034 maps false to -3.
                return R::Swap(if ok { 0 } else { -3 });
            }
            Operation::Bind(ok) | Operation::Detach(ok) => {
                calls.push(if matches!(op, Operation::Bind(_)) {
                    Request::Bind
                } else {
                    Request::Detach
                });
                if !ok {
                    return R::CurrentFailed;
                }
            }
            Operation::Destroy => self.destroy(calls),
            Operation::Remove(ok) => {
                if self.surface {
                    calls.push(Request::Detach);
                    if !ok {
                        return R::CurrentFailed;
                    }
                    self.destroy(calls);
                }
            }
            Operation::Release(ok) => return self.release(calls, ok),
            Operation::Cleanup(first, second) => {
                // T13.A05 invokes A03 and A06 before A05 repeats both.
                self.initialized = Some(false);
                calls.extend([Request::ReleaseRenderer, Request::Detach]);
                if !first {
                    return R::CurrentFailed;
                }
                self.destroy(calls);
                return self.release(calls, second);
            }
        }
        R::Ok
    }
}

pub(super) fn project(
    operations: &[Operation],
    gate: bool,
    safe: bool,
    flags: window_setup::Flags,
) -> Vec<Step> {
    let mut handles = Handles {
        gate,
        safe,
        flags,
        messages: window_messages::Messages {
            black: flags.black,
            ..Default::default()
        },
        ..Handles::default()
    };
    operations
        .iter()
        .map(|&op| {
            let mut requests = Vec::new();
            let result = handles.apply(op, &mut requests);
            Step {
                requests,
                result,
                surface: handles.surface,
                released: handles.released,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_detach_preserves_only_the_window_removed_after_detaching() {
        use Operation::*;
        let steps = project(
            &[
                Create(Window::Texture, true),
                Remove(false),
                Release(false),
                Cleanup(true, true),
                Bind(true),
            ],
            false,
            false,
            Default::default(),
        );
        assert!(steps[1].surface);
        assert!(!steps[2].surface && !steps[2].released);
        assert_eq!(
            steps[3].requests,
            [
                Request::ReleaseRenderer,
                Request::Detach,
                Request::Detach,
                Request::DestroyContext,
                Request::ReleaseThread,
                Request::Terminate
            ]
        );
        assert_eq!(steps[4].result, ResultCode::Released);
    }
}

#[cfg(test)]
mod render_order_tests {
    use super::*;
    use crate::model::call_orientation::{native_frame::Dispatch, texture::Delivery};
    #[test]
    fn only_an_earlier_release_can_zero_the_captured_texture() {
        for release_first in [false, true] {
            let mut state = Handles {
                surface: true,
                ..Default::default()
            };
            let mut calls = Vec::new();
            state.apply(
                Operation::Holder(Action::Create(
                    8,
                    Dispatch {
                        inline: true,
                        posted: false,
                        port_released: false,
                    },
                )),
                &mut calls,
            );
            let frame = Operation::Holder(Action::Submit(0, [1, 2], true));
            let release = Operation::Holder(Action::Release(Some(0), false, true));
            let drain = Operation::Holder(Action::Drain);
            let deliver = Operation::DeliverTexture(Delivery {
                ready: true,
                id: 99,
                turns: [0, 0],
                swap: true,
                posted: false,
            });
            let (a, b, first, second) = if release_first {
                (release, frame, drain, deliver)
            } else {
                (frame, release, deliver, drain)
            };
            state.apply(a, &mut calls);
            state.apply(b, &mut calls);
            calls.clear();
            assert_eq!(state.apply(second, &mut calls), ResultCode::MissingDelivery);
            assert!(calls.is_empty());
            assert_eq!(state.apply(first, &mut calls), ResultCode::Ok);
            let result = state.apply(second, &mut calls);
            assert_eq!(
                result,
                if release_first {
                    ResultCode::TextureDiagnostic(-7)
                } else {
                    ResultCode::Ok
                }
            );
            assert!(calls.contains(&Request::DeleteTexture(8)));
            assert!(state.counters.registry.pending.is_empty());
        }
    }
    #[test]
    fn replacing_a_frame_moves_it_behind_older_window_work() {
        let mut state = Handles::default();
        let mut calls = Vec::new();
        let dispatch = Operation::WindowMessage(window_messages::Event::Dispatch(true, true, true));
        state.apply(Operation::Texture([1, 2], true), &mut calls);
        state.counters.registry.enqueue(Pending::Background, true);
        assert_eq!(
            state.apply(dispatch, &mut calls),
            ResultCode::MissingDelivery
        );
        state.apply(Operation::Texture([3, 4], true), &mut calls);
        assert_eq!(state.apply(dispatch, &mut calls), ResultCode::Ok);
        state.apply(Operation::Texture([5, 6], false), &mut calls);
        assert_eq!(
            state.apply(dispatch, &mut calls),
            ResultCode::NoWindowMessage
        );
        assert!(!state.textures.has_frame());
    }

    #[test]
    fn inline_safe_shutdown_leaves_frame_before_release() {
        let mut state = Handles {
            safe: true,
            surface: true,
            ..Default::default()
        };
        let mut calls = Vec::new();
        state.apply(Operation::Texture([1, 2], true), &mut calls);
        state.apply(
            Operation::PortRelease(crate::model::call_orientation::port_release::Shutdown {
                connected: false,
                holder_posted: true,
                inline: true,
                cleanup_posted: false,
                detach: [true, true],
                pending: None,
            }),
            &mut calls,
        );
        assert_eq!(
            state.apply(Operation::Holder(Action::Drain), &mut calls),
            ResultCode::MissingDelivery
        );
        let frame = Delivery {
            ready: true,
            id: 7,
            turns: [0, 0],
            swap: true,
            posted: true,
        };
        assert_eq!(
            state.apply(Operation::DeliverTexture(frame), &mut calls),
            ResultCode::TextureDiagnostic(-6)
        );
        assert_eq!(
            state.apply(Operation::Holder(Action::Drain), &mut calls),
            ResultCode::Ok
        );
        assert!(state.counters.registry.pending.is_empty());
    }

    #[test]
    fn posted_calls_wait_for_earlier_work_without_mutating_it() {
        use surface_queries::Query;
        let mut state = Handles {
            surface: true,
            initialized: Some(true),
            ..Default::default()
        };
        let mut calls = Vec::new();
        let d = Dispatch {
            port_released: false,
            inline: false,
            posted: true,
        };
        state.apply(Operation::Texture([1, 2], true), &mut calls);
        for op in [
            Operation::SurfaceQuery(Query::Valid(false, d)),
            Operation::Holder(Action::Create(1, d)),
            Operation::ClearStarted(d),
            Operation::Enhance(enhancement::Setting::Lanczos(2), false, d),
        ] {
            assert_eq!(state.apply(op, &mut calls), ResultCode::MissingDelivery);
        }
        assert!(calls.is_empty());
        for inline in [true, false] {
            let dispatch = Dispatch {
                inline,
                posted: false,
                ..d
            };
            assert_eq!(
                state.apply(
                    Operation::SurfaceQuery(Query::Valid(false, dispatch)),
                    &mut calls
                ),
                ResultCode::Answer(inline)
            );
        }
        assert_eq!(calls, [Request::Post]);
        assert!(state.textures.has_frame());
        state.apply(Operation::Texture([3, 4], false), &mut calls);
        assert_eq!(
            state.apply(Operation::SurfaceQuery(Query::Valid(false, d)), &mut calls),
            ResultCode::Answer(true)
        );
    }
}
