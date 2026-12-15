//! Android 2.26.43.72 T10, SIC and VoipLiteCamera.
use super::{
    Effect, delivery::Queue, engine_callbacks::Event, engine_switch::Call,
    engine_texture::reset::Window,
};
/// Rjh preview lifecycle.
#[path = "camera_preview.rs"]
pub mod preview;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct Engine {
    attached: bool,
    started: bool,
    subscribed: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Delegate {
    Surface(u32, u32, [i32; 2]),
    Texture(u32, u32, [i32; 2]),
    Remove(u32),
}

/// Per-camera state and calls to SIC.A00, with engine and window ordinals.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Camera {
    #[serde(skip)]
    pub(super) window: Option<Window>,
    engines: BTreeMap<u32, Engine>,
    calls: Vec<Delegate>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    previews: BTreeMap<u32, preview::State>,
}

impl Camera {
    pub(super) fn preview(&mut self, id: u32, action: preview::Action) -> Effect {
        if id == 0 {
            return Effect::Skipped;
        }
        self.previews.entry(id).or_default().apply(action);
        Effect::Preview
    }
    pub(super) fn unused(&self) -> bool {
        self.engines.is_empty() && self.previews.is_empty()
    }
    pub(super) fn unsubscribe(&mut self) {
        for engine in self.engines.values_mut() {
            engine.subscribed = false;
        }
    }
    pub(super) fn frame(&mut self, id: u32, queue: &mut Queue) -> Effect {
        if id == 0 {
            return Effect::Skipped;
        }
        // Both camera entry points set A03 before checking A02.
        let engine = self.engines.entry(id).or_default();
        if !std::mem::replace(&mut engine.started, true) && engine.subscribed {
            queue.enqueue(Event::Started);
            Effect::CameraStarted(id)
        } else {
            Effect::Skipped
        }
    }

    pub(super) fn apply(&mut self, call: &Call, queue: &mut Queue) {
        match *call {
            Call::Callback(id, on) if id != 0 => {
                self.engines.entry(id).or_default().subscribed = on
            }
            Call::Attach(id, _) if id != 0 => {
                // ADm resets A03 on every attach, A00 gates only T0y.
                let engine = self.engines.entry(id).or_default();
                engine.started = false;
                if !std::mem::replace(&mut engine.attached, true) && engine.subscribed {
                    queue.enqueue(Event::Ready);
                }
            }
            Call::Resize(id, window, size) if id != 0 => {
                // Ca9 dispatches Cia for SurfaceTexture and Cib for Surface.
                match self.window {
                    Some(Window::Texture(..)) => {
                        if let Some(p) = self.previews.get_mut(&id) {
                            p.resize(preview::Source::Texture(window), size);
                        }
                        self.calls.push(Delegate::Texture(id, window, size))
                    }
                    Some(Window::Surface(_)) => {
                        if let Some(p) = self.previews.get_mut(&id) {
                            p.resize(preview::Source::Surface(window), size);
                        }
                        self.calls.push(Delegate::Surface(id, window, size))
                    }
                    _ => {}
                }
                if self.engines.entry(id).or_default().subscribed {
                    queue.enqueue(Event::Resized(size[0], size[1]));
                }
            }
            Call::Detach(id, _) | Call::Destroy(id, _) if id != 0 => {
                // CuL delegates to CuK. CXA runs before A00 is checked.
                if let Some(p) = self.previews.get_mut(&id) {
                    p.clear();
                }
                self.calls.push(Delegate::Remove(id));
                let engine = self.engines.entry(id).or_default();
                if std::mem::take(&mut engine.attached) && engine.subscribed {
                    queue.enqueue(Event::Removed);
                }
            }
            _ => {} // T10.ABh returns immediately.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Operation, engine_callbacks::Call as Port, project};
    use super::*;
    fn run(json: &str) -> super::super::Trace {
        let ops: Vec<Operation> = serde_json::from_str(json).unwrap();
        project(false, None, &ops)
    }
    #[test]
    fn transfer_resizes_before_subscription_and_frames_are_latched() {
        let t = run(
            r#"[{"surface":{"available":[2,{"window":{"texture":[26,false]},"driver":"ready"},null]}},{"surface":{"connect":7}},{"port":{"add":4}},{"camera_frame":7},{"camera_frame":7},"deliver","deliver"]"#,
        );
        assert_eq!(t.camera.calls, [Delegate::Texture(7, 2, [0, 0])]);
        assert_eq!(t.effects[3], Effect::CameraStarted(7));
        assert_eq!(t.effects[4], Effect::Skipped);
        assert_eq!(t.effects[5], Effect::Port(vec![Port::Broadcast(1)]));
        assert_eq!(t.effects[6], Effect::Skipped);
    }
    #[test]
    fn subscribed_surface_callbacks_follow_delegate_order() {
        let t = run(
            r#"[{"surface":{"connect":7}},{"surface":{"available":[2,{"window":{"surface":true},"driver":"ready"},null]}},{"surface":{"size":[2,33,44,{"window":"other","black":false,"swap":true}]}},{"surface":{"destroy":[2,true]}},"deliver","deliver","deliver"]"#,
        );
        assert_eq!(
            t.camera.calls,
            [Delegate::Surface(7, 2, [33, 44]), Delegate::Remove(7)]
        );
        assert_eq!(
            t.effects[4..],
            [
                Effect::Port(vec![Port::Connected, Port::Available(true)]),
                Effect::Port(vec![Port::Size(33, 44)]),
                Effect::Port(vec![Port::Available(false)])
            ]
        );
    }
}
