//! Tests of `rig spec`, with a temporary project each.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cli::{SpecArgs, SpecCommand, SpecKind};
use crate::exit;

use super::run_at;

struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "rig-command-spec-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let path = base.join("rig");
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn init_writes_the_skeleton_and_validate_reports_its_unfilled_placeholders() {
    let dir = Temp::new("init");
    let init = SpecArgs {
        cd: None,
        command: SpecCommand::Init {
            title: "Build a queue".into(),
        },
    };
    assert_eq!(run_at(&init, &dir.0), Ok(exit::OK));
    assert!(dir.0.join("spec/ARCHITECTURE.md").is_file());
    assert!(dir.0.join("spec/tasks/RIG-1 - Build-a-queue.md").is_file());
    let validate = SpecArgs {
        cd: None,
        command: SpecCommand::Validate,
    };
    assert_eq!(run_at(&validate, &dir.0), Ok(exit::FAILED));
}

#[test]
fn init_refuses_to_overwrite_an_existing_spec() {
    let dir = Temp::new("overwrite");
    let init = SpecArgs {
        cd: None,
        command: SpecCommand::Init {
            title: "First".into(),
        },
    };
    assert_eq!(run_at(&init, &dir.0), Ok(exit::OK));
    let second = SpecArgs {
        cd: None,
        command: SpecCommand::Init {
            title: "Second".into(),
        },
    };
    assert!(run_at(&second, &dir.0).is_err());
}

#[test]
fn new_writes_a_numbered_decision_from_its_template() {
    let dir = Temp::new("new");
    let init = SpecArgs {
        cd: None,
        command: SpecCommand::Init {
            title: "Build a queue".into(),
        },
    };
    assert_eq!(run_at(&init, &dir.0), Ok(exit::OK));
    let new = SpecArgs {
        cd: None,
        command: SpecCommand::New {
            kind: SpecKind::Decision,
            title: "One writer".into(),
        },
    };
    assert_eq!(run_at(&new, &dir.0), Ok(exit::OK));
    let written = std::fs::read_to_string(dir.0.join("spec/decisions/2 - One-writer.md")).unwrap();
    assert!(written.contains("id: DECISION-2"), "{written}");
    assert!(written.contains("## Alternatives"), "{written}");
}

#[test]
fn run_honours_the_cd_option() {
    let dir = Temp::new("cd");
    let args = SpecArgs {
        cd: Some(dir.0.clone()),
        command: SpecCommand::Init {
            title: "Build a queue".into(),
        },
    };
    assert_eq!(crate::commands::spec::run(&args), Ok(exit::OK));
    assert!(dir.0.join("spec/ARCHITECTURE.md").is_file());
}
