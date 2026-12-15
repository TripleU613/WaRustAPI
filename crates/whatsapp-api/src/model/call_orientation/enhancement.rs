//! Android 2.26.43.72 T13 enhancement and brightness interface.
use super::super::native_frame::Dispatch;
use super::{Handles, Request, ResultCode};
use serde::{Deserialize, Serialize};

/// Tbe arguments in public T13 order. Float values are binary32 bit patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    /// TBw stores the boolean last but restores FFIZI at the call.
    Thresholds(u32, u32, i32, bool, i32),
    /// TBx.setVideoEnhancement arguments.
    Video([u32; 4], bool),
    /// TBz.call forwards six integers and two switches.
    Edges([i32; 6], bool, bool),
    /// TC3 case 6.
    Overexposure(i32),
    /// TC3 case 7.
    Lanczos(i32),
    /// TC3 case 8.
    Interval(i32),
    /// TC3 default for discriminator 9.
    PixelStep(i32),
}

impl Handles {
    pub(super) fn enhance(
        &self,
        setting: Setting,
        ready: bool,
        mut dispatch: Dispatch,
        calls: &mut Vec<Request>,
    ) -> ResultCode {
        dispatch.port_released |= self.port_released;
        dispatch.posted &= !self.port_released;
        let status = match dispatch.accepted(self.gate, calls) {
            Err(code) => code,
            // TBw, TBx, TBz and TC3 consult A0E alone, even without a surface.
            Ok(()) if !self.initialized.unwrap_or(ready) => -6,
            Ok(()) => {
                calls.push(Request::Enhance(setting));
                0
            }
        };
        // Only useLanczosFilter returns the integer from A02.
        if matches!(setting, Setting::Lanczos(_)) {
            ResultCode::Lanczos(status)
        } else {
            ResultCode::Ok
        }
    }
}

/// Direct Tbe getter selected by T13.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// getAverageBrightness.
    Average,
    /// getCompositeBrightnessAvg.
    Composite,
    /// getEnhancedBrightnessAvg.
    Enhanced,
    /// getOverexposureAvg.
    Overexposure,
    /// getBrightnessToggleCount.
    Toggles,
    /// getEnhancedFrameCount.
    EnhancedFrames,
    /// getTotalFrameCount.
    TotalFrames,
}

/// Supplied native outcomes. Float payloads preserve all bits.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measurement {
    /// Average brightness.
    Average(u32),
    /// Composite brightness.
    Composite(u32),
    /// Enhanced brightness.
    Enhanced(u32),
    /// Overexposure average.
    Overexposure(u32),
    /// Toggle count.
    Toggles(i32),
    /// Enhanced frame count.
    EnhancedFrames(i32),
    /// Total frame count.
    TotalFrames(i32),
    /// No renderer call.
    Stats,
}
impl Measurement {
    pub(super) fn read(self, calls: &mut Vec<Request>) -> ResultCode {
        use ResultCode::{Count, FloatBits};
        let (metric, value) = match self {
            Self::Average(v) => (Metric::Average, FloatBits(v)),
            Self::Composite(v) => (Metric::Composite, FloatBits(v)),
            Self::Enhanced(v) => (Metric::Enhanced, FloatBits(v)),
            Self::Overexposure(v) => (Metric::Overexposure, FloatBits(v)),
            Self::Toggles(v) => (Metric::Toggles, Count(v)),
            Self::EnhancedFrames(v) => (Metric::EnhancedFrames, Count(v)),
            Self::TotalFrames(v) => (Metric::TotalFrames, Count(v)),
            Self::Stats => return ResultCode::NullStats,
        };
        calls.push(Request::Measure(metric));
        value
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initialization_without_surface_allows_thresholds_in_original_order() {
        let state = Handles {
            initialized: Some(true),
            ..Default::default()
        };
        let d = Dispatch {
            inline: false,
            posted: true,
            port_released: false,
        };
        let setting = Setting::Thresholds(0x80000000, 0x7fc00001, -2, true, 17);
        let mut calls = Vec::new();
        assert_eq!(state.enhance(setting, false, d, &mut calls), ResultCode::Ok);
        assert_eq!(calls, [Request::Post, Request::Enhance(setting)]);
    }
    #[test]
    fn failed_posts_only_return_status_for_lanczos() {
        let state = Handles::default();
        let d = Dispatch {
            inline: false,
            posted: false,
            port_released: false,
        };
        let mut calls = Vec::new();
        assert_eq!(
            state.enhance(Setting::Lanczos(1), true, d, &mut calls),
            ResultCode::Lanczos(-100)
        );
        assert_eq!(
            state.enhance(Setting::Interval(1), true, d, &mut calls),
            ResultCode::Ok
        );
        assert_eq!(Measurement::Stats.read(&mut calls), ResultCode::NullStats);
        assert_eq!(calls, [Request::Post, Request::Post]);
    }
}
