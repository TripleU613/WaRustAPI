use std::process::Command;

#[test]
fn poll_display_separates_counts_from_checkbox_state() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .args(["--json", "poll-display", "--counts", "2,3"])
            .args(args)
            .output()
            .unwrap()
    };
    let first = |args: &[&str]| {
        let out = run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()[0].clone()
    };
    assert_eq!(
        first(&[]),
        serde_json::json!({"position":1,"votes":2,"progress":66,"checked":null,"enabled":true})
    );
    assert_eq!(
        first(&["--quiz"]),
        serde_json::json!({"position":1,"votes":2,"progress":66,"checked":false,"enabled":false,"feedback":"hidden"})
    );
    let hidden = first(&["--quiz", "--newsletter", "guest"]);
    assert_eq!(
        hidden,
        serde_json::json!({"position":1,"votes":null,"progress":0,"checked":false,"enabled":true,"feedback":"hidden","newsletter_drawable":"0x7f080778"})
    );
    assert_eq!(
        first(&["--quiz", "--newsletter", "admin", "--deleted"]),
        hidden
    );
    assert_eq!(first(&["--state", "-1"])["enabled"], false);
    assert!(!run(&["--deleted"]).status.success());
}

#[test]
fn quiz_feedback_tracks_answer_and_personal_selection() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .args([
                "--json",
                "poll-display",
                "--counts",
                "3,2,1",
                "--newsletter",
                "guest",
            ])
            .args(args)
            .output()
            .unwrap()
    };
    for (selected, answer, expected) in [
        (
            "1",
            "2",
            [
                ("selected_incorrect", "0x7f080545"),
                ("unselected_correct", "0x7f080775"),
                ("unselected_incorrect", "0x7f080776"),
            ],
        ),
        (
            "2",
            "2",
            [
                ("unselected_incorrect", "0x7f080776"),
                ("selected_correct", "0x7f080570"),
                ("unselected_incorrect", "0x7f080776"),
            ],
        ),
    ] {
        let out = run(&["--quiz", "--selected", selected, "--correct", answer]);
        assert!(out.status.success());
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(rows.len(), 3);
        for (i, (feedback, drawable)) in expected.into_iter().enumerate() {
            assert_eq!(rows[i]["feedback"], feedback);
            assert_eq!(rows[i]["newsletter_drawable"], drawable);
            assert_eq!(rows[i]["checked"], feedback.starts_with("selected_"));
            assert_eq!(rows[i]["votes"], 3 - i);
        }
    }
    for args in [
        vec!["--quiz", "--selected", "1"],
        vec!["--quiz", "--correct", "1"],
        vec!["--selected", "1", "--correct", "2"],
        vec!["--quiz", "--selected", "0", "--correct", "1"],
        vec!["--quiz", "--selected", "1", "--correct", "4"],
    ] {
        let out = run(&args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn ordinary_ballot_distinguishes_unknown_withdrawn_and_multiple_checks() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .args(["--json", "poll-display", "--counts", "-2,3,2"])
            .args(args)
            .output()
            .unwrap()
    };
    for (args, expected) in [
        (vec![], serde_json::json!([null, null, null])),
        (
            vec!["--withdrawn"],
            serde_json::json!([false, false, false]),
        ),
        (
            vec!["--checked", "3,1"],
            serde_json::json!([true, false, true]),
        ),
    ] {
        let output = run(&args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(rows.len(), 3);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row["position"], i + 1);
            assert_eq!(row["checked"], expected[i]);
            assert_eq!(row["votes"], [0, 3, 2][i]);
            assert_eq!(row["progress"], [0, 100, 66][i]);
            assert!(row.get("feedback").is_none());
        }
    }
    for args in [
        vec!["--checked", "2,2"],
        vec!["--checked", "1,4"],
        vec!["--checked", "0"],
        vec!["--checked", "2", "--quiz"],
        vec!["--withdrawn", "--quiz"],
        vec!["--withdrawn", "--checked", "1"],
    ] {
        let output = run(&args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
}
