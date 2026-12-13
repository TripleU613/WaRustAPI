use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn preview(request: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
        .args(["--json", "calendar-preview"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn event_text_uses_trimmed_utf16_and_returns_no_labels() {
    let mut request = json!({"kind":"event_text","name":"\u{1c}🚲\u{a0}","name_limit":2,"detail_limit":3,"description":"  abc ","address":"home","location_name":"private"});
    for (field, value, code) in [
        ("name_limit", json!(1), json!(28)),
        ("name_limit", json!(2), json!(23)),
        ("description", json!("four"), json!(22)),
        ("description", Value::Null, json!(23)),
        ("location_name", json!(" abc "), json!(24)),
        ("address", json!(" abc "), Value::Null),
        ("name", json!("\u{1c}\u{a0}"), json!(28)),
        ("name", json!("\u{85}"), Value::Null),
    ] {
        request[field] = value;
        assert_eq!(
            preview(request.clone()),
            json!({"kind":"event_text","failed_check":code})
        );
    }
}

#[test]
fn invitation_overrides_require_both_context_fields() {
    for (code, original) in [
        "Unknown",
        "Active",
        "Canceled",
        "Suspended",
        "Deleted",
        "LeftEvent",
        "RemovedFromInviteList",
        "Unknown",
    ]
    .into_iter()
    .enumerate()
    {
        for (history, bundle) in [(false, false), (false, true), (true, false), (true, true)] {
            let out = preview(
                json!({"kind":"invitation","status_code":code,"history_sync":history,"bundle_sender_context":bundle,"feature_level":2}),
            );
            let expected = if history && bundle && (4..=6).contains(&code) {
                "Unknown"
            } else {
                original
            };
            assert_eq!(
                out,
                json!({"kind":"invitation","original":original,"displayed":expected})
            );
        }
    }
    assert_eq!(
        preview(
            json!({"kind":"invitation","history_sync":true,"bundle_sender_context":true,"feature_level":1})
        ),
        json!({"kind":"invitation","original":"Unknown","displayed":null})
    );
}

#[test]
fn reminder_schedule_checks_feature_offset_and_strict_future() {
    for (enabled, flag, offset, now, outcome) in [
        (false, false, 0, 0, "disabled"),
        (true, false, 1, 0, "inactive"),
        (true, true, 0, 0, "inactive"),
        (true, true, -1, 0, "inactive"),
        (true, true, 1, 999, "schedule"),
        (true, true, 1, 1000, "trigger_not_future"),
        (true, true, i64::MAX, 2999, "schedule"),
    ] {
        let result = preview(
            json!({"kind":"reminder_schedule","enabled":enabled,"now_ms":now,
        "event":{"start_ms":2000,"has_reminder":flag,"offset_sec":offset}}),
        );
        assert_eq!(result, json!({"kind":"reminder","decision":outcome}));
    }
}

#[test]
fn reminder_fire_checks_grace_then_start_then_chat() {
    for (canceled, offset, now, second, muted, archived, outcome) in [
        (true, 0, 0, 0, true, true, "canceled"),
        (false, 0, 0, 0, true, true, "inactive"),
        (false, 900, 760001, 1000001, true, true, "too_late"),
        (false, 900, 760000, 1000000, false, false, "continue"),
        (false, 900, 760000, 1000001, true, true, "started"),
        (false, 900, 760000, 760000, true, true, "muted"),
        (false, 900, 760000, 760000, false, true, "archived"),
        (false, 900, 99999, 99999, false, false, "continue"),
    ] {
        let result = preview(
            json!({"kind":"reminder_fire","canceled":canceled,"now_ms":now,
        "start_check_ms":second,"muted":muted,"archived":archived,
        "event":{"start_ms":1000000,"has_reminder":true,"offset_sec":offset}}),
        );
        assert_eq!(result, json!({"kind":"reminder","decision":outcome}));
    }
}
