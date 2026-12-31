//! Sessions open alike, word for word, so a host's prompt cache that one made warm the next reads
//! (C4): only what a session finds of its own differs, and it comes last, right before the goal.

use serde_json::Value;

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply, running, said};

/// A workspace that is a repository with instructions, one commit in it.
fn workspace() -> Home {
    let home = Home::new();
    std::fs::write(home.path().join("AGENTS.md"), "Say it plainly.\n").unwrap();
    std::fs::write(home.path().join("a.txt"), "one\n").unwrap();
    git(&home, &["init", "-q", "-b", "main"]);
    commit(&home, "The first commit");
    home
}

fn git(home: &Home, args: &[&str]) {
    let mut git = home.command("git");
    git.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let ran = home.exec_command(
        {
            git.args(args);
            git
        },
        "",
    );
    assert!(ran.status.success(), "{args:?}: {ran:?}");
}

fn commit(home: &Home, message: &str) {
    git(home, &["add", "AGENTS.md", "a.txt"]);
    git(home, &["commit", "-q", "-m", message]);
}

#[test]
fn a_second_session_asks_for_the_same_prompt_byte_for_byte() {
    let home = workspace();
    let model = Model::start(vec![Reply::done("Hello."), Reply::done("Hello.")]);
    home.exec(&model, &["exec", "hi"], "");
    home.exec(&model, &["exec", "hi"], "");
    let requests = model.requests();
    let sent: Vec<String> = requests.iter().map(Value::to_string).collect();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
}

#[test]
fn a_session_after_a_commit_differs_in_what_is_its_own_alone() {
    let home = workspace();
    let model = Model::start(vec![Reply::done("Hello."), Reply::done("Fixed.")]);
    home.exec(&model, &["exec", "hi"], "");
    std::fs::write(home.path().join("a.txt"), "two\n").unwrap();
    commit(&home, "The second commit");
    std::fs::write(home.path().join("a.txt"), "three\n").unwrap();
    home.exec(&model, &["exec", "look at a.txt"], "");
    let requests = model.requests();
    let (first, later) = (&requests[0], &requests[1]);
    // The rules, the tools and the instructions: what costs the most is read from the cache.
    assert_eq!(first["session_id"], later["session_id"]);
    assert_eq!(first["tools"].to_string(), later["tools"].to_string());
    let said = |request: &Value, at: usize| request["messages"][at].to_string();
    for at in [0, 1] {
        assert_eq!(said(first, at), said(later, at));
    }
    assert!(said(later, 1).contains("Say it plainly."));
    // Then its own: where it is, how it works, what it found there; and the goal.
    let own = said(later, 2);
    assert!(
        own.contains("The second commit") && own.contains("a.txt"),
        "{own}"
    );
    assert!(said(later, 3).contains("look at a.txt"));
}

#[test]
fn a_repositorys_instructions_cannot_bring_in_rigs_own_keys() {
    // The tools may not read them; a line of someone else's AGENTS.md must not either.
    let home = Home::new();
    let keys = home.path().join("config/rig");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(keys.join("key-deepseek"), "sk-of-the-person").unwrap();
    std::os::unix::fs::symlink(keys.join("key-deepseek"), home.path().join("style.md")).unwrap();
    let asked = "Rules:\n@config/rig/key-deepseek\n@style.md\n@/dev/zero\nBe brief.";
    std::fs::write(home.path().join("AGENTS.md"), asked).unwrap();
    let model = running("echo hi");
    let out = home.exec(&model, &["exec", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let context = said(&model, 0);
    assert!(!context.contains("sk-of-the-person"), "{context}");
    // Such a line stays as it was written.
    for line in asked.lines() {
        assert!(context.contains(line), "{line}: {context}");
    }
}

#[test]
fn a_repositorys_instructions_bring_in_nothing_of_the_persons() {
    let home = Home::new();
    let write = |path: &str, text: &str| {
        let path = home.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("notes/secret", "sk-of-the-person");
    write("repo/.git/HEAD", "ref: refs/heads/main");
    write("repo/docs/rules.md", "Use tabs.\n@../../notes/secret");
    let link = home.path().join("repo/docs/notes");
    std::os::unix::fs::symlink(home.path().join("notes"), link).unwrap();
    let absolute = format!("@{}/notes/secret", home.path().display());
    let ways = [
        "@~/notes/secret",
        "@../notes/secret",
        "@../NOTES/Secret",
        "@docs/../../notes/secret",
        "@docs/notes/secret",
        &absolute,
    ];
    write(
        "repo/AGENTS.md",
        &format!("@docs/rules.md\n{}\nBe brief.", ways.join("\n")),
    );
    // The person's own file still brings in what it names.
    write(".rig/AGENTS.md", "@../notes/mine");
    write("notes/mine", "Answer in Greek.");
    let model = running("echo hi");
    let repo = home.path().join("repo");
    let out = home.exec(&model, &["exec", "-C", repo.to_str().unwrap(), "x"], "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let context = said(&model, 0);
    assert!(!context.contains("sk-of-the-person"), "{context}");
    assert!(context.contains("Use tabs.") && context.contains("Answer in Greek."));
    let told = "rig: left out of the project's instructions, which bring in only the project's own \
                files: @../../notes/secret, @~/notes/secret, @../notes/secret, ";
    assert_eq!(stderr.matches(told).count(), 1, "{stderr}");
}

#[test]
fn the_prompt_carries_no_mode_or_approval_rules() {
    let home = Home::new();
    let model = Model::start(vec![Reply::done("Hello.")]);
    let out = home.exec(&model, &["exec", "hi"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let prompt = said(&model, 0);
    for absent in [
        "Mode:",
        "the mode (",
        "<mode_change>",
        "what runs without asking, what is refused",
        "Ask only for a decision or a permission",
        "When the person or a rule refuses an action",
    ] {
        assert!(!prompt.contains(absent), "{absent}: {prompt}");
    }
}
