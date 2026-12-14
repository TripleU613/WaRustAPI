use super::{
    ReminderCandidate, ReminderDetail as Detail, ReminderFile as File, ReminderFormatter,
    ReminderMedia as Media, ReminderPin as Pin, ReminderRenderInputs as Input,
};

fn render<'a>(kind: i32, detail: Detail<'a>, input: Input<'a>) -> String {
    let Some(ReminderCandidate::Text(s)) = ReminderFormatter::for_kind(kind)
        .renderer()
        .unwrap()
        .candidate_en(
            false,
            Input {
                detail: Some(detail),
                ..input
            },
        )
    else {
        panic!("missing text for {kind}")
    };
    s
}

#[test]
fn transcripts_keep_graphemes_and_only_append_ellipsis_on_overflow() {
    let input = Input {
        expanded: true,
        duration: Some("0:12"),
        ..Default::default()
    };
    for (value, expected) in [
        ("👩‍💻abc", "👩‍💻a…"),
        ("a\u{301}b", "a\u{301}b"),
        ("🇮🇪z", "🇮🇪z"),
    ] {
        assert_eq!(
            render(
                2,
                Detail::Audio {
                    voice: true,
                    transcript: Some(value),
                    limit: 2
                },
                input
            ),
            format!("🎤 Sent a voice message (0:12): {expected}")
        );
    }
    assert_eq!(
        render(
            2,
            Detail::Audio {
                voice: false,
                transcript: None,
                limit: 0
            },
            Input::default()
        ),
        "🎵 Voice message"
    );
}

#[test]
fn caption_forces_sent_counts() {
    let album = Detail::Album {
        photos: 2,
        videos: 1,
        captions: &[None, Some("\u{a0}"), Some("first"), Some("second")],
    };
    for (expanded, sent_media, expected) in [
        (false, false, "📷 2 photos, 1 video"),
        (false, true, "📷 Sent 2 photos, 1 video"),
        (true, false, "📷 Sent 2 photos, 1 video: first"),
        (true, true, "📷 Sent 2 photos, 1 video: first"),
    ] {
        assert_eq!(
            render(
                99,
                album,
                Input {
                    expanded,
                    sent_media,
                    ..Default::default()
                }
            ),
            expected
        );
    }
    assert_eq!(
        render(
            99,
            Detail::Album {
                photos: 0,
                videos: 0,
                captions: &[]
            },
            Input::default()
        ),
        "📷 "
    );
}

#[test]
fn pin_suppression_precedes_subtype_and_text() {
    let input = Input {
        round_pin: true,
        ..Default::default()
    };
    for (kind, suppressed, expected) in [
        (66, false, "Pinned a poll"),
        (92, false, "Pinned an event"),
        (92, true, "Pinned a message"),
        (0, false, "Pinned \"note\""),
        (42, false, "Pinned a message"),
        (78, false, "Pinned a message"),
    ] {
        assert_eq!(
            render(
                7,
                Detail::Pin(Pin::Target {
                    kind,
                    text: Some("note"),
                    suppressed
                }),
                input
            ),
            format!("📌 {expected}")
        );
    }
    assert_eq!(render(7, Detail::Pin(Pin::Legacy(None)), input), "");
}

#[test]
fn event_and_media_labels() {
    assert_eq!(
        render(
            92,
            Detail::Event {
                created: true,
                title: "Walk",
                date: "Monday",
                time: "2:00PM"
            },
            Input::default()
        ),
        "🗓 Created an event: Walk on Monday at 2:00PM"
    );
    for (n, expected) in [
        "📷 Photo",
        "🎥 Video",
        "🎤 Voice message",
        "🎵 Audio",
        "📄 Document",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            render(
                110,
                Detail::Media(Media::Typed {
                    ordinal: n as u8,
                    caption: None
                }),
                Input::default()
            ),
            expected
        );
    }
    assert_eq!(
        render(
            110,
            Detail::Media(Media::Lines("\r\n A \r\n\nB\n ")),
            Input::default()
        ),
        " A \n\nB"
    );
    assert_eq!(
        render(
            110,
            Detail::Media(Media::Typed {
                ordinal: 1,
                caption: Some("")
            }),
            Input::default()
        ),
        "🎥 "
    );
}

#[test]
fn file_name_and_caption_priority_and_mismatch() {
    let input = Input {
        expanded: true,
        ..Default::default()
    };
    let file = File {
        name: Some("report.pdf"),
        mime: Some("application/pdf"),
        units: 2,
        ..Default::default()
    };
    for k in [9, 63] {
        assert_eq!(
            render(k, Detail::File(file), input),
            "📄 Sent a PDF: \u{2068}report\u{2069} (2 pages)"
        );
        assert_eq!(
            render(k, Detail::File(file), Input::default()),
            "📄 report.pdf (2 pages)"
        );
        assert_eq!(
            render(
                k,
                Detail::File(File {
                    mime: Some("image/jpeg"),
                    ..file
                }),
                input
            ),
            "📄 Sent a file: \u{2068}report.pdf\u{2069}"
        );
        assert_eq!(
            render(
                k,
                Detail::File(File {
                    caption: Some("caption"),
                    ..file
                }),
                Input {
                    alternate: Some("override"),
                    ..input
                }
            ),
            "📄 Sent a PDF: \u{2068}override\u{2069}"
        );
    }
    assert!(!format!("{file:?}").contains("report"));
}

#[test]
fn filename_isolates_survive_utf16_cut_and_contact_count_beats_name() {
    let name = "😀".repeat(600);
    let input = Input {
        expanded: true,
        ..Default::default()
    };
    let file = File {
        name: Some(&name),
        ..Default::default()
    };
    let s = render(9, Detail::File(file), input);
    assert_eq!(s.encode_utf16().count(), 1027);
    assert!(s.ends_with("…\u{2069}"));
    let contacts = File {
        subtype: 7,
        contacts: 2,
        ..file
    };
    assert_eq!(
        render(9, Detail::File(contacts), input),
        "👤 Sent 2 contacts"
    );
    assert_eq!(
        render(9, Detail::File(contacts), Input::default()),
        format!("👤 {}", "😀".repeat(128))
    );
}

#[test]
fn missing_inputs_still_delegate() {
    for kind in [2, 7, 9, 63, 92, 99, 110] {
        let r = ReminderFormatter::for_kind(kind).renderer().unwrap();
        assert!(r.candidate_en(false, Input::default()).is_none());
        assert!(
            r.candidate_en(
                false,
                Input {
                    detail: Some(Detail::Expense(None)),
                    ..Default::default()
                }
            )
            .is_none()
        );
    }
}

#[test]
fn interactive_parts_and_explicit_overrides() {
    use super::ReminderInteractiveCaption as Parts;
    let parts = Parts {
        header: Some("H"),
        body: Some(" "),
        footer: Some("F"),
    };
    assert!(!format!("{parts:?}").contains("Some("));
    let detail = Detail::Interactive(parts);
    for (kind, prefix) in [
        (45, ""),
        (57, "📷 "),
        (62, "🎥 "),
        (97, "🛒 "),
        (111, "👾 "),
    ] {
        assert_eq!(
            render(kind, detail, Input::default()),
            format!("{prefix}H   F")
        );
        assert_eq!(
            render(
                kind,
                detail,
                Input {
                    resolved: Some("override"),
                    ..Default::default()
                }
            ),
            format!("{prefix}override")
        );
    }
    assert_eq!(
        render(
            57,
            detail,
            Input {
                order_status: true,
                ..Default::default()
            }
        ),
        "H   F"
    );
    assert_eq!(
        render(
            111,
            Detail::Interactive(Parts::default()),
            Input {
                text: Some("fallback"),
                ..Default::default()
            }
        ),
        "👾 GIF"
    );
    assert_eq!(
        render(
            45,
            Detail::Interactive(Parts {
                header: Some(""),
                body: Some("B"),
                footer: None
            }),
            Input::default()
        ),
        "B"
    );
}

#[test]
fn album_child_metadata_and_mask_order() {
    use super::{
        ReminderAlbumItem as Item, ReminderMention, ReminderMentionName, ReminderMentions,
    };
    let entries = [ReminderMention::Named {
        key: "1",
        name: ReminderMentionName::Special("Alex ||private||"),
    }];
    let mentions = ReminderMentions {
        entries: &entries,
        alternate_order: false,
        isolate_start: false,
        isolate_end: false,
        max_code_points: 100,
    };
    for (flags, mask_spoilers, expected) in [
        (0, true, "@Alex ||private||"),
        (1 << 47, false, "@Alex ||private||"),
        (1 << 47, true, "@Alex ⠁⠂⠃⠄⠅⠆⠇"),
    ] {
        let items = [
            Item::default(),
            Item {
                text: Some("\u{a0}"),
                ..Default::default()
            },
            Item {
                text: Some("@1"),
                mentions: Some(mentions),
                flags,
            },
            Item {
                text: Some("later"),
                ..Default::default()
            },
        ];
        assert!(!format!("{items:?}").contains("later"));
        let album = Detail::AlbumSource {
            photos: 1,
            videos: 0,
            items: &items,
            mask_spoilers,
        };
        assert_eq!(render(99, album, Input::default()), "📷 1 photo");
        assert_eq!(
            render(
                99,
                album,
                Input {
                    expanded: true,
                    ..Default::default()
                }
            ),
            format!("📷 Sent 1 photo: {expected}")
        );
    }
}

#[test]
fn caption_budget_includes_album_count() {
    use super::ReminderAlbumItem;
    let long = "x".repeat(1024);
    let items = [ReminderAlbumItem {
        text: Some(&long),
        ..Default::default()
    }];
    let detail = Detail::AlbumSource {
        photos: 0,
        videos: 2,
        items: &items,
        mask_spoilers: false,
    };
    let s = render(
        99,
        detail,
        Input {
            expanded: true,
            ..Default::default()
        },
    );
    assert_eq!(
        s,
        format!(
            "📷 Sent 2 videos: {}…",
            "x".repeat(1020 - "Sent 2 videos: ".len())
        )
    );
}
