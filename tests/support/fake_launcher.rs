use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

use rig::error::Result;
use rig::message::SessionSnapshot;

use rig::subagent::{ChildOutcome, LaunchRequest, SubagentControl, SubagentLauncher, SubagentManager};

pub struct FakeLauncher {
    pub(crate) requests: Mutex<Vec<LaunchRequest>>,
    pub(crate) controls: Mutex<Vec<Arc<SubagentControl>>>,
    pub(crate) outcomes: Mutex<VecDeque<ChildOutcome>>,
    pub(crate) default_outcome: ChildOutcome,
    pub(crate) gate: Option<Arc<(Mutex<bool>, Condvar)>>,
    pub(crate) hook: Mutex<Option<Arc<dyn Fn(&LaunchRequest, &Arc<SubagentManager>) + Send + Sync>>>,
    pub(crate) error: Mutex<Option<String>>,
}

impl FakeLauncher {
    pub fn new() -> Self {
        FakeLauncher {
            requests: Mutex::new(Vec::new()),
            controls: Mutex::new(Vec::new()),
            outcomes: Mutex::new(VecDeque::new()),
            default_outcome: ChildOutcome {
                exit_status: "Submitted".to_string(),
                submission: "done".to_string(),
                steps: 1,
                cost_usd: 0.0,
                trajectory: None,
                session: SessionSnapshot::default(),
            },
            gate: None,
            hook: Mutex::new(None),
            error: Mutex::new(None),
        }
    }

    pub fn returning(exit_status: &str, submission: &str, steps: u32, cost_usd: f64) -> Self {
        let mut launcher = FakeLauncher::new();
        launcher.default_outcome = ChildOutcome {
            exit_status: exit_status.to_string(),
            submission: submission.to_string(),
            steps,
            cost_usd,
            trajectory: None,
            session: SessionSnapshot::default(),
        };
        launcher
    }

    pub fn with_gate(mut self, gate: Arc<(Mutex<bool>, Condvar)>) -> Self {
        self.gate = Some(gate);
        self
    }

    pub fn requests(&self) -> Vec<LaunchRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Default for FakeLauncher {
    fn default() -> Self {
        FakeLauncher::new()
    }
}

impl SubagentLauncher for FakeLauncher {
    fn launch(
        &self,
        request: LaunchRequest,
        control: Arc<SubagentControl>,
        manager: Arc<SubagentManager>,
    ) -> Result<ChildOutcome> {
        self.requests.lock().unwrap().push(request.clone());
        self.controls.lock().unwrap().push(control.clone());
        if let Some(gate) = &self.gate {
            let (lock, cv) = &**gate;
            let mut open = lock.lock().unwrap();
            while !*open {
                open = cv.wait(open).unwrap();
            }
        }
        let hook = self.hook.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook(&request, &manager);
        }
        if let Some(message) = self.error.lock().unwrap().clone() {
            return Err(rig::error::RigError::Role(message));
        }
        if control.is_cancelled() {
            let mut outcome = self.default_outcome.clone();
            outcome.exit_status = "Cancelled".to_string();
            outcome.submission = String::new();
            outcome.trajectory = Some(request.trajectory_path.display().to_string());
            return Ok(outcome);
        }
        let mut outcome = self
            .outcomes
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| self.default_outcome.clone());
        if outcome.trajectory.is_none() {
            outcome.trajectory = Some(request.trajectory_path.display().to_string());
        }
        Ok(outcome)
    }
}
