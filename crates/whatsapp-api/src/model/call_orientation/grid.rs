//! VoipActivityV2.A1t in Android 2.26.43.72.
use serde::{Deserialize, Serialize};

/// Snapshot after the grid, DmR and call existence checks. Omitted values default to zero or false.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grid {
    /// ParticipantInfo.state values.
    pub states: Vec<i32>,
    /// Optional DmR.A08 participant snapshot.
    pub roster: Option<super::roster::Roster>,
    /// Current call video flag.
    pub video: bool,
    /// isAudioOnlyLightweight.
    pub lightweight: bool,
    /// isGroupCall.
    pub group: bool,
    /// groupJid present.
    pub group_id: bool,
    /// Activity A0r.
    pub r: bool,
    /// Activity A0s.
    pub s: bool,
    /// Activity A01.
    pub bottom: i32,
    /// Activity A02.
    pub alternate: i32,
    /// Activity A15.
    pub top: i32,
    /// Pixel dimension 0x7f070f22.
    pub dimension: i32,
    /// A14(0x6257).
    pub flag_6257: bool,
    /// A17(DC4.A06).
    pub dc4: bool,
    /// A0X.A01 visibility.
    pub visibility: i32,
}

/// Result after applying layout params.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Placement {
    /// Target of RelativeLayout rule 3, absent when removed.
    pub below: Option<u32>,
    /// DmR.A02 in left, top, right, bottom order.
    pub rect: [i32; 4],
    /// Whether A1L receives a changed rectangle.
    pub publish: bool,
    /// DmR.A0P after A11.
    pub controls_visible: bool,
    /// Early grid selection, before tile layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<super::roster::Selection>,
}

impl Grid {
    /// Apply one grid layout and retain its rectangle for the next callback.
    pub fn apply(&self, active: bool, previous: &mut Option<[i32; 4]>) -> Placement {
        // ExU.A00 counts state 1 only. A1t 004c compares against two.
        let clear = active
            || (!self.s
                && self.video
                && self
                    .states
                    .iter()
                    .filter(|&&state| state == 1)
                    .take(3)
                    .count()
                    <= 2);
        let (below, top, bottom) = if clear {
            (None, 0, 0)
        } else {
            let bottom = if self.r {
                self.alternate
            } else if self.s {
                0
            } else {
                self.bottom
            };
            // A1t 00aa..00d2 bypasses 0Nv.A0O for lightweight audio and groups without a JID.
            let eligible = self.video || (!self.lightweight && (!self.group || self.group_id));
            if eligible && (self.flag_6257 || self.dc4) {
                (None, self.top, bottom)
            } else {
                // A1t 00fa..0120 restores BELOW and resolves the resource dimension.
                (Some(0x7f0b09cc), self.dimension, bottom)
            }
        };
        let rect = [0, top, 0, bottom];
        // DmR.A0z compares before publishing. A11 still runs on equal bounds.
        let publish = previous.replace(rect) != Some(rect);
        Placement {
            below,
            rect,
            publish,
            controls_visible: self.visibility == 0,
            selection: self.roster.as_ref().map(super::roster::Roster::select),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn participants_and_repeated_insets() {
        let mut grid = Grid {
            states: vec![1, 1, 2, 3],
            video: true,
            dimension: 13,
            bottom: 5,
            top: 9,
            ..Grid::default()
        };
        let mut prev = None;
        assert_eq!(grid.apply(false, &mut prev).rect, [0; 4]);
        grid.states.push(1);
        assert_eq!(grid.apply(false, &mut prev).rect, [0, 13, 0, 5]);
        grid.visibility = 8;
        let repeat = grid.apply(false, &mut prev);
        assert!(!repeat.publish && !repeat.controls_visible);
        grid.dc4 = true;
        assert_eq!(grid.apply(false, &mut prev).rect, [0, 9, 0, 5]);
        assert_eq!(grid.apply(true, &mut prev).rect, [0; 4]);
    }
    #[test]
    fn audio_group_and_bottom_priority() {
        let mut grid = Grid {
            group: true,
            flag_6257: true,
            s: true,
            r: true,
            alternate: 7,
            top: 8,
            dimension: 3,
            ..Grid::default()
        };
        let mut prev = None;
        assert_eq!(grid.apply(false, &mut prev).rect, [0, 3, 0, 7]);
        grid.group_id = true;
        grid.r = false;
        assert_eq!(grid.apply(false, &mut prev).rect, [0, 8, 0, 0]);
        grid.lightweight = true;
        assert!(grid.apply(false, &mut prev).below.is_some());
    }
}
