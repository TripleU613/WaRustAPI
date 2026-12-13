//! Android 2.26.43.72 message-type selection for ordinary reminders.
use super::{ReminderCandidate, ReminderContext};

/// Static 1dp registration. The numbers identify providers within this APK
/// build. They are neither message types nor portable resource identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReminderFormatter {
    /// Index in the 154-element provider array. None is out of range.
    pub slot: Option<u8>,
    /// Explicit provider, including assignments to the default itself.
    pub assigned: Option<u32>,
}

impl ReminderFormatter {
    /// 2Jd.invoke case 48, 0122..0130, for the 1dp integration point.
    pub const DEFAULT_PROVIDER: u32 = 0x183de;

    /// Resolve the static registration without loading a formatter.
    pub fn for_kind(kind: i32) -> Self {
        // 1dd.<init> and 0HS.A09 create the half-open range 0..154.
        let slot = u8::try_from(kind).ok().filter(|&n| n < 154);
        Self {
            slot,
            assigned: slot.and_then(assigned),
        }
    }
}

impl ReminderContext<'_> {
    /// Supply as the fallback argument of ReminderNotice::message_body_en.
    /// Return None only for an unavailable provider. A selected empty or
    /// non-text result is final. Missing default text yields Other.
    pub fn message_fallback<'a>(
        self,
        mut render: impl FnMut(u32) -> Option<ReminderCandidate> + 'a,
    ) -> impl FnOnce() -> ReminderCandidate + 'a {
        let kind = self.kind;
        move || {
            // 1dd.A00 0044..0064 and 009c..00aa. No repeated request
            // for the same provider if the explicit default is unavailable.
            if let Some(id) = ReminderFormatter::for_kind(kind).assigned
                && id != ReminderFormatter::DEFAULT_PROVIDER
                && let Some(candidate) = render(id)
            {
                return candidate;
            }
            render(ReminderFormatter::DEFAULT_PROVIDER).unwrap_or(ReminderCandidate::Other)
        }
    }
}

// 1dc.A00 0050..0064 and 2Jl.invoke 0470..0484 populate the same
// array, first 272.A0l 1c44..1f56 (tail 0a4a), then Kly.A0J
// 31b0..3602 (tail 0a72). Group equal 05Z or N4a/N4W/N4X get IDs.
fn assigned(slot: u8) -> Option<u32> {
    Some(match slot {
        0 => 0xc216,
        1 | 37 => 0xc212,
        2 => 0xc213,
        3 => 0x183d8,
        4 => 0x183e3,
        5 => 0x196f,
        7 => 0x43b9,
        9 => 0x183d2,
        10 => 0x12e4,
        11 | 31 | 95 | 96 | 98 | 127 => 0x183db,
        12 => 0xc215,
        13 => 0x183d4,
        14 => 0x183e2,
        15 | 64 => 0x1c123,
        16 => 0x196e,
        19 | 33 | 35 | 36 | 38 | 39 | 47 | 50 | 56 | 58 | 67 | 68 | 69 | 70 | 71 | 74 | 75 | 76
        | 77 | 79 | 84 | 87 | 88 | 90 | 91 | 93 | 100 | 101 | 102 | 104 | 107 | 108 | 112 | 116
        | 118 | 119 | 120 | 121 | 122 | 123 | 125 | 128 | 129 | 130 | 131 | 135 | 137 | 138
        | 140 | 142 | 145 | 146 | 147 | 152 | 153 => ReminderFormatter::DEFAULT_PROVIDER,
        20 => 0x183d6,
        21 => 0x799,
        22 => 0x798,
        23 => 0x24252,
        24 => 0xfcc,
        25..=30 => 0x183c5,
        32 => 0x183c4,
        42 => 0xc26d,
        43 => 0xc26f,
        44 => 0x41a9,
        45 | 52 | 54 | 55 => 0x18f3,
        46 => 0x183d9,
        49 => 0xc214,
        51 => 0x797,
        57 => 0x18f2,
        62 => 0x183d7,
        63 => 0x183d1,
        66 | 106 | 109 => 0x183e0,
        72 => 0x4120,
        73 => 0x4121,
        78 => 0xc26e,
        81 => 0x411e,
        82 => 0xc26c,
        85 => 0x18f4,
        92 => 0x404d,
        94 => 0x10174,
        97 => 0x18f5,
        99 => 0x419c,
        103 => 0x1cc8,
        105 => 0x183d5,
        110 => 0x13ed,
        111 => 0x183d3,
        117 => 0x1c1c8,
        124 => 0xc27a,
        126 => 0x1028e,
        132 => 0xc279,
        133 => 0x1c29e,
        139 => 0x1c29f,
        143 => 0x141d0,
        150 => 0x411f,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn distinguish_missing_out_of_range_and_default_bindings() {
        let mut explicit = 0;
        let mut defaults = 0;
        let mut ids = BTreeSet::new();
        for kind in 0..154 {
            let f = ReminderFormatter::for_kind(kind);
            assert_eq!(f.slot, Some(kind as u8));
            if let Some(id) = f.assigned {
                explicit += 1;
                defaults += usize::from(id == ReminderFormatter::DEFAULT_PROVIDER);
                ids.insert(id);
            }
        }
        assert_eq!((explicit, defaults, ids.len()), (127, 55, 56));
        for kind in [i32::MIN, -1, 154, 256, i32::MAX] {
            assert_eq!(
                ReminderFormatter::for_kind(kind),
                ReminderFormatter {
                    slot: None,
                    assigned: None
                }
            );
        }
        for (kind, id) in [
            (0, Some(0xc216)),
            (6, None),
            (19, Some(0x183de)),
            (55, Some(0x18f3)),
            (150, Some(0x411f)),
            (153, Some(0x183de)),
        ] {
            assert_eq!(ReminderFormatter::for_kind(kind).assigned, id);
        }
    }
    #[test]
    fn unavailable_provider_falls_back_once() {
        for kind in [-1, 0, 6, 19, 154] {
            let context = ReminderContext {
                kind,
                ..Default::default()
            };
            let mut seen = Vec::new();
            let result = context.message_fallback(|id| {
                seen.push(id);
                None
            })();
            assert!(matches!(result, ReminderCandidate::Other));
            if kind == 0 {
                assert_eq!(seen, [0xc216, 0x183de]);
            } else {
                assert_eq!(seen, [0x183de]);
            }
        }
        for c in [
            ReminderCandidate::Other,
            ReminderCandidate::Skip,
            ReminderCandidate::Text(String::new()),
        ] {
            let mut seen = Vec::new();
            let _ = ReminderContext::default().message_fallback(|id| {
                seen.push(id);
                Some(c.clone())
            })();
            assert_eq!(seen, [0xc216]);
        }
    }
    #[test]
    fn provider_lookup_is_lazy_inside_reminder_dispatch() {
        use crate::model::call_log::{
            CallHistoryColumns, CallHistoryKey, CallReminder, ReminderContent, ReminderDispatch,
            ReminderMessage, ReminderPreview, ReminderTextSettings,
        };
        let mut row = CallHistoryColumns::default().project(
            CallHistoryKey {
                user: "peer".into(),
                call_id: "fixture".into(),
                from_me: false,
                transaction_id: 0,
            },
            None,
            &[],
            |_| None,
        );
        row.local.as_mut().unwrap().reminder = Some(CallReminder {
            id: "notice".into(),
            message_row_id: 4,
            timestamp: 0,
            notified: false,
        });
        let ReminderDispatch::Ready(notice) = row.reminder_dispatch("notice", 0x20, false, |_| {
            Some(ReminderMessage {
                kind: 1,
                actions: &[],
            })
        }) else {
            panic!()
        };
        let ctx = ReminderContext {
            kind: 1,
            ..Default::default()
        };
        let settings = ReminderTextSettings {
            sdk: 30,
            special_chat: false,
            special_sender: false,
        };
        for (generic, override_text, expected) in [
            (true, false, "Message"),
            (false, true, "You: Preview"),
            (false, false, "You: Image"),
        ] {
            let preview = ReminderPreview {
                generic,
                from_me: true,
                sender: None,
                chat: None,
                content: ReminderContent::Message,
            };
            let rendered = notice.message_body_en(
                preview,
                settings,
                |_| panic!(),
                || {
                    assert!(!generic);
                    vec![if override_text {
                        ReminderCandidate::Text("Preview".into())
                    } else {
                        ReminderCandidate::Skip
                    }]
                },
                ctx.message_fallback(|id| {
                    assert!(!generic && !override_text);
                    assert_eq!(id, 0xc212);
                    Some(ReminderCandidate::Text("Image".into()))
                }),
                ctx.plain_formatter(),
            );
            assert_eq!(rendered.as_deref(), Some(expected));
        }
    }
}
