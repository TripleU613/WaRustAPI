//! Android 2.26.43.72 VoipActivityV2.onBackPressed dispatch.
use super::pip::{Leave, Minimize};
use serde::{Deserialize, Serialize};

/// Back callback. Optional predicates default to false.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Back {
    /// Shared PiP inputs. Back ignores share_flag.
    pub back: Leave,
    /// Earlier consumers and fallback conditions.
    #[serde(default)]
    pub ui: Ui,
}

/// Observations in onBackPressed, named by their APK fields where meaning is unknown.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    /// A0O exists.
    pub overlay: bool,
    /// ContactPickerFragment.A58 result.
    pub picker_consumed: bool,
    /// A0L exists and F3H.A07 is true.
    pub panel: bool,
    /// A0I exists. Value indicates whether A0f or A1R holds a non-null value.
    pub model: Option<bool>,
    /// A0D exists and A02(true) consumes Back.
    pub handled: bool,
    /// A0X exists, A01 equals zero and F3K.A02 exists.
    pub surface: Option<Surface>,
    /// A2N matches the pending call lock-screen action.
    pub lock_action: bool,
    /// Fresh A0Z state is RECEIVED_CALL or REJOINING (1Cp.A04).
    pub pending: bool,
    /// Feature 0x3cea.
    pub notify: bool,
}

/// F0D fields checked before delegating Back.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Surface {
    /// A0u.
    pub u: bool,
    /// A0h.
    pub h: bool,
    /// A0F is an incoming call state.
    pub incoming: bool,
    /// A01.
    pub stage: i32,
}

/// Ordered effects. Helper names denote calls, without simulating their internals.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Call A1g.
    Overlay,
    /// Picker consumes Back.
    PickerConsumed,
    /// Call A1f.
    ClosePicker,
    /// Call F3H.A06(false).
    HidePanel,
    /// Call DmR.A0x.
    ResetModel,
    /// A0D consumed Back.
    Handled,
    /// Shared A2L/A2K result.
    Pip(Minimize),
    /// logBackPressed after successful entry.
    LogBack,
    /// CIU.A02 receives zero via 2LB.A0v.
    WriteZero,
    /// F3K.A08.
    SurfaceBack,
    /// FAz.A00 backgrounded_while_pending_call.
    BackgroundPending,
    /// Delegate to superclass.
    SuperBack,
}

impl Back {
    /// Follow the callback through its first return or builder assertion.
    pub fn project(&self) -> Vec<Action> {
        use Action::*;
        let ui = &self.ui;
        if ui.overlay {
            return vec![Overlay];
        }
        if self.back.picker {
            return vec![if ui.picker_consumed {
                PickerConsumed
            } else {
                ClosePicker
            }];
        }
        if ui.panel {
            return if ui.model.is_some() {
                vec![HidePanel, ResetModel]
            } else {
                vec![HidePanel]
            };
        }
        if ui.model == Some(true) {
            return vec![ResetModel];
        }
        if ui.handled {
            return vec![Handled];
        }
        let result = self.back.minimize();
        match result {
            Minimize::Entered => return vec![Pip(result), LogBack],
            Minimize::MissingBuilder => return vec![Pip(result)],
            _ => {}
        }
        let mut actions = vec![Pip(result), WriteZero];
        // 0110/0118 jump to 0176 unless both flags are set.
        if let Some(s) = &ui.surface
            && !(s.u && s.h)
            && (s.incoming || (1..=4).contains(&s.stage))
        {
            actions.push(SurfaceBack);
            return actions;
        }
        if ui.pending && ui.lock_action && ui.notify {
            actions.push(BackgroundPending);
        }
        actions.push(SuperBack);
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    #[test]
    fn back_priority_and_fallback() {
        let mut input:Back=serde_json::from_str(r#"{"back":{"mode":1,"sdk":26,"feature":true,"picker":true,"share_flag":true,"builder":true,"app_op":0,"waiting":false,"call":{"state":"connected_lonely","connected":false,"video":true,"self_video":false,"self_upgrade":false,"peer_upgrade":false},"entered":true},"ui":{"overlay":true,"panel":true,"model":false,"surface":{"stage":4},"pending":true,"lock_action":true,"notify":true}}"#).unwrap();
        assert_eq!(input.project(), [Overlay]);
        input.ui.overlay = false;
        assert_eq!(input.project(), [ClosePicker]);
        input.back.picker = false;
        assert_eq!(input.project(), [HidePanel, ResetModel]);
        input.ui.panel = false;
        assert_eq!(input.back.project(), Minimize::Skipped);
        assert_eq!(input.project(), [Pip(Minimize::Entered), LogBack]);
        input.back.entered = Some(false);
        assert_eq!(
            input.project(),
            [Pip(Minimize::Refused), WriteZero, SurfaceBack]
        );
        input.ui.surface.as_mut().unwrap().stage = 5;
        assert_eq!(
            input.project(),
            [
                Pip(Minimize::Refused),
                WriteZero,
                BackgroundPending,
                SuperBack
            ]
        );
    }
}
