//! Tests of deterministic spec skeleton creation.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{fill, init, new_file, safe_title, utc_date};
use crate::spec::layout::{code, next_number, spec_dir};
use crate::spec::templates::{ARCHITECTURE, DECISION, INDEX, RESEARCH, TASK};

struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let outer =
            std::env::temp_dir().join(format!("rig-init-{tag}-{}-{nanos}", std::process::id()));
        let path = outer.join("rig");
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap_or(&self.0));
    }
}

fn write(path: &std::path::Path, text: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

#[test]
fn safe_title_keeps_only_filename_characters() {
    assert_eq!(safe_title("Fix the parser!"), "Fix-the-parser");
    assert_eq!(safe_title("  a/b:c  "), "a-b-c");
    assert_eq!(safe_title("!!!"), "spec");
}

#[test]
fn fill_substitutes_only_the_derived_values() {
    assert_eq!(
        fill(
            "<CODE>-<n> <Title> <date>",
            "RIG",
            8,
            "New-Spec",
            "2026-12-31T00:00:00Z"
        ),
        "RIG-8 New-Spec 2026-12-31T00:00:00Z"
    );
    assert_eq!(
        fill(
            "<n> <Title> <date>",
            "RIG",
            8,
            "New-Spec",
            "2026-12-31T00:00:00Z"
        ),
        "8 New-Spec 2026-12-31T00:00:00Z"
    );
}

#[test]
fn init_creates_the_skeleton_with_the_derived_number() {
    let dir = Temp::new("skeleton");
    write(
        &spec_dir(&dir.0).join("tasks/RIG-7 - Old.md"),
        "---\nid: RIG-7\n---\n",
    );
    let created = init(dir.0.as_path(), "First Spec").unwrap();
    let spec = spec_dir(&dir.0);
    assert!(spec.join("tasks").is_dir());
    assert!(spec.join("decisions").is_dir());
    assert!(spec.join("research").is_dir());
    assert_eq!(created.len(), 3);
    assert!(created.contains(&spec.join("INDEX.md")));
    assert!(created.contains(&spec.join("ARCHITECTURE.md")));
    let task = spec.join("tasks/RIG-8 - First-Spec.md");
    assert!(created.contains(&task), "created {created:?}");
    assert_eq!(
        std::fs::read_to_string(&task).unwrap(),
        fill(TASK, "RIG", 8, "First-Spec", &utc_date())
    );
    assert_eq!(next_number(dir.0.as_path()), 9);
}

#[test]
fn init_never_overwrites_an_existing_file() {
    let dir = Temp::new("existing");
    let index = spec_dir(&dir.0).join("INDEX.md");
    write(&index, "owner's words");
    let err = init(dir.0.as_path(), "First Spec").unwrap_err();
    assert!(err.contains("INDEX.md"), "{err}");
    assert_eq!(std::fs::read_to_string(&index).unwrap(), "owner's words");
}

#[cfg(unix)]
#[test]
fn init_refuses_a_symlink_in_the_path() {
    use std::os::unix::fs::symlink;

    let dir = Temp::new("link");
    let other = dir.0.join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    symlink(&other, spec_dir(&dir.0)).unwrap();
    assert!(init(dir.0.as_path(), "First Spec").is_err());
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
}

#[test]
fn init_writes_the_index_and_architecture_templates() {
    let dir = Temp::new("templates");
    init(dir.0.as_path(), "Goal").unwrap();
    let spec = spec_dir(&dir.0);
    let date = utc_date();
    assert_eq!(
        std::fs::read_to_string(spec.join("INDEX.md")).unwrap(),
        fill(INDEX, "RIG", 1, "Goal", &date)
    );
    assert_eq!(
        std::fs::read_to_string(spec.join("ARCHITECTURE.md")).unwrap(),
        fill(ARCHITECTURE, "RIG", 1, "Goal", &date)
    );
}

#[test]
fn init_uses_the_projects_name_for_the_task_code() {
    let dir = Temp::new("flowdown");
    let root = dir.0.join("flowdown");
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(code(&root), "FLOW");
    init(&root, "First Spec").unwrap();
    let spec = spec_dir(&root);
    let task = spec.join("tasks/FLOW-1 - First-Spec.md");
    assert!(task.is_file());
    assert_eq!(
        std::fs::read_to_string(&task).unwrap(),
        fill(TASK, "FLOW", 1, "First-Spec", &utc_date())
    );
    let index = std::fs::read_to_string(spec.join("INDEX.md")).unwrap();
    assert!(index.contains("- FLOW-1 | <title> | <status>"), "{index}");
    assert!(index.contains("- id: FLOW-1"), "{index}");
}

#[test]
fn init_does_not_duplicate_a_legacy_task_number() {
    let dir = Temp::new("legacy-number");
    let root = dir.0.join("flowdown");
    std::fs::create_dir_all(&root).unwrap();
    write(
        &spec_dir(&root).join("tasks/TASK-7 - Old.md"),
        "---\nid: TASK-7\ntitle: Old\n---\n",
    );
    init(&root, "First Spec").unwrap();
    assert!(
        spec_dir(&root)
            .join("tasks/FLOW-8 - First-Spec.md")
            .is_file()
    );
    assert_eq!(next_number(&root), 9);
}

#[test]
fn init_is_atomic_when_a_target_already_exists() {
    let dir = Temp::new("atomic");
    let arch = spec_dir(&dir.0).join("ARCHITECTURE.md");
    write(&arch, "owner's architecture");
    assert!(init(dir.0.as_path(), "First Spec").is_err());
    assert_eq!(
        std::fs::read_to_string(&arch).unwrap(),
        "owner's architecture"
    );
    assert!(!spec_dir(&dir.0).join("INDEX.md").exists());
    assert!(!spec_dir(&dir.0).join("tasks").exists());
}

#[test]
fn new_file_creates_decision_and_research_from_their_templates() {
    let dir = Temp::new("new-file");
    init(dir.0.as_path(), "Goal").unwrap();
    let spec = spec_dir(&dir.0);
    let number = next_number(dir.0.as_path());
    let decided = new_file(dir.0.as_path(), "decision", "One writer").unwrap();
    assert_eq!(
        decided,
        spec.join("decisions")
            .join(format!("{number} - One-writer.md"))
    );
    let text = std::fs::read_to_string(&decided).unwrap();
    let date = text
        .lines()
        .find_map(|line| line.strip_prefix("date: "))
        .unwrap();
    assert_eq!(date.len(), 20, "date must be an ISO-8601 timestamp");
    assert!(date.ends_with('Z'), "{date}");
    assert_eq!(text, fill(DECISION, "RIG", number, "One-writer", date));
    assert_eq!(
        crate::spec::templates::headings(&text),
        crate::spec::templates::headings(DECISION)
    );
    let studied = new_file(dir.0.as_path(), "research", "Sandbox-options").unwrap();
    assert_eq!(
        studied,
        spec.join("research")
            .join(format!("{} - Sandbox-options.md", number + 1))
    );
    let text = std::fs::read_to_string(&studied).unwrap();
    assert!(text.starts_with(&format!(
        "---\nid: RESEARCH-{}\ntitle: Sandbox-options\nstatus: Open\n---\n",
        number + 1
    )));
    assert_eq!(
        crate::spec::templates::headings(&text),
        crate::spec::templates::headings(RESEARCH)
    );
}

#[test]
fn new_file_refuses_unknown_kinds_and_uninitialized_projects() {
    let dir = Temp::new("new-refuse");
    assert!(new_file(dir.0.as_path(), "decision", "One writer").is_err());
    init(dir.0.as_path(), "Goal").unwrap();
    assert!(new_file(dir.0.as_path(), "task", "Another").is_err());
    assert!(
        !spec_dir(&dir.0)
            .join("decisions")
            .read_dir()
            .is_ok_and(|d| d.count() > 0)
    );
}

#[test]
fn new_file_never_overwrites_an_existing_decision_or_research_file() {
    let dir = Temp::new("new-overwrite");
    init(dir.0.as_path(), "Goal").unwrap();
    let decision = new_file(dir.0.as_path(), "decision", "One writer").unwrap();
    write(&decision, "owner's decision");
    let another = new_file(dir.0.as_path(), "decision", "One writer").unwrap();
    assert_ne!(decision, another);
    assert_eq!(
        std::fs::read_to_string(&decision).unwrap(),
        "owner's decision"
    );

    let research = new_file(dir.0.as_path(), "research", "Sandbox").unwrap();
    write(&research, "owner's research");
    let another = new_file(dir.0.as_path(), "research", "Sandbox").unwrap();
    assert_ne!(research, another);
    assert_eq!(
        std::fs::read_to_string(&research).unwrap(),
        "owner's research"
    );
}

#[cfg(unix)]
#[test]
fn new_file_refuses_symlinks_in_the_path_and_marker() {
    use std::os::unix::fs::symlink;

    let dir = Temp::new("new-link");
    init(dir.0.as_path(), "Goal").unwrap();
    let spec = spec_dir(&dir.0);
    let other = dir.0.join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::remove_dir(spec.join("decisions")).unwrap();
    symlink(&other, spec.join("decisions")).unwrap();
    let err = new_file(dir.0.as_path(), "decision", "One writer").unwrap_err();
    assert!(err.contains("link"), "{err}");
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);

    std::fs::remove_file(spec.join("decisions")).unwrap();
    std::fs::create_dir_all(spec.join("decisions")).unwrap();
    let target = dir.0.join("external.md");
    write(&target, "external");
    std::fs::remove_file(spec.join("ARCHITECTURE.md")).unwrap();
    symlink(&target, spec.join("ARCHITECTURE.md")).unwrap();
    let err = new_file(dir.0.as_path(), "decision", "One writer").unwrap_err();
    assert!(err.contains("not initialized"), "{err}");
}
