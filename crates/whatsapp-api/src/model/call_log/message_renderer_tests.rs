use super::{ReminderCandidate, ReminderFormatter, ReminderRenderInputs as Input};

fn value(kind: i32, input: Input<'_>) -> String {
    let Some(ReminderCandidate::Text(value)) = ReminderFormatter::for_kind(kind)
        .renderer()
        .unwrap()
        .candidate_en(false, input)
    else {
        panic!("missing text for {kind}")
    };
    value
}

#[test]
fn media_caption_priority_and_nulls() {
    let i = Input {
        text: Some("source"),
        alternate: Some("override"),
        resolved: Some("resolved"),
        extra: Some("extra"),
        question: true,
        round_pin: true,
        sent_media: true,
        ..Default::default()
    };
    for (kind, expected) in [
        (1, "❓📷 extra"),
        (37, "❓📷 extra"),
        (57, "📷 resolved"),
        (111, "❓👾 resolved"),
        (13, "❓👾 override"),
        (5, "📍 resolved"),
        (85, "📍 resolved"),
        (16, "📍 source"),
        (97, "🛒 resolved"),
        (126, "📄 override"),
        (45, "resolved"),
        (3, "❓🎥 extra"),
        (62, "❓🎥 resolved"),
    ] {
        assert_eq!(value(kind, i), expected, "{kind}");
    }
    assert_eq!(
        value(
            57,
            Input {
                order_status: true,
                ..i
            }
        ),
        "resolved"
    );
    assert_eq!(
        value(
            111,
            Input {
                resolved: Some(""),
                ..i
            }
        ),
        "❓👾 Sent a GIF"
    );
    assert_eq!(
        value(
            1,
            Input {
                extra: Some(""),
                ..i
            }
        ),
        "❓📷 Sent a photo"
    );
    assert_eq!(
        value(
            13,
            Input {
                alternate: Some(""),
                ..i
            }
        ),
        "❓👾 source"
    );
    assert_eq!(value(5, Input::default()), "📌 Location");
    assert_eq!(value(45, Input::default()), "");
    assert!(!format!("{i:?}").contains("resolved"));
}

#[test]
fn video_duration_and_trim() {
    let i = Input {
        duration: Some("1:02"),
        expanded: true,
        ..Default::default()
    };
    assert_eq!(value(81, i), "🎥 Sent a video note (1:02)");
    assert_eq!(value(3, i), "🎥 Video (1:02)");
    assert_eq!(
        value(
            62,
            Input {
                resolved: Some("title  "),
                ..i
            }
        ),
        "🎥 title   (1:02)"
    );
    assert_eq!(
        value(
            62,
            Input {
                resolved: Some("title  "),
                duration: None,
                ..i
            }
        ),
        "🎥 title"
    );
}

#[test]
fn caption_limit_is_utf16_and_contact_limit_is_code_points() {
    let s = "😀".repeat(512);
    assert_eq!(
        value(
            1,
            Input {
                text: Some(&s),
                ..Default::default()
            }
        ),
        format!("📷 {s}")
    );
    assert_eq!(
        value(
            4,
            Input {
                text: Some(&s),
                expanded: true,
                ..Default::default()
            }
        ),
        format!("👤 Sent a contact: {}", "😀".repeat(128))
    );
    let prefix = "x".repeat(1019);
    let s = format!("{prefix}😀abcd");
    assert_eq!(
        value(
            1,
            Input {
                text: Some(&s),
                ..Default::default()
            }
        ),
        format!("📷 {prefix}�…")
    );
    assert_eq!(value(4, Input::default()), "👤 Contact");
    assert_eq!(
        value(
            4,
            Input {
                text: Some(""),
                ..Default::default()
            }
        ),
        "👤 "
    );
}

#[test]
fn gates_are_required_and_disabled_event_skips() {
    let i = Input {
        music_supported: Some(true),
        sent_media: true,
        event_level: Some(2),
        text: Some("Meeting"),
        ..Default::default()
    };
    assert_eq!(value(132, i), "🗓 invited you to an event: Meeting");
    assert_eq!(value(143, i), "🎵 Sent music");
    assert_eq!(
        value(
            143,
            Input {
                music_supported: Some(false),
                ..i
            }
        ),
        "Unsupported message. Tap for more info."
    );
    for k in [132, 143] {
        assert!(
            ReminderFormatter::for_kind(k)
                .renderer()
                .unwrap()
                .candidate_en(false, Input::default())
                .is_none()
        );
    }
    assert!(matches!(
        ReminderFormatter::for_kind(132)
            .renderer()
            .unwrap()
            .candidate_en(
                false,
                Input {
                    event_level: Some(1),
                    ..i
                }
            ),
        Some(ReminderCandidate::Skip)
    ));
}
