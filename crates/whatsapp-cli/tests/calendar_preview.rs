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

fn change(enabled: bool, change: Value, cancel: bool, decision: Option<&str>) {
    let actual = preview(json!({"kind":"reminder_change","enabled":enabled,"change":change}));
    assert_eq!(
        actual,
        json!({"kind":"reminder_change","cancel_previous":cancel,"decision":decision})
    );
}

fn candidate() -> Value {
    json!({"event":{"start_ms":10000,"has_reminder":true,"offset_sec":2},
    "canceled":false,"eligible_state":true,"eligibility_ms":7000,"schedule_ms":7999})
}

#[test]
fn attendance_update_and_incoming_edit_have_distinct_decline_effects() {
    let current = candidate();
    for (attendance, accepted) in [
        (Some("Going"), Some(true)),
        (Some("Maybe"), Some(true)),
        (Some("NotGoing"), Some(false)),
        (Some("Unknown"), None),
        (None, None),
    ] {
        for include in [false, true] {
            let response = json!({"attendance":attendance,"include_unknown":include});
            let yes = accepted.unwrap_or(include);
            change(
                true,
                json!({"action":"attendance_update","current":current,"response":response}),
                false,
                Some(if yes { "schedule" } else { "cancel_current" }),
            );
            change(
                true,
                json!({"action":"edit","previous":current["event"],"current":current,"incoming":response}),
                true,
                Some(if yes { "schedule" } else { "skip" }),
            );
        }
    }
}

#[test]
fn reminder_change_checks_old_and_new_events_separately() {
    let mut current = candidate();
    let previous = current["event"].clone();
    change(
        true,
        json!({"action":"remove","previous":previous}),
        true,
        None,
    );
    change(
        false,
        json!({"action":"remove","previous":previous}),
        false,
        None,
    );
    current["eligibility_ms"] = json!(10001);
    change(
        true,
        json!({"action":"add","current":current}),
        false,
        Some("elapsed"),
    );
    current["end_ms"] = json!(10001);
    current["schedule_ms"] = json!(10001);
    change(
        true,
        json!({"action":"add","current":current}),
        false,
        Some("trigger_not_future"),
    );
    current["eligible_state"] = json!(false);
    change(
        true,
        json!({"action":"add","current":current}),
        false,
        Some("ineligible"),
    );
    current["canceled"] = json!(true);
    change(
        true,
        json!({"action":"edit","previous":previous,"current":current}),
        true,
        Some("canceled"),
    );
    let mut inactive = previous;
    inactive["offset_sec"] = json!(0);
    change(
        true,
        json!({"action":"edit","previous":inactive,"current":candidate()}),
        false,
        Some("schedule"),
    );
}

fn start_change(now: i64, change: Value, cancel: bool, decision: Option<&str>) {
    assert_eq!(
        preview(json!({"kind":"start_change","now_ms":now,"change":change})),
        json!({"kind":"start_change","cancel_previous":cancel,"decision":decision})
    );
}

#[test]
fn start_alarm_uses_end_time_without_advance_reminder_guards() {
    let mut c = candidate();
    c["event"]["has_reminder"] = json!(false);
    c["event"]["offset_sec"] = json!(0);
    c["canceled"] = json!(true);
    c["eligible_state"] = json!(false);
    let previous = &c["event"];
    let edit = json!({"action":"edit","previous":previous,"current":c});
    start_change(10000, edit.clone(), true, Some("schedule"));
    start_change(10001, edit.clone(), true, Some("elapsed"));
    change(false, edit, false, Some("disabled"));
    start_change(
        0,
        json!({"action":"remove","previous":previous}),
        true,
        None,
    );
    c["end_ms"] = json!(12000);
    start_change(
        12000,
        json!({"action":"add","current":c}),
        false,
        Some("schedule"),
    );
    start_change(
        12001,
        json!({"action":"add","current":c}),
        false,
        Some("elapsed"),
    );
}

#[test]
fn start_alarm_decline_only_cancels_current_on_attendance_update() {
    let c = candidate();
    let r = json!({"attendance":"NotGoing","include_unknown":true});
    start_change(
        0,
        json!({"action":"edit","previous":c["event"],"current":c,"incoming":r}),
        true,
        Some("skip"),
    );
    start_change(
        0,
        json!({"action":"attendance_update","current":c,"response":r}),
        false,
        Some("cancel_current"),
    );
    start_change(
        0,
        json!({"action":"add","current":c,"incoming":{"attendance":"Maybe","include_unknown":false}}),
        false,
        Some("schedule"),
    );
}

#[test]
fn start_notification_accepts_both_exact_boundaries_and_java_min_value() {
    for (now, canceled, muted, archived, expected) in [
        (-660001, false, true, true, "outside_window"),
        (-660000, false, false, false, "continue"),
        (660000, false, false, false, "continue"),
        (660001, false, true, true, "outside_window"),
        (660001, true, true, true, "canceled"),
        (0, false, true, true, "muted"),
        (0, false, false, true, "archived"),
        (i64::MIN, false, false, false, "continue"),
    ] {
        assert_eq!(
            preview(
                json!({"kind":"start_fire","start_ms":0,"now_ms":now,"canceled":canceled,"muted":muted,"archived":archived})
            ),
            json!({"kind":"start_fire","decision":expected})
        );
    }
}

#[test]
fn notification_channel_and_fresh_attendance_apply_to_both_alarms() {
    for mut input in [
        json!({"kind":"start_fire","start_ms":10000,"now_ms":9000,"canceled":false,"muted":false,"archived":false}),
        json!({"kind":"reminder_fire","event":candidate()["event"],"now_ms":9000,"start_check_ms":9000,"canceled":false,"muted":false,"archived":false}),
    ] {
        for (sdk, capable, present, channel) in [
            (25, true, true, "empty"),
            (26, false, true, "empty"),
            (26, true, false, "other"),
            (26, true, true, "chat"),
        ] {
            input["display"] =
                json!({"sdk_int":sdk,"channel_capable":capable,"channel_present":present});
            let direct = preview(input.clone());
            assert_eq!(
                direct["display"],
                json!({"channel":channel,"invoke_display":true})
            );
            for (response, include, expected) in [
                ("NotGoing", true, false),
                ("Maybe", false, true),
                ("Unknown", true, true),
                ("Unknown", false, false),
            ] {
                input["display"]["incoming"] =
                    json!({"attendance":response,"include_unknown":include});
                let out = preview(input.clone());
                assert_eq!(
                    out["display"],
                    json!({"channel":channel,"invoke_display":expected})
                );
            }
        }
        input["muted"] = json!(true);
        let muted = preview(input);
        assert_eq!(muted["decision"], "muted");
        assert!(muted.get("display").is_none());
    }
}

#[test]
fn notification_builder_guards_and_utf16_limits_are_redacted() {
    for (mut input, category, id) in [
        (
            json!({"kind":"start_fire","start_ms":10000,"now_ms":9000,"canceled":false,"muted":false,"archived":false}),
            "event",
            84,
        ),
        (
            json!({"kind":"reminder_fire","event":candidate()["event"],"now_ms":9000,"start_check_ms":9000,"canceled":false,"muted":false,"archived":false}),
            "reminder",
            135,
        ),
    ] {
        input["display"] = json!({"sdk_int":26,"channel_capable":true,"channel_present":true,"content":{"record_present":false}});
        assert_eq!(
            preview(input.clone())["display"]["builder"]["status"],
            "missing_record"
        );
        input["display"]["content"]["record_present"] = json!(true);
        assert_eq!(
            preview(input.clone())["display"]["builder"]["status"],
            "missing_title"
        );
        input["display"]["content"]["title"] = json!("");
        let empty = preview(input.clone());
        assert_eq!(empty["display"]["builder"]["title"]["kept_utf16"], 0);
        assert!(empty["display"]["builder"]["body"].is_null());
        input["display"]["content"]["title"] = json!("x".repeat(5119) + "🚲private");
        input["display"]["content"]["body"] = json!("🚲".repeat(2560));
        let result = preview(input.clone());
        assert!(!result.to_string().contains("private"));
        assert_eq!(
            result["display"]["builder"],
            json!({"status":"ready","category":category,"notification_id":id,
            "title":{"kept_utf16":5120,"truncated":true,"split_surrogate":true},
            "body":{"kept_utf16":5120,"truncated":false,"split_surrogate":false}})
        );
        input["display"]["incoming"] = json!({"attendance":"NotGoing","include_unknown":true});
        assert!(preview(input)["display"].get("builder").is_none());
    }
}

#[test]
fn event_label_uses_earlier_limit_and_one_day_resource() {
    let mut input = json!({"kind":"start_fire","start_ms":10000,"now_ms":10000,"canceled":false,"muted":false,"archived":false,
        "display":{"sdk_int":26,"channel_capable":true,"channel_present":true,"content":{"record_present":true,"title":"Team","body":{"event_name":"x".repeat(1012),"utc_offset_minutes":0}}}});
    let at_limit = preview(input.clone());
    let builder = &at_limit["display"]["builder"];
    assert_eq!(builder["label"]["shortened"], false);
    assert_eq!(builder["body"]["kept_utf16"], 1027);
    input["display"]["content"]["body"]["event_name"] = json!("x".repeat(1019) + "🚲private");
    let cut = preview(input.clone());
    let builder = &cut["display"]["builder"];
    assert_eq!(
        builder["label"],
        json!({"resource_id":"0x7f121ab5","shortened":true,"split_surrogate":true})
    );
    assert_eq!(builder["body"]["kept_utf16"], 1024);
    assert!(!cut.to_string().contains("private"));
    for (offset, id) in [
        (86399, "0x7f121a7e"),
        (86400, "0x7f121a77"),
        (86401, "0x7f121a7e"),
    ] {
        let event = json!({"start_ms":100000000,"has_reminder":true,"offset_sec":offset});
        let now = 100000000 - offset * 1000;
        let result = preview(
            json!({"kind":"reminder_fire","event":event,"now_ms":now,"start_check_ms":now,"canceled":false,"muted":false,"archived":false,"display":input["display"]}),
        );
        assert_eq!(result["display"]["builder"]["label"]["resource_id"], id);
    }
}

#[test]
fn plain_event_summary_selects_resources_and_redacts_event_fields() {
    for own in [true, false] {
        for (kind, a, b, prefix) in [
            ("updated", "19d3", "19d4", "Updated "),
            ("canceled", "1993", "1994", "Canceled "),
            ("going", "1a9a", "1a9b", "Going to "),
            ("going_with_guest", "1a9d", "1a9e", "Going with guest to "),
            ("not_going", "1aa1", "1aa2", "Not going to "),
            ("maybe", "1a9f", "1aa0", "Maybe going to "),
        ] {
            let out = preview(
                json!({"kind":"event_summary","event_name":"private","is_self":own,"action":{"type":kind}}),
            );
            assert_eq!(
                out["resource_id"],
                format!("0x7f12{}", if own { a } else { b })
            );
            assert_eq!(out["kept_utf16"], prefix.len() + 7 + 3);
            assert!(!out.to_string().contains("private"));
        }
        let out = preview(
            json!({"kind":"event_summary","event_name":"private","is_self":own,"action":{"type":"created","date_label":"Fri","start_ms":0,"utc_offset_minutes":330}}),
        );
        let prefix = if own {
            "Created an event"
        } else {
            "Invited you to an event"
        };
        assert_eq!(
            out["kept_utf16"],
            format!("🗓 {prefix}: private on Fri at 5:30AM")
                .encode_utf16()
                .count()
        );
        assert_eq!(
            out["resource_id"],
            if own { "0x7f1219b7" } else { "0x7f1219b8" }
        );
        assert!(!out.to_string().contains("Fri"));
    }
    let out = preview(
        json!({"kind":"event_summary","event_name":"a".repeat(1019)+"🚲test","is_self":false,"action":{"type":"name"}}),
    );
    assert!(out["resource_id"].is_null());
    assert_eq!(out["split_surrogate"], true);
    assert_eq!(out["kept_utf16"], 1024);
    let out = preview(
        json!({"kind":"event_summary","event_name":"🚲","is_self":false,"action":{"type":"started"}}),
    );
    assert_eq!(out["resource_id"], "0x7f121ab5");
    assert_eq!(out["kept_utf16"], 17);
}

#[test]
fn local_event_dates_reproduce_supplied_date_labels() {
    for (locale, offset, date) in [
        ("en", 0, "1 Jan"),
        ("en-US", -1, "Dec 31"),
        ("en-ZA", 330, "01 Jan"),
    ] {
        let mut input = json!({"kind":"event_summary","event_name":"private","is_self":false,
            "action":{"type":"created_local","locale":locale,"start_ms":0,"utc_offset_minutes":offset}});
        let actual = preview(input.clone());
        input["action"] =
            json!({"type":"created","date_label":date,"start_ms":0,"utc_offset_minutes":offset});
        assert_eq!(actual, preview(input));
        assert!(!actual.to_string().contains("private"));
    }
}
