#[path = "support/task_fixture.rs"]
mod task_fixture;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

use rig::workflow::{
    check_ledger, check_plan, compute_scope_hash, graph_mermaid, graph_payload, load_task_file,
    mark_at, next_state, read_ledger, sort_task_marks, validate_mark, MarkRecord, MarkRequest,
};
use task_fixture::{write_scoped_task, write_task, write_task_text, SCOPED_TASK, VALID_TASK_PLAN};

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
        lock_scope: false,
        resume: false,
        terminal: false,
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
        scope: None,
        status: status.map(str::to_string),
        note: note.map(str::to_string),
        resume: None,
        terminal: None,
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
                ..Default::default()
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
    let record = serde_json::json!({"schema": 3, "event": "mark", "ts": "2026-01-01T00:00:00Z", "phase": "plan", "task": "TASK-1"});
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
    let line = serde_json::json!({"schema": 3, "event": "mark", "ts": "2026-01-01T00:00:00Z", "phase": "plan", "task": "TASK-1"});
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
                ..Default::default()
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
    bad_schema["schema"] = serde_json::json!(3);
    let mut missing_scope = stored_record("plan", None);
    missing_scope["schema"] = serde_json::json!(2);
    let mut unknown_field = stored_record("plan", None);
    unknown_field["owner"] = serde_json::json!("me");
    let cases = [
        ("bad-schema", bad_schema, "schema must be 1 or 2"),
        (
            "missing-scope",
            missing_scope,
            "schema 2 requires scope as 64 lowercase hex characters",
        ),
        (
            "unknown-field",
            unknown_field,
            "unknown field owner; use only schema, event, ts, phase, task, unit, status, note, skipped, scope, resume, terminal",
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

const TEST_SCOPE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn scoped_record(phase: &str, status: Option<&str>, ts: &str) -> serde_json::Value {
    let mut record = stored_record(phase, None);
    record["schema"] = serde_json::json!(2);
    record["ts"] = serde_json::json!(ts);
    record["scope"] = serde_json::json!(TEST_SCOPE);
    if let Some(status) = status {
        record["status"] = serde_json::json!(status);
    }
    record
}

#[test]
fn scoped_fixture_round_trips_through_the_task_loader() {
    let dir = temp_dir("scoped-fixture");
    let path = write_scoped_task(&dir);
    let (loaded_path, text) = load_task_file(&dir, "TASK-1").expect("scoped task loads");
    assert_eq!(loaded_path, path);
    assert_eq!(text, SCOPED_TASK);

    let variant = SCOPED_TASK.replace("First criterion.", "Variant criterion.");
    write_task_text(&dir, "TASK-2", &variant);
    let (_, text) = load_task_file(&dir, "TASK-2").expect("variant task loads");
    assert!(text.contains("id: TASK-2"));
    assert!(text.contains("Variant criterion."));
}

#[test]
fn scope_hash_matches_the_independent_fixture_and_excludes_finalization() {
    let expected = "07f8f295dea4398a3a4488ce62c9554df83bc7478107811cae14d0584f066d73";
    assert_eq!(compute_scope_hash(SCOPED_TASK).expect("fixture hash"), expected);
    let finalized = SCOPED_TASK
        .replace("status: In Progress", "status: Done")
        .replace("- [ ] #1 First criterion.", "- [x] #1 First criterion.   ")
        .replace("- [x] #2 Second criterion.", "- [ ] #2 Second criterion.");
    assert_eq!(compute_scope_hash(&finalized).expect("finalized hash"), expected);
    let changed = SCOPED_TASK.replace("Fixture scope lock.", "Changed scope lock.");
    assert_ne!(compute_scope_hash(&changed).expect("changed hash"), expected);
}

#[test]
fn schema_one_serialization_keeps_its_golden_bytes() {
    let line = serde_json::to_string(&rec("plan", None, None)).expect("serialize schema 1");
    assert_eq!(
        line,
        "{\"schema\":1,\"event\":\"mark\",\"ts\":\"2026-01-01T00:00:00Z\",\"phase\":\"plan\",\"task\":\"TASK-1\"}"
    );
}

#[test]
fn schema_two_records_drive_build_only_scoped_next() {
    let dir = temp_dir("schema-two-next");
    let path = dir.join("ledger.jsonl");
    write_jsonl(
        &path,
        &[
            stored_record("plan", None),
            scoped_record("plan-review", Some("ok"), "2026-01-02T00:00:00Z"),
            scoped_record("build", Some("fail"), "2026-01-03T00:00:00Z"),
        ],
    );
    let records = read_ledger(&path).expect("schema 2 records are readable");
    assert_eq!(records.len(), 3);
    let stored = serde_json::to_value(&records[1]).expect("schema 2 round trip");
    assert_eq!(stored["schema"], 2);
    assert_eq!(stored["scope"], TEST_SCOPE);

    let payload = next_state(&records, "TASK-1").expect("scoped next");
    assert_eq!(payload.phase, "build");
    assert!(payload.failed);
    assert_eq!(payload.branches, vec!["step 3 build defect"]);
    let value = serde_json::to_value(&payload).expect("payload json");
    assert_eq!(value["scoped"], true);
    assert_eq!(value["corrections"], 1);
}

#[test]
fn scoped_cap_generic_stop_and_terminal_stop_are_distinct() {
    let dir = temp_dir("scoped-stops");
    let cap_path = dir.join("cap.jsonl");
    write_jsonl(
        &cap_path,
        &[
            scoped_record("plan-review", Some("ok"), "2026-01-01T00:00:00Z"),
            scoped_record("build", Some("fail"), "2026-01-02T00:00:00Z"),
            scoped_record("review", Some("fail"), "2026-01-03T00:00:00Z"),
        ],
    );
    let cap = next_state(&read_ledger(&cap_path).expect("cap records"), "TASK-1")
        .expect("cap next");
    assert_eq!(cap.state, "stopped");
    assert!(cap.reason.contains("global correction budget exhausted (2/2)"), "{}", cap.reason);

    let stop_path = dir.join("stop.jsonl");
    let mut stop = scoped_record("stop", None, "2026-01-04T00:00:00Z");
    stop["note"] = serde_json::json!("pause");
    write_jsonl(
        &stop_path,
        &[
            scoped_record("plan-review", Some("ok"), "2026-01-01T00:00:00Z"),
            scoped_record("build", Some("fail"), "2026-01-02T00:00:00Z"),
            stop,
        ],
    );
    let stopped = next_state(&read_ledger(&stop_path).expect("stop records"), "TASK-1")
        .expect("stopped next");
    assert_eq!(stopped.state, "stopped");
    assert!(stopped.reason.contains("explicit owner resume required"), "{}", stopped.reason);
    let value = serde_json::to_value(&stopped).expect("stop payload json");
    assert_eq!(value["resume"], "build");
    assert_eq!(value["scoped"], true);

    let terminal_path = dir.join("terminal.jsonl");
    let mut terminal = scoped_record("stop", None, "2026-01-04T00:00:00Z");
    terminal["terminal"] = serde_json::json!(true);
    write_jsonl(
        &terminal_path,
        &[
            scoped_record("plan-review", Some("ok"), "2026-01-01T00:00:00Z"),
            terminal,
        ],
    );
    let terminal = next_state(&read_ledger(&terminal_path).expect("terminal records"), "TASK-1")
        .expect("terminal next");
    assert_eq!(terminal.state, "stopped");
    assert!(terminal.reason.contains("terminal stop"), "{}", terminal.reason);
    let value = serde_json::to_value(&terminal).expect("terminal payload json");
    assert_eq!(value["terminal"], true);
}

#[test]
fn check_plan_validates_host_budget_and_graph_turns() {
    assert!(
        check_plan("TASK-1", SCOPED_TASK).is_empty(),
        "standard fixture: {:?}",
        check_plan("TASK-1", SCOPED_TASK)
    );

    let excessive = SCOPED_TASK
        .replace("mode=standard", "mode=focused")
        .replace("children=4", "children=99");
    let problems = check_plan("TASK-1", &excessive);
    assert!(problems.join(" ").contains("children"), "{problems:?}");

    let wrong_host = SCOPED_TASK.replace("Host: rig", "Host: vibe");
    let problems = check_plan("TASK-1", &wrong_host);
    assert!(problems.join(" ").contains("Host"), "{problems:?}");

    let short_budget = SCOPED_TASK.replace(
        "corrections=1, turns=20, minutes=30",
        "corrections=1, turns=10, minutes=30",
    );
    let problems = check_plan("TASK-1", &short_budget);
    assert!(problems.join(" ").contains("graph turns"), "{problems:?}");
}

const BASE_BUDGET: &str =
    "mode=standard, children=4, reviews=2, corrections=1, turns=20, minutes=30";

fn with_budget(text: &str, budget: &str) -> String {
    text.lines()
        .map(|line| {
            if line.starts_with("Budget:") {
                format!("Budget: {budget}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn scoped_mark(phase: &str, status: Option<&str>, ts: &str) -> MarkRecord {
    MarkRecord {
        schema: 2,
        scope: Some(TEST_SCOPE.to_string()),
        ..rec_ts(phase, status, ts)
    }
}

fn locked_history() -> Vec<MarkRecord> {
    vec![
        rec_ts("plan", None, "2026-01-01T00:00:00Z"),
        scoped_mark("plan-review", Some("ok"), "2026-01-02T00:00:00Z"),
    ]
}

fn resume_request(phase: &str, note: &str) -> MarkRequest {
    MarkRequest {
        resume: true,
        ..with_note(req(phase), note)
    }
}

fn scoped_stop(terminal: bool, ts: &str) -> MarkRecord {
    let mut mark = scoped_mark("stop", None, ts);
    mark.note = Some("pause".to_string());
    mark.terminal = terminal.then_some(true);
    mark
}

#[test]
fn schema_conditional_record_validation_boundaries() {
    let dir = temp_dir("schema-conditional");
    let schema1 = stored_record("plan", None);
    let schema2 = scoped_record("plan", None, "2026-01-01T00:00:00Z");
    let mut cases = Vec::new();
    for (key, value) in [
        ("scope", serde_json::json!(TEST_SCOPE)),
        ("resume", serde_json::json!(true)),
        ("terminal", serde_json::json!(true)),
    ] {
        let mut record = schema1.clone();
        record[key] = value;
        cases.push((format!("schema1-{key}"), record, format!("{key} requires schema 2")));
    }
    let mut missing = schema2.clone();
    missing.as_object_mut().unwrap().remove("scope");
    cases.push(("missing-scope".into(), missing, "schema 2 requires scope".into()));
    for (name, scope) in [
        ("short-scope", "a".repeat(63)),
        ("uppercase-scope", "A".repeat(64)),
        ("non-hex-scope", "g".repeat(64)),
    ] {
        let mut record = schema2.clone();
        record["scope"] = serde_json::json!(scope);
        cases.push((name.into(), record, "64 lowercase hex".into()));
    }
    let mut wrong_scope_type = schema2.clone();
    wrong_scope_type["scope"] = serde_json::json!(7);
    cases.push(("wrong-scope-type".into(), wrong_scope_type, "64 lowercase hex".into()));
    for (key, value) in [
        ("resume", serde_json::json!(false)),
        ("terminal", serde_json::json!(false)),
        ("resume", serde_json::json!("true")),
        ("terminal", serde_json::json!(1)),
    ] {
        let mut record = schema2.clone();
        record[key] = value;
        cases.push((
            format!("invalid-{key}-{}", cases.len()),
            record,
            format!("{key} must be true when present"),
        ));
    }
    for (index, (name, record, needle)) in cases.iter().enumerate() {
        let path = dir.join(format!("{index}-{name}.jsonl"));
        write_jsonl(&path, std::slice::from_ref(record));
        let check = check_ledger(&path).expect("check reads invalid record");
        assert_eq!(check.records, 0, "{name}: invalid record counted");
        assert!(
            check.problems.join(" | ").contains(needle),
            "{name}: expected {needle:?} in {:?}",
            check.problems
        );
        assert!(
            read_ledger(&path).expect_err(name).to_string().contains(needle),
            "{name}: read_ledger rejected with the wrong error"
        );
    }
    for (name, key) in [("valid-resume", "resume"), ("valid-terminal", "terminal")] {
        let mut record = schema2.clone();
        record[key] = serde_json::json!(true);
        let path = dir.join(format!("{name}.jsonl"));
        write_jsonl(&path, &[record]);
        let check = check_ledger(&path).expect("valid schema 2 record");
        assert_eq!(check.records, 1, "{name}: {check:?}");
        assert!(check.problems.is_empty(), "{name}: {check:?}");
    }
}

#[test]
fn scope_hash_rejects_missing_fields_and_malformed_ac_regions() {
    for field in [
        "Goal:",
        "Scope:",
        "Requirements:",
        "Files:",
        "Units and waits:",
        "Checks:",
    ] {
        let changed = SCOPED_TASK
            .lines()
            .filter(|line| !line.trim_start().starts_with(field))
            .collect::<Vec<_>>()
            .join("\n");
        let error = compute_scope_hash(&changed).expect_err(field).to_string();
        assert!(error.contains("readiness card missing"), "{field}: {error}");
        assert!(error.contains(field), "{field}: {error}");
    }
    assert!(
        compute_scope_hash("no plan here")
            .expect_err("missing plan")
            .to_string()
            .contains("missing ## Implementation Plan")
    );
    let cases = vec![
        (
            "missing AC begin",
            SCOPED_TASK.replacen("<!-- AC:BEGIN -->\n", "", 1),
            "expected one AC:BEGIN/AC:END region",
        ),
        (
            "duplicate AC begin",
            SCOPED_TASK.replacen(
                "<!-- AC:END -->",
                "<!-- AC:BEGIN -->\n<!-- AC:END -->",
                1,
            ),
            "expected one AC:BEGIN/AC:END region",
        ),
        (
            "malformed criterion",
            SCOPED_TASK.replacen("- [ ] #1 First criterion.", "not a criterion", 1),
            "malformed acceptance criterion",
        ),
        (
            "duplicate criterion",
            SCOPED_TASK.replacen(
                "- [x] #2 Second criterion.",
                "- [ ] #1 Duplicate.",
                1,
            ),
            "duplicate acceptance criterion #1",
        ),
        (
            "empty criteria",
            SCOPED_TASK
                .replacen("- [ ] #1 First criterion.\n", "", 1)
                .replacen("- [x] #2 Second criterion.\n", "", 1),
            "acceptance criteria are empty",
        ),
    ];
    for (name, text, needle) in cases {
        let error = compute_scope_hash(&text).expect_err(name).to_string();
        assert!(error.contains(needle), "{name}: expected {needle:?} in {error}");
    }
}

#[test]
fn budget_declaration_and_grammar_boundaries() {
    let outside_host = SCOPED_TASK
        .replacen("Host: rig\n", "", 1)
        .replacen("```\n\n### Graph", "```\nHost: rig\n\n### Graph", 1);
    let cases = vec![
        (
            "wrong key order",
            with_budget(
                SCOPED_TASK,
                "mode=standard, reviews=2, children=4, corrections=1, turns=20, minutes=30",
            ),
            "fixed order",
        ),
        (
            "duplicate key",
            with_budget(
                SCOPED_TASK,
                "mode=standard, children=4, children=2, corrections=1, turns=20, minutes=30",
            ),
            "duplicate Budget key",
        ),
        (
            "missing key",
            with_budget(
                SCOPED_TASK,
                "mode=standard, children=4, reviews=2, turns=20, minutes=30",
            ),
            "Budget requires six fields",
        ),
        (
            "extra key",
            with_budget(SCOPED_TASK, &format!("{BASE_BUDGET}, extra=1")),
            "Budget requires six fields",
        ),
        (
            "unknown key",
            with_budget(
                SCOPED_TASK,
                "mode=standard, child=4, reviews=2, corrections=1, turns=20, minutes=30",
            ),
            "unknown or missing Budget keys",
        ),
        (
            "missing equals",
            with_budget(
                SCOPED_TASK,
                "mode=standard, children=4, reviews, corrections=1, turns=20, minutes=30",
            ),
            "malformed Budget field",
        ),
        (
            "double equals",
            with_budget(
                SCOPED_TASK,
                "mode=standard, children=4, reviews==2, corrections=1, turns=20, minutes=30",
            ),
            "malformed Budget field",
        ),
        (
            "empty field",
            with_budget(SCOPED_TASK, &format!("{BASE_BUDGET},")),
            "malformed Budget field",
        ),
        (
            "bad mode",
            with_budget(SCOPED_TASK, &BASE_BUDGET.replacen("standard", "other", 1)),
            "Budget mode must be standard or focused",
        ),
        ("Host outside card", outside_host, "must be inside the opening plan-readiness card"),
        (
            "duplicate Host",
            SCOPED_TASK.replacen("Host: rig", "Host: rig\nHost: rig", 1),
            "Host: must appear exactly once",
        ),
        (
            "inline Host is not a declaration",
            SCOPED_TASK.replacen("Host: rig", "`Host: rig`", 1),
            "Host: must appear exactly once",
        ),
        (
            "missing Budget",
            SCOPED_TASK.replacen(&format!("Budget: {BASE_BUDGET}\n"), "", 1),
            "Budget: must appear exactly once",
        ),
    ];
    for (name, text, needle) in cases {
        let problems = check_plan("TASK-1", &text);
        assert!(
            problems.join(" | ").contains(needle),
            "{name}: expected {needle:?} in {problems:?}"
        );
    }
}

#[test]
fn budget_numeric_boundaries_preserve_legacy_and_avoid_overflow() {
    for (key, old) in [
        ("children", "children=4"),
        ("reviews", "reviews=2"),
        ("corrections", "corrections=1"),
        ("turns", "turns=20"),
        ("minutes", "minutes=30"),
    ] {
        let budget = BASE_BUDGET.replacen(old, &format!("{key}=0"), 1);
        let problems = check_plan("TASK-1", &with_budget(SCOPED_TASK, &budget));
        assert!(
            problems
                .join(" | ")
                .contains(&format!("Budget {key} must be a positive integer")),
            "zero {key}: {problems:?}"
        );
    }
    for invalid in ["-1", "+1", "1.0", "", " 4"] {
        let budget = BASE_BUDGET.replacen("children=4", &format!("children={invalid}"), 1);
        let problems = check_plan("TASK-1", &with_budget(SCOPED_TASK, &budget));
        assert!(
            problems
                .join(" | ")
                .contains("Budget children must be a positive integer"),
            "invalid children {invalid:?}: {problems:?}"
        );
    }
    let relationship = BASE_BUDGET.replacen("children=4", "children=2", 1);
    assert!(
        check_plan("TASK-1", &with_budget(SCOPED_TASK, &relationship))
            .join(" | ")
            .contains("children must be at least reviews plus corrections")
    );

    let huge = "999999999999999999999999999999";
    let legacy = VALID_TASK_PLAN.replace("turns=50", &format!("turns={huge}"));
    assert!(
        check_plan("TASK-1", &legacy).is_empty(),
        "legacy huge turns stay valid: {:?}",
        check_plan("TASK-1", &legacy)
    );
    let huge_budget = format!(
        "mode=standard, children={huge}, reviews=2, corrections=1, turns={huge}, minutes={huge}"
    );
    assert!(
        check_plan("TASK-1", &with_budget(SCOPED_TASK, &huge_budget)).is_empty(),
        "arbitrary-size positive Budget values: {:?}",
        check_plan("TASK-1", &with_budget(SCOPED_TASK, &huge_budget))
    );
    let leading_zeroes = "mode=standard, children=0004, reviews=0002, corrections=0001, turns=00020, minutes=00030";
    assert!(
        check_plan("TASK-1", &with_budget(SCOPED_TASK, leading_zeroes)).is_empty(),
        "leading zeroes retain their numeric value: {:?}",
        check_plan("TASK-1", &with_budget(SCOPED_TASK, leading_zeroes))
    );

    let graph_line = "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=20";
    let two_units = SCOPED_TASK.replacen(
        graph_line,
        "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=18446744073709551615\nG | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=1",
        1,
    );
    let capped = with_budget(
        &two_units,
        "mode=standard, children=4, reviews=2, corrections=1, turns=18446744073709551615, minutes=30",
    );
    let problems = check_plan("TASK-1", &capped);
    assert!(
        problems
            .join(" | ")
            .contains("graph turns 18446744073709551616 exceed Budget turns 18446744073709551615"),
        "huge graph sum: {problems:?}"
    );

    for alias in [
        "/src/cli.rs",
        "../src/cli.rs",
        "./src/cli.rs",
        "src//cli.rs",
        "src/../src/cli.rs",
        "src/cli.rs/",
    ] {
        let standard = SCOPED_TASK.replace("src/a.rs", alias);
        assert!(
            check_plan("TASK-1", &standard).is_empty(),
            "standard mode keeps legacy path {alias:?}: {:?}",
            check_plan("TASK-1", &standard)
        );
    }
}

#[test]
fn focused_budget_limits_fail_before_sensitive_loading() {
    let focused = "mode=focused, children=4, reviews=2, corrections=1, turns=20, minutes=30";
    for (name, budget, needle) in [
        (
            "children",
            focused.replacen("children=4", "children=5", 1),
            "focused children=5 exceeds 4",
        ),
        (
            "reviews",
            focused.replacen("reviews=2", "reviews=3", 1),
            "focused reviews must be 2",
        ),
        (
            "corrections",
            focused.replacen("corrections=1", "corrections=2", 1),
            "focused corrections=2 exceeds 1",
        ),
        (
            "turns",
            focused.replacen("turns=20", "turns=41", 1),
            "focused turns=41 exceeds 40",
        ),
        (
            "minutes",
            focused.replacen("minutes=30", "minutes=31", 1),
            "focused minutes=31 exceeds 30",
        ),
    ] {
        let problems = check_plan("TASK-1", &with_budget(SCOPED_TASK, &budget));
        assert!(
            problems.join(" | ").contains(needle),
            "{name}: expected {needle:?} in {problems:?}"
        );
    }
    let graph_line = "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=20";
    let two_units = SCOPED_TASK.replacen(
        graph_line,
        "F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=10\nG | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=10",
        1,
    );
    let problems = check_plan("TASK-1", &with_budget(&two_units, focused));
    assert!(
        problems
            .join(" | ")
            .contains("focused mode requires exactly one graph unit"),
        "focused unit count: {problems:?}"
    );
}

#[test]
fn scope_lock_flag_and_prelock_correction_guards() {
    let plan = vec![rec_ts("plan", None, "2026-01-01T00:00:00Z")];
    let lock = MarkRequest {
        lock_scope: true,
        ..with_status(req("plan-review"), "ok")
    };
    assert!(validate_mark(&plan, &lock).is_ok(), "valid lock request");
    for (name, request) in [
        (
            "wrong phase",
            MarkRequest {
                lock_scope: true,
                ..req("plan")
            },
        ),
        (
            "wrong status",
            MarkRequest {
                lock_scope: true,
                ..with_status(req("plan-review"), "fail")
            },
        ),
        (
            "resume combination",
            MarkRequest {
                lock_scope: true,
                resume: true,
                ..with_status(req("plan-review"), "ok")
            },
        ),
        (
            "terminal combination",
            MarkRequest {
                lock_scope: true,
                terminal: true,
                ..with_status(req("plan-review"), "ok")
            },
        ),
        (
            "skip combination",
            MarkRequest {
                lock_scope: true,
                ..with_skip(with_status(req("plan-review"), "ok"), "review")
            },
        ),
    ] {
        let error = validate_mark(&plan, &request).expect_err(name);
        assert!(error.contains("--lock-scope"), "{name}: {error}");
    }
    verify_err(
        validate_mark(
            &plan,
            &MarkRequest {
                resume: true,
                ..req("build")
            },
        ),
        "--resume and --terminal require a schema-2 scope lock",
    );
    verify_err(
        validate_mark(
            &plan,
            &MarkRequest {
                terminal: true,
                ..req("stop")
            },
        ),
        "--resume and --terminal require a schema-2 scope lock",
    );

    let two_prelock_fails = vec![
        rec_ts("plan", None, "2026-01-01T00:00:00Z"),
        rec_ts("plan-review", Some("fail"), "2026-01-02T00:00:00Z"),
        rec_ts("plan", None, "2026-01-03T00:00:00Z"),
        rec_ts("plan-review", Some("fail"), "2026-01-04T00:00:00Z"),
        rec_ts("plan", None, "2026-01-05T00:00:00Z"),
    ];
    verify_err(
        validate_mark(&two_prelock_fails, &lock),
        "global correction budget exhausted (2/2)",
    );
    let one_prelock_fail = vec![
        rec_ts("plan", None, "2026-01-01T00:00:00Z"),
        rec_ts("plan-review", Some("fail"), "2026-01-02T00:00:00Z"),
        rec_ts("plan", None, "2026-01-03T00:00:00Z"),
        scoped_mark("plan-review", Some("ok"), "2026-01-04T00:00:00Z"),
        scoped_mark("build", Some("fail"), "2026-01-05T00:00:00Z"),
    ];
    let payload = next_state(&one_prelock_fail, "TASK-1").expect("prelock correction count");
    assert_eq!(payload.state, "stopped");
    assert!(
        payload.reason.contains("global correction budget exhausted (2/2)"),
        "{payload:?}"
    );
}

#[test]
fn locked_fail_returns_skips_and_post_lock_plan_guards() {
    let locked = locked_history();
    verify_err(
        validate_mark(&locked, &with_status(req("plan-review"), "fail")),
        "post-lock plan defects require `mark stop --terminal`",
    );
    verify_err(
        validate_mark(&locked, &with_skip(req("build"), "plan-review")),
        "--skip is disabled after scope lock",
    );
    verify_err(
        validate_mark(
            &locked,
            &MarkRequest {
                resume: true,
                ..req("build")
            },
        ),
        "--resume requires a generic stop",
    );
    verify_err(
        validate_mark(
            &locked,
            &MarkRequest {
                terminal: true,
                ..req("build")
            },
        ),
        "--terminal requires a stop mark",
    );
    verify_err(
        validate_mark(
            &locked,
            &MarkRequest {
                resume: true,
                ..req("stop")
            },
        ),
        "stop accepts neither --skip nor --resume",
    );
    verify_err(
        validate_mark(&locked, &with_skip(req("stop"), "review")),
        "stop accepts neither --skip nor --resume",
    );
    assert!(validate_mark(&locked, &req("stop")).is_ok());
    assert!(
        validate_mark(
            &locked,
            &MarkRequest {
                terminal: true,
                ..req("stop")
            },
        )
        .is_ok()
    );

    let mut build_fail = locked.clone();
    build_fail.push(scoped_mark("build", Some("fail"), "2026-01-03T00:00:00Z"));
    verify_err(
        validate_mark(&build_fail, &req("review")),
        "not an owning-node return after failed build",
    );
    assert!(validate_mark(&build_fail, &req("build")).is_ok());

    let mut review_fail = locked.clone();
    review_fail.push(scoped_mark("build", None, "2026-01-03T00:00:00Z"));
    review_fail.push(scoped_mark("review", Some("fail"), "2026-01-04T00:00:00Z"));
    verify_err(
        validate_mark(&review_fail, &req("verify")),
        "not an owning-node return after failed review",
    );
    assert!(validate_mark(&review_fail, &req("build")).is_ok());

    let mut verify_fail = locked;
    verify_fail.push(scoped_mark("build", None, "2026-01-03T00:00:00Z"));
    verify_fail.push(scoped_mark("review", None, "2026-01-04T00:00:00Z"));
    verify_fail.push(scoped_mark("verify", Some("fail"), "2026-01-05T00:00:00Z"));
    for phase in ["plan", "review", "verify", "commit"] {
        verify_err(
            validate_mark(&verify_fail, &req(phase)),
            "not an owning-node return after failed verify",
        );
    }
    assert!(validate_mark(&verify_fail, &req("build")).is_ok());
}

#[test]
fn locked_stop_resume_cap_and_commit_guards() {
    let mut stopped = locked_history();
    stopped.push(scoped_stop(false, "2026-01-03T00:00:00Z"));
    verify_err(
        validate_mark(&stopped, &req("build")),
        "scope-locked stop requires explicit --resume",
    );
    verify_err(
        validate_mark(
            &stopped,
            &MarkRequest {
                resume: true,
                ..req("build")
            },
        ),
        "--resume requires a note",
    );
    for note in [
        "",
        "Owner resume:",
        "Owner resume:   ",
        "owner resume: fixture",
        "fixture",
    ] {
        verify_err(
            validate_mark(&stopped, &resume_request("build", note)),
            "--resume requires a note of the form 'Owner resume: <reason>'",
        );
    }
    verify_err(
        validate_mark(&stopped, &resume_request("review", "Owner resume: fixture")),
        "resume must mark the pending phase",
    );
    assert!(
        validate_mark(&stopped, &resume_request("build", "Owner resume: fixture")).is_ok(),
        "valid explicit resume"
    );

    let mut terminal = locked_history();
    terminal.push(scoped_stop(true, "2026-01-03T00:00:00Z"));
    verify_err(
        validate_mark(&terminal, &resume_request("build", "Owner resume: fixture")),
        "terminal stop cannot resume",
    );

    let mut capped = locked_history();
    capped.push(scoped_mark("build", Some("fail"), "2026-01-03T00:00:00Z"));
    capped.push(scoped_mark("build", None, "2026-01-04T00:00:00Z"));
    capped.push(scoped_mark("review", Some("fail"), "2026-01-05T00:00:00Z"));
    verify_err(
        validate_mark(&capped, &req("build")),
        "global correction budget exhausted (2/2)",
    );
    capped.push(scoped_stop(false, "2026-01-06T00:00:00Z"));
    verify_err(
        validate_mark(&capped, &resume_request("build", "Owner resume: fixture")),
        "global correction budget exhausted (2/2)",
    );

    let mut committed = locked_history();
    committed.push(scoped_mark("build", None, "2026-01-03T00:00:00Z"));
    committed.push(scoped_mark("review", None, "2026-01-04T00:00:00Z"));
    committed.push(scoped_mark("verify", None, "2026-01-05T00:00:00Z"));
    committed.push(scoped_mark("commit", None, "2026-01-06T00:00:00Z"));
    verify_err(validate_mark(&committed, &req("stop")), "commit is terminal");
    verify_err(
        validate_mark(&committed, &resume_request("build", "Owner resume: fixture")),
        "commit is terminal",
    );
}

#[test]
fn next_payload_optional_field_presence_matrix_and_legacy_bytes() {
    fn presence(payload: rig::workflow::NextPayload) -> Vec<&'static str> {
        let value = serde_json::to_value(payload).expect("payload json");
        let object = value.as_object().expect("payload object");
        ["scoped", "corrections", "resume", "terminal"]
            .into_iter()
            .filter(|key| object.contains_key(*key))
            .collect()
    }

    let legacy = next_state(&[], "TASK-1").expect("legacy initial next");
    assert_eq!(
        serde_json::to_string(&legacy).expect("legacy payload bytes"),
        "{\"task\":\"TASK-1\",\"state\":\"next\",\"step\":1,\"phase\":\"plan\",\"title\":\"Write the plan\",\"mark\":\"plan\",\"failed\":false,\"branches\":[],\"reason\":\"\",\"note\":\"\",\"problems\":[]}"
    );
    assert!(presence(legacy).is_empty());

    let locked = locked_history();
    assert!(presence(next_state(&locked, "TASK-1").expect("locked next")).is_empty());

    let mut failed = locked.clone();
    failed.push(scoped_mark("build", Some("fail"), "2026-01-03T00:00:00Z"));
    assert_eq!(
        presence(next_state(&failed, "TASK-1").expect("failed next")),
        vec!["scoped", "corrections"]
    );

    let mut generic = locked.clone();
    generic.push(scoped_stop(false, "2026-01-03T00:00:00Z"));
    assert_eq!(
        presence(next_state(&generic, "TASK-1").expect("generic stop")),
        vec!["scoped", "resume"]
    );
    let mut terminal = locked.clone();
    terminal.push(scoped_stop(true, "2026-01-03T00:00:00Z"));
    assert_eq!(
        presence(next_state(&terminal, "TASK-1").expect("terminal stop")),
        vec!["terminal"]
    );

    let mut failed_generic = failed.clone();
    failed_generic.push(scoped_stop(false, "2026-01-04T00:00:00Z"));
    assert_eq!(
        presence(next_state(&failed_generic, "TASK-1").expect("failed generic stop")),
        vec!["scoped", "corrections", "resume"]
    );
    let mut failed_terminal = failed.clone();
    failed_terminal.push(scoped_stop(true, "2026-01-04T00:00:00Z"));
    assert_eq!(
        presence(next_state(&failed_terminal, "TASK-1").expect("failed terminal stop")),
        vec!["scoped", "corrections", "terminal"]
    );

    let mut capped = failed;
    capped.push(scoped_mark("build", None, "2026-01-04T00:00:00Z"));
    capped.push(scoped_mark("review", Some("fail"), "2026-01-05T00:00:00Z"));
    assert!(presence(next_state(&capped, "TASK-1").expect("capped next")).is_empty());

    let mut committed = locked;
    committed.push(scoped_mark("build", None, "2026-01-03T00:00:00Z"));
    committed.push(scoped_mark("review", None, "2026-01-04T00:00:00Z"));
    committed.push(scoped_mark("verify", None, "2026-01-05T00:00:00Z"));
    committed.push(scoped_mark("commit", None, "2026-01-06T00:00:00Z"));
    let done = next_state(&committed, "TASK-1").expect("committed next");
    assert_eq!(done.state, "done");
    assert!(presence(done).is_empty());
}
