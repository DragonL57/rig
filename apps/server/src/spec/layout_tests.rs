//! Tests of where a project's spec lives and how its numbered files are read.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{FILE_LIMIT, code, file_id, next_number, spec_dir};

struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let outer =
            std::env::temp_dir().join(format!("rig-spec-{tag}-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outer);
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

fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

#[test]
fn spec_dir_is_under_the_project_root() {
    let root = Path::new("/work/project");
    assert_eq!(spec_dir(root), PathBuf::from("/work/project/spec"));
}

#[test]
fn file_id_accepts_kind_prefixes_legacy_and_bare_numbers() {
    assert_eq!(
        file_id("RIG-7 - Fix parser.md", "tasks", "RIG"),
        Some(("RIG".into(), 7))
    );
    assert_eq!(
        file_id("TASK-7 - Old.md", "tasks", "RIG"),
        Some(("TASK".into(), 7))
    );
    assert_eq!(
        file_id("task-8 - Older.md", "tasks", "RIG"),
        Some(("TASK".into(), 8))
    );
    assert_eq!(
        file_id("7 - Fix parser.md", "tasks", "RIG"),
        Some(("RIG".into(), 7))
    );
    assert_eq!(
        file_id("decision-3 - One writer.md", "decisions", "RIG"),
        Some(("DECISION".into(), 3))
    );
    assert_eq!(
        file_id("4 - Cache.md", "decisions", "RIG"),
        Some(("DECISION".into(), 4))
    );
    assert_eq!(
        file_id("research-5 - Sandbox.md", "research", "RIG"),
        Some(("RESEARCH".into(), 5))
    );
    assert_eq!(
        file_id("12 - Sandbox.md", "research", "RIG"),
        Some(("RESEARCH".into(), 12))
    );
    assert_eq!(file_id("notes.md", "tasks", "RIG"), None);
    assert_eq!(file_id("TASK-7.md", "tasks", "RIG"), None);
}

#[test]
fn code_comes_from_the_projects_name_up_to_four_letters() {
    assert_eq!(code(Path::new("/work/rig")), "RIG");
    assert_eq!(code(Path::new("/work/my-cool-app")), "MYCO");
    assert_eq!(code(Path::new("/work/abcdefgh")), "ABCD");
    assert_eq!(code(Path::new("/work/!!!")), "SPEC");
}

#[test]
fn code_canonicalizes_a_relative_root() {
    let dir = Temp::new("layout-relative");
    assert_eq!(code(&dir.0.join(".")), "RIG");
}

#[test]
fn next_number_is_one_for_an_empty_project_without_git() {
    let dir = Temp::new("layout-empty");
    assert_eq!(next_number(dir.0.as_path()), 1);
}

#[test]
fn next_number_reads_filenames_and_frontmatter_ids() {
    let dir = Temp::new("layout-files");
    let spec = spec_dir(&dir.0);
    write(
        &spec.join("tasks/RIG-7 - Fix parser.md"),
        "---\nid: RIG-9\n---\n",
    );
    write(
        &spec.join("decisions/4 - Cache.md"),
        "---\nid: DECISION-4\n---\n",
    );
    write(
        &spec.join("research/12 - Sandbox.md"),
        "---\nid: RESEARCH-15\n---\n",
    );
    assert_eq!(next_number(dir.0.as_path()), 16);
}

#[test]
fn next_number_counts_legacy_task_ids() {
    let dir = Temp::new("layout-legacy");
    let root = dir.0.join("flowdown");
    std::fs::create_dir_all(&root).unwrap();
    let spec = spec_dir(&root);
    write(
        &spec.join("tasks/TASK-7 - Old.md"),
        "---\nid: TASK-9\n---\n",
    );
    write(
        &spec.join("tasks/FLOW-3 - New.md"),
        "---\nid: FLOW-3\n---\n",
    );
    assert_eq!(next_number(&root), 10);
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "test fixture builds a git repository with a direct command"
)]
fn next_number_reads_recent_git_subjects() {
    let dir = Temp::new("layout-git");
    let run = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&dir.0)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&["init", "-q"]).status.success());
    assert!(
        run(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "RIG-23 feat: something"
        ])
        .status
        .success()
    );
    assert_eq!(next_number(dir.0.as_path()), 24);
}

#[test]
fn next_number_ignores_an_oversized_file() {
    let dir = Temp::new("layout-big");
    let path = spec_dir(&dir.0).join("tasks/RIG-1 - Large.md");
    write(
        &path,
        &format!("id: RIG-98\n{}", "x".repeat(FILE_LIMIT + 1)),
    );
    assert_eq!(next_number(dir.0.as_path()), 2);
}

#[cfg(unix)]
#[test]
fn next_number_ignores_a_symlinked_spec_directory() {
    use std::os::unix::fs::symlink;

    let dir = Temp::new("layout-link");
    let other = dir.0.join("elsewhere");
    write(
        &other.join("tasks/RIG-99 - Outside.md"),
        "---\nid: RIG-99\n---\n",
    );
    symlink(&other, spec_dir(&dir.0)).unwrap();
    assert_eq!(next_number(dir.0.as_path()), 1);
}

#[test]
fn next_number_reads_crlf_frontmatter_ids() {
    let dir = Temp::new("layout-crlf");
    let path = spec_dir(&dir.0).join("tasks/RIG-7 - CRLF.md");
    write(&path, "---\r\nid: RIG-7\r\n---\r\n");
    assert_eq!(next_number(dir.0.as_path()), 8);
}
