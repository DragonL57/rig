//! Modes as the person writes them: named sets of rules in `~/.config/rig/settings.json`, chosen
//! with `--mode`, replacing a built-in one of the same name, and refused when they cannot be read.

use serde_json::json;

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply, running, said};

/// A home whose settings hold `modes`.
#[expect(
    clippy::needless_pass_by_value,
    reason = "a test helper takes its arguments as the tests write them, by value"
)]
fn with_modes(modes: serde_json::Value) -> Home {
    let home = Home::new();
    let dir = home.path().join("config/rig");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("settings.json"),
        json!({ "modes": modes }).to_string(),
    )
    .unwrap();
    home
}

#[test]
fn a_mode_of_the_persons_runs_what_it_allows_and_the_model_is_told_its_rules() {
    let home = with_modes(
        json!({"review": {"allow": ["bash(echo *)"], "description": "Review with checks."}}),
    );
    let model = running("echo checked");
    let out = home.exec(&model, &["exec", "--mode", "review", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let context = said(&model, 0);
    assert!(
        context.contains("review") && context.contains("bash(echo *)"),
        "{context}"
    );
    assert!(said(&model, 1).contains("checked"));
}

#[test]
fn the_persons_mode_replaces_a_built_in_one_of_the_same_name() {
    // The built-in `plan` would run it where it changes nothing; the person's lets it change.
    let home = with_modes(json!({"plan": {"allow": ["bash(touch *)"], "deny": ["jobs"]}}));
    let model = running("touch made.txt");
    let out = home.exec(&model, &["exec", "--mode", "plan", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(home.path().join("made.txt").exists(), "{}", said(&model, 1));
}

#[test]
fn flags_add_rules_to_the_mode() {
    let home = with_modes(json!({"review": {"allow": ["bash(echo *)"]}}));
    let model = running("echo checked");
    let args = ["exec", "--mode", "review", "--deny", "bash(echo *)", "x"];
    let out = home.exec(&model, &args, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        said(&model, 1).contains("bash(echo *)"),
        "refused by the flag's rule"
    );
}

#[test]
fn an_unknown_mode_is_not_ready_and_the_modes_are_listed() {
    let home = with_modes(json!({"review": {"allow": ["bash"]}}));
    for name in ["nosuch", "autonomous"] {
        let out = home.exec(&running("echo hi"), &["exec", "--mode", name, "x"], "");
        assert_eq!(out.status.code(), Some(3), "{name}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains("default, plan, bypass, review"), "{stderr}");
    }
}

#[test]
fn a_mode_that_cannot_be_read_is_not_ready_and_says_where() {
    let home = with_modes(json!({"broken": {"allow": ["bash(echo *"]}}));
    let out = home.exec(&running("echo hi"), &["exec", "x"], "");
    assert_eq!(out.status.code(), Some(3));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("settings.json") && stderr.contains("broken"),
        "{stderr}"
    );
}

#[test]
fn settings_that_are_no_json_stop_the_run_and_say_where() {
    // One comma too many: taken as no settings, what the file denies would silently not hold.
    let home = Home::new();
    let dir = home.path().join("config/rig");
    std::fs::create_dir_all(&dir).unwrap();
    let broken = "{\"modes\": {\"default\": {\"deny\": [\"bash\"]}},\n}";
    std::fs::write(dir.join("settings.json"), broken).unwrap();
    let model = running("echo hi");
    let out = home.exec(&model, &["exec", "x"], "");
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(
        stderr.contains("settings.json") && stderr.contains("line 2"),
        "{stderr}"
    );
    assert_eq!(model.requests().len(), 0);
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
fn plan_refuses_a_file_change_and_bypass_allows_it() {
    for (mode, made) in [("plan", false), ("bypass", true)] {
        let home = Home::new();
        let model = running("echo a > a.md");
        let out = home.exec(&model, &["exec", "--mode", mode, "x"], "");
        assert_eq!(out.status.code(), Some(0), "{mode}: {}", text(&out.stderr));
        assert_eq!(home.path().join("a.md").exists(), made, "{mode}");
    }
}

#[test]
fn the_starting_mode_is_set_in_settings_and_flags_win() {
    let home = Home::new();
    home.with_settings(&json!({"mode": "bypass"}));
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command": "touch made.txt", "escalate": true}),
        ),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(home.path().join("made.txt").exists(), "{}", said(&model, 1));

    let home = Home::new();
    home.with_settings(&json!({"mode": "bypass"}));
    let model = Model::start(vec![
        Reply::call(
            "bash",
            json!({"command": "touch made.txt", "escalate": true}),
        ),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "--mode", "plan", "x"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!home.path().join("made.txt").exists());
    assert!(said(&model, 1).contains("mode plan"), "{}", said(&model, 1));
}
