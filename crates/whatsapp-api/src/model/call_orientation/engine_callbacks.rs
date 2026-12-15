//! Android 2.26.43.72 TDU case 20 and TAx case 21.
use super::{Effect, engine_switch::Route};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Events are supplied in executor delivery order.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// T0x.
    Started,
    /// T0y.
    Ready,
    /// T0z.
    Removed,
    /// T0w width and height.
    Resized(i32, i32),
    /// addRenderListener ordinal.
    Add(u32),
    /// removeRenderListener ordinal.
    Remove(u32),
    /// notifyWhenReady.
    Rearm,
    /// clearRendererStarted.
    Clear,
    /// hasValidSurface or readyToNotify.
    Valid,
    /// release with executor initialization and primary cleanup acceptance.
    Release(bool, bool),
}

/// Observable calls in APK order.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Call {
    /// BqG.
    Connected,
    /// COJ.
    Resumed,
    /// COI.
    Paused,
    /// CKf.
    Available(bool),
    /// CPj.
    Size(i32, i32),
    /// CCg for an added listener.
    Immediate(u32),
    /// CCg count for the current listener set.
    Broadcast(usize),
    /// Returned A09.
    Valid(bool),
    /// TCz case 13 dispatched to the default engine.
    ClearPrimary,
    /// Cfb(null) on the active engine.
    Unsubscribe(u32),
    /// 098.A03.
    StopCallbacks,
    /// TB2 case 10 submission outcome.
    Cleanup(bool),
    /// T11.A0H shutdown.
    Shutdown,
    /// BtJ.
    Disconnected,
}

/// T12 atomic flags and listener membership.
#[derive(Default, Debug, PartialEq, Eq, Serialize)]
pub struct Port {
    /// A09.
    pub valid: bool,
    /// A0A.
    pub started: bool,
    /// A0B.
    pub connected: bool,
    /// A0C.
    pub released: bool,
    /// A08 ordinals in sorted order for inspection.
    pub listeners: BTreeSet<u32>,
}

impl Port {
    pub(super) fn step(&mut self, event: Event, remote: bool, route: &mut Option<Route>) -> Effect {
        let mut calls = Vec::new();
        match event {
            Event::Add(id) => {
                self.listeners.insert(id);
                // T12 ignores add's return value, including duplicate membership.
                if self.started && self.valid {
                    calls.push(Call::Immediate(id));
                }
            }
            Event::Remove(id) => {
                self.listeners.remove(&id);
            }
            Event::Rearm => self.connected = false,
            Event::Clear => {
                self.started = false;
                calls.push(Call::ClearPrimary);
            }
            Event::Valid => calls.push(Call::Valid(self.valid)),
            Event::Release(initialized, accepted) => {
                self.listeners.clear();
                let first = !std::mem::replace(&mut self.released, true);
                calls.push(Call::Unsubscribe(route.map_or(0, |r| r.active)));
                if initialized {
                    calls.push(Call::StopCallbacks);
                }
                if first {
                    calls.extend([Call::Cleanup(accepted), Call::Shutdown]);
                }
                if std::mem::take(&mut self.connected) {
                    calls.push(Call::Disconnected);
                }
                if let Some(r) = route {
                    r.window = None;
                    r.size = [0, 0];
                }
            }
            // TAx 0804..0814 checks A0C before inspecting TUY.
            _ if self.released => {}
            Event::Started => {
                if !std::mem::replace(&mut self.started, true) && !self.listeners.is_empty() {
                    calls.push(Call::Broadcast(self.listeners.len()));
                }
            }
            Event::Ready => {
                self.started = false;
                self.valid = true;
                // Both 08ca and 184e jump to CKf(true) at 1896.
                calls.push(if std::mem::replace(&mut self.connected, true) {
                    Call::Resumed
                } else {
                    Call::Connected
                });
                calls.push(Call::Available(true));
            }
            Event::Removed => {
                self.valid = false;
                if remote {
                    calls.push(Call::Paused);
                }
                calls.push(Call::Available(false));
            }
            Event::Resized(w, h) => calls.push(Call::Size(w, h)),
        }
        Effect::Port(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_ready_and_listener_add_have_distinct_guards() {
        let mut p = Port::default();
        let mut run = |event| p.step(event, true, &mut None);
        run(Event::Add(1));
        assert_eq!(run(Event::Started), Effect::Port(vec![Call::Broadcast(1)]));
        assert_eq!(run(Event::Add(1)), Effect::Port(vec![]));
        run(Event::Ready);
        run(Event::Started);
        assert_eq!(run(Event::Add(1)), Effect::Port(vec![Call::Immediate(1)]));
        assert_eq!(
            run(Event::Removed),
            Effect::Port(vec![Call::Paused, Call::Available(false)])
        );
        assert_eq!(
            run(Event::Ready),
            Effect::Port(vec![Call::Resumed, Call::Available(true)])
        );
        assert!(!p.started);
    }
    #[test]
    fn release_ignores_late_callbacks_and_shuts_down_once() {
        let mut p = Port::default();
        let mut route = Some(Route {
            active: 4,
            window: Some(3),
            size: [10, 20],
        });
        p.step(Event::Ready, false, &mut route);
        assert_eq!(
            p.step(Event::Release(true, false), false, &mut route),
            Effect::Port(vec![
                Call::Unsubscribe(4),
                Call::StopCallbacks,
                Call::Cleanup(false),
                Call::Shutdown,
                Call::Disconnected
            ])
        );
        assert_eq!(
            p.step(Event::Removed, false, &mut route),
            Effect::Port(vec![])
        );
        assert!(p.valid);
        assert_eq!(route.unwrap().window, None);
        assert_eq!(
            p.step(Event::Release(true, true), false, &mut route),
            Effect::Port(vec![Call::Unsubscribe(4), Call::StopCallbacks])
        );
    }
}
