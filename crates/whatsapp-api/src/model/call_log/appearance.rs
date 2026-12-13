//! Android 2.26.43.72 CallLogActivityViewModel.A05 resource choices.
use super::CallHistoryRow;
use serde::Serialize;

/// Resource IDs passed to FCa. Android resolves colors for the current theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CallAppearance {
    /// Drawable in A05 register v33.
    pub icon: &'static str,
    /// Color resource in v34.
    pub tint: &'static str,
    /// Color resource boxed from v22 into v29.
    pub detail_color: &'static str,
}

/// Distinct property combinations for a single saved call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CallAppearances {
    /// EN5.A1A outside 1 and 2. Property 0x40cd cannot affect this case.
    pub default_mode: CallAppearance,
    /// EN5.A1A 1 or 2 with property 0x40cd disabled.
    pub alternate_off: CallAppearance,
    /// EN5.A1A 1 or 2 with property 0x40cd enabled.
    pub alternate_on: CallAppearance,
}

impl CallHistoryRow {
    /// Resolve A05 using the supplied EN5.A1A and 0x40cd values.
    pub fn appearance(&self, mode: i32, property_40cd: bool) -> CallAppearance {
        // A05 001e..0030, 052c..053c maps 1 and 2 to the same branches.
        let alternate = matches!(mode, 1 | 2);
        let link = self.local.as_ref().is_some_and(|d| d.call_link.is_some());
        let outgoing = self.key.from_me;
        // A05 007e..008c, 0490..052c. DxN.A0d reads raw A08 even on video.
        let icon = if link {
            "0x7f080f35"
        } else if matches!(self.call_type, 2 | 3) {
            "0x7f0802b5"
        } else if alternate && !outgoing && matches!(self.result, 2 | 4) {
            if self.video {
                "0x7f080a05"
            } else {
                "0x7f080b12"
            }
        } else {
            match (outgoing, self.video) {
                (true, true) => "0x7f0802b1",
                (true, false) => "0x7f0802b4",
                (false, true) => "0x7f0802b0",
                (false, false) => "0x7f0802b2",
            }
        };
        // A05 calls EGl.A00 with false. Nonlink inputs never reach its
        // property-dependent link-result-8 comparison at 0026.
        let highlighted = if link {
            self.result != 5 && !(property_40cd && self.result == 8)
        } else {
            !outgoing && !matches!(self.result, 5 | 6 | 9)
        };
        // A05 00b0..00ba and 046a..048c override F3U.A03 in two cases.
        let tint = if !alternate && link {
            "0x7f060215"
        } else if highlighted {
            "0x7f0607c9"
        } else if alternate {
            "0x7f0608bd"
        } else if outgoing {
            "0x7f0607ca"
        } else {
            "0x7f0607c7"
        };
        // A05 00de..00ec forces the first color on links. Otherwise
        // F3U.A02 receives false at 03b8 and ignores its result-8 exception.
        let detail_color = if link || !highlighted {
            "0x7f060371"
        } else {
            "0x7f0607c9"
        };
        CallAppearance {
            icon,
            tint,
            detail_color,
        }
    }

    /// Return every distinct settings branch without reading device state.
    pub fn appearances(&self) -> CallAppearances {
        CallAppearances {
            default_mode: self.appearance(0, false),
            alternate_off: self.appearance(1, false),
            alternate_on: self.appearance(1, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CallHistoryColumns, CallHistoryKey, LocalCallLink};
    use super::*;
    fn row() -> CallHistoryRow {
        CallHistoryColumns::default().project(
            CallHistoryKey {
                call_id: "fixture".into(),
                user: "12345@lid".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        )
    }

    #[test]
    fn call_icons_prioritize_links_then_raw_type_then_alternate_miss() {
        let mut r = row();
        for (video, incoming, outgoing, missed) in [
            (false, "0x7f0802b2", "0x7f0802b4", "0x7f080b12"),
            (true, "0x7f0802b0", "0x7f0802b1", "0x7f080a05"),
        ] {
            r.video = video;
            for result in [2, 4, 5, 6, 8, 9, 100] {
                r.result = result;
                r.key.from_me = false;
                assert_eq!(r.appearance(-1, true).icon, incoming);
                assert_eq!(
                    r.appearance(1, false).icon,
                    if matches!(result, 2 | 4) {
                        missed
                    } else {
                        incoming
                    }
                );
                r.key.from_me = true;
                assert_eq!(r.appearance(2, true).icon, outgoing);
            }
        }
        r.result = 2;
        r.key.from_me = false;
        for raw in [2, 3] {
            r.call_type = raw;
            assert_eq!(r.appearance(1, true).icon, "0x7f0802b5");
        }
        r.local.as_mut().unwrap().call_link = Some(LocalCallLink {
            row_id: 1,
            creator: None,
        });
        assert_eq!(r.appearance(2, true).icon, "0x7f080f35");
    }

    #[test]
    fn call_colors_separate_link_tint_from_detail_and_scope_property_to_eight() {
        let mut r = row();
        for outgoing in [false, true] {
            r.key.from_me = outgoing;
            for result in [i32::MIN, 2, 4, 5, 6, 8, 9, 100, i32::MAX] {
                r.result = result;
                r.local.as_mut().unwrap().call_link = None;
                let a = r.appearances();
                assert_eq!(a.alternate_off, a.alternate_on);
                let normal = outgoing || matches!(result, 5 | 6 | 9);
                assert_eq!(
                    a.default_mode.tint,
                    if outgoing {
                        "0x7f0607ca"
                    } else if normal {
                        "0x7f0607c7"
                    } else {
                        "0x7f0607c9"
                    }
                );
                assert_eq!(
                    a.alternate_on.tint,
                    if normal { "0x7f0608bd" } else { "0x7f0607c9" }
                );
                assert_eq!(
                    a.default_mode.detail_color,
                    if normal { "0x7f060371" } else { "0x7f0607c9" }
                );
                r.local.as_mut().unwrap().call_link = Some(LocalCallLink {
                    row_id: 1,
                    creator: None,
                });
                let a = r.appearances();
                assert_eq!(a.default_mode, r.appearance(3, true));
                assert_eq!(a.default_mode.tint, "0x7f060215");
                assert_eq!(a.alternate_on, r.appearance(2, true));
                assert_eq!(
                    a.alternate_off.tint,
                    if result == 5 {
                        "0x7f0608bd"
                    } else {
                        "0x7f0607c9"
                    }
                );
                assert_eq!(
                    a.alternate_on.tint,
                    if matches!(result, 5 | 8) {
                        "0x7f0608bd"
                    } else {
                        "0x7f0607c9"
                    }
                );
                assert_eq!(a.alternate_on.detail_color, "0x7f060371");
            }
        }
    }
}
