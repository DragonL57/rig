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
