use super::*;
use crate::testing::Scratch;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn each_directory_gives_its_first_file_from_the_root_down() {
    let repo = Scratch::new();
    let root = repo.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(&root.join("AGENTS.md"), "root rules");
    write(&root.join("CLAUDE.md"), "@AGENTS.md");
    write(&root.join("app/CLAUDE.md"), "app rules");
    write(&root.join("app/web/AGENTS.md"), "web rules");
    write(&root.join("app/web/AGENTS.override.md"), "web override");
    let found = project(&root.join("app/web"), &[]).found;
    let texts: Vec<&str> = found.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(texts, ["root rules", "app rules", "web override"]);
}

#[test]
fn a_line_that_is_only_an_at_path_brings_that_file_in_once() {
    let repo = Scratch::new();
    let root = repo.path();
    write(
        &root.join("CLAUDE.md"),
        "Read these:\n@docs/style.md\n@docs/style.md\n@missing.md\nand email me@example.com",
    );
    write(&root.join("docs/style.md"), "Use tabs.\n@../CLAUDE.md");
    let found = project(root, &[]).found.remove(0);
    assert_eq!(
        found.text,
        "Read these:\nUse tabs.\n@missing.md\nand email me@example.com"
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_leads_to_what_is_private_is_none_of_the_projects() {
    let repo = Scratch::new();
    let private = repo.path().join("home/rig");
    write(&private.join("key"), "sk-1");
    std::os::unix::fs::symlink(private.join("key"), repo.path().join("AGENTS.md")).unwrap();
    let read = project(repo.path(), &[private]);
    assert_eq!(read.found, []);
    assert_eq!(
        read.left,
        [tools::workspace::written(&repo.path().join("AGENTS.md"))]
    );
    // The person's own instructions may bring in what they like.
    write(&repo.path().join(".rig/AGENTS.md"), "@../home/rig/key");
    let own = personal(Some(repo.path())).unwrap();
    assert_eq!(own.text, "sk-1");
}

#[test]
fn the_persons_own_file_lives_in_the_rig_home() {
    let home = Scratch::new();
    assert_eq!(personal(Some(home.path())), None);
    write(&home.path().join(".rig/AGENTS.md"), "Answer briefly.");
    assert_eq!(personal(Some(home.path())).unwrap().text, "Answer briefly.");
}

#[test]
fn a_huge_file_is_cut_and_says_so() {
    let repo = Scratch::new();
    write(&repo.path().join("AGENTS.md"), &"x".repeat(FILE_LIMIT + 10));
    let found = project(repo.path(), &[]).found;
    assert!(
        found[0]
            .text
            .ends_with("[10 more bytes not shown: read the file for the rest]")
    );
}

fn call(name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: "c1".into(),
        name: name.into(),
        arguments,
    }
}

#[test]
fn a_command_that_reads_an_instruction_file_is_kept() {
    let output = "Exit code: 0\nWall time: 0 seconds\nOutput:\nweb rules";
    for command in ["cat app/web/AGENTS.md", "sed -n 1,200p docs/CLAUDE.md"] {
        let read = call("bash", serde_json::json!({ "command": command }));
        assert!(reads_one(&read, output), "{command}");
    }
}

#[test]
fn another_command_another_tool_or_a_larger_output_is_not() {
    let output = "Exit code: 0\nOutput:\nfn main() {}";
    let other = call("bash", serde_json::json!({"command": "cat src/main.rs"}));
    assert!(!reads_one(&other, output));
    let patch = call(
        "apply_patch",
        serde_json::json!("*** Update File: AGENTS.md"),
    );
    assert!(!reads_one(&patch, output));
    // A search of every file that names one is no instruction file.
    let search = call("bash", serde_json::json!({"command": "rg -n AGENTS.md"}));
    assert!(!reads_one(&search, &"x".repeat(FILE_LIMIT * 2)));
}

#[cfg(unix)]
#[test]
fn a_projects_file_brings_in_nothing_outside_the_repository() {
    let place = Scratch::new();
    let secret = place.path().join("secret");
    write(&secret, "sk-1");
    let repo = place.path().join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let asked = format!("@../secret\n@{}\n@link\n@docs/in.md", secret.display());
    write(&repo.join("app/AGENTS.md"), "@../../secret\n@../docs/in.md");
    write(&repo.join("AGENTS.md"), &asked);
    write(&repo.join("docs/in.md"), "Use tabs.");
    std::os::unix::fs::symlink(&secret, repo.join("link")).unwrap();
    let Project { found, left } = project(&repo.join("app"), &[]);
    let texts: Vec<&str> = found.iter().map(|f| f.text.as_str()).collect();
    let kept = format!("@../secret\n@{}\n@link\nUse tabs.", secret.display());
    assert_eq!(texts, [kept.as_str(), "@../../secret\nUse tabs."]);
    let secret = format!("@{}", secret.display());
    assert_eq!(left, ["@../secret", &secret, "@link", "@../../secret"]);
}
