//! Offline Android 2.26.43.72 VoipActivityV2 orientation requests.
//! See docs/protocol/call-log.md and the call-orientation evidence bundle.
/// Call picture-in-picture aspect ratio.
pub mod aspect;
/// Call screen Back dispatch.
pub mod back;
/// EGL initialization on the T13 handler.
pub mod egl;
/// EGL window surface operations.
pub mod egl_surface;
/// Call grid bitmap scheduling.
pub mod frames;
/// Call grid placement and inset updates.
pub mod grid;
/// External texture holder ownership and queued releases.
pub mod holder;
/// Renderer listener registration and surface callbacks.
pub mod listeners;
/// Picture-in-picture callback sequences.
pub mod mode;
/// Native frame dispatch and renderer notifications.
pub mod native_frame;
/// Call tile ordering and list partition.
pub mod order;
/// Camera photo rendering and shared APK decisions.
pub mod photo_pixels;
/// Participant pin state and ordinary grid focus.
pub mod pin;
/// Picture-in-picture layout callbacks.
pub mod pip;
/// T13 port shutdown ordering.
pub mod port_release;
/// Call grid video port ownership.
pub mod ports;
/// Call tile publication and wave affordance.
pub mod publish;
/// Screen sharing and render stream ownership.
pub mod render;
/// T12 video engine render state and control updates.
pub mod render_state;
/// Video port factory selection and constructor inputs.
pub mod renderer;
/// Call grid participant filtering.
pub mod roster;
/// Screen share callback identity and binding.
pub mod screen_port;
/// Screen sharing tile lists.
pub mod share;
/// Queued external texture rendering.
pub mod texture;
/// Call tile updates after bitmap work.
pub mod tiles;

/// Foldable preference and screen history.
pub mod fold;

/// Screen point returned by LX/16x.A01 and resource density.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    /// Pixel width.
    pub width: i32,
    /// Pixel height.
    pub height: i32,
    /// DisplayMetrics.density.
    pub density: f32,
}

/// One call-screen observation. Omitted predicates are false.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Effective Android SDK_INT.
    pub sdk: u32,
    /// Configuration.smallestScreenWidthDp.
    pub smallest_dp: i32,
    /// Missing if no point is available.
    pub display: Option<Display>,
    /// Omit for direct A0k. For configuration changes supply diff or -1 for first.
    pub config_diff: Option<i32>,
    /// Hardware hinge feature.
    #[serde(default)]
    pub hinge: bool,
    /// detect_device_foldable.
    #[serde(default)]
    pub foldable: bool,
    /// detect_device_foldable_bookmode.
    #[serde(default)]
    pub book_mode: bool,
    /// LX/EN5.A0u.
    #[serde(default)]
    pub flag_8e60: bool,
    /// LX/EoL.A02 foldable predicate.
    #[serde(default)]
    pub flag_6fa: bool,
    /// LX/EoL.A02 general predicate.
    #[serde(default)]
    pub flag_644: bool,
    /// Activity.isFinishing.
    #[serde(default)]
    pub finishing: bool,
    /// Activity.isDestroyed.
    #[serde(default)]
    pub destroyed: bool,
    /// Observed IllegalArgumentException from setRequestedOrientation.
    #[serde(default)]
    pub rejected: bool,
}

/// Result of one observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Configuration change did not enter A0k.
    Ignored,
    /// Finishing or destroyed.
    Inactive,
    /// Same request as the cached A1S.
    Unchanged,
    /// Framework request issued.
    Requested,
    /// Rejection cleared A1S.
    Rejected,
}

/// Request and cache values use the Android integer constants.
#[derive(Debug, serde::Serialize)]
pub struct Step {
    /// Effective width calculated for the supplied sample.
    pub effective_dp: i32,
    /// Predicted call-screen action.
    pub action: Action,
    /// Argument to setRequestedOrientation if called.
    pub requested: Option<i32>,
    /// A1S after this observation.
    pub cached: Option<i32>,
}

/// Local projection of VoipActivityV2.A1S for one activity lifetime.
#[derive(Debug, Default)]
pub struct Orientation {
    cached: Option<i32>,
}

impl Sample {
    fn detected(self) -> bool {
        self.sdk >= 30 && (self.hinge || self.foldable)
    }
    fn eligible(self, width: i32) -> bool {
        width >= 600 || (width >= 500 && self.book_mode)
    }

    fn width(self) -> Result<i32, &'static str> {
        if self.smallest_dp < 0 {
            return Err("negative configuration width");
        }
        if let Some(d) = self.display {
            if d.width <= 0 || d.height <= 0 || !d.density.is_finite() || d.density <= 0.0 {
                return Err("invalid display dimensions or density");
            }
            // LX/16x.A00 0030..007a uses float division, then compares
            // the absolute float error against the double constant 0.15.
            let dp = d.width.min(d.height) as f32 / d.density;
            if f64::from((dp - self.smallest_dp as f32).abs()) <= f64::from(self.smallest_dp) * 0.15
            {
                return Ok(dp as i32);
            }
        }
        Ok(self.smallest_dp)
    }
}

impl Orientation {
    /// Apply a supplied observation without changing a device or starting a call.
    pub fn apply(&mut self, s: Sample) -> Result<Step, &'static str> {
        let width = s.width()?;
        // LX/00c.A06 and LX/0ri.A06 0000..0060.
        let foldable = s.detected();
        // LX/0ri.A00 and LX/EoL.A02: at least 600dp, or book mode at 500dp.
        let eligible = s.eligible(width);
        // LX/6oe.A00 maps false to 1 and true to 2.
        let target = if eligible && (s.flag_644 || (foldable && s.flag_6fa)) {
            2
        } else {
            1
        };
        let mut requested = None;
        // onConfigurationChanged 000c..006a and A0k 0000..0088.
        let action = if s
            .config_diff
            .is_some_and(|diff| !s.flag_8e60 || diff & 0xd00 == 0 || !foldable)
        {
            Action::Ignored
        } else if s.finishing || s.destroyed {
            Action::Inactive
        } else if s.flag_8e60 && self.cached == Some(target) {
            Action::Unchanged
        } else {
            requested = Some(target);
            if s.rejected {
                Action::Rejected
            } else {
                Action::Requested
            }
        };
        if s.rejected && requested.is_none() {
            return Err("no orientation request to reject");
        }
        if requested.is_some() {
            self.cached = requested.filter(|_| !s.rejected);
        }
        Ok(Step {
            effective_dp: width,
            action,
            requested,
            cached: self.cached,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Sample {
        serde_json::from_str(
            r#"{"sdk":30,"smallest_dp":600,"flag_8e60":true,"hinge":true,"flag_6fa":true}"#,
        )
        .unwrap()
    }
    #[test]
    fn configuration_gate_and_rejection_reset() -> Result<(), &'static str> {
        let mut state = Orientation::default();
        let mut s = sample();
        s.config_diff = Some(0x80);
        assert_eq!(state.apply(s)?.action, Action::Ignored);
        s.config_diff = Some(0x100);
        assert_eq!(state.apply(s)?.requested, Some(2));
        assert_eq!(state.apply(s)?.action, Action::Unchanged);
        s.smallest_dp = 499;
        s.rejected = true;
        assert_eq!(state.apply(s)?.cached, None);
        s.rejected = false;
        assert_eq!(state.apply(s)?.requested, Some(1));
        s.destroyed = true;
        assert_eq!(state.apply(s)?.action, Action::Inactive);
        Ok(())
    }
    #[test]
    fn point_tolerance_is_inclusive_and_truncates() -> Result<(), &'static str> {
        let mut s = sample();
        for (pixels, expected) in [
            (1019, 600),
            (1020, 510),
            (1199, 599),
            (1380, 690),
            (1381, 600),
        ] {
            s.display = Some(Display {
                width: 2000,
                height: pixels,
                density: 2.0,
            });
            assert_eq!(s.width()?, expected);
        }
        Ok(())
    }
}
