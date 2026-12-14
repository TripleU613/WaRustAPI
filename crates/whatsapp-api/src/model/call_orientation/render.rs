//! Android 2.26.43.72 FDM video port operations with caller-supplied surface state.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A single manager instance. Keys are participant ordinals.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    /// FDM.A04 predicate.
    pub local: BTreeSet<u32>,
    /// A0A peer ports mapped to hasValidSurface().
    pub peers: BTreeMap<u32, bool>,
    /// A0K presence.
    pub preview: bool,
    /// A0J owner.
    pub screen: Option<u32>,
    /// A0B membership independent of port ownership.
    pub requested: BTreeSet<u32>,
}

/// Operations in invocation order.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// A05 with sharer ordinal.
    Screen(u32),
    /// A0B with participant ordinal and desired state.
    Stream(u32, bool),
    /// A0A with participant ordinal.
    Release(u32),
    /// A07 with the camera provider predicate at 0096.
    Reset(bool),
}

/// Observable port and stream operations, one per action.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// No port or stream operation. Request membership can still change.
    None,
    /// Returned A0J unchanged.
    Reused,
    /// Created A0J after releasing this previous owner if present.
    Created(Option<u32>),
    /// Called startVideoRenderStream.
    Start,
    /// Called stopVideoRenderStream.
    Stop,
    /// Released A0K.
    Preview,
    /// Released the selected peer port.
    Peer,
    /// Released peer keys, screen owner, preview presence and stopCameraPreview call.
    Reset(Vec<u32>, Option<u32>, bool, bool),
}

/// Independent video manager trace.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// Initial ownership and surface validity.
    #[serde(default)]
    pub state: State,
    /// Synchronous calls.
    pub actions: Vec<Action>,
}

/// Final manager state and ordered effects.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Remaining ownership and requested streams.
    pub state: State,
    /// One result per input action.
    pub effects: Vec<Effect>,
}

impl State {
    fn apply(&mut self, action: Action) -> Effect {
        match action {
            // FDM.A05 0000..007e reuses equal sharers before calling STF.A00.
            Action::Screen(key) if self.screen == Some(key) => Effect::Reused,
            Action::Screen(key) => Effect::Created(self.screen.replace(key)),
            Action::Stream(key, enabled) => {
                if self.local.contains(&key) {
                    return Effect::None;
                }
                // A0B 006c jumps back to 002a after removal. Both paths test the surface.
                if enabled {
                    self.requested.insert(key);
                } else {
                    self.requested.remove(&key);
                }
                match (self.peers.get(&key), enabled) {
                    (Some(true), _) => Effect::None,
                    (_, true) => Effect::Start,
                    (_, false) => Effect::Stop,
                }
            }
            // A0A 0010..006a never clears A0B or the screen share.
            Action::Release(key) => {
                if self.local.contains(&key) {
                    if std::mem::take(&mut self.preview) {
                        return Effect::Preview;
                    }
                } else if self.peers.remove(&key).is_some() {
                    return Effect::Peer;
                }
                Effect::None
            }
            // A07 clears A0A and A0C, leaving the distinct A0B map intact.
            Action::Reset(camera) => Effect::Reset(
                std::mem::take(&mut self.peers).into_keys().collect(),
                self.screen.take(),
                std::mem::take(&mut self.preview),
                camera,
            ),
        }
    }
}

impl History {
    /// Project successful calls without allocating native ports.
    pub fn project(mut self) -> Report {
        let effects = self
            .actions
            .into_iter()
            .map(|a| self.state.apply(a))
            .collect();
        Report {
            state: self.state,
            effects,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_survive_surface_suppression_and_reset() {
        let mut state = State {
            peers: [(1, true), (2, false)].into(),
            preview: true,
            ..State::default()
        };
        assert_eq!(state.apply(Action::Stream(1, true)), Effect::None);
        assert_eq!(state.apply(Action::Stream(2, false)), Effect::Stop);
        assert_eq!(state.apply(Action::Screen(1)), Effect::Created(None));
        assert_eq!(state.apply(Action::Screen(1)), Effect::Reused);
        assert_eq!(state.apply(Action::Screen(2)), Effect::Created(Some(1)));
        assert_eq!(
            state.apply(Action::Reset(true)),
            Effect::Reset(vec![1, 2], Some(2), true, true)
        );
        assert_eq!(state.requested, [1].into());
        assert_eq!(state.apply(Action::Stream(1, false)), Effect::Stop);
        assert_eq!(state, State::default());
    }
}
