//! Android 2.26.43.72 T12.A00 and Sfr window snapshots.
use super::{Effect, State};
use serde::{Deserialize, Serialize};

/// Ordinal zero denotes the default T11 engine.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// connectSecondaryEngine.
    Connect(u32),
    /// disconnectSecondaryEngine.
    Disconnect(u32),
    /// CKg window ordinal.
    Available(u32),
    /// onSurfaceSizeChanged window, width and height.
    Size(u32, i32, i32),
    /// onSurfaceDestroyed window and resolved 0lm.A0d.
    Destroy(u32, bool),
}

/// T12.A00 engine and A02 surface snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Route {
    /// Active engine ordinal.
    pub active: u32,
    /// Sfr.A02 window.
    pub window: Option<u32>,
    /// Sfr.A01 and A00.
    pub size: [i32; 2],
}

/// Calls in execution order. Engine ordinal comes first.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Call {
    /// Cfb receives A0H when true, null otherwise.
    Callback(u32, bool),
    /// ADm.
    Attach(u32, u32),
    /// Ca9.
    Resize(u32, u32, [i32; 2]),
    /// CuL.
    Detach(u32, u32),
    /// CuK.
    Destroy(u32, u32),
    /// ABh.
    Apply(u32, State),
    /// T12.A0A is cleared before publishing the engine.
    ClearStarted,
}

impl Route {
    pub(super) fn step(&mut self, event: Event, state: State) -> Effect {
        let old = self.active;
        let target = match event {
            Event::Connect(id) if old == 0 && id != old => id,
            Event::Disconnect(id) if id == old => 0,
            Event::Available(id) => {
                // CKg 0024..003e keeps dimensions even across a new window.
                self.window = Some(id);
                return Effect::Engine(vec![Call::Attach(old, id)]);
            }
            Event::Size(id, w, h) if self.window == Some(id) => {
                self.size = [w, h];
                return Effect::Engine(vec![Call::Resize(old, id, self.size)]);
            }
            Event::Destroy(id, flag) if self.window == Some(id) => {
                // Sfr.A03 resets both dimensions and the referent before CuL/CuK.
                self.window = None;
                self.size = [0, 0];
                return Effect::Engine(vec![if flag {
                    Call::Detach(old, id)
                } else {
                    Call::Destroy(old, id)
                }]);
            }
            _ => return Effect::Skipped,
        };
        // T12.A00 0000..005e transfers the surface before publishing the state.
        let mut calls = vec![Call::Callback(old, false)];
        if let Some(id) = self.window {
            calls.extend([
                Call::Detach(old, id),
                Call::Attach(target, id),
                Call::Resize(target, id, self.size),
            ]);
        }
        calls.extend([
            Call::Apply(target, state),
            Call::ClearStarted,
            Call::Callback(target, true),
        ]);
        self.active = target;
        Effect::Engine(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Operation, project};
    use super::*;
    #[test]
    fn transfers_current_window_and_replays_latest_settings_on_return() {
        use Operation::Route;
        let trace = project(
            false,
            None,
            &[
                Route(Event::Available(1)),
                Route(Event::Size(1, 80, 40)),
                Route(Event::Available(2)),
                Route(Event::Connect(4)),
                Route(Event::Connect(5)),
                Route(Event::Disconnect(5)),
                Operation::Scale(3, None),
                Route(Event::Disconnect(4)),
            ],
        );
        assert_eq!(trace.effects[4], Effect::Skipped);
        assert_eq!(trace.effects[5], Effect::Skipped);
        assert_eq!(
            trace.effects[6],
            Effect::Engine(vec![Call::Apply(4, trace.state)])
        );
        assert_eq!(
            trace.effects[7],
            Effect::Engine(vec![
                Call::Callback(4, false),
                Call::Detach(4, 2),
                Call::Attach(0, 2),
                Call::Resize(0, 2, [80, 40]),
                Call::Apply(0, trace.state),
                Call::ClearStarted,
                Call::Callback(0, true)
            ])
        );
    }
    #[test]
    fn stale_destruction_preserves_size_and_matching_destruction_resets_it() {
        let mut route = Route {
            active: 3,
            window: Some(4),
            size: [10, 20],
        };
        let state = State::default();
        assert_eq!(route.step(Event::Destroy(1, true), state), Effect::Skipped);
        assert_eq!(route.size, [10, 20]);
        assert_eq!(
            route.step(Event::Destroy(4, false), state),
            Effect::Engine(vec![Call::Destroy(3, 4)])
        );
        assert_eq!(
            route.step(Event::Disconnect(3), state),
            Effect::Engine(vec![
                Call::Callback(3, false),
                Call::Apply(0, state),
                Call::ClearStarted,
                Call::Callback(0, true)
            ])
        );
        assert_eq!(route, Route::default());
    }
}
