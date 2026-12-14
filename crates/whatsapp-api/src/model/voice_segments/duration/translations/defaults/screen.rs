//! Screen-dependent display resource selection for the compiled Android table.
use super::entry;

/// Window dimensions and smallest width, in density-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Screen {
    /// Requested density in dpi. Omission excludes density-specific tables.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density_dpi: Option<u16>,
    /// Android API level. Omission excludes version-specific tables.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sdk: Option<u16>,
    /// Current available width in dp.
    pub width: u16,
    /// Current available height in dp.
    pub height: u16,
    /// Smallest width across orientations in dp.
    pub smallest: u16,
}
impl std::str::FromStr for Screen {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        const ERROR: &str = "expected WIDTHxHEIGHT or WIDTHxHEIGHTxSMALLEST in positive dp";
        let mut parts = s
            .split('x')
            .map(|s| s.parse::<u16>().ok().filter(|n| *n > 0).ok_or(ERROR));
        let width = parts.next().ok_or(ERROR)??;
        let height = parts.next().ok_or(ERROR)??;
        let smallest = parts.next().transpose()?.unwrap_or(width.min(height));
        if parts.next().is_some() || smallest > width.min(height) {
            return Err(ERROR);
        }
        Ok(Self {
            density_dpi: None,
            sdk: None,
            width,
            height,
            smallest,
        })
    }
}

/// Nonzero minimums indicate qualifiers stored on the selected Android table.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Threshold {
    /// Explicit density bucket in dpi, if present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density_dpi: Option<u16>,
    /// Minimum Android API level, if present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sdk: Option<u16>,
    /// Minimum width in dp.
    pub width: u16,
    /// Minimum height in dp.
    pub height: u16,
    /// Minimum smallest width in dp.
    pub smallest: u16,
    /// Portrait or landscape when an orientation is required.
    pub orientation: Option<&'static str>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    smallest: u16,
    size: u32,
    oriented: bool,
    night: bool,
    density: (bool, u16),
    sdk: u16,
}

impl Threshold {
    pub(super) fn read(table: &[u8]) -> Option<(Self, bool)> {
        // 2.26.43.72 ResTable_config starts after the 20-byte type header.
        // Reject unrelated qualifiers, including minor SDK versions.
        let c = table.get(20..84)?;
        if c[..4] != 64u32.to_le_bytes()
            || c[4..12] != [0; 8]
            || c[13] != 0
            || c[16..24] != [0; 8]
            || c[26..29] != [0; 3]
            || c[36..] != [0; 28]
        {
            return None;
        }
        let night = match c[29] {
            0 => false,
            0x20 => true,
            _ => return None,
        };
        let orientation = match c[12] {
            0 => None,
            1 => Some("portrait"),
            2 => Some("landscape"),
            _ => return None,
        };
        let dp = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
        Some((
            Self {
                // ResTable_config density and sdkVersion in Android 2.26.43.72.
                density_dpi: std::num::NonZeroU16::new(dp(14)).map(u16::from),
                sdk: std::num::NonZeroU16::new(dp(24)).map(u16::from),
                smallest: dp(30),
                width: dp(32),
                height: dp(34),
                orientation,
            },
            night,
        ))
    }

    fn rank(self, screen: Screen, night: bool) -> Option<Rank> {
        let direction = if screen.width > screen.height {
            "landscape"
        } else {
            "portrait"
        };
        if self.sdk > screen.sdk
            || (self.density_dpi.is_some() && screen.density_dpi.is_none())
            || self.width > screen.width
            || self.height > screen.height
            || self.smallest > screen.smallest
            || self.orientation.is_some_and(|o| o != direction)
        {
            return None;
        }
        // AOSP ResTable_config::isBetterThan: minimizing the sum of dp
        // differences for eligible candidates maximizes the sum of minima.
        // AOSP ResourceTypes.cpp isBetterThan: choose the smallest bucket
        // at or above the target, else the largest below it. Default is mdpi.
        let bucket = self.density_dpi.unwrap_or(160);
        let density = if bucket >= screen.density_dpi.unwrap_or(160) {
            (true, u16::MAX - bucket)
        } else {
            (false, bucket)
        };
        Some(Rank {
            smallest: self.smallest,
            size: u32::from(self.width) + u32::from(self.height),
            oriented: self.orientation.is_some(),
            night,
            density,
            sdk: self.sdk.unwrap_or(0),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Table<'a> {
    pub threshold: Threshold,
    pub night: bool,
    pub data: &'a [u8],
}

pub(super) fn select<'a>(
    tables: &[Table<'a>],
    id: u32,
    night: bool,
    screen: Screen,
) -> Option<(&'a [u8], bool, Threshold)> {
    let mut best = None;
    let mut chosen = None;
    for t in tables {
        if t.data[8] != (id >> 16) as u8 || (t.night && !night) {
            continue;
        }
        let Some(rank) = t.threshold.rank(screen, t.night) else {
            continue;
        };
        if best.as_ref().is_some_and(|old| old >= &rank) {
            continue;
        }
        if let Some(record) = entry(t.data, id) {
            chosen = Some((record, t.night, t.threshold));
            best = Some(rank);
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn density_edges_and_version_cutoffs() {
        let mut s = "360x700".parse::<Screen>().unwrap();
        let buckets = [160, 240, 320, 480].map(|d| Threshold {
            density_dpi: Some(d),
            ..Default::default()
        });
        assert!(buckets[0].rank(s, false).is_none());
        for (target, expected) in [
            (120, 160),
            (160, 160),
            (161, 240),
            (240, 240),
            (241, 320),
            (320, 320),
            (321, 480),
            (480, 480),
            (640, 480),
        ] {
            s.density_dpi = Some(target);
            let choice = buckets.iter().max_by_key(|b| b.rank(s, false)).unwrap();
            assert_eq!(choice.density_dpi, Some(expected));
        }
        let version = Threshold {
            sdk: Some(24),
            ..Default::default()
        };
        for sdk in [None, Some(23), Some(24), Some(31)] {
            s.sdk = sdk;
            assert_eq!(
                version.rank(s, false) > Threshold::default().rank(s, false),
                sdk >= Some(24)
            );
        }
    }

    #[test]
    fn compiled_thresholds_and_unrelated_fields() {
        // Android 2.26.43.72 0x7f07034b night-w360dp-h700dp table.
        let mut table = [0u8; 84];
        table[20] = 64;
        table[49] = 32;
        table[52..54].copy_from_slice(&360u16.to_le_bytes());
        table[54..56].copy_from_slice(&700u16.to_le_bytes());
        let (limit, night) = Threshold::read(&table).unwrap();
        assert!(night);
        assert_eq!(limit.width, 360);
        assert_eq!(limit.height, 700);
        assert!(limit.rank("360x700".parse().unwrap(), night).is_some());
        table[44] = 28;
        table[34..36].copy_from_slice(&320u16.to_le_bytes());
        let qualified = Threshold::read(&table).unwrap().0;
        assert_eq!(qualified.sdk, Some(28));
        assert_eq!(qualified.density_dpi, Some(320));
        table[46] = 1;
        assert!(Threshold::read(&table).is_none());
        assert!(Threshold::read(&table[..83]).is_none());
    }

    #[test]
    fn bounds_orientation_and_priority() {
        let s = "360x700".parse::<Screen>().unwrap();
        assert_eq!(s.smallest, 360);
        for invalid in ["0x700", "360x", "360x700x361", "1x2x1x2", "65536x1"] {
            assert!(invalid.parse::<Screen>().is_err());
        }
        let fit = Threshold {
            width: 360,
            height: 700,
            ..Default::default()
        };
        let portrait = Threshold {
            orientation: Some("portrait"),
            ..Default::default()
        };
        let sw = Threshold {
            smallest: 360,
            ..Default::default()
        };
        assert!(sw.rank(s, false) > fit.rank(s, true));
        assert!(fit.rank(s, false) > portrait.rank(s, true));
        assert!(portrait.rank(s, false) > Threshold::default().rank(s, true));
        assert!(fit.rank(s, true) > fit.rank(s, false));
        assert!(sw.rank("360x700x320".parse().unwrap(), false).is_none());
        assert!(portrait.rank("700x360".parse().unwrap(), false).is_none());
        for size in ["359x700", "360x699"] {
            assert!(fit.rank(size.parse().unwrap(), false).is_none());
        }
    }
}
