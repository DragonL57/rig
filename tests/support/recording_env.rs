use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use rig::env::{Environment, ExecOutcome};
use rig::error::Result;
use rig::message::{Action, EnvOutput, ObservationDetail};

pub struct RecordingEnv {
    outcomes: Mutex<VecDeque<ExecOutcome>>,
    pub actions: Arc<Mutex<Vec<Action>>>,
}

impl RecordingEnv {
    pub fn new(outcomes: Vec<ExecOutcome>) -> Self {
        RecordingEnv {
            outcomes: Mutex::new(outcomes.into()),
            actions: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Environment for RecordingEnv {
    fn execute(&self, action: &Action, _remaining: Option<Duration>) -> Result<ExecOutcome> {
        self.actions.lock().unwrap().push(action.clone());
        Ok(self
            .outcomes
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(ExecOutcome::Completed(EnvOutput {
                output: String::new(),
                offload_path: None,
                detail: ObservationDetail::Bash { returncode: 0, exception_info: String::new() },
            })))
    }

    fn serialize_info(&self) -> Value {
        json!({"type": "recording"})
    }
}
