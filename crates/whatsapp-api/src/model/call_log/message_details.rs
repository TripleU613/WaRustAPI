//! Android 2.26.43.72 reminder formatting with local, type-specific inputs.
use super::message_renderers::{android_space, caption_value};
use super::{ReminderCandidate, ReminderRenderInputs};

/// Extra fields selected by the B0g owner. A missing or mismatched variant
/// delegates. Null fields inside a supplied variant follow the Android branch.
#[derive(Clone, Copy)]
pub enum ReminderDetail<'a> {
    /// Raw Adl inputs. Voice type and transcript eligibility resolve during formatting.
    AudioSource(super::ReminderAudio<'a>),
    /// Adl.A00. Use the resolved voice predicate and only eligible transcripts.
    Audio {
        /// Jzu.A02 in expanded mode, otherwise 18U.A05 == 1.
        voice: bool,
        /// 8tC.A0m after transcript eligibility checks.
        transcript: Option<&'a str>,
        /// Positive 0x8f58 limit, or zero to leave the transcript intact.
        limit: usize,
    },
    /// Cqy.A01 for file or contact-card attachments.
    File(super::ReminderFile<'a>),
    /// COR.A0L base implementation, after 1aj.A00 selects the resolver.
    Interactive(super::ReminderInteractiveCaption<'a>),
    /// 1aj.A00 dispatch from local interactive data and settings.
    InteractiveSource(&'a super::ReminderInteractive<'a>),
    /// 2J1.B0g with child message metadata in source order.
    AlbumSource {
        /// Resolved photo count.
        photos: u64,
        /// Resolved video count.
        videos: u64,
        /// Loaded children. Use an empty slice when loading failed.
        items: &'a [super::ReminderAlbumItem<'a>],
        /// Local setting 0x56cd.
        mask_spoilers: bool,
    },
    /// 2J1.A00 counts and ordered captions after local mention and spoiler formatting.
    Album {
        /// Resolved photo count.
        photos: u64,
        /// Resolved video count.
        videos: u64,
        /// Null or blank entries are skipped.
        captions: &'a [Option<&'a str>],
    },
    /// 2In calls 1ac.A00 with both modes set to zero.
    Event {
        /// 09F.BVC result.
        created: bool,
        /// Local 7M3.A07 title.
        title: &'a str,
        /// Local 0Fe.A04 date.
        date: &'a str,
        /// Local time formatted with h:mma.
        time: &'a str,
    },
    /// 2J0.B0g pin target after local lookup.
    Pin(super::ReminderPin<'a>),
    /// 6Et.B0g media preview source.
    Media(super::ReminderMedia<'a>),
    /// DwA.A03, absent for a non-DwA row.
    Expense(Option<&'a str>),
    /// 0cL.A0R display name, absent for missing Dw9.A00.
    Paid(Option<&'a str>),
    /// 2Is uses the F3J.A01 mode and formatted F3J.A09 date.
    /// Supply None if the chat or date is absent.
    History {
        /// F3J.A01 result. Mode 1 includes the theme, 2 shares only the theme.
        mode: i32,
        /// Formatted shared date or None when either date or chat is absent.
        date: Option<&'a str>,
    },
    /// 18Y.B06 and B08. True means QUIZ, false POLL, None no subtype.
    Poll {
        /// Poll or quiz title.
        title: &'a str,
        /// Resolved B08 subtype. True for quiz, false for poll.
        quiz: Option<bool>,
    },
    /// 1g5.A0A, A02 and A05 in display order.
    Product([Option<&'a str>; 3]),
    /// 1g8.A00, A07 and flag 0x131d.
    Cart {
        /// Number of cart items.
        items: u32,
        /// Optional cart note.
        note: Option<&'a str>,
        /// Use the 0x131d order label instead of the item count.
        order_request: bool,
    },
    /// One HfJ.A08 result per original contact, preserving null entries.
    Contacts(&'a [Option<&'a str>]),
    /// 9JS.A09, 8vB.A04 on the extracted token and flag 0x236d.
    Sticker {
        /// Original 9JS.A09 string.
        metadata: Option<&'a str>,
        /// 8vB.A04 result for the token before the first space.
        single_emoji: bool,
        /// Whether the sticker icon feature is active.
        enabled: bool,
    },
    /// BTC uses ordinary Cqk text unless 1gA.A12 selects D7S.Avv.
    AlternateText {
        /// True when 1gA.A12 selects alternate text.
        selected: bool,
        /// D7S.Avv text, possibly absent.
        value: Option<&'a str>,
    },
}

impl std::fmt::Debug for ReminderDetail<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderDetail([redacted])")
    }
}

impl ReminderDetail<'_> {
    pub(super) fn candidate(
        self,
        owner: &str,
        input: ReminderRenderInputs<'_>,
    ) -> Option<ReminderCandidate> {
        use ReminderCandidate::{Skip, Text};
        let expanded = input.expanded;
        let value = match (owner, self) {
            // 2Ik.B0g calls 0Cf.A0q, whereas 2Iy checks only length.
            ("2Ik", Self::Expense(title)) => {
                match title.filter(|s| !s.chars().all(android_space)) {
                    Some(s) => format!("💳 Asked to split an expense: {s}"),
                    None => "💳 Asked to split an expense".into(),
                }
            }
            ("2Iy", Self::Paid(name)) => {
                let Some(s) = name.filter(|s| !s.is_empty()) else {
                    return Some(Skip);
                };
                format!("Marked {s} as paid")
            }
            // 2Is.B0g checks chat and date before the theme-only branch.
            ("2Is", Self::History { mode, date }) => match (date, mode) {
                (None, _) => String::new(),
                (Some(_), 2) => "Sent you the chat theme.".into(),
                (Some(d), 1) => {
                    format!("Sent you the chat theme and message history that starts on {d}.")
                }
                (Some(d), _) => format!("Sent you message history that starts on {d}."),
            },
            // E5l.<clinit> assigns POLL ordinal 0 and QUIZ ordinal 1.
            ("Adi", Self::Poll { title, quiz }) => match (expanded, quiz) {
                (true, Some(true)) => format!("🏆 Quiz: {title}"),
                (true, Some(false)) => format!("📊 Poll: {title}"),
                (_, Some(true)) => format!("🏆 {title}"),
                _ => format!("📊 {title}"),
            },
            ("BTC", Self::AlternateText { selected, value }) => {
                if selected {
                    value.unwrap_or_default().into()
                } else {
                    input.ordinary()
                }
            }
            ("Cqu", Self::Product([a, b, c])) => {
                // Cqu.A00 trims A02 + A05 first, then joins A0A.
                let tail = format!("{} {}", b.unwrap_or_default(), c.unwrap_or_default());
                let joined = format!(
                    "{} {}",
                    a.unwrap_or_default(),
                    tail.trim_matches(android_space)
                );
                let text = joined.trim_matches(android_space);
                let value = match (expanded, text) {
                    (true, "") => "Sent a product".into(),
                    (true, _) => format!("Sent a product: {text}"),
                    (false, _) => text.to_owned(),
                };
                caption_value(Some(&value), "🛒", "Product", false)
            }
            (
                "Cqw",
                Self::Cart {
                    items,
                    note,
                    order_request,
                },
            ) => {
                // Cqw.A00 and Bw6.A00, plurals 0x7f1001fc and 0x7f10031f.
                let mut s = if order_request {
                    "You received an order request.".into()
                } else {
                    let prefix = if expanded { "Sent a cart with " } else { "" };
                    format!("{prefix}{items} item{}", plural(items as usize))
                };
                if !order_request && let Some(note) = note.filter(|s| !s.is_empty()) {
                    s.push_str(": ");
                    s.push_str(note);
                }
                caption_value(Some(&s), "🛒", "Cart", false)
            }
            ("Cqj", Self::Contacts(names)) => contacts(names, expanded),
            (
                "Adk",
                Self::Sticker {
                    metadata,
                    single_emoji,
                    enabled,
                },
            ) => {
                // Adk.A00 0044..00aa only cuts at U+0020 with index > 0.
                let token = metadata.unwrap_or_default();
                let token = match token.find(' ') {
                    Some(n) if n > 0 => &token[..n],
                    _ => token,
                };
                let icon = if enabled && single_emoji && !token.is_empty() {
                    token
                } else {
                    "💟"
                };
                let label = if input.sent_media {
                    "Sent a sticker"
                } else {
                    "Sticker"
                };
                format!("{icon} {label}")
            }
            _ => return None,
        };
        Some(Text(value))
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn contacts(names: &[Option<&str>], expanded: bool) -> String {
    // CLr.A02 and Cqj.B0g search only 0x64 entries. The count uses the full list.
    let name = names
        .iter()
        .take(100)
        .flatten()
        .find(|name| !name.is_empty());
    let n = names.len();
    let others = n.saturating_sub(1);
    let text = match (expanded, name, n) {
        (true, Some(s), 1) => format!("Sent a contact: {s}"),
        (true, None, 1) => "Sent a contact".into(),
        (true, Some(s), _) => format!("Sent contacts: {s} and {others} other{}", plural(others)),
        (true, None, _) => format!("Sent {n} contact{}", plural(n)),
        (false, Some(s), _) => format!("{s} and {others} other contact{}", plural(others)),
        (false, None, _) => format!("{n} contact{}", plural(n)),
    };
    format!("👤 {text}")
}

#[cfg(test)]
pub(super) fn sample(owner: &str) -> Option<ReminderDetail<'static>> {
    use ReminderDetail::*;
    Some(match owner {
        "2In" => Event {
            created: false,
            title: "A",
            date: "Mon",
            time: "1:00PM",
        },
        "2J1" => Album {
            photos: 1,
            videos: 0,
            captions: &[],
        },
        "2J0" => Pin(super::ReminderPin::Generic),
        "6Et" => Media(super::ReminderMedia::Warning),
        "Adl" => Audio {
            voice: true,
            transcript: None,
            limit: 0,
        },
        "Cqy" => File(Default::default()),
        "2Ik" => Expense(None),
        "2Iy" => Paid(Some("A")),
        "2Is" => History {
            mode: 2,
            date: Some("today"),
        },
        "Adi" => Poll {
            title: "A",
            quiz: None,
        },
        "Cqu" => Product([None; 3]),
        "Cqw" => Cart {
            items: 1,
            note: None,
            order_request: false,
        },
        "Cqj" => Contacts(&[]),
        "BTC" => AlternateText {
            selected: false,
            value: None,
        },
        "Adk" => Sticker {
            metadata: None,
            single_emoji: false,
            enabled: false,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::ReminderFormatter;
    use super::*;
    use ReminderDetail::*;

    fn render(kind: i32, detail: ReminderDetail<'_>, expanded: bool) -> Option<ReminderCandidate> {
        ReminderFormatter::for_kind(kind)
            .renderer()
            .unwrap()
            .candidate_en(
                false,
                ReminderRenderInputs {
                    detail: Some(detail),
                    expanded,
                    text: Some("ordinary"),
                    question: true,
                    ..Default::default()
                },
            )
    }
    fn text(kind: i32, detail: ReminderDetail<'_>, expanded: bool) -> String {
        match render(kind, detail, expanded) {
            Some(ReminderCandidate::Text(s)) => s,
            _ => panic!("missing text for {kind}"),
        }
    }

    #[test]
    fn missing_values_distinguish_skip_empty_and_unresolved() {
        assert_eq!(
            text(133, Expense(Some("\u{a0} ")), false),
            "💳 Asked to split an expense"
        );
        assert_eq!(
            text(133, Expense(Some(" dinner ")), true),
            "💳 Asked to split an expense:  dinner "
        );
        assert!(matches!(
            render(139, Paid(None), false),
            Some(ReminderCandidate::Skip)
        ));
        assert_eq!(text(139, Paid(Some(" ")), false), "Marked   as paid");
        assert!(render(139, Expense(None), false).is_none());
        assert_eq!(
            text(
                117,
                History {
                    mode: 2,
                    date: None
                },
                true
            ),
            ""
        );
        assert_eq!(
            text(
                117,
                History {
                    mode: 2,
                    date: Some("May")
                },
                false
            ),
            "Sent you the chat theme."
        );
        assert_eq!(
            text(
                117,
                History {
                    mode: 1,
                    date: Some("May")
                },
                false
            ),
            "Sent you the chat theme and message history that starts on May."
        );
        assert_eq!(
            text(
                46,
                AlternateText {
                    selected: true,
                    value: None
                },
                false
            ),
            ""
        );
        assert_eq!(
            text(
                46,
                AlternateText {
                    selected: false,
                    value: Some("ignored")
                },
                false
            ),
            "❓ ordinary"
        );
    }

    #[test]
    fn contact_names_use_bounded_search_and_unbounded_count() {
        let mut names = [None; 101];
        names[100] = Some("private");
        assert_eq!(text(14, Contacts(&names), true), "👤 Sent 101 contacts");
        names[99] = Some("Alex");
        assert_eq!(
            text(14, Contacts(&names), true),
            "👤 Sent contacts: Alex and 100 others"
        );
        assert_eq!(
            text(14, Contacts(&[None, Some("Alex")]), false),
            "👤 Alex and 1 other contact"
        );
        assert_eq!(text(14, Contacts(&[None]), true), "👤 Sent a contact");
        assert_eq!(
            text(14, Contacts(&[Some("Alex")]), false),
            "👤 Alex and 0 other contacts"
        );
        assert!(!format!("{:?}", Contacts(&names)).contains("private"));
    }

    #[test]
    fn cart_and_product_keep_branch_specific_spacing() {
        assert_eq!(
            text(23, Product([Some("A"), Some(" B "), Some("C")]), true),
            "🛒 Sent a product: A B  C"
        );
        assert_eq!(text(23, Product([None; 3]), false), "🛒 Product");
        assert_eq!(
            text(
                44,
                Cart {
                    items: 1,
                    note: Some("ok"),
                    order_request: false
                },
                true
            ),
            "🛒 Sent a cart with 1 item: ok"
        );
        assert_eq!(
            text(
                44,
                Cart {
                    items: 2,
                    note: None,
                    order_request: false
                },
                false
            ),
            "🛒 2 items"
        );
        assert_eq!(
            text(
                44,
                Cart {
                    items: 2,
                    note: Some("ignored"),
                    order_request: true
                },
                true
            ),
            "🛒 You received an order request."
        );
    }

    #[test]
    fn polls_and_stickers_use_resolved_subtypes() {
        for kind in [66, 106, 109] {
            for (quiz, expected) in [
                (Some(true), "🏆 Quiz: Q"),
                (Some(false), "📊 Poll: Q"),
                (None, "📊 Q"),
            ] {
                assert_eq!(text(kind, Poll { title: "Q", quiz }, true), expected);
            }
        }
        for (enabled, single_emoji, expected) in [
            (true, true, "🐟 Sticker"),
            (false, true, "💟 Sticker"),
            (true, false, "💟 Sticker"),
        ] {
            assert_eq!(
                text(
                    20,
                    Sticker {
                        metadata: Some("🐟 fish"),
                        single_emoji,
                        enabled
                    },
                    false
                ),
                expected
            );
        }
    }
}
