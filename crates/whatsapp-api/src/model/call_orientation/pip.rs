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
                let hint = changed
                    && row.sdk >= 26
                    && row.feature
                    && row.app_op == Some(0)
                    && row.mode == 3;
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
}
