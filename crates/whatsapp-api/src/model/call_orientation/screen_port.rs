//! Android 2.26.43.72 FDK callbacks use object identity independently of the sharer.
use super::render::Effect;
use serde::{Deserialize, Serialize};

/// Callback ordinals identify ports, not participant keys.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Callback {
    /// BqG.
    Connect(u64),
    /// CPj ignores the dimensions.
    Size(u64),
    /// BtJ.
    Disconnect(u64),
    /// COI.
    Pause(u64),
    /// COJ.
    Resume(u64),
}

/// Screen selection and binding. Port zero denotes a pre-existing selection.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Binding {
    /// Allocation number of the latest A0J. Selection exists only with a screen owner.
    pub generation: u64,
    /// A0I, retained until a matching disconnect or replacement binding.
    pub bound: Option<u64>,
    /// Most recent CjD target, independent of A0I.
    pub target: Option<u64>,
}

impl Binding {
    pub(super) fn callback(&mut self, selected: bool, event: Callback) -> Effect {
        match event {
            // FDK.BqG 0010 and CPj 0008 compare against A0J by reference.
            Callback::Connect(port) | Callback::Size(port)
                if selected && port == self.generation =>
            {
                self.bound = Some(port);
                self.target = Some(port);
                Effect::ScreenBind(port)
            }
            // BtJ 0010 checks A0I even after the selection changes.
            Callback::Disconnect(port) if self.bound == Some(port) => {
                self.bound = None;
                self.target = None;
                Effect::ScreenUnbind
            }
            // COJ 0020 issues CjD without reading or updating either field.
            Callback::Resume(port) => {
                self.target = Some(port);
                Effect::ScreenPoint(port)
            }
            _ => Effect::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_orientation::render::{Action, History, State};

    #[test]
    fn late_callbacks_follow_port_identity_across_reselection() {
        use Action::{Screen, ScreenCallback as Event};
        use Callback::{Connect, Disconnect, Resume, Size};
        let result = History {
            factory: None,
            state: State::default(),
            actions: vec![
                Screen(7),
                Event(Connect(1)),
                Screen(8),
                Screen(7),
                Screen(7),
                Event(Size(1)),
                Event(Disconnect(1)),
                Event(Size(3)),
                Event(Resume(1)),
                Event(Disconnect(1)),
            ],
        }
        .project();
        assert_eq!(
            &result.effects[5..],
            &[
                Effect::None,
                Effect::ScreenUnbind,
                Effect::ScreenBind(3),
                Effect::ScreenPoint(1),
                Effect::None
            ]
        );
        assert_eq!(
            result.state.binding,
            Some(Binding {
                generation: 3,
                bound: Some(3),
                target: Some(1)
            })
        );
    }
}
