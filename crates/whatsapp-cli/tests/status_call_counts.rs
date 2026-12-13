use std::io::Write;
use std::process::{Command, Stdio};

fn preview(input: &str) -> std::process::Output {
    run(input, &[])
}
fn run(input: &str, args: &[&str]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
        .env_remove("WHATSAPP_API_PROFILE")
        .args(["--json", "status-call-counts"])
        .args(args)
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
fn status_call_counts_keep_request_order_and_redact_rows() {
    let out = preview(
        r#"{"start":0,"today":8,"users":[33333,22222,33333,44444],
        "calls":[{"user":22222,"timestamp":1,"duration":8,"group":0,"link":0,"video":0},
        {"user":33333,"timestamp":8,"duration":1,"group":0,"link":0,"video":1}],
        "cache":[[33333,{"counts":{"audio":1,"video":2},"total":{"audio":7,"video":8}}]]}"#,
    );
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"total":{"audio":7,"video":9},"users":[{"audio":1,"video":3},{"audio":1,"video":0},{"audio":1,"video":3},null]})
    );
    let bad = preview(r#"{"private-fixture":7}"#);
    assert!(!bad.status.success() && bad.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&bad.stderr).contains("private-fixture"));
}

#[test]
fn build_status_call_cache_excludes_midnight_and_omits_ids() {
    let out = run(
        r#"{"start":0,"today":8,"users":[33333,22222,33333],"calls":[{"user":22222,"timestamp":0,"duration":8,"group":0,"link":0,"video":0},{"user":33333,"timestamp":8,"duration":1,"group":0,"link":0,"video":1}]}"#,
        &["--build-cache"],
    );
    assert!(out.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap(),
        serde_json::json!({"total":{"audio":1,"video":0},"users":[{"audio":0,"video":0},{"audio":1,"video":0},{"audio":0,"video":0}]})
    );
    let bad = run(
        r#"{"start":0,"today":8,"users":[33333],"calls":[],"cache":[[33333,{"counts":{"audio":0,"video":1},"total":{"audio":1,"video":2}}]]}"#,
        &["--build-cache"],
    );
    assert!(!bad.status.success() && bad.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&bad.stderr).contains("33333"));
}
