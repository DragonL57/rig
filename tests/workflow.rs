#[path = "support/task_fixture.rs"]
mod task_fixture;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

use rig::workflow::{
    check_ledger, check_plan, graph_mermaid, graph_payload, load_task_file, mark_at, next_state,
    read_ledger, sort_task_marks, validate_mark, MarkRecord, MarkRequest,
};
use task_fixture::{write_task, VALID_TASK_PLAN};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-workflow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn req(phase: &str) -> MarkRequest {
    MarkRequest {
        task: "TASK-1".to_string(),
        phase: phase.to_string(),
        status: None,
        note: None,
        skip: None,
    }
}

fn with_note(mut request: MarkRequest, note: &str) -> MarkRequest {
    request.note = Some(note.to_string());
    request
}

fn with_status(mut request: MarkRequest, status: &str) -> MarkRequest {
    request.status = Some(status.to_string());
    request
}

fn with_skip(mut request: MarkRequest, skip: &str) -> MarkRequest {
    request.skip = Some(skip.to_string());
    request
}

fn rec_at(phase: &str, status: Option<&str>, note: Option<&str>, ts: &str) -> MarkRecord {
    MarkRecord {
        schema: 1,
        event: "mark".to_string(),
        ts: ts.to_string(),
        phase: phase.to_string(),
        task: "TASK-1".to_string(),
        status: status.map(str::to_string),
        note: note.map(str::to_string),
        skipped: None,
    }
}

fn rec(phase: &str, status: Option<&str>, note: Option<&str>) -> MarkRecord {
    rec_at(phase, status, note, "2026-01-01T00:00:00Z")
}

fn rec_ts(phase: &str, status: Option<&str>, ts: &str) -> MarkRecord {
    rec_at(phase, status, None, ts)
}

fn verify_err(result: std::result::Result<Vec<String>, String>, needle: &str) {
    let err = result.expect_err("expected rejection");
    assert!(
        err.to_lowercase().contains(&needle.to_lowercase()),
        "expected {needle:?} in {err:?}"
    );
}

fn plan_with_graph(units: &str, fanout: &str) -> String {
    format!(
        "## Implementation Plan\n\n1. Do the work.\n\nDone when: `cargo test` passes.\n\n### Graph\n\n```rig-graph\n{units}\n```\n\nFan-out: {fanout}\n"
    )
}

#[test]
fn first_mark_rules() {
    assert_eq!(validate_mark(&[], &req("plan")).unwrap(), Vec::<String>::new());
    validate_mark(&[], &req("stop")).expect("stop is legal first when it records a stop");
    verify_err(validate_mark(&[], &req("plan-review")), "--note");
    validate_mark(&[], &with_note(req("build"), "chain: plan -> build"))
        .expect("bootstrap mark with note");
    verify_err(
        validate_mark(&[], &with_skip(with_note(req("build"), "chain"), "plan-review")),
        "--skip",
    );
    for legacy in ["proceed", "invariants", "dispatch", "handoff"] {
        verify_err(
            validate_mark(&[], &with_note(req(legacy), "chain")),
            "unknown phase",
        );
    }
}

#[test]
fn linear_advance_and_skip_rules() {
    let marks = vec![rec("plan", None, None)];
    validate_mark(&marks, &req("plan-review")).expect("direct next");
    verify_err(validate_mark(&marks, &req("build")), "--skip");
    verify_err(
        validate_mark(&marks, &with_skip(req("build"), "plan-review")),
        "--note",
    );
    let skipped = validate_mark(
        &marks,
        &with_skip(with_note(req("build"), "plan review not needed"), "plan-review"),
    )
    .expect("skip move with note");
    assert_eq!(skipped, vec!["plan-review".to_string()]);

    let marks = vec![rec("plan", None, None), rec("plan-review", Some("ok"), None)];
    validate_mark(&marks, &req("build")).expect("direct next");
    verify_err(
        validate_mark(&marks, &with_skip(req("build"), "plan-review")),
        "takes no --skip",
    );

    let marks = vec![
        rec("plan", None, None),
        rec("plan-review", Some("ok"), None),
        rec("build", None, None),
    ];
    validate_mark(&marks, &req("review")).expect("direct next phase needs no skip");
    verify_err(validate_mark(&marks, &req("verify")), "--skip");
    verify_err(
        validate_mark(&marks, &with_skip(req("verify"), "review")),
        "--note",
    );
    let skipped = validate_mark(
        &marks,
        &with_skip(with_note(req("verify"), "review not needed"), "review"),
    )
    .expect("skip move with note");
    assert_eq!(skipped, vec!["review".to_string()]);

    for raw in ["invariants", "dispatch", "invariants,dispatch"] {
        verify_err(
            validate_mark(
                &marks,
                &with_skip(with_note(req("verify"), "legacy skip"), raw),
            ),
            "skip only plan-review, review",
        );
    }
    verify_err(
        validate_mark(
            &marks,
            &with_skip(with_note(req("verify"), "multi skip"), "plan-review,review"),
        ),
        "--skip",
    );
}

#[test]
fn fail_returns_allow_only_the_owning_node() {
    let marks = vec![rec("plan", None, None), rec("plan-review", Some("fail"), None)];
    verify_err(
        validate_mark(&marks, &with_note(req("plan-review"), "retry")),
        "owning-node return",
    );
    verify_err(
        validate_mark(&marks, &with_note(req("build"), "advance")),
        "owning-node return",
    );
    validate_mark(&marks, &req("plan")).expect("plan-review fail returns to plan");
    let marks = vec![rec("verify", Some("fail"), None)];
    for phase in ["plan", "build"] {
        validate_mark(&marks, &req(phase)).expect("verify fail returns to plan or build");
    }
    verify_err(
        validate_mark(&marks, &req("review")),
        "owning-node return",
    );
    let marks = vec![rec("review", Some("fail"), None)];
    validate_mark(&marks, &req("build")).expect("review fail returns to build");
    verify_err(
        validate_mark(&marks, &req("verify")),
        "owning-node return",
    );
}

#[test]
fn unresolved_fail_return_bans_skip() {
    let marks = vec![
        rec("plan", None, None),
        rec("plan-review", Some("fail"), None),
        rec("plan", None, None),
        rec("build", None, None),
    ];
    verify_err(
        validate_mark(
            &marks,
            &with_skip(with_note(req("verify"), "skip ahead"), "review"),
        ),
        "unresolved",
    );
    let marks = vec![rec("verify", Some("fail"), None), rec("build", None, None)];
    verify_err(
        validate_mark(
            &marks,
            &with_skip(with_note(req("verify"), "skip review again"), "review"),
        ),
        "unresolved",
    );
    let marks = vec![
        rec("verify", Some("fail"), None),
        rec("build", None, None),
        rec("review", Some("ok"), None),
    ];
    validate_mark(&marks, &req("verify")).expect("review passes again before verify");
}

#[test]
fn status_and_phase_validation() {
    let marks = vec![rec("plan", None, None), rec("plan-review", Some("ok"), None)];
    verify_err(validate_mark(&marks, &with_status(req("build"), "ok")), "accepted only on");
    let marks = vec![rec("plan-review", Some("fail"), None)];
    verify_err(validate_mark(&marks, &with_status(req("plan"), "bogus")), "bogus");
    verify_err(validate_mark(&[rec("plan", None, None)], &req("nonsense")), "unknown phase");
    for legacy in ["proceed", "invariants", "dispatch", "handoff"] {
        let err = validate_mark(&[rec("plan", None, None)], &req(legacy))
            .expect_err("legacy phase mark rejected");
        assert!(
            err.contains(&format!("unknown phase '{legacy}'")),
            "legacy phase needle: {err}"
        );
        assert!(
            err.contains("use one of: plan, plan-review, build, review, verify, commit, stop"),
            "current phase list: {err}"
        );
        assert!(!err.contains("allowed next"), "no allowed-next text: {err}");
    }
    let long_note = "x".repeat(5000);
    verify_err(
        validate_mark(&[rec("plan", None, None)], &with_note(req("plan-review"), &long_note)),
        "4096",
    );
    verify_err(
        validate_mark(
            &[rec("plan", None, None)],
            &MarkRequest {
                task: "1".into(),
                phase: "plan-review".into(),
                status: None,
                note: None,
                skip: None,
            },
        ),
        "TASK-N",
    );
}

#[test]
fn stop_rules_table() {
    enum Expect {
        Ok,
        Err(&'static str),
    }
    let cases: Vec<(&str, Vec<MarkRecord>, MarkRequest, Expect)> = vec![
        (
            "stop with --skip is rejected",
            vec![rec("plan", None, None)],
            with_skip(req("stop"), "plan-review"),
            Expect::Err("--skip"),
        ),
        (
            "stop after commit is rejected",
            vec![rec("commit", None, None)],
            req("stop"),
            Expect::Err("after commit"),
        ),
        (
            "second consecutive stop is rejected",
            vec![rec("plan", None, None), rec("stop", None, Some("waiting"))],
            req("stop"),
            Expect::Err("second consecutive stop"),
        ),
        ("first stop is legal", vec![], req("stop"), Expect::Ok),
        (
            "first stop with a note is legal",
            vec![],
            with_note(req("stop"), "waiting on key"),
            Expect::Ok,
        ),
        (
            "resume after trailing stop is allowed",
            vec![rec("plan", None, None), rec("stop", None, Some("waiting"))],
            req("plan-review"),
            Expect::Ok,
        ),
    ];
    for (name, marks, request, expected) in cases {
        let result = validate_mark(&marks, &request);
        match expected {
            Expect::Ok => assert_eq!(result.expect(name), Vec::<String>::new(), "{name}"),
            Expect::Err(needle) => {
                let err = result.expect_err(name);
                assert!(
                    err.to_lowercase().contains(&needle.to_lowercase()),
                    "{name}: expected {needle:?} in {err:?}"
                );
            }
        }
    }
}

#[test]
fn stop_rule_rejections_name_no_legacy_phase() {
    let cases: Vec<(Vec<MarkRecord>, MarkRequest)> = vec![
        (
            vec![rec("plan", None, None)],
            with_skip(req("stop"), "plan-review"),
        ),
        (vec![rec("commit", None, None)], req("stop")),
        (
            vec![rec("plan", None, None), rec("stop", None, Some("waiting"))],
            req("stop"),
        ),
        (
            vec![rec("dispatch", None, None)],
            with_skip(req("stop"), "plan-review"),
        ),
    ];
    for (marks, request) in cases {
        let err = validate_mark(&marks, &request).expect_err("stop rule rejection");
        for legacy in ["proceed", "invariants", "dispatch", "handoff"] {
            assert!(
                !err.contains(legacy),
                "legacy phase {legacy} leaked into stop-rule text: {err}"
            );
        }
    }
}

#[test]
fn next_state_walks_the_chain_and_reports_caps() {
    let payload = next_state(&[], "TASK-1").expect("next");
    assert_eq!(payload.state, "next");
    assert_eq!(payload.step, 1);
    assert_eq!(payload.phase, "plan");
    assert_eq!(payload.mark.as_deref(), Some("plan"));
    let payload = next_state(&[rec("plan", None, None)], "TASK-1").expect("next");
    assert_eq!(payload.step, 2);
    assert_eq!(payload.phase, "plan-review");
    let payload = next_state(
        &[rec("plan", None, None), rec("plan-review", Some("fail"), None)],
        "TASK-1",
    )
    .expect("next");
    assert_eq!(payload.step, 1);
    assert_eq!(payload.phase, "plan");
    let capped = vec![
        rec("plan", None, None),
        rec("plan-review", Some("fail"), None),
        rec("plan", None, None),
        rec("plan-review", Some("fail"), None),
    ];
    let payload = next_state(&capped, "TASK-1").expect("next");
    assert_eq!(payload.state, "stopped");
    assert!(payload.reason.contains("cap"), "reason: {}", payload.reason);
    let payload = next_state(
        &[rec("plan", None, None), rec("stop", None, Some("waiting on key"))],
        "TASK-1",
    )
    .expect("next");
    assert_eq!(payload.state, "stopped");
    assert_eq!(payload.reason, "stop condition reached");
    assert_eq!(payload.note, "waiting on key");
    let payload = next_state(&[rec("commit", None, None)], "TASK-1").expect("next");
    assert_eq!(payload.state, "done");
    let review_fail = next_state(&[rec("review", Some("fail"), None)], "TASK-1").expect("next");
    assert_eq!(review_fail.phase, "build");
    assert_eq!(review_fail.step, 3);
    let capped_review = vec![
        rec("review", Some("fail"), None),
        rec("build", None, None),
        rec("review", Some("fail"), None),
    ];
    let payload = next_state(&capped_review, "TASK-1").expect("next");
    assert_eq!(payload.state, "stopped");
    assert!(payload.reason.contains("cap"), "reason: {}", payload.reason);
    let failed_verify = vec![rec("plan", None, None), rec("verify", Some("fail"), None)];
    let payload = next_state(&failed_verify, "TASK-1").expect("next");
    assert!(payload.failed);
    assert_eq!(
        payload.branches,
        vec![
            "step 1 plan defect".to_string(),
            "step 3 build defect".to_string()
        ]
    );
}

#[test]
fn next_state_and_graph_order_marks_by_timestamp() {
    let reversed = vec![
        rec_ts("build", None, "2026-01-03T00:00:00Z"),
        rec_ts("plan-review", Some("ok"), "2026-01-02T00:00:00Z"),
        rec_ts("plan", None, "2026-01-01T00:00:00Z"),
    ];
    let payload = next_state(&reversed, "TASK-1").expect("next");
    assert_eq!(payload.phase, "review");
    assert_eq!(payload.step, 4);

    let latest_fail = vec![
        rec_ts("plan-review", Some("fail"), "2026-01-03T00:00:00Z"),
        rec_ts("plan-review", Some("ok"), "2026-01-02T00:00:00Z"),
        rec_ts("plan", None, "2026-01-01T00:00:00Z"),
    ];
    let payload = next_state(&latest_fail, "TASK-1").expect("next");
    assert_eq!(payload.phase, "plan");
    assert_eq!(payload.step, 1);
    let graph = graph_payload(&latest_fail, "TASK-1");
    let node = &graph["nodes"][1];
    assert_eq!(node["phase"], "plan-review");
    assert_eq!(node["status"], "fail", "status from the latest timestamp");

    let mut unsorted = latest_fail.clone();
    sort_task_marks(&mut unsorted);
    assert_eq!(
        unsorted.iter().map(|mark| mark.ts.as_str()).collect::<Vec<_>>(),
        vec![
            "2026-01-01T00:00:00Z",
            "2026-01-02T00:00:00Z",
            "2026-01-03T00:00:00Z",
        ]
    );
    let mut with_bad_ts = vec![
        rec_ts("plan", None, "2026-01-02T00:00:00Z"),
        rec_ts("plan-review", Some("ok"), "not-a-timestamp"),
    ];
    sort_task_marks(&mut with_bad_ts);
    assert_eq!(with_bad_ts[0].ts, "not-a-timestamp");
}

#[test]
fn mark_at_locks_and_serializes_concurrent_marks() {
    let dir = temp_dir("lock");
    let ledger = dir.join(".rig").join("ledger.jsonl");
    let first = mark_at(&ledger, &req("plan")).expect("first mark");
    assert_eq!(first.schema, 1);
    assert_eq!(first.event, "mark");
    let ledger = Arc::new(ledger);
    let barrier = Arc::new(Barrier::new(8));
    let successes = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let ledger = ledger.clone();
        let barrier = barrier.clone();
        let successes = successes.clone();
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            if mark_at(&ledger, &req("plan-review")).is_ok() {
                successes.fetch_add(1, Ordering::SeqCst);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("thread");
    }
    assert_eq!(
        successes.load(Ordering::SeqCst),
        1,
        "exactly one concurrent mark wins"
    );
    let records = read_ledger(&ledger).expect("ledger reads");
    assert_eq!(records.len(), 2, "no lost update");
    let check = check_ledger(&ledger).expect("ledger valid");
    assert!(check.problems.is_empty());
    assert_eq!(check.records, 2);
}

#[test]
fn ledger_validation_rejects_malformed_and_unknown_schema() {
    let dir = temp_dir("ledger");
    let ok = dir.join("ok.jsonl");
    let check = check_ledger(&ok).expect("missing ledger is empty");
    assert_eq!(check.records, 0);
    assert!(check.problems.is_empty());

    let malformed = dir.join("bad.jsonl");
    std::fs::write(&malformed, "not json\n").unwrap();
    assert!(read_ledger(&malformed).is_err());
    assert!(!check_ledger(&malformed).expect("check reports problems").problems.is_empty());

    let future = dir.join("future.jsonl");
    let record = serde_json::json!({"schema": 2, "event": "mark", "ts": "2026-01-01T00:00:00Z", "phase": "plan", "task": "TASK-1"});
    std::fs::write(&future, format!("{record}\n")).unwrap();
    let err = read_ledger(&future).expect_err("unknown schema rejected");
    assert!(err.to_string().contains("schema"), "err: {err}");
}

#[test]
fn ledger_schema_validation_matrix() {
    let dir = temp_dir("ledger-matrix");
    let base = || {
        serde_json::json!({
            "schema": 1,
            "event": "mark",
            "ts": "2026-01-01T00:00:00Z",
            "phase": "plan",
            "task": "TASK-1"
        })
    };
    let mut missing = base();
    missing.as_object_mut().unwrap().remove("ts");
    let mut wrong_type = base();
    wrong_type["status"] = serde_json::json!(5);
    let mut unknown_field = base();
    unknown_field["owner"] = serde_json::json!("me");
    let mut unknown_phase = base();
    unknown_phase["phase"] = serde_json::json!("bogus");
    let mut invalid_status = base();
    invalid_status["status"] = serde_json::json!("maybe");
    let mut bad_ts = base();
    bad_ts["ts"] = serde_json::json!("not-a-timestamp");
    let mut bad_task = base();
    bad_task["task"] = serde_json::json!("1");
    let mut long_note = base();
    long_note["note"] = serde_json::json!("x".repeat(4097));
    let mut non_skippable = base();
    non_skippable["skipped"] = serde_json::json!(["plan"]);
    let mut unordered_skip = base();
    unordered_skip["skipped"] = serde_json::json!(["review", "dispatch"]);

    let cases: Vec<(&str, serde_json::Value, &str)> = vec![
        ("missing field", missing, "missing required field ts"),
        ("wrong-type field", wrong_type, "must be ok or fail"),
        ("unknown field", unknown_field, "unknown field owner"),
        ("unknown phase", unknown_phase, "phase 'bogus' is not one of"),
        ("invalid status", invalid_status, "status 'maybe' must be ok or fail"),
        ("bad ts", bad_ts, "not an ISO timestamp"),
        ("bad task id", bad_task, "task '1' is not a task id"),
        ("note over limit", long_note, "note is 4097 characters"),
        ("non-skippable skipped phase", non_skippable, "not skippable"),
        ("out-of-order skipped phases", unordered_skip, "chain order"),
    ];
    for (name, record, needle) in cases {
        let path = dir.join(format!("{}.jsonl", name.replace(' ', "-")));
        std::fs::write(&path, format!("{record}\n")).unwrap();
        let check = check_ledger(&path).expect("check reads");
        assert_eq!(check.records, 0, "{name}: invalid record not counted");
        assert!(!check.problems.is_empty(), "{name}: problem reported");
        let joined = check.problems.join(" | ");
        assert!(joined.contains(needle), "{name}: expected {needle:?} in {joined:?}");
        let err = read_ledger(&path).expect_err(name);
        assert!(err.to_string().contains(needle), "{name}: read_ledger error {err}");
    }

    let combined = dir.join("combined.jsonl");
    let valid = base();
    let mut bad1 = base();
    bad1["phase"] = serde_json::json!("bogus");
    bad1["extra"] = serde_json::json!(true);
    let mut bad2 = base();
    bad2["task"] = serde_json::json!("nope");
    bad2["skipped"] = serde_json::json!(["plan"]);
    let text = format!("{valid}\n{bad1}\n{bad2}\n");
    std::fs::write(&combined, text).unwrap();
    let check = check_ledger(&combined).expect("check reads");
    assert_eq!(check.records, 1);
    let joined = check.problems.join(" | ");
    for needle in [
        "line 2: phase 'bogus' is not one of",
        "line 2: unknown field extra",
        "line 3: task 'nope' is not a task id",
        "line 3: skipped phase 'plan' is not skippable",
    ] {
        assert!(joined.contains(needle), "expected {needle:?} in {joined:?}");
    }
    assert!(read_ledger(&combined).is_err());
}

#[test]
fn mark_at_rejects_corrupt_and_unknown_schema_without_appending() {
    let dir = temp_dir("corrupt-ledger");
    let corrupt = dir.join("corrupt.jsonl");
    let corrupt_bytes = b"not json\n".to_vec();
    std::fs::write(&corrupt, &corrupt_bytes).unwrap();
    let err = mark_at(&corrupt, &req("plan")).expect_err("corrupt ledger rejected");
    assert!(err.to_string().to_lowercase().contains("invalid json"), "{err}");
    assert_eq!(
        std::fs::read(&corrupt).unwrap(),
        corrupt_bytes,
        "corrupt ledger bytes unchanged"
    );

    let schema2 = dir.join("schema2.jsonl");
    let line = serde_json::json!({"schema": 2, "event": "mark", "ts": "2026-01-01T00:00:00Z", "phase": "plan", "task": "TASK-1"});
    let schema2_bytes = format!("{line}\n").into_bytes();
    std::fs::write(&schema2, &schema2_bytes).unwrap();
    let err = mark_at(&schema2, &req("plan")).expect_err("schema 2 ledger rejected");
    assert!(err.to_string().contains("schema"), "{err}");
    assert_eq!(
        std::fs::read(&schema2).unwrap(),
        schema2_bytes,
        "schema 2 ledger bytes unchanged"
    );
    assert_eq!(
        std::fs::read_to_string(&schema2).unwrap().lines().count(),
        1,
        "no appended line"
    );
}

#[test]
fn shape_errors_precede_ledger_creation_and_corrupt_ledger_reads() {
    let dir = temp_dir("shape-first");
    let cases: Vec<(&str, MarkRequest, &str)> = vec![
        (
            "bad task id",
            MarkRequest {
                task: "1".into(),
                phase: "plan".into(),
                status: None,
                note: None,
                skip: None,
            },
            "TASK-N",
        ),
        ("unknown phase", req("nonsense"), "unknown phase"),
        ("legacy phase", req("proceed"), "unknown phase 'proceed'"),
        ("unknown status", with_status(req("plan-review"), "bogus"), "bogus"),
        (
            "status on non-status phase",
            with_status(req("build"), "ok"),
            "accepted only on",
        ),
        ("overlong note", with_note(req("plan"), &"x".repeat(4097)), "4096"),
    ];
    let corrupt_path = dir.join("corrupt.jsonl");
    let corrupt_bytes = b"not json\n".to_vec();
    std::fs::write(&corrupt_path, &corrupt_bytes).unwrap();
    for (index, (name, request, needle)) in cases.iter().enumerate() {
        let fresh = dir
            .join(format!("fresh-{index}"))
            .join(".rig")
            .join("ledger.jsonl");
        let err = mark_at(&fresh, request).expect_err(name);
        assert!(
            err.to_string().to_lowercase().contains(&needle.to_lowercase()),
            "{name}: {err}"
        );
        assert!(!fresh.exists(), "{name}: no ledger file created");
        assert!(
            !fresh.parent().unwrap().parent().unwrap().exists(),
            "{name}: no .rig directory created"
        );

        let err = mark_at(&corrupt_path, request).expect_err(name);
        let message = err.to_string();
        assert!(
            message.to_lowercase().contains(&needle.to_lowercase()),
            "{name} on corrupt ledger: {message}"
        );
        assert!(
            !message.to_lowercase().contains("invalid json"),
            "{name}: shape error reported before ledger read: {message}"
        );
        assert_eq!(
            std::fs::read(&corrupt_path).unwrap(),
            corrupt_bytes,
            "{name}: ledger bytes unchanged"
        );
    }

    let missing = dir.join("missing").join(".rig").join("ledger.jsonl");
    let err = mark_at(&missing, &req("plan-review")).expect_err("first plan-review needs a note");
    assert!(err.to_string().contains("--note"), "{err}");
    assert!(!missing.exists(), "rejected transition creates no ledger file");
    assert!(
        !missing.parent().unwrap().parent().unwrap().exists(),
        "rejected transition creates no .rig directory"
    );
}

#[test]
fn plan_lint_unit_field_matrix() {
    let good = "files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=50";
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "missing field",
            "A | files=src/a.rs | waits=none | check=cargo test | isolation=shared".to_string(),
            "missing turns=",
        ),
        (
            "misordered fields",
            "A | waits=none | files=src/a.rs | check=cargo test | isolation=shared | turns=50"
                .to_string(),
            "reorder the fields",
        ),
        (
            "extra field",
            format!("A | {good} | owner=me"),
            "unexpected extra field",
        ),
        (
            "bad unit id",
            format!("a | {good}"),
            "id must match",
        ),
        (
            "duplicate unit id",
            format!("A | {good}\nA | files=src/b.rs | waits=none | check=cargo test | isolation=shared | turns=50"),
            "duplicate unit id",
        ),
        (
            "empty files",
            "A | files= | waits=none | check=cargo test | isolation=shared | turns=50".to_string(),
            "files is empty",
        ),
        (
            "empty check",
            "A | files=src/a.rs | waits=none | check= | isolation=shared | turns=50".to_string(),
            "check is empty",
        ),
        (
            "bad isolation",
            "A | files=src/a.rs | waits=none | check=cargo test | isolation=cloud | turns=50"
                .to_string(),
            "isolation 'cloud'",
        ),
        (
            "turns = 0",
            "A | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=0"
                .to_string(),
            "positive integer",
        ),
        (
            "non-integer turns",
            "A | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=abc"
                .to_string(),
            "positive integer",
        ),
        (
            "self-wait",
            "A | files=src/a.rs | waits=A | check=cargo test | isolation=shared | turns=50"
                .to_string(),
            "waits on itself",
        ),
        (
            "check containing pipe separator",
            "A | files=src/a.rs | waits=none | check=cargo test | tee log | isolation=shared | turns=50"
                .to_string(),
            "must not contain ' | '",
        ),
    ];
    for (name, units, needle) in cases {
        let plan = plan_with_graph(&units, "Fan-out: A first.");
        let problems = check_plan("TASK-1", &plan);
        let joined = problems.join(" | ");
        assert!(
            joined.to_lowercase().contains(&needle.to_lowercase()),
            "{name}: expected {needle:?} in {joined:?}"
        );
    }
}

#[test]
fn plan_lint_fanout_order_and_single_unit_exemption() {
    let wrong_order = plan_with_graph(
        "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=50\nA | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=50",
        "Fan-out: A first; F after A in one message.",
    );
    let problems = check_plan("TASK-1", &wrong_order);
    let joined = problems.join(" | ").to_lowercase();
    assert!(joined.contains("fan-out"), "{joined}");
    assert!(joined.contains("order") || joined.contains("before"), "{joined}");
    assert!(!joined.contains("cycle"), "{joined}");
    assert_eq!(problems.len(), 1, "{problems:?}");

    let single = plan_with_graph(
        "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=50",
        "one unit, because one file needs one owner",
    );
    assert!(check_plan("TASK-1", &single).is_empty(), "{:?}", check_plan("TASK-1", &single));

    let two_units = plan_with_graph(
        "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=50\nA | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=50",
        "one unit, because one file needs one owner",
    );
    let problems = check_plan("TASK-1", &two_units);
    assert!(
        problems.join(" ").to_lowercase().contains("fan-out"),
        "{problems:?}"
    );
}

#[test]
fn check_plan_validates_plan_section_and_graph() {
    assert!(
        check_plan("TASK-1", VALID_TASK_PLAN).is_empty(),
        "valid plan passes: {:?}",
        check_plan("TASK-1", VALID_TASK_PLAN)
    );

    let no_done_when = VALID_TASK_PLAN.replace("Done when: `cargo test` passes.", "");
    let problems = check_plan("TASK-1", &no_done_when);
    assert!(!problems.is_empty());
    assert!(problems.join(" ").to_lowercase().contains("done when"));

    let missing_plan = "## Notes\n\nNothing yet.\n";
    let problems = check_plan("TASK-1", missing_plan);
    assert!(problems.join(" ").contains("Implementation Plan"));

    let no_fanout = VALID_TASK_PLAN.replace("Fan-out: F first; A after F in one message.\n", "");
    let problems = check_plan("TASK-1", &no_fanout);
    assert!(problems.join(" ").to_lowercase().contains("fan-out"), "{problems:?}");

    let duplicate_file = VALID_TASK_PLAN.replace(
        "A | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=50\n```",
        "A | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=50\nG | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=50\n```",
    );
    let problems = check_plan("TASK-1", &duplicate_file);
    assert!(problems.join(" ").to_lowercase().contains("src/a.rs"), "{problems:?}");

    let unknown_wait = VALID_TASK_PLAN.replace("A | files=src/b.rs | waits=F |", "A | files=src/b.rs | waits=Z |");
    let problems = check_plan("TASK-1", &unknown_wait);
    assert!(problems.join(" ").to_lowercase().contains("wait"), "{problems:?}");

    let cycle = VALID_TASK_PLAN
        .replace("F | files=src/a.rs | waits=none |", "F | files=src/a.rs | waits=A |")
        .replace(
            "Fan-out: F first; A after F in one message.",
            "Fan-out: A first; F after A in one message.",
        );
    let problems = check_plan("TASK-1", &cycle);
    assert!(problems.join(" ").to_lowercase().contains("cycle"), "{problems:?}");

    let placeholder = format!("{VALID_TASK_PLAN}\nTODO fix the plan\n");
    let problems = check_plan("TASK-1", &placeholder);
    assert!(
        problems.join(" ").to_uppercase().contains("TODO")
            || problems.join(" ").to_lowercase().contains("placeholder"),
        "{problems:?}"
    );
}

#[test]
fn plan_section_markers_and_code_spans_are_respected() {
    let marker_plan = format!(
        "{}\n<!-- SECTION:PLAN:END -->\n\n## Notes\n\nTODO outside the plan\n",
        VALID_TASK_PLAN.replace(
            "## Implementation Plan\n",
            "## Implementation Plan\n\n<!-- SECTION:PLAN:BEGIN -->\n",
        )
    );
    assert!(
        check_plan("TASK-1", &marker_plan).is_empty(),
        "{:?}",
        check_plan("TASK-1", &marker_plan)
    );

    let masked = format!(
        "{}\n```text\nTODO in fenced block\n```\nUse `TBD` and `FIXME` here.\n",
        VALID_TASK_PLAN.trim_end()
    );
    assert!(check_plan("TASK-1", &masked).is_empty(), "{:?}", check_plan("TASK-1", &masked));

    let fenced_done = format!(
        "{}\n```text\nDone when: fake\n```\n",
        VALID_TASK_PLAN.replace("Done when: `cargo test` passes.\n", "")
    );
    let problems = check_plan("TASK-1", &fenced_done);
    assert!(problems.join(" ").to_lowercase().contains("done when"), "{problems:?}");
}

#[test]
fn load_task_file_and_graph_rendering() {
    let dir = temp_dir("graph");
    let path = write_task(&dir, "TASK-7", VALID_TASK_PLAN);
    let (found, text) = load_task_file(&dir, "TASK-7").expect("task file");
    assert_eq!(found, path);
    assert!(text.contains("id: TASK-7"));
    assert!(load_task_file(&dir, "TASK-99").is_err());

    let marks = vec![rec("plan", None, None)];
    let payload = graph_payload(&marks, "TASK-7");
    assert_eq!(payload["task"], "TASK-7");
    assert!(payload["nodes"].is_array());
    assert!(payload["mermaid"].is_string());
    let mermaid = graph_mermaid(&marks, "TASK-7");
    assert!(mermaid.contains("plan"));
    assert!(mermaid.contains("plan-review"));
}

#[test]
fn graph_payload_lists_phases_edges_and_mermaid() {
    let phases = [
        ("plan", 1, "Write the plan"),
        ("plan-review", 2, "Review the plan"),
        ("build", 3, "Build units with tests first"),
        ("review", 4, "Review"),
        ("verify", 5, "Verify and stop"),
        ("commit", 6, "Hand off and commit once"),
    ];
    let expected_edges = [
        ("plan", "plan-review"),
        ("plan-review", "build"),
        ("build", "review"),
        ("review", "verify"),
        ("verify", "commit"),
    ];
    let marks = vec![
        rec("plan", None, None),
        rec("plan-review", Some("fail"), None),
        rec("plan-review", Some("ok"), None),
        rec("build", None, None),
    ];
    let payload = graph_payload(&marks, "TASK-1");
    assert_eq!(payload["task"], "TASK-1");
    let nodes = payload["nodes"].as_array().expect("nodes array");
    assert_eq!(nodes.len(), 6);
    for (index, (phase, step, title)) in phases.iter().enumerate() {
        let node = &nodes[index];
        assert_eq!(node["phase"], *phase);
        assert_eq!(node["step"], *step);
        assert_eq!(node["title"], *title);
        let reached = matches!(*phase, "plan" | "plan-review" | "build");
        assert_eq!(node["reached"], reached, "{phase} reached");
        match *phase {
            "plan" | "build" => assert!(node["status"].is_null(), "{phase}: {node:?}"),
            "plan-review" => assert_eq!(node["status"], "ok", "last mark status for plan-review"),
            _ => assert!(node["status"].is_null(), "{phase}: {node:?}"),
        }
    }
    let edges = payload["edges"].as_array().expect("edges array");
    assert_eq!(edges.len(), 5);
    for (edge, (from, to)) in edges.iter().zip(expected_edges.iter()) {
        assert_eq!(edge["from"], *from);
        assert_eq!(edge["to"], *to);
    }
    let mermaid = payload["mermaid"].as_str().expect("mermaid");
    for (from, to) in expected_edges {
        let arrow = format!("{} --> {}", from.replace('-', "_"), to.replace('-', "_"));
        assert!(mermaid.contains(&arrow), "mermaid missing {arrow}: {mermaid}");
    }
    assert_eq!(mermaid, graph_mermaid(&marks, "TASK-1"));
}

#[test]
fn graph_matches_stored_phase_strings_without_legacy_aliasing() {
    let legacy_history = vec![
        rec("plan", None, None),
        rec("plan-review", Some("ok"), None),
        rec("proceed", None, None),
        rec("invariants", None, None),
        rec("dispatch", None, None),
    ];
    let payload = graph_payload(&legacy_history, "TASK-1");
    let nodes = payload["nodes"].as_array().expect("nodes array");
    assert_eq!(nodes.len(), 6);
    for node in nodes {
        let phase = node["phase"].as_str().expect("phase");
        let reached = node["reached"].as_bool().expect("reached");
        match phase {
            "plan" => assert!(reached, "plan reached"),
            "plan-review" => {
                assert!(reached, "plan-review reached");
                assert_eq!(node["status"], "ok");
            }
            _ => {
                assert!(!reached, "{phase} must not alias a legacy mark: {node:?}");
                assert!(node["status"].is_null(), "{phase}: {node:?}");
            }
        }
    }

    let legacy_only = vec![rec("proceed", None, None), rec("handoff", None, None)];
    let payload = graph_payload(&legacy_only, "TASK-1");
    let nodes = payload["nodes"].as_array().expect("nodes array");
    assert_eq!(nodes.len(), 6);
    for node in nodes {
        assert_eq!(node["reached"], false, "legacy-only history: {node:?}");
        assert!(node["status"].is_null(), "legacy-only history: {node:?}");
    }
    let mermaid = graph_mermaid(&legacy_only, "TASK-1");
    assert_eq!(
        mermaid.matches("reached").count(),
        1,
        "only the classDef line names reached; no reached class is emitted: {mermaid}"
    );
}

fn stored_record(phase: &str, skipped: Option<serde_json::Value>) -> serde_json::Value {
    let mut record = serde_json::json!({
        "schema": 1,
        "event": "mark",
        "ts": "2026-01-01T00:00:00Z",
        "phase": phase,
        "task": "TASK-1"
    });
    if let Some(skipped) = skipped {
        record["skipped"] = skipped;
    }
    record
}

fn write_jsonl(path: &Path, records: &[serde_json::Value]) -> Vec<u8> {
    let text: String = records
        .iter()
        .map(|record| format!("{record}\n"))
        .collect();
    std::fs::write(path, &text).unwrap();
    text.into_bytes()
}

#[test]
fn stored_stop_record_is_readable() {
    let dir = temp_dir("stored-stop");
    let path = dir.join("stop.jsonl");
    write_jsonl(&path, &[stored_record("stop", None)]);
    let check = check_ledger(&path).expect("check reads");
    assert!(check.problems.is_empty(), "{:?}", check.problems);
    assert_eq!(check.records, 1);
    let records = read_ledger(&path).expect("stored stop readable");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].phase, "stop");
}

#[test]
fn stored_skip_lists_read_in_legacy_chain_order() {
    let dir = temp_dir("stored-skips");
    let readable: Vec<(&str, &str, serde_json::Value)> = vec![
        ("proceed", "plan-review", serde_json::json!(["plan-review"])),
        ("dispatch", "invariants", serde_json::json!(["invariants"])),
        ("review", "dispatch", serde_json::json!(["dispatch"])),
        ("verify", "review", serde_json::json!(["review"])),
        (
            "review",
            "invariants,dispatch",
            serde_json::json!(["invariants", "dispatch"]),
        ),
        (
            "verify",
            "dispatch,review",
            serde_json::json!(["dispatch", "review"]),
        ),
        (
            "verify",
            "invariants,dispatch,review",
            serde_json::json!(["invariants", "dispatch", "review"]),
        ),
        (
            "verify",
            "plan-review,invariants,dispatch,review",
            serde_json::json!(["plan-review", "invariants", "dispatch", "review"]),
        ),
    ];
    for (index, (phase, name, skipped)) in readable.iter().enumerate() {
        let path = dir.join(format!("readable-{index}.jsonl"));
        write_jsonl(&path, &[stored_record(phase, Some(skipped.clone()))]);
        let check = check_ledger(&path).expect("check reads");
        assert!(check.problems.is_empty(), "{name}: {:?}", check.problems);
        assert_eq!(check.records, 1, "{name}");
        let records = read_ledger(&path).expect("legacy skip list readable");
        assert_eq!(records.len(), 1, "{name}");
        assert_eq!(records[0].phase, *phase, "{name}");
    }

    // A stored optional unit field is readable; MarkRecord drops it, so no round-trip is claimed.
    let path = dir.join("unit-field.jsonl");
    let mut record = stored_record("build", None);
    record["unit"] = serde_json::json!("R");
    write_jsonl(&path, &[record]);
    let check = check_ledger(&path).expect("check reads");
    assert!(check.problems.is_empty(), "{:?}", check.problems);
    assert_eq!(read_ledger(&path).expect("unit field readable").len(), 1);

    let problems: Vec<(&str, serde_json::Value, &str)> = vec![
        (
            "reversed-dispatch-invariants",
            stored_record("review", Some(serde_json::json!(["dispatch", "invariants"]))),
            "skipped must list phases in chain order: invariants,dispatch",
        ),
        (
            "reversed-review-plan-review",
            stored_record("verify", Some(serde_json::json!(["review", "plan-review"]))),
            "skipped must list phases in chain order: plan-review,review",
        ),
        (
            "duplicate",
            stored_record("verify", Some(serde_json::json!(["review", "review"]))),
            "skipped must list distinct phases; do not list a phase twice",
        ),
        (
            "non-skippable",
            stored_record("build", Some(serde_json::json!(["plan"]))),
            "skipped phase 'plan' is not skippable; skip only plan-review, review, invariants, dispatch",
        ),
        (
            "stored-proceed",
            stored_record("build", Some(serde_json::json!(["proceed"]))),
            "skipped phase 'proceed' is not skippable; skip only plan-review, review, invariants, dispatch",
        ),
        (
            "stored-handoff",
            stored_record("commit", Some(serde_json::json!(["handoff"]))),
            "skipped phase 'handoff' is not skippable; skip only plan-review, review, invariants, dispatch",
        ),
        (
            "wrong-type",
            stored_record("review", Some(serde_json::json!(["review", 5]))),
            "skipped must contain only phase strings",
        ),
        (
            "empty",
            stored_record("review", Some(serde_json::json!([]))),
            "skipped must be a non-empty list of phases drawn from plan-review, review, invariants, dispatch",
        ),
        (
            "non-list",
            stored_record("review", Some(serde_json::json!("review"))),
            "skipped must be a non-empty list of phases drawn from plan-review, review, invariants, dispatch",
        ),
    ];
    for (name, record, needle) in problems {
        let path = dir.join(format!("{name}.jsonl"));
        write_jsonl(&path, &[record]);
        let check = check_ledger(&path).expect("check reads");
        assert_eq!(check.records, 0, "{name}: invalid record not counted");
        let joined = check.problems.join(" | ");
        assert!(
            joined.contains(needle),
            "{name}: expected {needle:?} in {joined:?}"
        );
        let err = read_ledger(&path).expect_err(name);
        assert!(
            err.to_string().contains(needle),
            "{name}: read_ledger error {err}"
        );
    }

    let mut bad_schema = stored_record("plan", None);
    bad_schema["schema"] = serde_json::json!(2);
    let mut unknown_field = stored_record("plan", None);
    unknown_field["owner"] = serde_json::json!("me");
    let cases = [
        ("bad-schema", bad_schema, "schema must be 1"),
        (
            "unknown-field",
            unknown_field,
            "unknown field owner; use only schema, event, ts, phase, task, unit, status, note, skipped",
        ),
    ];
    for (name, record, needle) in cases {
        let path = dir.join(format!("{name}.jsonl"));
        write_jsonl(&path, &[record]);
        let check = check_ledger(&path).expect("check reads");
        let joined = check.problems.join(" | ");
        assert!(
            joined.contains(needle),
            "{name}: expected {needle:?} in {joined:?}"
        );
        assert!(read_ledger(&path).is_err(), "{name}");
    }
}

#[test]
fn legacy_tails_resume_at_build_or_commit() {
    let cases: Vec<(&str, &str, u32, &str)> = vec![
        ("proceed", "build", 3, "verify"),
        ("invariants", "build", 3, "review"),
        ("dispatch", "build", 3, "verify"),
        ("handoff", "commit", 6, "build"),
    ];
    for (tail, target, step, wrong) in cases {
        let marks = vec![rec("plan", None, None), rec(tail, None, None)];
        let payload = next_state(&marks, "TASK-1").expect("next");
        assert_eq!(payload.phase, target, "{tail} next phase");
        assert_eq!(payload.step, step, "{tail} next step");
        assert_eq!(payload.state, "next", "{tail}");

        let err = validate_mark(&marks, &req(wrong)).expect_err("wrong phase refused");
        assert!(
            err.contains(&format!("allowed next: {target}")),
            "{tail}: expected 'allowed next: {target}' in {err}"
        );
        let err = validate_mark(
            &marks,
            &with_skip(with_note(req(target), "n"), "review"),
        )
        .expect_err("skip-bearing resume mark refused");
        assert!(
            err.contains("takes no --skip"),
            "{tail}: expected 'takes no --skip' in {err}"
        );
        assert!(
            err.contains(&format!("allowed next: {target}")),
            "{tail}: expected 'allowed next: {target}' in {err}"
        );
        validate_mark(&marks, &req(target)).expect("legacy tail accepts the resume mark");
    }
}

#[test]
fn legacy_ledger_mark_appends_and_preserves_prefix() {
    let dir = temp_dir("legacy-append");
    let cases: Vec<(&str, &str, &str)> = vec![
        ("proceed", "build", "verify"),
        ("invariants", "build", "review"),
        ("dispatch", "build", "verify"),
        ("handoff", "commit", "build"),
    ];
    for (tail, target, wrong) in cases {
        let path = dir.join(format!("{tail}.jsonl"));
        let original = write_jsonl(
            &path,
            &[stored_record("plan", None), stored_record(tail, None)],
        );
        let err = mark_at(&path, &req(wrong)).expect_err("wrong phase refused");
        assert!(
            err.to_string().contains(&format!("allowed next: {target}")),
            "{tail}: {err}"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            original,
            "{tail}: refused mark appended"
        );

        let err = mark_at(&path, &with_skip(with_note(req(target), "n"), "review"))
            .expect_err("skip-bearing resume mark refused");
        assert!(err.to_string().contains("takes no --skip"), "{tail}: {err}");
        assert!(
            err.to_string().contains(&format!("allowed next: {target}")),
            "{tail}: {err}"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            original,
            "{tail}: skip-bearing resume mark appended"
        );

        mark_at(&path, &req(target)).expect("legacy tail accepts the resume mark");
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            bytes.starts_with(&original),
            "{tail}: original byte prefix changed"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap().lines().count(),
            3,
            "{tail}: one line appended"
        );
        let records = read_ledger(&path).expect("ledger still readable");
        assert_eq!(records.len(), 3, "{tail}");
        assert_eq!(records[2].phase, target, "{tail}");
    }
}

#[test]
fn trailing_stop_resumes_legacy_tail_at_build() {
    let marks = vec![
        rec("plan", None, None),
        rec("dispatch", None, None),
        rec("stop", None, Some("waiting on owner")),
    ];
    let payload = next_state(&marks, "TASK-1").expect("next");
    assert_eq!(payload.state, "stopped");
    assert_eq!(payload.reason, "stop condition reached");
    assert_eq!(payload.note, "waiting on owner");
    assert_eq!(payload.phase, "build");
    assert_eq!(payload.step, 3);
    assert_eq!(payload.mark.as_deref(), Some("build"));
    validate_mark(&marks, &req("build")).expect("resume mark accepted after trailing stop");
}

#[test]
fn plan_lint_placeholder_boundaries() {
    let inline = format!(
        "{}\nUse `???` and `TODO` as inline code.\n",
        VALID_TASK_PLAN.trim_end()
    );
    assert!(
        check_plan("TASK-1", &inline).is_empty(),
        "{:?}",
        check_plan("TASK-1", &inline)
    );

    let fenced = format!(
        "{}\n```text\n??? TODO FIXME\n```\n",
        VALID_TASK_PLAN.trim_end()
    );
    assert!(
        check_plan("TASK-1", &fenced).is_empty(),
        "{:?}",
        check_plan("TASK-1", &fenced)
    );

    let boundaries = format!(
        "{}\nTODOS FIXMEISH a???b ????? stay word-boundaried.\n",
        VALID_TASK_PLAN.trim_end()
    );
    assert!(
        check_plan("TASK-1", &boundaries).is_empty(),
        "{:?}",
        check_plan("TASK-1", &boundaries)
    );

    let bare = format!("{}\nA bare ??? placeholder.\n", VALID_TASK_PLAN.trim_end());
    let problems = check_plan("TASK-1", &bare);
    assert!(problems.join(" ").contains("???"), "{problems:?}");
}
