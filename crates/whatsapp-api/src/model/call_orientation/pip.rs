//! VoipActivityV2.A5p in Android 2.26.43.72. Rectangles use left, top, right, bottom.
use serde::{Deserialize, Serialize};

/// Offline layout callbacks sharing one call view model.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    /// Initial DmR.A1D, absent when the view model is missing.
    pub landscape: Option<bool>,
    /// Ordered callbacks.
    pub pip: Vec<Layout>,
}

/// Android view and system inputs sampled at a layout callback.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// Previous local bounds.
    pub old: [i32; 4],
    /// Current local bounds.
    pub new: [i32; 4],
    /// Output rectangle after getGlobalVisibleRect, even on false.
    pub visible: [i32; 4],
    /// Android SDK level.
    pub sdk: i32,
    /// Picture-in-picture system feature.
    pub feature: bool,
    /// checkOp result or null on caught exception.
    pub app_op: Option<i32>,
    /// Activity field A00.
    pub mode: i32,
    /// Whether A04 exists.
    pub builder: bool,
}

/// Side effects for one callback.
#[derive(Debug, Serialize)]
pub struct Update {
    /// Rectangle submitted to the system, if any.
    pub source_hint: Option<[i32; 4]>,
    /// Resulting DmR.A1D, absent without a view model.
    pub landscape: Option<bool>,
    /// Whether A0C and A08 are requested.
    pub refresh: bool,
}

impl Trace {
    /// Replay callbacks. The A04 assertion stops processing before view-model updates.
    pub fn project(&self) -> Result<Vec<Update>, &'static str> {
        let mut landscape = self.landscape;
        self.pip
            .iter()
            .map(|row| {
                let changed = row.old != row.new;
                // A2L and A2D, then A5p offset 003c.
                let hint = changed && allowed(row.sdk, row.feature, row.app_op) && row.mode == 3;
                if hint && !row.builder {
                    return Err("PiP Params Builder is null");
                }
                let before = landscape;
                if changed && landscape.is_some() {
                    let [left, top, right, bottom] = row.visible;
                    // Rect.width/height use Java int subtraction. LX/2LD.A1K compares strictly.
                    landscape = Some(right.wrapping_sub(left) > bottom.wrapping_sub(top));
                }
                Ok(Update {
                    source_hint: hint.then_some(row.visible),
                    landscape,
                    refresh: before != landscape,
                })
            })
            .collect()
    }
}

/// Input to VoipActivityV2.onUserLeaveHint.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leave {
    /// Current activity mode A00.
    pub mode: i32,
    /// Android SDK level.
    pub sdk: i32,
    /// System PiP feature.
    pub feature: bool,
    /// AppOps result, absent on caught failure.
    pub app_op: Option<i32>,
    /// Contact picker present.
    pub picker: bool,
    /// Screen share A0G equals TRUE.
    pub share_flag: bool,
    /// Separate getCallInfo() lookup returned a waiting room.
    pub waiting: bool,
    /// Call passed to A2K, absent if unavailable.
    pub call: Option<Call>,
    /// A04 builder exists.
    pub builder: bool,
    /// System entry result, absent for caught exception.
    pub entered: Option<bool>,
}

/// Snapshot of the call predicates used during minimization.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// Raw call state category.
    pub state: State,
    /// Default peer state, absent without that peer.
    pub peer_state: Option<i32>,
    /// CallInfo.hasConnectedPeer().
    pub connected: bool,
    /// CallInfo.isVideoEnabled.
    pub video: bool,
    /// CallInfo.isSelfVideoEnabled().
    pub self_video: bool,
    /// Local upgrade requested.
    pub self_upgrade: bool,
    /// Remote upgrade requested.
    pub peer_upgrade: bool,
}

/// Raw states distinguished by A2K.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// ACTIVE.
    Active,
    /// CONNECTED_LONELY.
    ConnectedLonely,
    /// All remaining states.
    Other,
}

/// Result of the leave callback. Only success calls A1B(0).
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Minimize {
    /// No entry request.
    Skipped,
    /// A04 assertion before the system call.
    MissingBuilder,
    /// System returned false.
    Refused,
    /// System threw a caught exception.
    Exception,
    /// System returned true.
    Entered,
}

impl Leave {
    /// Project entry without opening a window.
    pub fn project(&self) -> Minimize {
        if self.picker || self.share_flag {
            return Minimize::Skipped;
        }
        self.minimize()
    }

    pub(super) fn minimize(&self) -> Minimize {
        let Some(call) = &self.call else {
            return Minimize::Skipped;
        };
        if !allowed(self.sdk, self.feature, self.app_op) || self.mode == 0 {
            return Minimize::Skipped;
        }
        // A2K 002c jumps directly to 006c, past the upgrade check.
        if !(self.waiting && call.self_video) {
            // A0a remaps ACTIVE with ParticipantInfo.hasIncomingCall (2 or 3).
            // A2K 005c checks the raw CONNECTED_LONELY state independently.
            let eligible = match call.state {
                State::Active => call.connected && !matches!(call.peer_state, Some(2 | 3)),
                State::ConnectedLonely => true,
                State::Other => false,
            };
            if !call.video || !eligible || call.self_upgrade || call.peer_upgrade {
                return Minimize::Skipped;
            }
        }
        if !self.builder {
            return Minimize::MissingBuilder;
        }
        match self.entered {
            Some(true) => Minimize::Entered,
            Some(false) => Minimize::Refused,
            None => Minimize::Exception,
        }
    }
}

// VoipActivityV2.A2L and A2D.
pub(super) fn allowed(sdk: i32, feature: bool, app_op: Option<i32>) -> bool {
    sdk >= 26 && feature && app_op == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> Layout {
        Layout {
            old: [0; 4],
            new: [0, 0, 1, 2],
            visible: [3, 4, 9, 5],
            sdk: 26,
            feature: true,
            app_op: Some(0),
            mode: 3,
            builder: true,
        }
    }
    #[test]
    fn hint_and_rotation_are_independent() {
        let updates = Trace {
            landscape: Some(false),
            pip: vec![
                Layout {
                    old: row().new,
                    ..row()
                },
                Layout {
                    app_op: None,
                    builder: false,
                    ..row()
                },
                row(),
                Layout {
                    visible: [0; 4],
                    sdk: 25,
                    ..row()
                },
            ],
        }
        .project()
        .unwrap();
        assert!(!updates[0].refresh && updates[0].source_hint.is_none());
        assert!(updates[1].refresh && updates[1].source_hint.is_none());
        assert_eq!(updates[2].source_hint, Some(row().visible));
        assert!(!updates[2].refresh);
        assert_eq!(updates[3].landscape, Some(false));
        assert!(updates[3].refresh && updates[3].source_hint.is_none());
    }
    #[test]
    fn builder_required_only_for_submission() {
        let mut trace = Trace {
            landscape: None,
            pip: vec![Layout {
                builder: false,
                ..row()
            }],
        };
        assert!(trace.project().is_err());
        trace.pip[0].mode = 2;
        assert_eq!(trace.project().unwrap()[0].landscape, None);
    }
    #[test]
    fn minimize_branches() {
        let mut leave = Leave {
            mode: 1,
            sdk: 26,
            feature: true,
            app_op: Some(0),
            picker: false,
            share_flag: false,
            waiting: false,
            builder: true,
            entered: Some(true),
            call: Some(Call {
                state: State::Active,
                connected: true,
                peer_state: Some(2),
                video: true,
                self_video: true,
                self_upgrade: false,
                peer_upgrade: false,
            }),
        };
        assert_eq!(leave.project(), Minimize::Skipped);
        leave.call.as_mut().unwrap().peer_state = None;
        assert_eq!(leave.project(), Minimize::Entered);
        leave.call.as_mut().unwrap().connected = false;
        assert_eq!(leave.project(), Minimize::Skipped);
        leave.call.as_mut().unwrap().state = State::ConnectedLonely;
        assert_eq!(leave.project(), Minimize::Entered);
        leave.call.as_mut().unwrap().peer_upgrade = true;
        assert_eq!(leave.project(), Minimize::Skipped);
        leave.waiting = true;
        leave.entered = None;
        assert_eq!(leave.project(), Minimize::Exception);
        leave.builder = false;
        assert_eq!(leave.project(), Minimize::MissingBuilder);
        leave.picker = true;
        assert_eq!(leave.project(), Minimize::Skipped);
    }
}
