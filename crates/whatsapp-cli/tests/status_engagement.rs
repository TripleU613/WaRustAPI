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
