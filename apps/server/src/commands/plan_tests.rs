//! Tests of `rig plan` over files the model would write.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::cli::{PlanArgs, PlanCommand};
use crate::error::Failure;
use crate::exit;

use super::run;

static FILE: AtomicU64 = AtomicU64::new(0);

fn write(text: &str) -> PathBuf {
    let n = FILE.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("rig-plan-{}-{n}.json", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_plan_with_a_missing_done_condition_is_refused_before_it_runs() {
    let file = write(
        r#"{"milestones":[{"id":"m1","goal":"migrate","steps":[
            {"id":"s1","goal":"search","tool":"bash","done":"list saved"},
            {"id":"s2","goal":"edit","tool":"apply_patch","needs":["s1"]}
        ]}]}"#,
    );
    let code = run(&PlanArgs {
        command: PlanCommand::Validate { file: file.clone() },
    })
    .unwrap();
    assert_eq!(code, exit::FAILED);
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_valid_plan_reports_ok_and_ready_steps() {
    let file = write(
        r#"{"milestones":[{"id":"m1","goal":"migrate","steps":[
            {"id":"s1","goal":"search","tool":"bash","done":"list saved"},
            {"id":"s2","goal":"edit","tool":"apply_patch","done":"tests pass","needs":["s1"]},
            {"id":"s3","goal":"other","tool":"apply_patch","done":"tests pass","needs":["s1"]}
        ]}]}"#,
    );
    assert_eq!(
        run(&PlanArgs {
            command: PlanCommand::Validate { file: file.clone() },
        })
        .unwrap(),
        exit::OK
    );
    assert_eq!(
        run(&PlanArgs {
            command: PlanCommand::Ready {
                file: file.clone(),
                done: vec!["s1".into()],
            },
        })
        .unwrap(),
        exit::OK
    );
    // `error::print` writes to the process's error output, which the test harness does not
    // capture; compute the ready ids through the same core function so the assertion can fail.
    let plan = crate::plan::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let ready: Vec<String> = crate::plan::ready(&plan, &["s1".into()])
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ready, vec!["s2", "s3"]);
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_trigger_with_an_empty_step_is_a_usage_error() {
    let file = write(
        r#"{"milestones":[{"id":"m1","goal":"migrate","steps":[
            {"id":"s1","goal":"search","tool":"bash","done":"list saved"}
        ]}]}"#,
    );
    for trigger in ["failed_twice:", "contradicted:"] {
        let result = run(&PlanArgs {
            command: PlanCommand::Replan {
                file: file.clone(),
                done: vec![],
                trigger: trigger.into(),
            },
        });
        assert!(
            matches!(result, Err(Failure::Usage(_))),
            "{trigger}: {result:?}"
        );
    }
    let _ = std::fs::remove_file(file);
}
