#[path = "support/fake_launcher.rs"]
mod fake_launcher;
#[path = "support/fixture_harness.rs"]
mod fixture_harness;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use fake_launcher::FakeLauncher;
use fixture_harness::fixture_harness;
use rig::config::Limits;
use rig::harness::AllowedSubagents;
use rig::message::{AgentRequest, Message, SessionSnapshot};
use rig::subagent::{
    AgentStatus, ChildOutcome, GetOutcome, Redactor, SpawnSpec, SteerOutcome, SubagentControl,
    SubagentManager, WaitAllOutcome,
};

impl FakeLauncher {
    fn with_outcomes(mut self, outcomes: Vec<ChildOutcome>) -> Self {
        self.outcomes = Mutex::new(outcomes.into());
        self
    }

    fn with_error(mut self, message: &str) -> Self {
        self.error = Mutex::new(Some(message.to_string()));
        self
    }

    fn with_hook(mut self, hook: impl Fn(&rig::subagent::LaunchRequest, &Arc<SubagentManager>) + Send + Sync + 'static) -> Self {
        self.hook = Mutex::new(Some(Arc::new(hook)));
        self
    }

    fn controls(&self) -> Vec<Arc<SubagentControl>> {
        self.controls.lock().unwrap().clone()
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-subagent-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn redactor() -> Redactor {
    Arc::new(|text: &str| text.replace("sk-secret", "<redacted>"))
}

fn request(role: &str) -> AgentRequest {
    AgentRequest {
        prompt: "do the work".to_string(),
        description: "work item".to_string(),
        subagent_type: role.to_string(),
        name: None,
        model: None,
        max_turns: None,
        run_in_background: true,
        resume: None,
        inherit_context: false,
    }
}

fn spec(root: &Path, role: &str) -> SpawnSpec {
    SpawnSpec {
        parent_depth: 0,
        parent_allowed: AllowedSubagents::All,
        parent_model: "parent-model".to_string(),
        parent_limits: Limits::default(),
        parent_messages: Vec::new(),
        request: request(role),
        remaining_wall: Some(Duration::from_secs(60)),
        remaining_cost_usd: None,
        task_id: "TASK-2".to_string(),
        cwd: root.to_path_buf(),
        harness_home: fixture_harness(root),
    }
}

fn make_manager(root: &Path, launcher: Arc<FakeLauncher>, max_background: usize, max_depth: u32) -> Arc<SubagentManager> {
    SubagentManager::new(
        root.join("run"),
        launcher,
        max_background,
        max_depth,
        redactor(),
    )
}

fn wait_finished(manager: &SubagentManager, agent_ref: &str) -> GetOutcome {
    manager.get_result(agent_ref, true, false, Some(Instant::now() + Duration::from_secs(5)))
}

#[test]
fn background_spawn_returns_immediately_and_runs_on_worker() {
    let root = temp_dir("bg");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "child done", 2, 0.5));
    let manager = make_manager(&root, launcher.clone(), 2, 2);
    let handle = manager.spawn_background(spec(&root, "implementer")).expect("spawn");
    assert!(handle.background);
    assert_eq!(handle.role, "implementer");
    assert!(handle.agent_id.starts_with("implementer-"));
    let outcome = wait_finished(&manager, &handle.agent_id);
    let GetOutcome::Finished(record) = outcome else { panic!("expected finished, got {outcome:?}") };
    assert_eq!(record.exit_status.as_deref(), Some("Submitted"));
    assert_eq!(record.submission.as_deref(), Some("child done"));
    assert_eq!(record.steps, 2);
    assert_eq!(record.cost_usd, 0.5);
    assert!(record.trajectory.is_some());
    let result_path = root.join("run").join("subagents").join(&handle.agent_id).join("result.json");
    let result: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&result_path).expect("result.json")).expect("json");
    assert_eq!(result["agent_id"], handle.agent_id);
    assert_eq!(result["exit_status"], "Submitted");
    assert_eq!(result["submission"], "child done");
    assert_eq!(result["steps"], 2);
    assert_eq!(result["cost_usd"], 0.5);
    assert!(result["trajectory"].is_string());
    assert_eq!(launcher.requests().len(), 1);
    manager.shutdown_workers();
}

#[test]
fn worker_pool_bounds_background_concurrency_and_queues_fifo() {
    let root = temp_dir("fifo");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    let first = manager.spawn_background(spec(&root, "implementer")).expect("first");
    let second = manager.spawn_background(spec(&root, "implementer")).expect("second");
    assert_eq!(first.status, AgentStatus::Running);
    assert_eq!(second.status, AgentStatus::Queued);
    let pending = manager.get_result(&second.agent_id, false, false, None);
    assert!(matches!(pending, GetOutcome::Pending { status: AgentStatus::Queued, .. }), "pending: {pending:?}");
    assert!(manager.has_pending_work());
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    assert_eq!(wait_finished(&manager, &first.agent_id).status(), AgentStatus::Finished);
    assert_eq!(wait_finished(&manager, &second.agent_id).status(), AgentStatus::Finished);
    let requests = launcher.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].agent_id, first.agent_id);
    assert_eq!(requests[1].agent_id, second.agent_id);
    manager.shutdown_workers();
}

trait OutcomeStatus {
    fn status(&self) -> AgentStatus;
}

impl OutcomeStatus for GetOutcome {
    fn status(&self) -> AgentStatus {
        match self {
            GetOutcome::Finished(record) => record.status,
            GetOutcome::Pending { status, .. } => *status,
            GetOutcome::Error { message } => panic!("unexpected error: {message}"),
        }
    }
}

#[test]
fn queue_full_rejects_before_allocating() {
    let root = temp_dir("queue-full");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = make_manager(&root, launcher, 1, 2);
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(manager.spawn_background(spec(&root, "implementer")).expect("spawn within cap").agent_id);
    }
    let error = manager.spawn_background(spec(&root, "implementer")).expect_err("queue full");
    assert!(error.to_string().contains("queue full"), "error: {error}");
    let dir = root.join("run").join("subagents");
    let count = std::fs::read_dir(&dir).expect("subagents dir").count();
    assert_eq!(count, ids.len(), "rejected spawn creates no directory");
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    for id in ids {
        assert_eq!(wait_finished(&manager, &id).status(), AgentStatus::Finished);
    }
    manager.shutdown_workers();
}

#[test]
fn foreground_blocks_registers_stores_and_returns_accounting() {
    let root = temp_dir("fg");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "fg result", 3, 0.25));
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    let outcome = manager.run_foreground(spec(&root, "implementer")).expect("foreground");
    assert_eq!(outcome.record.exit_status.as_deref(), Some("Submitted"));
    assert_eq!(outcome.record.submission.as_deref(), Some("fg result"));
    assert_eq!(outcome.accounting.steps, 3);
    assert_eq!(outcome.accounting.cost_usd, 0.25);
    assert_eq!(outcome.record.agent_id, outcome.accounting.agent_id);
    assert!(!manager.has_pending_work(), "foreground results never trigger the gate");
    let drain = manager.drain_notifications();
    assert!(drain.notifications.is_empty());
    assert!(drain.accounting.is_empty());
    let result_path = root.join("run").join("subagents").join(&outcome.record.agent_id).join("result.json");
    assert!(result_path.is_file());
    let fetched = manager.get_result(&outcome.record.agent_id, false, false, None);
    assert!(matches!(fetched, GetOutcome::Finished(_)));
    manager.shutdown_workers();
}

#[test]
fn role_model_and_turn_precedence_is_resolved_in_launch_request() {
    let root = temp_dir("precedence");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    let mut pinned = spec(&root, "model-pinned");
    pinned.request.model = Some("call-model".to_string());
    pinned.request.max_turns = Some(9);
    let outcome = manager.run_foreground(pinned).expect("pinned");
    assert_eq!(outcome.record.role, "model-pinned");
    let mut explicit = spec(&root, "implementer");
    explicit.request.model = Some("call-model".to_string());
    explicit.request.max_turns = Some(9);
    manager.run_foreground(explicit).expect("explicit");
    let mut plain = spec(&root, "plain");
    plain.request.model = Some("call-model".to_string());
    plain.request.max_turns = Some(9);
    manager.run_foreground(plain).expect("plain");
    let fallback = spec(&root, "plain");
    manager.run_foreground(fallback).expect("fallback");
    let mut lower = spec(&root, "implementer");
    lower.request.max_turns = Some(3);
    manager.run_foreground(lower).expect("lower");
    let requests = launcher.requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[0].model, "pinned-model", "role model wins over call model");
    assert_eq!(requests[0].max_turns, 9, "call max_turns applies when role has no explicit max_turns");
    assert_eq!(requests[1].model, "call-model");
    assert_eq!(requests[1].max_turns, 7, "above-ceiling request clamps to the explicit role max_turns");
    assert_eq!(requests[2].model, "call-model");
    assert_eq!(requests[2].max_turns, 9);
    assert_eq!(requests[3].model, "parent-model");
    assert_eq!(requests[3].max_turns, 20, "role default max_turns is 20");
    assert_eq!(requests[4].max_turns, 3, "a lower request takes effect under the explicit ceiling");
    assert_eq!(requests[0].limits.max_steps, 9);
    assert_eq!(requests[1].limits.max_steps, 7);
    assert_eq!(requests[3].limits.max_steps, 20);
    assert_eq!(requests[4].limits.max_steps, 3);
    manager.shutdown_workers();
}

#[test]
fn validation_errors_happen_before_id_and_directory_allocation() {
    let root = temp_dir("validation");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = make_manager(&root, launcher, 1, 2);
    let mut cases = Vec::new();
    let mut unknown = spec(&root, "missing-role");
    unknown.request.subagent_type = "missing-role".to_string();
    cases.push(unknown);
    let mut disallowed = spec(&root, "implementer");
    disallowed.parent_allowed = AllowedSubagents::None;
    cases.push(disallowed);
    let mut list_disallowed = spec(&root, "implementer");
    let mut allowed = std::collections::BTreeSet::new();
    allowed.insert("plain".to_string());
    list_disallowed.parent_allowed = AllowedSubagents::List(allowed);
    cases.push(list_disallowed);
    let mut deep = spec(&root, "implementer");
    deep.parent_depth = 2;
    cases.push(deep);
    let mut bad_name = spec(&root, "implementer");
    bad_name.request.name = Some("bad name!".to_string());
    cases.push(bad_name);
    let mut no_wall = spec(&root, "implementer");
    no_wall.remaining_wall = Some(Duration::ZERO);
    cases.push(no_wall);
    for case in cases {
        let error = manager.run_foreground(case).expect_err("must reject");
        assert!(!error.to_string().is_empty());
    }
    let mut named = spec(&root, "implementer");
    named.request.name = Some("worker".to_string());
    manager.run_foreground(named).expect("named");
    let mut duplicate = spec(&root, "implementer");
    duplicate.request.name = Some("worker".to_string());
    let error = manager.run_foreground(duplicate).expect_err("duplicate name");
    assert!(error.to_string().contains("already in use"), "error: {error}");
    let dir = root.join("run").join("subagents");
    let count = std::fs::read_dir(&dir).expect("subagents dir").count();
    assert_eq!(count, 1, "only the accepted spawn created a directory");
    manager.shutdown_workers();
}

#[test]
fn get_result_supports_id_name_pending_wait_timeout_and_verbose() {
    let root = temp_dir("get");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = make_manager(&root, launcher, 1, 2);
    let mut named = spec(&root, "implementer");
    named.request.name = Some("worker".to_string());
    let handle = manager.spawn_background(named).expect("spawn");
    let by_name = manager.get_result("worker", false, false, None);
    assert!(matches!(by_name, GetOutcome::Pending { .. }), "by name: {by_name:?}");
    let timeout = manager.get_result(&handle.agent_id, true, false, Some(Instant::now() + Duration::from_millis(30)));
    match timeout {
        GetOutcome::Error { message } => assert!(message.contains("wait timed out"), "message: {message}"),
        other => panic!("expected timeout, got {other:?}"),
    }
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    let finished = manager.get_result("worker", true, true, Some(Instant::now() + Duration::from_secs(5)));
    let GetOutcome::Finished(record) = finished else { panic!("expected finished, got {finished:?}") };
    assert!(record.messages.is_some(), "verbose includes messages");
    let unknown = manager.get_result("nobody", false, false, None);
    match unknown {
        GetOutcome::Error { message } => assert!(message.contains("unknown subagent"), "message: {message}"),
        other => panic!("expected unknown error, got {other:?}"),
    }
    manager.shutdown_workers();
}

#[test]
fn steer_delivers_to_queued_and_running_and_rejects_finished_or_unknown() {
    let root = temp_dir("steer");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    let first = manager.spawn_background(spec(&root, "implementer")).expect("first");
    let second = manager.spawn_background(spec(&root, "implementer")).expect("second");
    assert_eq!(manager.steer(&first.agent_id, "hurry sk-secret"), SteerOutcome::Steered);
    assert_eq!(manager.steer(&second.agent_id, "queued steer"), SteerOutcome::Steered);
    let controls = launcher.controls();
    assert_eq!(controls.len(), 1, "only the running child has launched");
    assert_eq!(controls[0].take_steering(), vec!["hurry <redacted>".to_string()]);
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    assert_eq!(wait_finished(&manager, &first.agent_id).status(), AgentStatus::Finished);
    assert_eq!(wait_finished(&manager, &second.agent_id).status(), AgentStatus::Finished);
    let controls = launcher.controls();
    assert_eq!(controls.len(), 2);
    assert_eq!(controls[1].take_steering(), vec!["queued steer".to_string()]);
    assert!(matches!(manager.steer(&first.agent_id, "late"), SteerOutcome::Rejected { .. }));
    assert!(matches!(manager.steer("nobody", "late"), SteerOutcome::Rejected { .. }));
    manager.shutdown_workers();
}

#[test]
fn resume_continues_finished_session_and_rejects_invalid_states() {
    let root = temp_dir("resume");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    let mut first = spec(&root, "implementer");
    first.request.name = Some("worker".to_string());
    let outcome = manager.run_foreground(first).expect("first");
    let agent_id = outcome.record.agent_id.clone();
    let mut resume = spec(&root, "implementer");
    resume.request.resume = Some(agent_id.clone());
    resume.request.name = Some("worker".to_string());
    resume.request.max_turns = Some(4);
    let resumed = manager.run_foreground(resume).expect("resume");
    assert_eq!(resumed.record.agent_id, agent_id, "resume keeps the same id");
    assert_eq!(resumed.record.name.as_deref(), Some("worker"));
    let requests = launcher.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].agent_id, agent_id);
    assert_eq!(requests[1].max_turns, 4, "a lower request budget takes effect on resume under the explicit ceiling");
    assert!(requests[1].resume_state.is_some(), "resume carries the stored session");

    let mut unknown = spec(&root, "implementer");
    unknown.request.resume = Some("nobody".to_string());
    assert!(manager.run_foreground(unknown).is_err());
    let mut mismatch = spec(&root, "plain");
    mismatch.request.resume = Some(agent_id.clone());
    assert!(manager.run_foreground(mismatch).is_err());
    let mut inherit = spec(&root, "implementer");
    inherit.request.resume = Some(agent_id.clone());
    inherit.request.inherit_context = true;
    assert!(manager.run_foreground(inherit).is_err());
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher2 = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager2 = make_manager(&root.join("other"), launcher2, 1, 2);
    let running = manager2.spawn_background(spec(&root.join("other"), "implementer")).expect("running");
    let mut resume_running = spec(&root.join("other"), "implementer");
    resume_running.request.resume = Some(running.agent_id.clone());
    assert!(manager2.run_foreground(resume_running).is_err());
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    assert_eq!(wait_finished(&manager2, &running.agent_id).status(), AgentStatus::Finished);
    manager.shutdown_workers();
    manager2.shutdown_workers();
}

#[test]
fn resume_before_delivery_accounts_each_launch_once() {
    let root = temp_dir("resume-accounting");
    let launcher = Arc::new(FakeLauncher::new().with_outcomes(vec![
        ChildOutcome {
            exit_status: "Submitted".into(),
            submission: "first".into(),
            steps: 2,
            cost_usd: 0.4,
            trajectory: None,
            session: SessionSnapshot::default(),
        },
        ChildOutcome {
            exit_status: "Submitted".into(),
            submission: "second".into(),
            steps: 3,
            cost_usd: 0.6,
            trajectory: None,
            session: SessionSnapshot::default(),
        },
    ]));
    let manager = make_manager(&root, launcher, 1, 2);
    let handle = manager.spawn_background(spec(&root, "implementer")).expect("spawn");
    assert_eq!(wait_finished(&manager, &handle.agent_id).status(), AgentStatus::Finished);
    assert!(manager.has_pending_work(), "finished background result is undelivered");
    let mut resume = spec(&root, "implementer");
    resume.request.resume = Some(handle.agent_id.clone());
    let resumed = manager.run_foreground(resume).expect("resume before drain");
    assert_eq!(resumed.accounting.cost_usd, 1.0, "foreground resume returns all unaccounted deltas once");
    assert_eq!(resumed.accounting.steps, 5);
    assert_eq!(resumed.record.cost_usd, 1.0, "record total is cumulative");
    assert_eq!(resumed.record.steps, 5);
    let drain = manager.drain_notifications();
    assert!(drain.notifications.is_empty(), "foreground resume delivered the record inline");
    assert!(drain.accounting.is_empty(), "all deltas were accounted by the foreground resume");
    let second = manager.drain_notifications();
    assert!(second.notifications.is_empty());
    assert!(second.accounting.is_empty());
    manager.shutdown_workers();
}

#[test]
fn cancelled_queued_and_running_records_write_results_and_accounting() {
    let root = temp_dir("cancel");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = make_manager(&root, launcher, 1, 2);
    let running = manager.spawn_background(spec(&root, "implementer")).expect("running");
    let queued = manager.spawn_background(spec(&root, "implementer")).expect("queued");
    assert_eq!(running.status, AgentStatus::Running);
    assert_eq!(queued.status, AgentStatus::Queued);
    let cancel_manager = Arc::clone(&manager);
    let canceller = std::thread::spawn(move || cancel_manager.cancel_all_and_join());
    std::thread::sleep(Duration::from_millis(30));
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    let accounting = canceller.join().expect("cancel thread");
    assert_eq!(accounting.len(), 1, "the running child reports its unaccounted delta");
    assert_eq!(accounting[0].agent_id, running.agent_id);
    assert_eq!(accounting[0].steps, 1);
    assert_eq!(accounting[0].cost_usd, 0.0);
    let queued_record = match manager.get_result(&queued.agent_id, false, false, None) {
        GetOutcome::Finished(record) => record,
        other => panic!("queued record: {other:?}"),
    };
    assert_eq!(queued_record.exit_status.as_deref(), Some("Cancelled"));
    assert_eq!(queued_record.trajectory, None);
    let queued_result: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("run").join("subagents").join(&queued.agent_id).join("result.json")).expect("queued result"),
    )
    .expect("json");
    assert_eq!(queued_result["exit_status"], "Cancelled");
    assert!(queued_result["trajectory"].is_null());
    let running_record = match manager.get_result(&running.agent_id, false, false, None) {
        GetOutcome::Finished(record) => record,
        other => panic!("running record: {other:?}"),
    };
    assert_eq!(running_record.exit_status.as_deref(), Some("Cancelled"));
    assert!(running_record.trajectory.is_some());
    manager.shutdown_workers();
}

#[test]
fn notifications_redact_and_wait_all_reports_timeout() {
    let root = temp_dir("notify");
    let launcher = Arc::new(FakeLauncher::returning("Submitted", "result sk-secret", 2, 0.3));
    let manager = make_manager(&root, launcher, 1, 2);
    let handle = manager.spawn_background(spec(&root, "implementer")).expect("spawn");
    assert_eq!(wait_finished(&manager, &handle.agent_id).status(), AgentStatus::Finished);
    assert!(manager.has_pending_work());
    let drain = manager.drain_notifications();
    assert_eq!(drain.notifications.len(), 1);
    assert_eq!(drain.notifications[0].submission, "result <redacted>");
    assert_eq!(drain.accounting.len(), 1);
    assert_eq!(drain.accounting[0].cost_usd, 0.3);
    assert!(!manager.has_pending_work());
    let result_text = std::fs::read_to_string(root.join("run").join("subagents").join(&handle.agent_id).join("result.json")).expect("result");
    assert!(!result_text.contains("sk-secret"), "result.json redacts the secret: {result_text}");
    assert!(result_text.contains("<redacted>"));

    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager2 = make_manager(&root.join("other"), launcher, 1, 2);
    let _handle = manager2.spawn_background(spec(&root.join("other"), "implementer")).expect("spawn");
    assert_eq!(manager2.wait_all(Some(Instant::now() + Duration::from_millis(20))), WaitAllOutcome::TimedOut);
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    assert_eq!(manager2.wait_all(Some(Instant::now() + Duration::from_secs(5))), WaitAllOutcome::Finished);
    manager.shutdown_workers();
    manager2.shutdown_workers();
}

#[test]
fn nested_foreground_spawn_does_not_deadlock_and_workers_join() {
    let root = temp_dir("nested");
    let hook_root = root.clone();
    let launcher = Arc::new(FakeLauncher::new().with_hook(move |request, manager| {
        if request.role.name == "implementer" && request.depth == 1 {
            let nested = SpawnSpec {
                parent_depth: 1,
                parent_allowed: AllowedSubagents::All,
                parent_model: "parent-model".to_string(),
                parent_limits: Limits::default(),
                parent_messages: Vec::new(),
                request: AgentRequest {
                    prompt: "nested".to_string(),
                    description: "nested work".to_string(),
                    subagent_type: "plain".to_string(),
                    name: None,
                    model: None,
                    max_turns: None,
                    run_in_background: true,
                    resume: None,
                    inherit_context: false,
                },
                remaining_wall: Some(Duration::from_secs(60)),
                remaining_cost_usd: None,
                task_id: "TASK-2".to_string(),
                cwd: hook_root.clone(),
                harness_home: fixture_harness(&hook_root),
            };
            let handle = manager.spawn_background(nested).expect("nested spawn");
            let outcome = manager.get_result(&handle.agent_id, true, false, Some(Instant::now() + Duration::from_secs(5)));
            assert!(matches!(outcome, GetOutcome::Finished(_)), "nested outcome: {outcome:?}");
        }
    }));
    let manager = make_manager(&root, launcher, 2, 2);
    let outcome = manager.run_foreground(spec(&root, "implementer")).expect("foreground");
    assert_eq!(outcome.record.exit_status.as_deref(), Some("Submitted"));
    manager.shutdown_workers();
}

#[test]
fn inherit_context_redacts_parent_messages() {
    let root = temp_dir("inherit");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    let mut inherit = spec(&root, "implementer");
    inherit.request.inherit_context = true;
    let parent: Message = serde_json::from_value(json!({
        "role": "assistant",
        "content": "parent reply sk-secret",
        "reasoning_content": "parent reasoning sk-secret"
    }))
    .expect("parent message");
    inherit.parent_messages = vec![Message::user("parent secret sk-secret"), parent];
    manager.run_foreground(inherit).expect("inherit");
    let requests = launcher.requests();
    assert_eq!(requests[0].parent_messages.len(), 2);
    assert_eq!(requests[0].parent_messages[0].content.as_deref(), Some("parent secret <redacted>"));
    let parent = serde_json::to_value(&requests[0].parent_messages[1]).expect("parent json");
    assert_eq!(parent["content"], "parent reply <redacted>");
    assert_eq!(parent["reasoning_content"], "parent reasoning <redacted>");
    assert!(!parent.to_string().contains("sk-secret"));
    assert_eq!(requests[0].depth, 1);
    assert_eq!(requests[0].prompt, "do the work");
    assert_eq!(requests[0].task_id, "TASK-2");
    assert_eq!(requests[0].cwd, root);
    assert!(requests[0].harness_home.ends_with("harness"));
    manager.shutdown_workers();
}

#[test]
fn spawn_errors_are_returned_and_launcher_error_marks_record() {
    let root = temp_dir("errors");
    let launcher = Arc::new(FakeLauncher::new().with_error("launcher boom sk-secret"));
    let manager = make_manager(&root, launcher, 1, 2);
    let error = manager.run_foreground(spec(&root, "implementer")).expect_err("launcher error");
    assert!(error.to_string().contains("launcher boom"));
    let records = std::fs::read_dir(root.join("run").join("subagents")).expect("dir");
    let mut found = false;
    for entry in records {
        let path = entry.unwrap().path().join("result.json");
        if path.is_file() {
            let text = std::fs::read_to_string(&path).expect("result");
            assert!(!text.contains("sk-secret"), "error result redacts secret: {text}");
            let value: serde_json::Value = serde_json::from_str(&text).expect("json");
            assert_eq!(value["exit_status"], "Error");
            found = true;
        }
    }
    assert!(found, "error record writes result.json");
    manager.shutdown_workers();
}

#[test]
fn background_handle_is_running_when_a_worker_is_free_and_queued_when_busy() {
    let root = temp_dir("handle-status");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let launcher = Arc::new(FakeLauncher::new().with_gate(gate.clone()));
    let manager = make_manager(&root, launcher, 1, 2);
    let first = manager.spawn_background(spec(&root, "implementer")).expect("first");
    let second = manager.spawn_background(spec(&root, "implementer")).expect("second");
    assert_eq!(first.status, AgentStatus::Running);
    assert_eq!(second.status, AgentStatus::Queued);
    {
        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
    assert_eq!(wait_finished(&manager, &first.agent_id).status(), AgentStatus::Finished);
    assert_eq!(wait_finished(&manager, &second.agent_id).status(), AgentStatus::Finished);
    manager.shutdown_workers();
}

#[test]
fn result_json_contains_expected_fields_and_redacts_description() {
    let root = temp_dir("result-fields");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = make_manager(&root, launcher, 1, 2);
    let mut item = spec(&root, "implementer");
    item.request.description = "desc sk-secret".to_string();
    item.request.name = Some("named".to_string());
    let outcome = manager.run_foreground(item).expect("foreground");
    let path = root.join("run").join("subagents").join(&outcome.record.agent_id).join("result.json");
    let value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("result")).expect("json");
    for key in ["agent_id", "name", "role", "description", "exit_status", "submission", "steps", "cost_usd", "trajectory"] {
        assert!(value.get(key).is_some(), "missing key {key}: {value}");
    }
    assert_eq!(value["description"], "desc <redacted>");
    assert_eq!(value["name"], "named");
    assert_eq!(value["role"], "implementer");
    assert_eq!(value["steps"], 1);
    assert_eq!(value["cost_usd"], 0.0);
    manager.shutdown_workers();
}

#[test]
fn explicit_max_turns_ceiling_bounds_requests_without_touching_model_pins() {
    let root = temp_dir("ceiling");
    let launcher = Arc::new(FakeLauncher::new());
    let manager = make_manager(&root, launcher.clone(), 1, 2);
    // The implementer fixture card declares max_turns: 7 explicitly.
    for (request_turns, expected) in [(None, 7), (Some(3), 3), (Some(7), 7), (Some(99), 7)] {
        let mut item = spec(&root, "implementer");
        item.request.max_turns = request_turns;
        manager.run_foreground(item).expect("spawn");
        let requests = launcher.requests();
        let last = requests.last().expect("request");
        assert_eq!(last.max_turns, expected, "request {request_turns:?}");
        assert_eq!(last.limits.max_steps, expected, "request {request_turns:?} limits");
    }
    let mut plain = spec(&root, "plain");
    plain.request.max_turns = Some(30);
    manager.run_foreground(plain).expect("plain raise");
    let mut pinned = spec(&root, "model-pinned");
    pinned.request.model = Some("call-model".to_string());
    pinned.request.max_turns = Some(2);
    manager.run_foreground(pinned).expect("pinned");
    let requests = launcher.requests();
    assert_eq!(
        requests[4].max_turns, 30,
        "non-explicit role keeps the request raise path"
    );
    assert_eq!(requests[5].model, "pinned-model", "owner model pin unchanged");
    assert_eq!(
        requests[5].max_turns, 2,
        "non-explicit pinned role keeps the request budget"
    );
    manager.shutdown_workers();
}
