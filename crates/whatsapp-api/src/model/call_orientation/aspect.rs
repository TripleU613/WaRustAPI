//! Android 2.26.43.72 call picture-in-picture target and application.
use serde::{Deserialize, Serialize};

/// Display metrics and camera snapshots. Dimensions are nonnegative pixel pairs.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// Display width and height.
    pub aspect: [u32; 2],
    /// Configuration.orientation.
    pub orientation: i32,
    /// Selected participant, absent if the lookup missed.
    pub participant: Option<Participant>,
    /// Current adjusted preview.
    pub preview: Option<[u32; 2]>,
    /// Last adjusted camera preview.
    pub last: Option<[u32; 2]>,
    /// Android SDK.
    pub sdk: i32,
    /// System PiP feature.
    pub feature: bool,
    /// AppOps result.
    pub app_op: Option<i32>,
    /// Activity A04 exists.
    pub builder: bool,
    /// Activity A0t.
    pub active: bool,
}

/// F2K.A01 participant branch.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Participant {
    /// Local camera.
    Local,
    /// Remote participant.
    Remote {
        /// Video width and height.
        video: [u32; 2],
        /// Participant videoOrientation in quarter turns.
        turns: i32,
        /// isRequestingRotatedVideo.
        rotated: bool,
        /// DmR.A01 rotation index.
        rotation: i32,
    },
}

/// Separate view-model and activity results.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ResultSize {
    /// Default numerator and denominator before reduction.
    pub default_size: [u32; 2],
    /// Selected pixels before clamping, absent below SDK 26.
    pub selected: Option<[u32; 2]>,
    /// Published reduced numerator and denominator.
    pub ratio: Option<[u32; 2]>,
    /// A1I would update the builder for this publication.
    pub set_builder: bool,
    /// A1I would also submit parameters.
    pub submit: bool,
}
impl Input {
    fn point(&self) -> Option<[u32; 2]> {
        match *self.participant.as_ref()? {
            Participant::Local => self.preview.or(self.last),
            Participant::Remote {
                video,
                turns,
                rotated,
                rotation,
            } => {
                // F2K.A01 uses a landscape preview if available, never the cached one here.
                let mut size = self.preview.map_or(video, |[x, y]| [x.max(y), x.min(y)]);
                let adjustment = if rotated && rotation >= 0 {
                    rotation
                } else {
                    0
                };
                let degrees = turns
                    .wrapping_sub(adjustment)
                    .wrapping_mul(90)
                    .wrapping_add(360);
                if degrees % 180 != 0 {
                    size.swap(0, 1);
                }
                Some(size)
            }
        }
    }
    /// Project DmR.A11 followed by A1I if the resulting value is delivered.
    pub fn project(&self) -> ResultSize {
        let mut default_size = self.aspect;
        // VoipActivityV2.onCreate 08ea, 09ac: configuration 2 reverses metrics.
        if self.orientation == 2 {
            default_size.swap(0, 1);
        }
        let selected = (self.sdk >= 26).then(|| self.point().unwrap_or(default_size));
        let set_builder = super::pip::allowed(self.sdk, self.feature, self.app_op) && self.builder;
        ResultSize {
            default_size,
            selected,
            ratio: selected.map(clamp),
            set_builder,
            submit: set_builder && self.active,
        }
    }
}

// DmR.A01 0048..0098 uses Rational.compareTo with 100 and 239.
// Android NaN (0/0) sorts above finite values, as does positive infinity.
fn clamp([x, y]: [u32; 2]) -> [u32; 2] {
    if y == 0 || u64::from(x) * 100 > u64::from(y) * 239 {
        return [239, 100];
    }
    if u64::from(x) * 239 < u64::from(y) * 100 {
        return [100, 239];
    }
    let (mut a, mut b) = (x, y);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    [x / a, y / a]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_order_and_rotation() {
        let mut input = Input {
            aspect: [1920, 1080],
            orientation: 2,
            participant: None,
            preview: Some([300, 400]),
            last: Some([200, 100]),
            sdk: 26,
            feature: true,
            app_op: Some(0),
            builder: true,
            active: false,
        };
        assert_eq!(input.project().ratio, Some([9, 16]));
        input.participant = Some(Participant::Remote {
            video: [16, 9],
            turns: 1,
            rotated: true,
            rotation: 1,
        });
        assert_eq!(input.project().ratio, Some([4, 3]));
        input.preview = None;
        assert_eq!(input.project().ratio, Some([16, 9]));
        input.participant = Some(Participant::Local);
        assert_eq!(input.project().ratio, Some([2, 1]));
        assert!(!input.project().submit);
        input.sdk = 25;
        assert_eq!(input.project().ratio, None);
    }
    #[test]
    fn exact_bounds() {
        for pair in [[99, 239], [0, 1], [200, 478]] {
            assert_eq!(clamp(pair), [100, 239]);
        }
        for pair in [[240, 100], [0, 0], [1, 0], [478, 200]] {
            assert_eq!(clamp(pair), [239, 100]);
        }
        assert_eq!(clamp([2147483647, 2147483646]), [2147483647, 2147483646]);
    }
}
