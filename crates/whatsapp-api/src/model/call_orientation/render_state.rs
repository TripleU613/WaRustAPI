//! Android 2.26.43.72 T12.A01 render-state transitions.
use super::egl_surface::enhancement::Setting;
use serde::{Deserialize, Serialize};
/// VoipLiteCamera secondary engine.
#[path = "engine_camera.rs"]
pub mod camera;
#[path = "engine_delivery.rs"]
mod delivery;
/// T12 primary brightness measurements.
#[path = "engine_brightness.rs"]
pub mod engine_brightness;
/// T12 callbacks, listeners and release.
#[path = "engine_callbacks.rs"]
pub mod engine_callbacks;
/// T12 engine routing and surface transfers.
#[path = "engine_switch.rs"]
pub mod engine_switch;
/// T12 primary surface texture lifecycle.
#[path = "engine_texture.rs"]
pub mod engine_texture;
/// Route surface changes into the primary worker.
#[path = "engine_routing.rs"]
pub mod routing;

/// SjQ.A07 initializes numeric fields to zero and nested settings to null.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct State {
    /// SjQ.A01.
    pub scale: i32,
    /// SjQ.A02.
    pub lanczos: i32,
    /// SjQ.A00 as raw binary32.
    pub radius_bits: u32,
    /// SjQ.A06.
    pub black: bool,
    /// SjQ.A05, SWg constructor arguments.
    pub video: Option<([u32; 4], bool)>,
    /// SjQ.A03, SWf constructor arguments.
    pub thresholds: Option<(u32, u32, i32, bool, i32)>,
    /// SjQ.A04, SXY constructor arguments.
    pub edges: Option<([i32; 6], bool, bool)>,
}

/// Ordered public T12 setters.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    /// Select Rjh for a secondary engine and optionally act on its wrapper.
    Preview(u32, camera::preview::Action),
    /// VoipLiteCamera reached its T10 first-frame check for this engine.
    CameraFrame(u32),
    /// Surface routing with worker observations.
    Surface(routing::Event),
    /// Deliver the next callback scheduled by the primary GL worker.
    Deliver,
    /// Submit or run a primary texture task.
    Texture(engine_texture::Action),
    /// Direct or queued primary measurement.
    Brightness(engine_brightness::Query),
    /// Delivered engine callback or public listener operation.
    Port(engine_callbacks::Event),
    /// T12 engine selection and surface callbacks.
    Route(engine_switch::Event),
    /// Scale and optional setScaleTypeForVR flag write.
    Scale(i32, Option<bool>),
    /// BrE and setCornerRadius.
    RadiusBits(u32),
    /// shouldDrawBlackColorPreRender.
    Black(bool),
    /// Enhancement setter and observed T11.A0I for direct composite setters.
    Enhance(Setting, bool),
}

/// Effects in setter order. The suppressed paths still occupy a step.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Applied an explicit Rjh input.
    Preview,
    /// T10 emitted T0x for the camera ordinal.
    CameraStarted(u32),
    /// Engine calls and primary worker outcomes in their respective orders.
    Surface(Vec<engine_switch::Call>, Vec<engine_texture::Outcome>),
    /// Texture cache, pending work and GL effects.
    Texture(engine_texture::Outcome),
    /// Primary measurement result.
    Brightness(engine_brightness::Outcome),
    /// Ordered port responses.
    Port(Vec<engine_callbacks::Call>),
    /// Ordered T12 engine calls.
    Engine(Vec<engine_switch::Call>),
    /// TZk.ABh receives the complete replacement snapshot.
    Apply(State),
    /// T11.A0B receives a composite brightness setter.
    Direct(Setting),
    /// No engine call.
    Skipped,
}

/// T12 state for one allocation.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Trace {
    /// Camera adapter state and ordered delegate calls.
    #[serde(skip_serializing_if = "camera::Camera::unused")]
    pub camera: camera::Camera,
    /// Undelivered worker callbacks, including the scheduled head.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_callbacks: Option<usize>,
    /// Final callback state for traces with port events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<engine_callbacks::Port>,
    /// Engine and surface after explicit routing events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<engine_switch::Route>,
    /// Final A03, initially read from 0x103e.
    pub scale_guard: bool,
    /// Final A01.
    pub state: State,
    /// Includes an initial preview setter when supplied by the factory.
    pub effects: Vec<Effect>,
}
impl Trace {
    fn route_event(&mut self, event: engine_switch::Event) -> Effect {
        let result = self.route.get_or_insert_default().step(event, self.state);
        // A00 resets A0A on an actual engine transfer only.
        if let Effect::Engine(calls) = &result
            && calls.contains(&engine_switch::Call::ClearStarted)
            && let Some(port) = &mut self.port
        {
            port.started = false;
        }
        result
    }

    fn step(
        &mut self,
        op: Operation,
        remote: bool,
        textures: &mut engine_texture::Worker,
        callbacks: &mut delivery::Queue,
    ) -> Effect {
        match op {
            Operation::Preview(id, action) => return self.camera.preview(id, action),
            Operation::CameraFrame(id) => return self.camera.frame(id, callbacks),
            Operation::Deliver => {
                let Some(event) = callbacks.pop() else {
                    return Effect::Skipped;
                };
                return self
                    .port
                    .get_or_insert_default()
                    .step(event, remote, &mut self.route);
            }
            Operation::Texture(action) => {
                let released = self.port.as_ref().is_some_and(|p| p.released);
                let mut out = textures.step(action, released);
                callbacks.capture(
                    &mut out.calls,
                    !released && self.route.is_none_or(|route| route.active == 0),
                );
                return Effect::Texture(out);
            }
            Operation::Brightness(query) => {
                let query = if textures.cleaned() {
                    query.after_cleanup()
                } else {
                    query
                };
                return Effect::Brightness(
                    query.read(self.port.as_ref().is_some_and(|p| p.released)),
                );
            }
            Operation::Port(event) => {
                let event = if let engine_callbacks::Event::Release(initialized, accepted) = event {
                    textures.schedule_cleanup(accepted);
                    self.camera.unsubscribe();
                    engine_callbacks::Event::Release(callbacks.stop() || initialized, accepted)
                } else {
                    event
                };
                if matches!(event, engine_callbacks::Event::Clear)
                    && !self.port.as_ref().is_some_and(|p| p.released)
                {
                    textures.clear_started();
                }
                return self
                    .port
                    .get_or_insert_default()
                    .step(event, remote, &mut self.route);
            }
            Operation::Route(event) => return self.route_event(event),
            Operation::Surface(event) => return self.surface(event, textures, callbacks),
            Operation::Scale(value, guard) => {
                // setScaleTypeForVR writes A03 first. The jump at 004e
                // re-enters the update path for any nonzero scale.
                if let Some(value) = guard {
                    self.scale_guard = value;
                }
                if self.scale_guard && value == 0 {
                    return Effect::Skipped;
                }
                self.state.scale = value;
            }
            Operation::RadiusBits(bits) => self.state.radius_bits = bits,
            Operation::Black(value) => self.state.black = value,
            Operation::Enhance(setting, ready) => match setting {
                Setting::Lanczos(value) => self.state.lanczos = value,
                Setting::Video(bits, on) => self.state.video = Some((bits, on)),
                Setting::Thresholds(a, b, c, d, e) => self.state.thresholds = Some((a, b, c, d, e)),
                Setting::Edges(args, a, b) => self.state.edges = Some((args, a, b)),
                // These three methods check T11.A0I and bypass T12.A01.
                Setting::Interval(_) | Setting::PixelStep(_) | Setting::Overexposure(_) => {
                    return if ready && !textures.cleaned() {
                        Effect::Direct(setting)
                    } else {
                        Effect::Skipped
                    };
                }
            },
        }
        if let Some(route) = self.route {
            return Effect::Engine(vec![engine_switch::Call::Apply(route.active, self.state)]);
        }
        Effect::Apply(self.state)
    }
}

/// Project one serialized sequence of T12 updates without native rendering.
pub fn project(scale_guard: bool, preview: Option<bool>, operations: &[Operation]) -> Trace {
    project_for_port(false, scale_guard, preview, operations)
}

/// Project T12 events with the factory's A0F remote predicate.
pub fn project_for_port(
    remote: bool,
    scale_guard: bool,
    preview: Option<bool>,
    operations: &[Operation],
) -> Trace {
    let mut textures = engine_texture::Worker::default();
    let mut callbacks = delivery::Queue::default();
    let mut trace = Trace {
        camera: camera::Camera::default(),
        pending_callbacks: None,
        port: None,
        route: None,
        scale_guard,
        state: State::default(),
        effects: Vec::new(),
    };
    for op in preview
        .map(Operation::Black)
        .into_iter()
        .chain(operations.iter().copied())
    {
        let effect = trace.step(op, remote, &mut textures, &mut callbacks);
        // Only the primary T11 uses this worker. A transfer back applies the full snapshot.
        if !trace.port.as_ref().is_some_and(|p| p.released) {
            match &effect {
                Effect::Apply(state) => textures.submit_settings(*state),
                Effect::Engine(calls) => {
                    for call in calls {
                        if let engine_switch::Call::Apply(0, state) = call {
                            textures.submit_settings(*state);
                        }
                    }
                }
                _ => {}
            }
        }
        trace.effects.push(effect);
    }
    trace.pending_callbacks = callbacks.pending();
    trace
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_only_suppresses_zero_and_vr_writes_persist() {
        let trace = project(
            true,
            None,
            &[
                Operation::Scale(-1, None),
                Operation::Scale(0, None),
                Operation::Scale(0, Some(false)),
                Operation::Scale(2, Some(true)),
            ],
        );
        assert_eq!(trace.effects[1], Effect::Skipped);
        assert!(matches!(
            trace.effects[0],
            Effect::Apply(State { scale: -1, .. })
        ));
        assert!(matches!(
            trace.effects[2],
            Effect::Apply(State { scale: 0, .. })
        ));
        assert_eq!(trace.state.scale, 2);
        assert!(trace.scale_guard);
    }
    #[test]
    fn snapshots_preserve_float_bits_and_direct_calls_leave_state_unchanged() {
        let direct = Setting::PixelStep(7);
        let trace = project(
            false,
            Some(true),
            &[
                Operation::RadiusBits(0x80000000),
                Operation::Enhance(Setting::Video([1, 2, 3, 4], true), false),
                Operation::Enhance(direct, false),
                Operation::Enhance(direct, true),
            ],
        );
        assert!(trace.state.black);
        assert_eq!(trace.state.radius_bits, 0x80000000);
        assert_eq!(trace.effects[2], Effect::Apply(trace.state));
        assert_eq!(trace.effects[3], Effect::Skipped);
        assert_eq!(trace.effects[4], Effect::Direct(direct));
    }
}
