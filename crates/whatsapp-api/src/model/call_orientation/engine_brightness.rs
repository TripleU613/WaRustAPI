//! Android 2.26.43.72 T12.A05 primary measurements, independent of T12 routing.
use serde::{Deserialize, Serialize};

/// T11.A0I at read time and an observed native result.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Query {
    initialized: bool,
    reading: Reading,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reading {
    AverageBrightness(u32),
    EnhancedBrightnessAvg(u32),
    CompositeBrightnessAvg(u32),
    OverexposureAvg(u32),
    TotalFrameCount(i32),
    EnhancedFrameCount(i32),
    BrightnessToggleCount(i32),
    Stats(Completion),
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Completion {
    Shutdown,
    Rejected,
    Interrupted,
    Timeout,
    ExecutionFailure,
    Cancelled,
    Ready([u32; 4], [i32; 4]),
}

/// T11.A01 wait budget, if Future.get was reached, and the caller-visible result.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    wait_limit_ms: Option<u32>,
    result: Option<Value>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Value {
    FloatBits(u32),
    Count(i32),
    Stats {
        average_brightness: u32,
        enhanced_brightness_avg: u32,
        composite_brightness_avg: u32,
        overexposure_avg: u32,
        composite_brightness_frame_count: i32,
        total_frame_count: i32,
        enhanced_frame_count: i32,
        brightness_toggle_count: i32,
    },
}

impl Query {
    pub(super) fn after_cleanup(mut self) -> Self {
        self.initialized = false;
        self
    }
    pub(super) fn read(self, released: bool) -> Outcome {
        let mut wait_limit_ms = None;
        // T12 scalar getters check only A0I. Preserve binary32 payloads verbatim.
        let result = match self.reading {
            Reading::AverageBrightness(v)
            | Reading::EnhancedBrightnessAvg(v)
            | Reading::CompositeBrightnessAvg(v)
            | Reading::OverexposureAvg(v) => {
                Some(Value::FloatBits(if self.initialized { v } else { 0 }))
            }
            Reading::TotalFrameCount(v)
            | Reading::EnhancedFrameCount(v)
            | Reading::BrightnessToggleCount(v) => {
                Some(Value::Count(if self.initialized { v } else { 0 }))
            }
            // T11.A0A checks release and shutdown before submission.
            Reading::Stats(Completion::Shutdown | Completion::Rejected) => None,
            Reading::Stats(_) if released => None,
            Reading::Stats(completion) => {
                // T11.A01: Future.get(0x1388, MILLISECONDS).
                wait_limit_ms = Some(5000);
                match completion {
                    // TCz.invoke case 14, v2..v9 in BrightnessStats constructor order.
                    Completion::Ready(
                        [
                            average_brightness,
                            enhanced_brightness_avg,
                            composite_brightness_avg,
                            overexposure_avg,
                        ],
                        [
                            composite_brightness_frame_count,
                            total_frame_count,
                            enhanced_frame_count,
                            brightness_toggle_count,
                        ],
                    ) if self.initialized => Some(Value::Stats {
                        average_brightness,
                        enhanced_brightness_avg,
                        composite_brightness_avg,
                        overexposure_avg,
                        composite_brightness_frame_count,
                        total_frame_count,
                        enhanced_frame_count,
                        brightness_toggle_count,
                    }),
                    _ => None,
                }
            }
        };
        Outcome {
            wait_limit_ms,
            result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scalar_preserves_nan_and_uses_positive_zero_before_init() {
        let mut query = Query {
            initialized: false,
            reading: Reading::AverageBrightness(0xffc00001),
        };
        assert_eq!(query.read(false).result, Some(Value::FloatBits(0)));
        query.initialized = true;
        assert_eq!(query.read(true).result, Some(Value::FloatBits(0xffc00001)));
    }
    #[test]
    fn aggregate_waits_only_after_submission() {
        let query = Query {
            initialized: true,
            reading: Reading::Stats(Completion::Ready([1, 2, 3, 4], [5, 6, 7, 8])),
        };
        assert_eq!(
            query.read(true),
            Outcome {
                wait_limit_ms: None,
                result: None
            }
        );
        assert_eq!(
            Query {
                initialized: false,
                ..query
            }
            .read(false),
            Outcome {
                wait_limit_ms: Some(5000),
                result: None
            }
        );
        assert!(matches!(
            query.read(false).result,
            Some(Value::Stats {
                composite_brightness_frame_count: 5,
                total_frame_count: 6,
                enhanced_frame_count: 7,
                brightness_toggle_count: 8,
                ..
            })
        ));
        for c in [
            Completion::Shutdown,
            Completion::Rejected,
            Completion::Interrupted,
            Completion::Timeout,
            Completion::ExecutionFailure,
            Completion::Cancelled,
        ] {
            let out = Query {
                reading: Reading::Stats(c),
                ..query
            }
            .read(false);
            assert_eq!(out.result, None);
            assert_eq!(
                out.wait_limit_ms,
                (!matches!(c, Completion::Shutdown | Completion::Rejected)).then_some(5000)
            );
        }
    }
}
