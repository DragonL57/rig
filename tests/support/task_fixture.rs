use std::path::{Path, PathBuf};

pub const VALID_TASK_PLAN: &str = r#"## Implementation Plan

1. Do the work.

Done when: `cargo test` passes.

### Graph

```rig-graph
F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=50
A | files=src/b.rs | waits=F | check=cargo test | isolation=shared | turns=50
```

Fan-out: F first; A after F in one message.
"#;

pub const SCOPED_TASK: &str = r#"---
id: TASK-1
title: Scoped fixture
status: In Progress
---

## Description

Scoped fixture task.

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 First criterion.
- [x] #2 Second criterion.
<!-- AC:END -->

## Implementation Plan
<!-- SECTION:PLAN:BEGIN -->
```text
Goal: Fixture scope lock.
Scope: Validate schema-2 behavior.
Requirements: AC1-AC2.
Files: src/a.rs.
Units and waits: F turns=20 waits=none.
Routed playbooks: workflow.
Defaults: standard mode.
Out of scope: none.
Risks: none.
Checks: cargo test.
Host: rig
Budget: mode=standard, children=4, reviews=2, corrections=1, turns=20, minutes=30
```

### Graph

```rig-graph
F | files=src/a.rs | waits=none | check=cargo test | isolation=shared | turns=20
```

Fan-out: one unit, because shared fixture.

Done when: `cargo test` passes.
<!-- SECTION:PLAN:END -->
"#;

pub fn write_scoped_task(cwd: &Path) -> PathBuf {
    write_task_text(cwd, "TASK-1", SCOPED_TASK)
}

pub fn write_task_text(cwd: &Path, id: &str, text: &str) -> PathBuf {
    let path = cwd
        .join("backlog")
        .join("tasks")
        .join(format!("task-{} - scoped.md", id.trim_start_matches("TASK-")));
    let text = text.replacen("id: TASK-1", &format!("id: {id}"), 1);
    write_task_file(&path, &text);
    path
}

pub fn write_task(cwd: &Path, id: &str, plan_body: &str) -> PathBuf {
    let path = cwd
        .join("backlog")
        .join("tasks")
        .join(format!("task-{} - demo.md", id.trim_start_matches("TASK-")));
    let text = format!("---\nid: {id}\ntitle: demo\nstatus: In Progress\n---\n\n## Description\n\nDemo task.\n\n{plan_body}");
    write_task_file(&path, &text);
    path
}

fn write_task_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent dir");
    }
    std::fs::write(path, content).expect("write file");
}
