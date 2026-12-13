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
