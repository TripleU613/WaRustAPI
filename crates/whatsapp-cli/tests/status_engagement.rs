use std::io::Write;
use std::process::{Command, Stdio};

fn preview(input: &str) -> std::process::Output {
    run(input, "status-engagement")
}
fn run(input: &str, command: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
        .env_remove("WHATSAPP_API_PROFILE")
        .args(["--json", command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
#[test]
fn nested_windows_keep_positions_and_omit_keys() {
    let result = preview(
        r#"{"day":90,"week":30,"thirty_days":1,"users":[12345678,2,12345678,3],"rows":[
{"user":12345678,"date_time":0,"counts":{"views":256}},
{"user":12345678,"date_time":1,"counts":{"views":1}},
{"user":12345678,"date_time":30,"counts":{"views":2}},
{"user":12345678,"date_time":90,"counts":{"views":4,"dwell_time_ms":2147483647}},
{"user":12345678,"date_time":90,"counts":{"dwell_time_ms":1}},
{"user":12345678,"date_time":91,"counts":{"views":8}},
{"user":3,"date_time":1,"counts":{}}
]}"#,
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(!v.to_string().contains("12345678"));
    assert_eq!(v[0], v[2]);
    assert_eq!(v[0]["day"]["views"], 4);
    assert_eq!(v[0]["week"]["views"], 6);
    assert_eq!(v[0]["thirty_days"]["views"], 7);
    assert_eq!(v[0]["day"]["dwell_time_ms"], i32::MIN);
    assert!(v[1].is_null());
    assert_eq!(v[3]["day"]["likes"], 0);
}

#[test]
fn rejects_inverted_days_and_unknown_fields() {
    for input in [
        r#"{"day":1,"week":30,"thirty_days":90,"users":[],"rows":[]}"#,
        r#"{"day":90,"week":30,"thirty_days":1,"users":[],"rows":[],"extra":12345678}"#,
    ] {
        let result = preview(input);
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("12345678"));
    }
}

#[test]
fn refresh_uses_account_minimum_and_midnight_even_without_blob() {
    let input = serde_json::json!({
"day":90,"today":100,"week":30,"thirty_days":1,
"users":[12345678,2,3,4,2],
"signals":[[1,{"last_expired_status_timestamp":7}],
[12345678,{"last_expired_status_timestamp":-1,"cached_engagement_timestamp":100}],
[2,{"last_expired_status_timestamp":12,"cached_engagement_timestamp":99,"has_music_count":8}],
[4,{"cached_engagement_timestamp":101}]],
"rows":[{"user":12345678,"date_time":90,"counts":{"views":10}},
{"user":2,"date_time":30,"counts":{"views":3}},
{"user":3,"date_time":90,"counts":{"likes":5}}]});
    let check = |input: &serde_json::Value| {
        let result = run(&input.to_string(), "status-refresh");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(!v.to_string().contains("12345678"));
        v
    };
    let v = check(&input);
    assert_eq!(v[0]["signals"]["last_expired_status_timestamp"], 7);
    assert_eq!(v[0]["refresh"], false);
    assert!(v[0]["windows"].is_null());
    assert_eq!(v[1]["refresh"], true);
    assert_eq!(v[1]["windows"]["week"]["views"], 3);
    assert_eq!(v[1]["signals"]["has_music_count"], 8);
    assert_eq!(v[1]["signals"]["last_expired_status_timestamp"], 12);
    assert_eq!(v[1], v[4]);
    assert!(v[2]["signals"].is_null());
    assert_eq!(v[2]["windows"]["day"]["likes"], 5);
    assert_eq!(v[3]["refresh"], false);
    let mut cached = input;
    cached["cached_minimum"] = 0.into();
    assert_eq!(
        check(&cached)[3]["signals"]["last_expired_status_timestamp"],
        0
    );
    cached["cached_minimum"] = 23.into();
    assert_eq!(
        check(&cached)[0]["signals"]["last_expired_status_timestamp"],
        23
    );
}

#[test]
fn cache_matches_proto2_fixture_and_only_writes_stale_union() {
    let calls = serde_json::json!({"counts":{"audio":0,"video":1},"total":{"audio":2,"video":3}});
    let data = serde_json::json!({
        "input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,4,5,1,6],
            "signals":[[2,{"cached_engagement_timestamp":100}]],
            "rows":[{"user":1,"date_time":90,"counts":{"impressions":0,"clicks":1,"views":2,"likes":3,"text_replies":4,"quick_replies":5,"reshares":6,"dwell_time_ms":7,"incoming_views":8}}]},
        "groups":[[1,{"common_frequent_groups_number":0,"common_recent_groups_number":1,"frequents_most_common_group_position":2,"recents_most_common_group_position":3,"total_common_groups":4}],
        [2,{}],[3,{"total_common_groups":0}],[6,{"total_common_groups":null}]],
        "calls":[[1,calls],[2,calls],[4,calls]]
    });
    let result = run(&data.to_string(), "status-window-cache");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let values: Vec<Option<String>> = serde_json::from_slice(&result.stdout).unwrap();
    // protoc --encode=Cache from 2.26.43.72 GCi/GCk/GCj/GCh.dynamicMethod.
    let expected = "0a1208001001180220032804300538064007480812120800100118022003280430053806400748081a12080010011802200328043005380640074808220a080010011802200328042a080800100118022003";
    let empty = "0a1208001000180020002800300038004000480012120800100018002000280030003800400048001a12080010001800200028003000380040004800";
    assert_eq!(
        values,
        vec![
            Some(expected.into()),
            None,
            Some(format!("{empty}22022800")),
            Some(format!("{empty}2a080800100118022003")),
            None,
            Some(expected.into()),
            Some(format!("{empty}2200"))
        ]
    );
}

#[test]
fn common_groups_preserve_list_multiplicity_set_membership_and_nulls() {
    let mut input = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3],"signals":[],"rows":[]},
    "common_groups":{"frequent":[7,8,8],"recent":[8,9],"memberships":[[1,[8,8]],[2,[]]]}});
    let result = run(&input.to_string(), "status-window-cache");
    assert!(result.status.success());
    let values: Vec<Option<String>> = serde_json::from_slice(&result.stdout).unwrap();
    // GCj counts 2+1, positions 1 and 0, total 3. Empty set emits only total zero.
    assert!(
        values[0]
            .as_ref()
            .unwrap()
            .ends_with("220a08021001180120002803")
    );
    assert!(values[1].as_ref().unwrap().ends_with("22022800"));
    assert_eq!(values[2], None);
    input["groups"] = serde_json::json!([[1, {}]]);
    assert!(
        !run(&input.to_string(), "status-window-cache")
            .status
            .success()
    );
}

#[test]
fn frequent_rows_feed_group_positions_and_keep_ordered_inputs() {
    let mut data = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2],"signals":[],"rows":[]},
    "common_groups":{"frequent":{"rows":[{"group":9,"message_type":1,"message_count":3},{"group":8,"message_type":2,"message_count":4},{"group":9,"message_type":2,"message_count":1}],"chats":[[8,{"primary":10,"comparison":0}]],"use_fallback":false},"recent":[],"memberships":[[1,[9]],[2,[8]]]}});
    let derived = run(&data.to_string(), "status-window-cache");
    assert!(derived.status.success());
    data["common_groups"]["frequent"] = serde_json::json!([8, 9]);
    let direct = run(&data.to_string(), "status-window-cache");
    assert!(direct.status.success());
    assert_eq!(derived.stdout, direct.stdout);
    data["common_groups"]["frequent"] = serde_json::json!({"rows":[]});
    assert!(
        !run(&data.to_string(), "status-window-cache")
            .status
            .success()
    );
}

#[test]
fn rebuilt_frequency_cache_uses_both_message_types() {
    let mut data = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2],"signals":[],"rows":[]},
        "common_groups":{"frequent":{"now":900000000,"use_fallback":false,"tie_order":[8,9],"history":[
            {"sort_id":1,"received_timestamp":208800000,"from_me":1,"group":9,"message_type":1},
            {"sort_id":2,"received_timestamp":900000000,"from_me":1,"group":9,"message_type":257},
            {"sort_id":3,"received_timestamp":900000000,"from_me":1,"group":8,"message_type":1}
        ]},"recent":[],"memberships":[[1,[9]],[2,[8]]]}});
    let rebuilt = run(&data.to_string(), "status-window-cache");
    assert!(rebuilt.status.success());
    data["common_groups"]["frequent"] = serde_json::json!([9, 8]);
    let ordered = run(&data.to_string(), "status-window-cache");
    assert!(ordered.status.success());
    assert_eq!(rebuilt.stdout, ordered.stdout);
}

#[test]
fn recent_snapshot_matches_ordered_groups_and_redacts_sort_keys() {
    let row = |group: i64, key: &str, t: i64| serde_json::json!({"group":group,"sort_key":key,"time":{"primary":t,"comparison":0},"state":{"j":1,"k":2,"s":0},"group_state":0,"secondary_value":0,"marked":false});
    let mut data = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3],"signals":[],"rows":[]},
        "common_groups":{"frequent":[],"recent":{"rows":[row(7,"private-test",3),row(8,"\u{e000}",2),row(9,"\u{10000}",2)],"unified_inbox_option":0,"use_fallback":false,"allow_fallback_state":false,"visibility":"marked"},"memberships":[[1,[7]],[2,[8]],[3,[9]]]}});
    let check = |data: &serde_json::Value, expected: &[i64]| {
        let result = run(&data.to_string(), "status-window-cache");
        assert!(result.status.success());
        assert!(!String::from_utf8_lossy(&result.stdout).contains("private-test"));
        let mut ordered = data.clone();
        ordered["common_groups"]["recent"] = serde_json::json!(expected);
        let baseline = run(&ordered.to_string(), "status-window-cache");
        assert!(baseline.status.success());
        assert_eq!(result.stdout, baseline.stdout);
    };
    check(&data, &[7, 9, 8]);
    data["common_groups"]["recent"]["rows"][0]["secondary_value"] = 1.into();
    data["common_groups"]["recent"]["rows"][1]["marked"] = true.into();
    data["common_groups"]["recent"]["rows"][2]["visibility"] = false.into();
    check(&data, &[]);
    data["common_groups"]["recent"]["unified_inbox_option"] = 1.into();
    data["common_groups"]["recent"]["rows"][1]["visibility"] = true.into();
    check(&data, &[7, 8]);
    data["common_groups"]["recent"]["rows"][0]["group_state"] = 1.into();
    data["common_groups"]["recent"]["visibility"] = "disabled".into();
    check(&data, &[9, 8]);
}

#[test]
fn participant_rows_use_own_aliases_and_preserve_known_empty_membership() {
    let mut data = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,4,5,6,1],"signals":[],"rows":[]},
    "common_groups":{"frequent":[7,8,9],"recent":[9,7],"memberships":{
        "users":[[1,11],[2,12],[3,13],[4,14],[5,13]],
        "groups":[[71,7],[72,7],[81,8],[91,9],[99,null]],
        "participants":[[11,91],[12,81],[13,71],[13,72],[13,72],[13,91],[14,99],[14,12345678],[15,81],[16,71]],
        "self_phone":[1,15],"self_lid":[2,16]
    }}});
    let rows = run(&data.to_string(), "status-window-cache");
    assert!(
        rows.status.success(),
        "{}",
        String::from_utf8_lossy(&rows.stderr)
    );
    let values: Vec<Option<String>> = serde_json::from_slice(&rows.stdout).unwrap();
    assert_eq!(values[2], values[4]);
    assert_eq!(values[0], values[6]);
    assert!(values[3].as_ref().unwrap().ends_with("22022800"));
    assert!(values[5].is_none());
    data["common_groups"]["memberships"] =
        serde_json::json!([[1, [8]], [2, [7]], [3, [7, 9]], [4, []], [5, [9, 7]]]);
    let direct = run(&data.to_string(), "status-window-cache");
    assert!(direct.status.success());
    assert_eq!(rows.stdout, direct.stdout);
}

#[test]
fn reader_rebuilds_only_misses_and_adds_last_today_row_once() {
    let mut source = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,4,5,6,1],"signals":[],"rows":[
        {"user":1,"date_time":90,"counts":{"views":7,"likes":2147483647}},
        {"user":1,"date_time":100,"counts":{"views":12}},
        {"user":1,"date_time":100,"counts":{"views":3,"likes":1}},
        {"user":1,"date_time":101,"counts":{"views":20}},
        {"user":2,"date_time":30,"counts":{"views":4}},
        {"user":3,"date_time":1,"counts":{"views":5}},
        {"user":4,"date_time":90,"counts":{"views":6}},
        {"user":5,"date_time":90,"counts":{"views":8}},
        {"user":6,"date_time":100,"counts":{"views":9}}
    ]},"groups":[[1,{"total_common_groups":0}]],"calls":[[1,{"counts":{"audio":0,"video":1},"total":{"audio":2,"video":3}}]]});
    let writer = run(&source.to_string(), "status-window-cache");
    assert!(writer.status.success());
    let blobs: serde_json::Value = serde_json::from_slice(&writer.stdout).unwrap();
    source["input"]["signals"] = serde_json::json!([[1,{"cached_engagement_timestamp":100}],[2,{"cached_engagement_timestamp":99}],[3,{"cached_engagement_timestamp":100}],[4,{"cached_engagement_timestamp":100}],[5,{"cached_engagement_timestamp":101}]]);
    source["input"]["rows"][0]["counts"]["views"] = 100.into();
    source["groups"] = serde_json::json!([]);
    source["calls"] = serde_json::json!([]);
    let mut data = serde_json::json!({"source":source,"blobs":[[1,"ff"],[1,blobs[0]],[2,blobs[0]],[3,"0a02ff"],[5,""],[6,blobs[0]]]});
    let result = run(&data.to_string(), "status-cache-read");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let v: Vec<serde_json::Value> = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        v.iter()
            .map(|r| r["lookup"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "hit",
            "stale",
            "malformed",
            "missing",
            "hit",
            "missing",
            "hit"
        ]
    );
    assert_eq!(v[0], v[6]);
    for key in ["day", "week", "thirty_days"] {
        assert_eq!(v[0]["windows"][key]["views"], 10);
        assert_eq!(v[0]["windows"][key]["likes"], i32::MIN);
        assert_eq!(v[5]["windows"][key]["views"], 9);
    }
    assert_eq!(v[0]["groups"]["total_common_groups"], 0);
    assert!(v[0]["groups"]["common_recent_groups_number"].is_null());
    assert_eq!(v[0]["calls"]["total"]["video"], 3);
    assert_eq!(v[1]["windows"]["week"]["views"], 4);
    assert_eq!(v[2]["windows"]["thirty_days"]["views"], 5);
    assert_eq!(v[3]["windows"]["day"]["views"], 6);
    assert_eq!(v[4]["windows"]["day"]["views"], 0);
    data["blobs"] = serde_json::json!([[1, "bad-input-private"]]);
    let invalid = run(&data.to_string(), "status-cache-read");
    assert!(!invalid.status.success());
    assert!(!String::from_utf8_lossy(&invalid.stderr).contains("bad-input-private"));
}

#[test]
fn stored_participants_fill_only_absent_group_records() {
    let data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,
            "users":[1,2,3,4,1],"rows":[],"signals":[[1,{"cached_engagement_timestamp":100}]]},
            "groups":[[2,{"total_common_groups":9}]]},
        "blobs":[[1,""]],
        "stored_participants":{"frequent":[[],[1,1,2],[1]],"recent":[[1,3],[3]]}
    });
    let output = run(&data.to_string(), "status-cache-read");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(rows[0], rows[4]);
    assert_eq!(rows[0]["lookup"], "hit");
    let g = &rows[0]["groups"];
    assert_eq!(g["common_frequent_groups_number"], 2);
    assert_eq!(g["frequents_most_common_group_position"], 1);
    assert_eq!(g["recents_most_common_group_position"], 0);
    assert_eq!(g["total_common_groups"], 3);
    assert_eq!(rows[1]["groups"]["total_common_groups"], 9);
    assert!(rows[1]["groups"]["common_frequent_groups_number"].is_null());
    assert_eq!(rows[2]["groups"]["common_recent_groups_number"], 2);
    assert!(rows[2]["groups"]["frequents_most_common_group_position"].is_null());
    assert_eq!(rows[3]["groups"]["total_common_groups"], 0);
    assert!(rows[3]["groups"]["common_recent_groups_number"].is_null());
}

#[test]
fn raw_call_log_keeps_history_separate_from_current_counts() {
    let row = |user: i64, timestamp: i64, video: i64| serde_json::json!({"user":user,"timestamp":timestamp,"video":video,"duration":1,"group":0,"link":0});
    let mut source = serde_json::json!({"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,1],"signals":[],"rows":[]},"call_log":[row(1,1,0),row(2,99,1),row(4,80,0),row(4,0,0),row(1,100,1),row(4,101,0)]});
    let writer = run(&source.to_string(), "status-window-cache");
    assert!(writer.status.success());
    let blobs: Vec<String> = serde_json::from_slice(&writer.stdout).unwrap();
    assert_eq!(blobs[0], blobs[3]);
    source["input"]["signals"] = serde_json::json!([[1,{"cached_engagement_timestamp":100}],[2,{"cached_engagement_timestamp":100}]]);
    let data = serde_json::json!({"source":source,"blobs":[[1,blobs[0]],[2,""]]});
    let out = run(&data.to_string(), "status-cache-read");
    assert!(out.status.success());
    let values: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(values[0], values[3]);
    assert_eq!(
        values[0]["calls"]["counts"],
        serde_json::json!({"audio":1,"video":0})
    );
    assert_eq!(
        values[0]["ranked_calls"]["counts"],
        serde_json::json!({"audio":1,"video":1})
    );
    assert!(values[1]["calls"].is_null());
    assert_eq!(values[1]["ranked_calls"]["counts"]["video"], 1);
    assert_eq!(values[2]["calls"]["counts"]["audio"], 0);
    assert_eq!(
        values[2]["calls"]["total"],
        serde_json::json!({"audio":2,"video":1})
    );
    for item in values {
        assert_eq!(
            item["ranked_calls"]["total"],
            serde_json::json!({"audio":3,"video":2})
        );
    }
    source["calls"] =
        serde_json::json!([[1,{"counts":{"audio":0,"video":0},"total":{"audio":0,"video":0}}]]);
    assert!(
        !run(&source.to_string(), "status-window-cache")
            .status
            .success()
    );
    source["calls"] = serde_json::json!([]);
    source["call_log"] = serde_json::json!([]);
    source["input"]["signals"] = serde_json::json!([]);
    let empty = run(&source.to_string(), "status-window-cache");
    assert_eq!(
        serde_json::from_slice::<Vec<String>>(&empty.stdout)
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn ranking_counters_come_from_the_last_signal_even_on_a_miss() {
    let counts = serde_json::json!({"user_mentioned_count": -1, "group_mentioned_count": 2, "has_music_count": 3, "resharable_status_count": 4, "close_sharing_status_count": 5, "cross_app_from_fb_count": 6, "cross_app_from_ig_count": 7});
    let mut signal = counts.clone();
    signal["cached_engagement_timestamp"] = 99.into();
    signal["first_status_timestamp"] = 42.into();
    let data = serde_json::json!({"source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3],"signals":[[1,{}],[1,signal],[2,{"cached_engagement_timestamp":100}]],"rows":[]}},"blobs":[[1,""],[2,""]]});
    let out = run(&data.to_string(), "status-cache-read");
    let values: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(values[0]["lookup"], "stale");
    assert_eq!(values[0]["signal_counts"], counts);
    assert_eq!(values[1]["signal_counts"]["user_mentioned_count"], 0);
    assert!(values[2].get("signal_counts").is_none());
    assert!(values[1].get("ranked_calls").is_none());
}

#[test]
fn context_preserves_absence_and_applies_chat_time_gate() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,
            "users":[1,2,3,4,5,6,1],"signals":[[1,{"cached_engagement_timestamp":100}]],"rows":[]}},
        "blobs":[[1,""]],
        "chat_context":{"use_fallback":true,
            "chats":[[1,{"primary":2,"comparison":5,"fallback":8}],
                [2,{"primary":0,"comparison":5,"fallback":8}],
                [3,{"primary":0,"comparison":-5}],[4,{"primary":-2,"comparison":-3}]],
            "contacts":[[1,{"has_a0n":true,"a0e":1}],[2,{"has_a0n":false,"a0e":1}],
                [3,{"has_a0n":true,"a0e":0}],[4,{"has_a0n":true,"a0e":-1}],
                [5,{"has_a0n":true,"a0e":-2}]]}
    });
    for (gate, expected) in [
        (true, [5, 8, 0, -2, 0, 0, 5]),
        (false, [5, 5, -5, -2, 0, 0, 5]),
    ] {
        data["chat_context"]["use_fallback"] = gate.into();
        let out = run(&data.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let values: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(values.len(), expected.len());
        for (item, time) in values.iter().zip(expected) {
            assert_eq!(item["chat_timestamp"], time);
        }
        for (item, flag) in values.iter().zip([true, false, false, false, true]) {
            assert_eq!(item["is_business"], flag);
        }
        assert!(values[5].get("is_business").is_none());
        assert_eq!(values[0], values[6]);
    }
}

#[test]
fn post_windows_include_today_and_reuse_only_the_matching_offset() {
    let row = |date_time: i64, count: i64| serde_json::json!({"date_time":date_time,"my_posts_count_per_day":count});
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,
            "users":[1,2],"signals":[],"rows":[]}},
        "blobs":[],
        "post_history":{"rows":[row(0,64),row(1,1),row(30,2),row(90,4),row(100,8),
            row(101,16),row(i64::MAX,32),{"date_time":100},{"my_posts_count_per_day":128}],
            "cache":{"day":{"start":89,"count":44},"week":{"start":30,"count":91}}}
    });
    let out = run(&data.to_string(), "status-cache-read");
    let values: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        values[0]["my_posts"],
        serde_json::json!({"day":28,"week":91,"thirty_days":31})
    );
    assert_eq!(values[0]["my_posts"], values[1]["my_posts"]);
    data["post_history"] = serde_json::json!({"rows":[]});
    let empty = run(&data.to_string(), "status-cache-read");
    let values: Vec<serde_json::Value> = serde_json::from_slice(&empty.stdout).unwrap();
    assert_eq!(
        values[0]["my_posts"],
        serde_json::json!({"day":0,"week":0,"thirty_days":0})
    );
    data["post_history"]["rows"] = serde_json::json!([row(90, i64::MAX), row(90, 1)]);
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn ranking_rates_use_merged_rows_and_float_arithmetic() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2],"signals":[],"rows":[
            {"user":1,"date_time":100,"counts":{"views":3,"impressions":6,"clicks":9,"likes":-1,"dwell_time_ms":4500,"incoming_views":1,"quick_replies":2,"text_replies":3,"reshares":6}},
            {"user":1,"date_time":30,"counts":{"impressions":6}},
            {"user":1,"date_time":1,"counts":{"impressions":12}},
            {"user":2,"date_time":90,"counts":{"views":1,"clicks":1}}
        ]}},
        "blobs":[],"include_rates":true,
        "post_history":{"rows":[{"date_time":90,"my_posts_count_per_day":4}]}
    });
    let preview = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()
    };
    let rows = preview(&data);
    let rates = &rows[0]["rates"];
    assert_eq!(rates.as_object().unwrap().len(), 27);
    for (key, value) in [
        ("ctr_at_1d", 1.5),
        ("view_rate_at_7d", 0.25),
        ("view_rate_at_30d", 0.125),
        ("like_rate_at_1d", 0.0),
        ("text_reply_rate_at_1d", 0.5),
        ("quick_reply_rate_at_1d", f64::from(2.0_f32 / 6.0)),
        ("reshare_at_1d", 1.0),
        ("avg_dwell_time_at_1d", 1.5),
        ("reverse_view_rate_at_1d", 0.25),
        ("reciprocal_view_score_at_1d", f64::from(1.0_f32 / 3.0)),
    ] {
        assert_eq!(rates[key], value, "{key}");
    }
    assert_eq!(rows[1]["rates"]["view_rate_at_1d"], 0.0);
    data.as_object_mut().unwrap().remove("post_history");
    assert_eq!(
        preview(&data)[0]["rates"]["reciprocal_view_score_at_1d"],
        0.0
    );
    data["include_rates"] = false.into();
    assert!(preview(&data)[0].get("rates").is_none());
}

#[test]
fn numeric_features_respect_personalisation_properties_and_sparse_calls() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2],
            "signals":[[1,{"user_mentioned_count":1,"group_mentioned_count":-1}]],
            "rows":[{"user":1,"date_time":100,"counts":{"views":1,"impressions":2,"dwell_time_ms":1500}}]},
            "call_log":[{"user":1,"duration":1,"timestamp":100,"video":0,"group":0,"link":0}]},
        "blobs":[], "stored_participants":{"frequent":[[1]],"recent":[]},
        "feature_selection":{"omit_personalised":false,"enabled_properties":[]}
    });
    let preview = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()
    };
    let result = preview(&data);
    let first = &result[0]["numeric_features"];
    let second = &result[1]["numeric_features"];
    assert_eq!(first["platform"], 2);
    assert_eq!(first["view_rate_at_1d"], 0.5);
    assert_eq!(first["most_frequent_groups_pos"], 0);
    assert_eq!(first["total_common_groups"], 1);
    assert_eq!(first["audio_call_rate_30d"], 1.0);
    assert_eq!(second["audio_calls_30d"], 1);
    assert_eq!(second["audio_call_rate_30d"], 0.0);
    data["source"].as_object_mut().unwrap().remove("call_log");
    assert!(
        preview(&data)[1]["numeric_features"]
            .get("audio_call_rate_30d")
            .is_none()
    );
    assert!(second.get("total_common_groups").is_none());
    assert!(first.get("avg_dwell_time_at_1d").is_none());
    data["feature_selection"]["enabled_properties"] = serde_json::json!([28045]);
    assert_eq!(
        preview(&data)[0]["numeric_features"]["avg_dwell_time_at_1d"],
        1.5
    );
    data["feature_selection"]["omit_personalised"] = true.into();
    let filtered = preview(&data);
    assert_eq!(
        filtered[0]["numeric_features"],
        serde_json::json!({"platform":2,"is_user_mentioned":1,"is_group_mentioned":0,"is_close_sharing_status":0})
    );
    assert!(filtered[0].get("rates").is_none());
}

#[test]
fn activity_selects_resolved_memberships_and_wall_clock_seconds() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,1],"signals":[],"rows":[]}},
        "blobs":[],
        "chat_context":{"use_fallback":false,"contacts":[],"chats":[[1,{"primary":1001,"comparison":0}],[2,{"primary":7999,"comparison":0}]]},
        "feature_selection":{"omit_personalised":false,"enabled_properties":[]},
        "activity":{"now_ms":5000,"clamp_elapsed":false,"favorites_ready":true,"favorites":[1],"subscriptions":[2,2]}
    });
    let preview = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = preview(&data);
    assert_eq!(rows[0], rows[3]);
    assert_eq!(rows[0]["is_favorite"], 1);
    assert_eq!(rows[0]["is_status_notification_enabled"], 0);
    assert_eq!(rows[1]["is_status_notification_enabled"], 1);
    assert_eq!(rows[0]["last_activity_elapsed_time"], 3);
    assert_eq!(rows[1]["last_activity_elapsed_time"], -2);
    assert!(rows[2].get("last_activity_elapsed_time").is_none());
    data["activity"]["clamp_elapsed"] = true.into();
    data["activity"]["favorites_ready"] = false.into();
    data["activity"]["subscriptions"] = serde_json::Value::Null;
    let rows = preview(&data);
    assert_eq!(rows[0]["is_favorite"], 0);
    assert!(rows[0].get("is_status_notification_enabled").is_none());
    assert_eq!(rows[1]["last_activity_elapsed_time"], 0);
    assert_eq!(rows[2]["last_activity_elapsed_time"], 0);
    data["feature_selection"]["omit_personalised"] = true.into();
    let rows = preview(&data);
    assert!(rows[0].get("is_favorite").is_none());
    assert!(rows[0].get("last_activity_elapsed_time").is_none());
    data.as_object_mut().unwrap().remove("feature_selection");
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn story_projection_separates_wall_time_and_adjusted_clock() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,1],
          "signals":[[3,{"last_expired_status_timestamp":100}],[1,{"first_status_timestamp":2592000101_i64,
          "has_music_count":1,"resharable_status_count":1,"cross_app_from_fb_count":2}]],"rows":[]}},
        "blobs":[],
        "chat_context":{"use_fallback":false,"contacts":[],"chats":[[1,{"primary":1000,"comparison":0}]]},
        "feature_selection":{"omit_personalised":false,"enabled_properties":[31125,35348]},
        "activity":{"now_ms":5000,"clamp_elapsed":true,"favorites_ready":false,"favorites":[],
            "stories":{"elapsed_realtime_ms":6000,"primary_offset_ms":2592000000_i64,"secondary_offset_ms":10,"wall_offset_ms":1,
                "rows":[[1,{"latest_ms":2592003000_i64,"posts_no":1,"total_stories":2,"is_group":false,"status_type":8}]]}}
    });
    let preview = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = preview(&data);
    assert_eq!(rows[0], rows[2]);
    assert_eq!(rows[0]["last_activity_elapsed_time"], 4);
    assert_eq!(rows[0]["latest_post_elapsed_time"], 3);
    assert_eq!(rows[0]["oldest_post_elapsed_time"], 5);
    assert_eq!(rows[0]["is_new_poster"], 1);
    assert_eq!(rows[0]["music_presence_bucket_8"], 1);
    assert_eq!(rows[0]["viewed_stories_rate"], 0.5);
    assert_eq!(rows[0]["cross_post_source"], 1);
    assert_eq!(rows[0]["is_reshareable"], 1);
    assert_eq!(rows[0]["status_type"], 3);
    assert!(rows[0].get("cross_post_source_ig").is_none());
    assert!(rows[1].get("total_stories").is_none());
    data["source"]["input"]["cached_minimum"] = 101.into();
    data["feature_selection"]["omit_personalised"] = true.into();
    let limited = preview(&data);
    assert_eq!(limited[0]["is_new_poster"], 0);
    assert_eq!(limited[0]["total_stories"], 2);
    assert!(limited[0].get("viewed_stories_rate").is_none());
    assert!(limited[0].get("posts_no").is_none());
}

#[test]
fn music_buckets_advance_at_every_android_float_threshold() {
    // Hex.A04 four-byte payload at 0014, read as exact f32 fractions.
    let bits = [
        0x3cb60ae9, 0x3dcccccd, 0x3de38e2a, 0x3e12491b, 0x3e2aaac1, 0x3e99999a, 0x3ecccccd,
        0x3f000000, 0x3f19999a,
    ];
    let mut users = Vec::new();
    let mut signals = Vec::new();
    let mut summaries = Vec::new();
    let mut expected = Vec::new();
    for (index, boundary) in bits.into_iter().enumerate() {
        for value in [boundary - 1, boundary, boundary + 1] {
            // Exact binary denominator keeps the input representable.
            let total = 1_i32 << 29;
            let count = (f64::from(f32::from_bits(value)) * f64::from(total)) as i32;
            let id = users.len() + 1;
            users.push(id);
            signals.push(serde_json::json!([id,{"has_music_count":count}]));
            summaries.push(serde_json::json!([id,{"latest_ms":0,"posts_no":0,"total_stories":total,"is_group":false,"status_type":0}]));
            expected.push(index + usize::from(value >= boundary));
        }
    }
    let data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":users,"signals":signals,"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":true,"enabled_properties":[]},
        "activity":{"now_ms":0,"clamp_elapsed":false,"favorites_ready":false,"favorites":[],
        "stories":{"elapsed_realtime_ms":0,"primary_offset_ms":0,"secondary_offset_ms":0,"wall_offset_ms":0,"rows":summaries}}});
    let out = run(&data.to_string(), "status-cache-read");
    let values: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(values.len(), expected.len());
    for (row, bucket) in values.iter().zip(expected) {
        let features = row["numeric_features"].as_object().unwrap();
        assert_eq!(
            features
                .keys()
                .filter(|k| k.starts_with("music_presence_bucket_"))
                .count(),
            1
        );
        assert_eq!(features[&format!("music_presence_bucket_{bucket}")], 1);
    }
}

#[test]
fn viewer_categories_follow_aliases_property_and_missing_inputs() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]}},
        "blobs":[], "feature_selection":{"omit_personalised":true,"enabled_properties":[39845]},
        "viewer":{"country_code":"gB"}
    });
    let preview = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .remove(0)
    };
    for (tag, expected) in [
        ("IW-il", "he"),
        ("in", "id"),
        ("Ji-US", "yi"),
        ("tl-PH", "fil"),
        ("NO", "nb"),
        ("ENG", "eng"),
        ("zh-Hant-TW", "zh"),
    ] {
        data["viewer"]["language_tag"] = tag.into();
        assert_eq!(
            preview(&data)["categorical_features"],
            serde_json::json!({"platform_v2":"2","locale":expected,"country_code_v2":"GB"})
        );
    }
    for invalid in ["und-US", "EN_us", "a", "abcd", "ab1", "-US", "éx"] {
        data["viewer"]["language_tag"] = invalid.into();
        assert!(
            preview(&data)["categorical_features"]
                .get("locale")
                .is_none()
        );
    }
    data["viewer"] = serde_json::json!({"language_tag":"en","country_code":"xyz"});
    data["feature_selection"]["enabled_properties"] = serde_json::json!([]);
    assert_eq!(
        preview(&data)["categorical_features"],
        serde_json::json!({"platform_v2":"2"})
    );
    let viewer = data.as_object_mut().unwrap().remove("viewer").unwrap();
    assert!(preview(&data).get("categorical_features").is_none());
    data["viewer"] = viewer;
    data.as_object_mut().unwrap().remove("feature_selection");
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn story_categories_match_numeric_thresholds_and_duplicate_positions() {
    let data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,1],
          "signals":[[1,{"has_music_count":1}]],"rows":[]}},
        "blobs":[],"viewer":{},
        "feature_selection":{"omit_personalised":false,"enabled_properties":[31125,35348]},
        "activity":{"now_ms":5000,"clamp_elapsed":true,"favorites_ready":false,"favorites":[],
            "stories":{"elapsed_realtime_ms":6000,"primary_offset_ms":0,"secondary_offset_ms":10,"wall_offset_ms":1,
                "rows":[[1,{"latest_ms":3000,"posts_no":1,"total_stories":2,"is_group":false,"status_type":8}]]}}
    });
    let out = run(&data.to_string(), "status-cache-read");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        rows[0]["categorical_features"],
        serde_json::json!({"platform_v2":"2","status_type_v2":"3","music_presence_bucket":"8"})
    );
    assert_eq!(rows[0]["numeric_features"]["music_presence_bucket_8"], 1);
    assert_eq!(
        rows[1]["categorical_features"],
        serde_json::json!({"platform_v2":"2"})
    );
    assert_eq!(
        rows[2]["categorical_features"],
        rows[0]["categorical_features"]
    );
}

#[test]
fn contact_rank_lists_preserve_precision_order_and_independent_gates() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,1,3],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[27345,27346]},
        "activity":{"now_ms":5000,"clamp_elapsed":true,"favorites_ready":false,"favorites":[],
            "contact_ranks":[[1,[["mutual_contact",1],["profile_picture",-0.75],["mutual_contact",0.1]]],
                [2,[["profile_picture",2]]],[2,[["mutual_contact",0]]]]}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = read(&data);
    assert_eq!(rows[0], rows[2]);
    assert_eq!(rows[0]["mutual_contact_rank"], f64::from(0.1_f32));
    assert_eq!(rows[0]["profile_pic_rank"], -0.75);
    assert_eq!(rows[1]["mutual_contact_rank"], 0.0);
    assert!(rows[1].get("profile_pic_rank").is_none());
    assert!(rows[3].get("mutual_contact_rank").is_none());
    data["feature_selection"]["omit_personalised"] = true.into();
    let rows = read(&data);
    assert!(rows[0].get("mutual_contact_rank").is_none());
    assert_eq!(rows[0]["profile_pic_rank"], -0.75);
    data["feature_selection"] =
        serde_json::json!({"omit_personalised":false,"enabled_properties":[27345]});
    let rows = read(&data);
    assert!(rows[0].get("profile_pic_rank").is_none());
    assert_eq!(rows[0]["mutual_contact_rank"], f64::from(0.1_f32));
    for bad in [
        serde_json::json!(["unknown", 1]),
        serde_json::json!(["mutual_contact", 1e99]),
    ] {
        data["activity"]["contact_ranks"][0][1][0] = bad;
        assert!(!run(&data.to_string(), "status-cache-read").status.success());
    }
}

#[test]
fn chat_list_positions_use_filtered_order_and_type_specific_totals() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,4,1],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[]},
        "activity":{"now_ms":0,"clamp_elapsed":false,"favorites_ready":false,"favorites":[],
        "stories":{"elapsed_realtime_ms":0,"primary_offset_ms":0,"secondary_offset_ms":0,"wall_offset_ms":0,
        "chat_lists":{"identities":[[1,0,false],[2,1,false],[4,18,false],[5,7,false],[6,2,false],[7,0,true],[8,11,false],[9,28,false]],
          "frequent":[5,1,2,4,7,1,8,9,6],"frequent_v2":[2,1,6,2],"recent":[4,2,1],
          "pinned":[1,1,2,5,7],"allow_list":[2,1,4,7]},
        "rows":[[1,{"latest_ms":1,"posts_no":1,"total_stories":2,"is_group":false,"status_type":0}],
        [2,{"latest_ms":1,"posts_no":1,"total_stories":2,"is_group":true,"status_type":1}],
        [3,{"latest_ms":1,"posts_no":1,"total_stories":2,"is_group":false,"status_type":2}],
        [4,{"latest_ms":1,"posts_no":1,"total_stories":2,"is_group":false,"status_type":3}]]}}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = read(&data);
    assert_eq!(rows[0], rows[4]);
    for (key, n) in [
        ("frequent_pos", 2),
        ("frequents_no", 3),
        ("frequent_pos_v2", 0),
        ("frequents_no_v2", 1),
        ("recents_pos", 1),
        ("recents_no", 2),
        ("is_pinned", 1),
        ("pinned_no", 1),
        ("is_in_allow_list", 1),
        ("status_allow_list_size", 2),
        ("groups_is_pinned", 0),
    ] {
        assert_eq!(rows[0][key], n, "{key}");
    }
    for (key, n) in [
        ("groups_frequents_pos", 0),
        ("groups_frequents_number", 2),
        ("groups_frequent_pos_v2", 2),
        ("groups_frequents_no_v2", 3),
        ("groups_recents_position", 0),
        ("groups_recents_number", 1),
        ("groups_is_pinned", 1),
        ("groups_pinned_number", 1),
        ("is_in_allow_list", 0),
        ("is_pinned", 0),
    ] {
        assert_eq!(rows[1][key], n, "{key}");
    }
    assert!(rows[1].get("frequents_no").is_none());
    assert!(rows[2].get("frequents_no").is_none());
    assert!(rows[2].get("groups_frequents_number").is_none());
    assert_eq!(rows[2]["groups_is_pinned"], 0);
    assert_eq!(rows[3]["recents_pos"], 0);
    assert!(rows[3].get("frequent_pos_v2").is_none());
    data["activity"]["stories"]["chat_lists"]["recent"] = serde_json::json!([]);
    assert!(read(&data)[0].get("recents_no").is_none());
    data["feature_selection"]["omit_personalised"] = true.into();
    let hidden = read(&data);
    assert!(hidden[0].get("is_pinned").is_none());
    assert!(hidden[1].get("groups_frequents_pos").is_none());
    for bad in [
        serde_json::json!([]),
        serde_json::json!([[1, 0, false], [1, 1, false]]),
    ] {
        data["activity"]["stories"]["chat_lists"]["identities"] = bad;
        assert!(!run(&data.to_string(), "status-cache-read").status.success());
    }
}

#[test]
fn channel_counts_follow_the_cached_android_object_and_opt_out() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,1],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[25155,30057]},
        "activity":{"now_ms":0,"clamp_elapsed":false,"favorites_ready":true,"favorites":[1,2],
        "stories":{"elapsed_realtime_ms":0,"primary_offset_ms":0,"secondary_offset_ms":0,"wall_offset_ms":0,
        "channels":{"keys":[[1,"100@newsletter"],[2,"200@newsletter"]],"privacy_channels_recommendation_opt_out":false,
        "newsletter_ranking_features":serde_json::json!([
            {"jid":"100@newsletter","channelNumFollow1d":55},
            {"jid":"100@newsletter","channelNumGuestOpens28d":42,"channelNumFollow1d":"3.7","userFollowNum1d":0,"channelNumGuestOpens7d":4294967297_i64,"channelNumFollowerOpens7d":4},
            {"jid":"200@newsletter","channelNumFollow1d":42},
            {"jid":"invalid","channelNumFollow1d":null}
        ]).to_string()},
        "rows":[[1,{"latest_ms":1,"posts_no":1,"total_stories":2,"is_group":false,"status_type":2}],
        [2,{"latest_ms":1,"posts_no":1,"total_stories":2,"is_group":false,"status_type":0}]]}}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8_lossy(&out.stdout).contains("@newsletter"));
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = read(&data);
    assert_eq!(rows[0], rows[2]);
    for (k, v) in [
        ("wach_channel_num_guest_opens_28d", 42),
        ("wach_channel_num_follow_1d", 3),
        ("wach_user_follow_num_1d", 0),
        ("wach_channel_num_guest_opens_7d", 1),
        ("wach_channel_num_follower_opens_7d", 4),
    ] {
        assert_eq!(rows[0][k], v, "{k}");
    }
    assert!(rows[1].get("wach_channel_num_follow_1d").is_none());
    data["activity"]["stories"]["channels"]["privacy_channels_recommendation_opt_out"] =
        true.into();
    let hidden = read(&data);
    assert!(hidden[0].get("wach_channel_num_follow_1d").is_none());
    assert!(hidden[0].get("is_favorite").is_none());
    assert_eq!(hidden[1]["is_favorite"], 1);
    data["feature_selection"]["enabled_properties"] = serde_json::json!([25155]);
    assert_eq!(read(&data)[0]["wach_channel_num_follow_1d"], 3);
    data["feature_selection"]["enabled_properties"] = serde_json::json!([]);
    assert!(read(&data)[0].get("wach_channel_num_follow_1d").is_none());
    data["feature_selection"]["enabled_properties"] = serde_json::json!([25155]);
    for raw in [
        "[",
        r#"[{"jid":"100@newsletter","channelNumFollow1d":1},{"jid":"300@newsletter","userFollowNum1d":null}]"#,
        r#"[{"jid":"100@newsletter","channelNumFollow1d":1},5]"#,
    ] {
        data["activity"]["stories"]["channels"]["newsletter_ranking_features"] = raw.into();
        assert!(read(&data)[0].get("wach_channel_num_follow_1d").is_none());
    }
}

#[test]
fn status_forest_routes_numeric_missing_and_mapped_values() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,1],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[39845]},
        "activity":{"now_ms":0,"clamp_elapsed":false,"favorites_ready":true,"favorites":[1]},
        "viewer":{"language_tag":"ji-US"},
        "forest":{"features":["is_favorite","locale"],"feature_is_categorical":[false,true],
            "categories":{"locale":{"yi":3,"fr":9}},"objective":1,"outputs":[],"base_scores":[0.25],
            "trees":[
                {"values":[1,10,20],"features":[0],"left":[1],"right":[2],"default_left":[false]},
                {"values":[0,2,4],"features":[1],"left":[1],"right":[2],"default_left":[true],"category_offsets":[0,2],"category_values":[3,5]}
            ]}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["prediction"].take())
            .collect::<Vec<_>>()
    };
    let predicted = read(&data);
    assert_eq!(
        predicted[0],
        serde_json::json!({"outputs":[["score",24.25]],"score":24.25})
    );
    assert_eq!(predicted[1]["score"], 14.25);
    assert_eq!(predicted[0], predicted[2]);
    data["viewer"]["language_tag"] = "fr".into();
    assert_eq!(read(&data)[0]["score"], 22.25);
    data["viewer"]["language_tag"] = "de".into();
    data["feature_selection"]["omit_personalised"] = true.into();
    assert_eq!(read(&data)[1]["score"], 22.25);
    data["forest"]["trees"][1]["default_left"][0] = false.into();
    assert_eq!(read(&data)[1]["score"], 24.25);
    data["forest"]["trees"][0]["left"][0] = 0.into();
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
    data["forest"]["trees"] = serde_json::json!([]);
    data.as_object_mut().unwrap().remove("viewer");
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn status_forest_transforms_vector_leaves_and_weights_in_output_order() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]}},
        "blobs":[],"viewer":{},"feature_selection":{"omit_personalised":false,"enabled_properties":[]},
        "forest":{"features":[],"feature_is_categorical":[],"objective":0,
            "outputs":["view","skip","like"],"base_scores":[0.25,1,0.5],
            "trees":[{"values":[1],"features":[],"left":[],"right":[],"default_left":[],"leaf_vectors":[8,0,1]}]}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()[0]["prediction"]
            .take()
    };
    let p = read(&data);
    assert_eq!(p["outputs"][0][0], "view");
    let sigmoid = 1.0 / (1.0 + (-1.0_f64).exp());
    assert!((p["score"].as_f64().unwrap() - (0.25 + sigmoid + 0.5)).abs() < 1e-14);
    data["forest"]["weights"] = serde_json::json!({"view":2.0,"like":-0.25});
    assert!((read(&data)["score"].as_f64().unwrap() - 0.375).abs() < 1e-14);
    data["forest"]["weights"] = serde_json::json!({});
    assert_eq!(read(&data)["score"], 0.0);
    data["forest"]["outputs"] = serde_json::json!(["x", "x", "z"]);
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn status_model_reads_android_protobuf_and_legacy_thresholds() {
    // Independently serialized with protoc from Android 2.26.43.72
    // GCl/GCm/GCf/GCe descriptors. See docs/protocol/status.md.
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]}},
        "blobs":[],"viewer":{"language_tag":"ji-US"},
        "feature_selection":{"omit_personalised":false,"enabled_properties":[39845]},
        "forest":{"proto_hex":"0a08706c6174666f726d12260a010012180000000000000040000000000000f03f00000000000000401a01012201022a0101180121000000000000d03f"}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()[0]["prediction"]
            .take()
    };
    assert_eq!(read(&data)["score"], 2.25);
    data["forest"]["compact"] = true.into();
    let packed = read(&data);
    assert_eq!(packed["compact_used"], true);
    assert_eq!(packed["score"], 2.25);
    // Float node values override the double list. Categorical split order
    // wins over GCf.node=99. The second output inherits the scalar base.
    data["forest"]["proto_hex"]="0a066c6f63616c65123d0a0100120800000000000045401a01012201022a0101320508631201073a10000000000000803f0000004000008040420c000000000000000000000040180121000000000000d03f2a01612a016232040000003f3a100a066c6f63616c6512060a0279691007420101".into();
    assert_eq!(
        read(&data)["outputs"],
        serde_json::json!([["a", 2.5], ["b", 4.25]])
    );
    data["forest"]["weights"] = serde_json::json!({"b":-2});
    assert_eq!(read(&data)["score"], -8.5);
    data["viewer"]["language_tag"] = "fr".into();
    assert_eq!(read(&data)["score"], -2.5);
    // Child integers 65537 and 65538 narrow to signed shorts 1 and 2.
    data["forest"] = serde_json::json!({"proto_hex":"0a08706c6174666f726d121b0a01001a038180042203828004420c000000400000803f000000401801"});
    assert_eq!(read(&data)["score"], 2.0);
    data["forest"]["compact"] = true.into();
    let fallback = read(&data);
    assert_eq!(fallback["compact_used"], false);
    assert_eq!(fallback["score"], 2.0);
    // Missing vector data contributes nothing on a two-output tree.
    data["forest"]["proto_hex"] = "120642040000803f180121000000000000d03f2a01612a0162".into();
    assert_eq!(read(&data)["score"], 0.5);
    // Default classifier, zero base and no trees.
    data["forest"]["proto_hex"] = "1800".into();
    assert_eq!(read(&data)["score"], 0.5);
    for invalid in [
        serde_json::json!({"proto_hex":"not-hex"}),
        serde_json::json!({"proto_hex":"0a03ff"}),
        serde_json::json!({"proto_hex":"1801","trees":[]}),
    ] {
        data["forest"] = invalid;
        assert!(!run(&data.to_string(), "status-cache-read").status.success());
    }
}

#[test]
fn packed_status_defaults_cross_word_boundaries_and_fall_back_together() {
    // GCl.trees field 2. Each GCm splits on the missing feature with leaves 1 and 2.
    let tree = |left: bool| {
        format!(
            "121a0a01001a01012201022a01{:02x}420c000000000000803f00000040",
            u8::from(left)
        )
    };
    let mut hex = String::from("0a01781801");
    for i in 0..67 {
        hex.push_str(&tree(matches!(i, 0 | 63 | 64 | 66)));
    }
    let mut request = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]}},
        "blobs":[],"viewer":{},"feature_selection":{"omit_personalised":false,"enabled_properties":[]},
        "forest":{"proto_hex":hex,"compact":true}
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()[0]["prediction"]
            .take()
    };
    let p = read(&request);
    assert_eq!(p["compact_used"], true);
    assert_eq!(p["score"], 130.0);
    // A nonadjacent right child forces fallback even after 67 eligible trees.
    hex.push_str(&tree(true).replace("220102", "220103"));
    request["forest"]["proto_hex"] = hex.into();
    let p = read(&request);
    assert_eq!(p["compact_used"], false);
    assert_eq!(p["score"], 131.0);
}

#[test]
fn status_boost_changes_only_eligible_combined_scores() {
    let mut data = serde_json::json!({
    "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2],
    "signals":[[1,{"cross_app_from_fb_count":2}]],"rows":[]}},
    "blobs":[],"viewer":{"language_tag":"en"},
    "feature_selection":{"omit_personalised":false,"enabled_properties":[31125]},
    "activity":{"now_ms":5000,"clamp_elapsed":true,"favorites_ready":false,"favorites":[],
    "stories":{"elapsed_realtime_ms":6000,"primary_offset_ms":0,"secondary_offset_ms":10,"wall_offset_ms":1,
    "rows":[[1,{"latest_ms":3000,"posts_no":1,"total_stories":2,"is_group":false,"status_type":8}]]}},
    "forest":{"proto_hex":"0a08706c6174666f726d12260a010012180000000000000040000000000000f03f00000000000000401a01012201022a0101180121000000000000d03f","compact":true}
    });
    let read = |data: &serde_json::Value| {
        let out = run(&data.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()
    };
    for model in [
        data["forest"].clone(),
        serde_json::json!({"features":["platform"],"feature_is_categorical":[false],"outputs":["score"],"objective":1,"base_scores":[0.25],"trees":[{"values":[1,2,3],"features":[0],"left":[1],"right":[2],"default_left":[false]}]}),
    ] {
        data["forest"] = model;
        let mut expected = read(&data);
        let score = expected[0]["prediction"]["score"].as_f64().unwrap();
        expected[0]["prediction"]["score"] = (score + 2.5).into();
        data["forest"]["boost_config"]=r#"{"1 == 1":{"boost_value":1},"cross_post_source >= 1 or 0 > 1 and 0 < 1":{"boost_value":"2"},"not (cross_post_source_ig != 1)":{"boost_value":-0.5}}"#.into();
        assert_eq!(read(&data), expected);
    }
}

#[test]
fn status_order_preserves_positions_and_reverses_tied_scores() {
    let mut data = serde_json::json!({
    "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,4,1,5],"signals":[],"rows":[]}},
    "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[]},
    "activity":{"now_ms":0,"clamp_elapsed":false,"favorites_ready":true,"favorites":[1]},
    "viewer":{"language_tag":"en"},
    "order_keys":[{"jid_type":0,"secondary":1},{"jid_type":0,"secondary":6},{"jid_type":7,"secondary":0},{"jid_type":11,"secondary":0},{"jid_type":0,"secondary":1},{"jid_type":0,"secondary":2}]
    });
    let read = |data: &serde_json::Value| {
        let out = run(&data.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|row| row["presentation_position"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(read(&data), [6, 3, 2, 1, 5, 4]);
    data["forest"] = serde_json::json!({"features":["is_favorite"],"feature_is_categorical":[false],"objective":1,"outputs":["score"],"base_scores":[0.0],"trees":[{"values":[0.5,1,3],"features":[0],"left":[1],"right":[2],"default_left":[true]}]});
    assert_eq!(read(&data), [4, 5, 2, 1, 3, 6]);
    data["order_keys"].as_array_mut().unwrap().pop();
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn cached_status_scores_can_order_without_a_model_or_fill_only_misses() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,1],"signals":[],"rows":[]}},
        "blobs":[],
        "score_cache":{"entries":[[1,{"score":4.0,"outputs":[["x",4.0]]}],[1,{"score":-1.0,"outputs":[["x",0.5]]}]]},
        "order_keys":[{"jid_type":0,"secondary":3},{"jid_type":0,"secondary":9},{"jid_type":0,"secondary":1}]
    });
    let read = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()
    };
    let saved = read(&data);
    assert_eq!(saved[0]["prediction"]["score"], -1.0);
    assert_eq!(saved[2]["prediction"]["outputs"][0][1], 0.5);
    assert_eq!(saved[0]["score_source"], "cached");
    assert_eq!(saved[1]["score_source"], "missing");
    assert!(saved[1].get("prediction").is_none());
    assert_eq!(saved[1]["presentation_position"], 3);
    data["feature_selection"] =
        serde_json::json!({"omit_personalised":false,"enabled_properties":[]});
    data["viewer"] = serde_json::json!({"language_tag":"en"});
    data["forest"] = serde_json::json!({"features":["platform"],"feature_is_categorical":[false],"objective":1,"outputs":["score"],"base_scores":[1.0],"trees":[{"values":[0.5,1,3],"features":[0],"left":[1],"right":[2],"default_left":[true]}]});
    let mixed = read(&data);
    assert_eq!(mixed[1]["score_source"], "computed");
    assert_eq!(mixed[1]["presentation_position"], 1);
    assert_eq!(mixed[2]["prediction"], saved[0]["prediction"]);
    data["score_cache"]["force_refresh"] = true.into();
    let fresh = read(&data);
    assert!(fresh.iter().all(|v| v["score_source"] == "computed"));
    assert_ne!(fresh[0]["prediction"], saved[0]["prediction"]);
    assert_eq!(fresh[0]["prediction"], fresh[2]["prediction"]);
}

#[test]
fn logistic_status_fallback_uses_monthly_clicks_and_handles_bad_weights() {
    let mut data = serde_json::json!({
    "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2],"signals":[],"rows":[
    {"user":1,"date_time":2,"counts":{"clicks":2,"impressions":5}}]}},
    "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[]},
    "order_keys":[{"jid_type":0,"secondary":3},{"jid_type":0,"secondary":9}],
    "logistic":{"coefficients":"{\"platform\":\"1.5\",\"intercept\":-3}","denominator_offset":5}
    });
    let read = |data: &serde_json::Value| {
        let out = run(&data.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()
    };
    let rows = read(&data);
    assert_eq!(
        rows[0]["prediction"],
        serde_json::json!({"score":0.25,"outputs":[]})
    );
    assert_eq!(rows[1]["prediction"]["score"], 0.1);
    assert_eq!(rows[0]["presentation_position"], 1);
    data["logistic"]["coefficients"] = r#"{"intercept":9,"invalid":false}"#.into();
    assert_eq!(read(&data), rows);
    data["logistic"]["coefficients"] = r#"{"platform":1.5}"#.into();
    data["score_cache"] = serde_json::json!({"entries":[]});
    let scored = read(&data);
    assert_eq!(scored[1]["score_source"], "computed");
    assert!(
        (scored[1]["prediction"]["score"].as_f64().unwrap() - 0.19051482536448665).abs() < 1e-14
    );
    for offset in [0, -6, i32::MAX] {
        data["logistic"]["denominator_offset"] = offset.into();
        let rows = read(&data);
        assert_eq!(
            rows[if offset == 0 { 1 } else { 0 }]["prediction"]["score"],
            0.0
        );
    }
    data["forest"] = serde_json::json!({"proto_hex":"1800"});
    assert!(!run(&data.to_string(), "status-cache-read").status.success());
}

#[test]
fn status_output_settings_select_exact_version_and_preserve_double_precision() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[]},"viewer":{}
    });
    let score = |request: &serde_json::Value| {
        let out = run(&request.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).unwrap()[0]["prediction"]["score"].as_f64().unwrap()
    };
    for model in [
        serde_json::json!({"features":[],"feature_is_categorical":[],"outputs":["score"],"base_scores":[0.25],"objective":1,"trees":[{"values":[2.0],"features":[],"left":[],"right":[],"default_left":[]}]}),
        serde_json::json!({"proto_hex":"0a08706c6174666f726d12260a010012180000000000000040000000000000f03f00000000000000401a01012201022a0101180121000000000000d03f","compact":true}),
    ] {
        data["forest"] = model;
        let base = score(&data);
        assert!(base > 0.0);
        data["forest"]["weight_config"] =
            serde_json::json!({"model_name":"m_v","version":-2,"settings":{"m_v_2":{"score":9}}});
        assert_eq!(score(&data), base);
        for (entry, weight) in [
            (serde_json::json!({}), 0.0),
            (serde_json::json!({"bad":null,"score":"NaN"}), 1.0),
            (serde_json::json!({"unknown":1}), 0.0),
            (
                serde_json::json!({"bad":[],"score":"0.1000000001"}),
                0.1000000001,
            ),
            (serde_json::json!(false), 1.0),
        ] {
            data["forest"]["weight_config"]["settings"]["m_v_-2"] = entry;
            assert!((score(&data) - base * weight).abs() < 1e-14);
        }
        data["forest"]["weights"] = serde_json::json!({"score":0.1000000001});
        assert!(!run(&data.to_string(), "status-cache-read").status.success());
        data["forest"]
            .as_object_mut()
            .unwrap()
            .remove("weight_config");
        assert!((score(&data) - base * 0.1000000001).abs() < 1e-14);
    }
}

#[test]
fn contact_cache_reads_cutoff_and_keeps_aliases_one_hop() {
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3,4,1],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[27345,27346]},
        "activity":{"now_ms":5000,"clamp_elapsed":true,"favorites_ready":false,"favorites":[],
          "contact_ranks":{"enabled":true,"now_ms":86400100,"retention_days":1,"aliases":[[1,2],[2,3],[4,99]],"rows":[
            {"chat":2,"signal_type":0,"value":1.5,"update_ts":100},
            {"chat":2,"signal_type":1,"value":7,"update_ts":99},
            {"chat":2,"signal_type":3,"value":8,"update_ts":100},
            {"chat":3,"signal_type":1,"value":9,"update_ts":300},
            {"chat":3,"signal_type":1,"value":0,"update_ts":100},
            {"chat":4,"signal_type":0,"value":3,"update_ts":150},
            {"chat":null,"signal_type":0,"value":10,"update_ts":150}
          ]}}
    });
    let read = |data: &serde_json::Value| {
        let out = run(&data.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = read(&data);
    assert_eq!(rows[0]["mutual_contact_rank"], 1.5);
    assert_eq!(rows[0], rows[4]);
    assert!(rows[0].get("profile_pic_rank").is_none());
    assert_eq!(rows[1]["profile_pic_rank"], 0.0);
    assert_eq!(rows[1], rows[2]);
    assert!(rows[3].get("mutual_contact_rank").is_none());
    data["activity"]["contact_ranks"]["enabled"] = false.into();
    assert!(read(&data).iter().all(
        |row| row.get("mutual_contact_rank").is_none() && row.get("profile_pic_rank").is_none()
    ));
}

#[test]
fn contact_refresh_is_due_at_equality_and_caps_before_aliasing() {
    let entries: Vec<_> = (1..=51).map(|i| (i, i)).collect();
    let mut data = serde_json::json!({
        "source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,49,50,51],"signals":[],"rows":[]}},
        "blobs":[],"feature_selection":{"omit_personalised":false,"enabled_properties":[27345,27346]},
        "activity":{"now_ms":0,"clamp_elapsed":false,"favorites_ready":false,"favorites":[],
          "contact_ranks":{"enabled":true,"now_ms":86400100,"retention_days":1,"aliases":[[1,200]],"rows":[
            {"chat":200,"signal_type":0,"value":8,"update_ts":100},
            {"chat":200,"signal_type":1,"value":7,"update_ts":100}
          ],"refresh":{"check_ms":86400000,"interval_days":1,"write_ms":86400100,"cleanup_ms":86400100,
            "batches":[{"ordinal":4,"entries":entries},{"ordinal":8,"entries":[[51,7],[51,9],[null,8]]},{"ordinal":9,"entries":[[50,11]]}]}}
        }
    });
    let read = |data: &serde_json::Value| {
        let out = run(&data.to_string(), "status-cache-read");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
            .unwrap()
            .into_iter()
            .map(|mut row| row["numeric_features"].take())
            .collect::<Vec<_>>()
    };
    let rows = read(&data);
    assert_eq!(rows[0]["mutual_contact_rank"], 1.0);
    assert_eq!(rows[0]["profile_pic_rank"], 7.0);
    assert_eq!(rows[1]["mutual_contact_rank"], 49.0);
    assert!(rows[2].get("mutual_contact_rank").is_none());
    assert_eq!(rows[3]["mutual_contact_rank"], 51.0);
    assert_eq!(rows[3]["profile_pic_rank"], 9.0);
    data["activity"]["contact_ranks"]["refresh"]["last_fetch_ms"] = 1.into();
    assert_eq!(read(&data)[0]["mutual_contact_rank"], 8.0);
    data["activity"]["contact_ranks"]["refresh"]["last_fetch_ms"] = 0.into();
    data["activity"]["contact_ranks"]["refresh"]["cleanup_ms"] = 86400101.into();
    assert!(read(&data)[0].get("profile_pic_rank").is_none());
    data["activity"]["contact_ranks"]["refresh"]["batches"] = serde_json::json!([]);
    assert_eq!(read(&data)[0]["profile_pic_rank"], 7.0);
}
