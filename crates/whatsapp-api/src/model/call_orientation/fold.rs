//! Foldable call-screen history from Android 2.26.43.72 LX/F62 and LX/0ri.
//! Persistence here is a supplied snapshot only. No device settings are modified.

use super::{Action, Orientation, Sample, Step};
use serde::{Deserialize, Serialize};

/// LX/PPl.A00 item classified by LX/EHx.A00 and LX/EtQ.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    /// Not an LX/Fvq.
    Other,
    /// LX/EtQ.A01.
    Horizontal,
    /// LX/EtQ.A02.
    Vertical,
}

/// Stored extrema of the shorter and longer pixel axes, respectively.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    /// foldable_min_display_width and height.
    pub min: [i32; 2],
    /// foldable_max_display_width and height.
    pub max: [i32; 2],
}

impl Bounds {
    fn include(&mut self, point: [i32; 2]) {
        // LX/0ri.A06 016e..01a6 updates each axis independently.
        for (i, value) in point.into_iter().enumerate() {
            self.min[i] = self.min[i].min(value);
            self.max[i] = self.max[i].max(value);
        }
    }
}

/// Persistent inputs shared between activity instances.
#[derive(Default, Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    /// detect_device_foldable.
    pub foldable: bool,
    /// detect_device_foldable_bookmode.
    pub book_mode: bool,
    /// Optional previously observed extrema.
    pub bounds: Option<Bounds>,
}

/// Ordered host observations.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// LX/F62.accept.
    Layout {
        /// In display feature order.
        features: Vec<Feature>,
    },
    /// Existing orientation preview using the current stored preferences.
    Apply {
        /// Leave foldable and book_mode unset here.
        sample: Sample,
    },
    /// Start another activity with the same preferences.
    Recreate,
}

/// State after one event.
#[derive(Debug, Serialize)]
pub struct Observation {
    /// Current preference snapshot.
    pub profile: Profile,
    /// LX/F62 issued the corresponding true writes.
    pub wrote_foldable: bool,
    /// Vertical fold first observed.
    pub wrote_book_mode: bool,
    /// LX/0ri.A06 applied the two pairs, even if unchanged.
    pub wrote_bounds: bool,
    /// Only present for an apply event.
    pub orientation: Option<Step>,
}

/// Inputs for one offline history.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    /// Missing preferences start false with no measured bounds.
    #[serde(default)]
    pub initial: Profile,
    /// Layout, apply and recreate events in supplied order.
    pub events: Vec<Event>,
}

impl Trace {
    /// Replay layout and orientation observations in memory.
    pub fn project(self) -> Result<Vec<Observation>, &'static str> {
        let mut profile = self.initial;
        if let Some(b) = profile.bounds
            && (b.min[0] <= 0
                || b.min[0] > b.min[1]
                || b.max[0] > b.max[1]
                || b.min[0] > b.max[0]
                || b.min[1] > b.max[1])
        {
            return Err("invalid stored foldable bounds");
        }
        let mut activity = Orientation::default();
        let mut output = Vec::with_capacity(self.events.len());
        for event in self.events {
            let before = profile;
            let mut orientation = None;
            let mut wrote_bounds = false;
            match event {
                Event::Layout { features } => {
                    // EHx.A00 002e..003e selects the first Fvq only.
                    if let Some(first) = features.into_iter().find(|f| *f != Feature::Other) {
                        // F62.accept 0014..0082 never clears either flag.
                        profile.foldable = true;
                        profile.book_mode |= first == Feature::Vertical;
                    }
                }
                Event::Recreate => activity = Orientation::default(),
                Event::Apply { mut sample } => {
                    if sample.foldable || sample.book_mode {
                        return Err("supply foldable preferences on initial instead of sample");
                    }
                    sample.foldable = profile.foldable;
                    sample.book_mode = profile.book_mode;
                    let step = activity.apply(sample)?;
                    // EoL.A02 0052 calls A06(true) only after the width gate.
                    // A0k checks A1S and calls the framework after this read.
                    if !matches!(step.action, Action::Ignored | Action::Inactive)
                        && sample.eligible(step.effective_dp)
                        && sample.detected()
                        && let Some(d) = sample.display
                    {
                        let point = [d.width.min(d.height), d.width.max(d.height)];
                        profile
                            .bounds
                            .get_or_insert(Bounds {
                                min: point,
                                max: point,
                            })
                            .include(point);
                        wrote_bounds = true;
                    }
                    orientation = Some(step);
                }
            }
            output.push(Observation {
                profile,
                wrote_foldable: before.foldable != profile.foldable,
                wrote_book_mode: before.book_mode != profile.book_mode,
                wrote_bounds,
                orientation,
            });
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_feature_and_activity_lifetime() -> Result<(), Box<dyn std::error::Error>> {
        let sample = serde_json::json!({"sdk":30,"smallest_dp":500,"flag_6fa":true,"flag_8e60":true,
            "display":{"width":2000,"height":1000,"density":2}});
        let apply = serde_json::json!({"event":"apply","sample":sample});
        let trace: Trace = serde_json::from_value(serde_json::json!({"events":[
            {"event":"layout","features":["other","horizontal","vertical"]},apply,
            {"event":"layout","features":["vertical"]},apply,apply,
            {"event":"recreate"},{"event":"layout","features":[]},apply
        ]}))?;
        let rows = trace.project()?;
        assert!(rows[0].wrote_foldable && !rows[0].wrote_book_mode);
        assert!(!rows[1].wrote_bounds && rows[2].wrote_book_mode);
        assert!(rows[4].wrote_bounds && rows[7].profile.book_mode);
        assert_eq!(
            rows[4].orientation.as_ref().unwrap().action,
            Action::Unchanged
        );
        assert_eq!(rows[7].orientation.as_ref().unwrap().requested, Some(2));
        Ok(())
    }
    #[test]
    fn independent_axes() {
        let mut b = Bounds {
            min: [600, 1700],
            max: [700, 1900],
        };
        b.include([500, 2200]);
        b.include([1100, 1400]);
        assert_eq!(b.min, [500, 1400]);
        assert_eq!(b.max, [1100, 2200]);
    }
}
