//! The slash commands at the prompt.

use std::os::unix::fs::PermissionsExt as _;

use super::{LONG, until_file};
use crate::common::home::Home;
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
fn slash_down_enter_opens_model_which_applies_the_one_chosen() {
    // The bug a person hit: "/" alone, Down to a command, Enter said "unknown command /".
    // `/model` is the second command offered: Down marks it, Enter opens its picker.
    let model = Model::start(vec![Reply::done("Hi.")]);
    let mut term = Term::start(&model, &[]);
    term.press("/");
    term.wait_for("/model", LONG);
    term.press(key::DOWN).press(key::ENTER);
    let screen = term.wait_for("• Model", LONG);
    assert!(!screen.contains("unknown command"), "{screen}");
    assert!(screen.contains("OpenRouter"), "{screen}");
    assert!(screen.contains("❯"), "a model is marked:\n{screen}");
    // Choose by id so catalog updates cannot move the current model under the cursor.
    term.type_text("openai/gpt-6.3-astra");
    term.wait_for("GPT-6.3 Astra", LONG);
    term.press(key::ENTER);
    // One Enter confirms both the model and its inline reasoning level.
    term.wait_for("Now openrouter", LONG);
    term.type_text("hello").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    let used = model.requests()[0]["model"].as_str().unwrap().to_string();
    assert_eq!(used, "openai/gpt-6.3-astra");
    let settings = std::fs::read_to_string(term.file("../config/rig/settings.json")).unwrap();
    assert!(settings.contains(&used), "{used} is not in {settings}");
}

#[test]
fn the_header_names_the_model_model_switched_to() {
    // The bug a person saw: after /model the header line still named the model the session
    // started with. A switch prints the header again, with the model now in use.
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("/model").press(key::ENTER);
    term.wait_for("• Model", LONG);
    term.press(key::DOWN).press(key::ENTER);
    let screen = term.wait_for("Now openrouter · ", LONG);
    let chosen = screen
        .lines()
        .find_map(|line| line.trim().strip_prefix("Now openrouter · "))
        .and_then(|rest| rest.split(' ').next())
        .unwrap()
        .to_string();
    term.wait_for(&format!("· openrouter · {chosen} ·"), LONG);
}

#[test]
fn a_session_inherits_the_saved_model_over_an_ambient_model_variable() {
    // The bug a person hit: an agent or shell exporting `RIG_MODEL` displaced the model and
    // reasoning saved with /login, so every new session started on its model instead.
    let model = Model::start(vec![]);
    let term = Term::with_settings(
        &model,
        &[],
        &[("RIG_MODEL", "deepseek/deepseek-v4.1-flash")],
        &serde_json::json!({
            "provider": "openrouter",
            "model": "anthropic/claude-haiku-5.5",
            "reasoning": "high"
        }),
    );
    let screen = term.wait_for("· openrouter · anthropic/claude-haiku-5.5 ·", LONG);
    assert!(!screen.contains("deepseek/deepseek-v4.1-flash"), "{screen}");
}

#[test]
fn a_model_switch_names_the_settings_file_from_the_home_directory() {
    // The full path of a temporary home filled three rows of the screen; a person knows it as ~.
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("/model").press(key::ENTER);
    term.wait_for("• Model", LONG);
    term.press(key::DOWN).press(key::ENTER);
    term.wait_for("saved as the default in ~/config/rig/settings.json", LONG);
}

#[test]
fn a_model_switch_never_writes_over_settings_it_cannot_read() {
    // The person's modes, hosts and their keys are in that file: with one comma wrong in it, a
    // choice saved over it would lose them all.
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("/model").press(key::ENTER);
    term.wait_for("• Model", LONG);
    let settings = term.home().join("config/rig/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let broken = "{\"hosts\": [{\"name\": \"work\", \"key\": \"sk\"}],}";
    std::fs::write(&settings, broken).unwrap();
    term.press(key::DOWN).press(key::ENTER);
    term.wait_for("(not saved:", LONG);
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), broken);
}

#[test]
fn a_key_pasted_at_login_is_said_saved_once_and_where_from_the_home_directory() {
    // A new person's first screen read `Saved the key …; saved in …`, the path from the root.
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("/login").press(key::ENTER);
    term.wait_for("Login › Provider", LONG);
    term.press(key::ENTER);
    term.wait_for("Sign in again", LONG);
    term.press(key::DOWN).press(key::ENTER);
    term.wait_for("Paste an API key", LONG);
    term.press(key::ENTER);
    term.wait_for("paste it and press Enter", LONG);
    term.type_text("sk-or-v1-a-test-key-0123").press(key::ENTER);
    term.wait_for(
        "Saved the key sk-or-...0123 in ~/config/rig/credentials.",
        LONG,
    );
}

#[test]
fn slash_mode_offers_the_modes_the_server_says() {
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("/mode by");
    let screen = term.wait_for("bypass", LONG);
    assert!(
        screen.contains("Everything runs without asking"),
        "{screen}"
    );
}

#[test]
fn model_offers_a_provider_keyed_only_in_this_terminal() {
    let model = Model::start(vec![]);
    let key_here = [("ANTHROPIC_API_KEY", "sk-ant-test-0123456789")];
    let mut term = Term::spawn(&model, &[], &key_here);
    term.wait_for("❯", LONG);
    term.type_text("/model").press(key::ENTER);
    let screen = term.wait_for("• Model", LONG);
    assert!(screen.contains("Anthropic"), "{screen}");
}

#[test]
fn a_command_given_as_the_first_message_is_carried_out_not_sent_to_the_model() {
    // The bug: `rig "/status"` went to the model as a task.
    let model = Model::start(vec![]);
    let term = Term::start(&model, &["/status"]);
    let screen = term.wait_for("workspace  ", LONG);
    assert!(screen.contains("session    "), "{screen}");
    // The bug: the workspace and the key's file were written from the root, rows of them.
    assert!(screen.contains("workspace  ~/"), "{screen}");
    assert!(model.requests().is_empty(), "{:?}", model.requests());
}

#[test]
fn a_new_kept_for_after_the_task_says_how_to_open_a_session() {
    // The bug: `/clear` (another spelling of `/new`) kept with Tab for after the task reached
    // the session, which did nothing with it and said nothing.
    let model = Model::start(vec![
        Reply::call("bash", serde_json::json!({"command": until_file("go")})),
        Reply::done("Done."),
    ]);
    let mut term = Term::start(&model, &["-y"]);
    term.type_text("wait a little").press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    term.type_text("/clear").press(key::TAB);
    term.wait_for("⏎ /clear", LONG);
    std::fs::write(term.file("go"), "").unwrap();
    term.wait_for("/new opens a session when typed at the prompt", LONG);
}

#[test]
fn a_mistyped_command_or_mode_says_what_there_is_and_asks_the_model_nothing() {
    let model = Model::start(vec![]);
    let mut term = Term::start(&model, &[]);
    term.type_text("/frobnicate").press(key::ENTER);
    term.wait_for("unknown command /frobnicate: /help lists them", LONG);
    term.type_text("/mode planning").press(key::ENTER);
    term.wait_for("unknown mode planning: default, plan, bypass", LONG);
    // Still in the mode it was, not the nearest name.
    term.type_text("/status").press(key::ENTER);
    let screen = term.wait_for("workspace  ", LONG);
    assert!(screen.contains("mode       default"), "{screen}");
    assert!(model.requests().is_empty(), "{:?}", model.requests());
}

#[test]
fn outside_a_repository_git_is_never_run() {
    // On a Mac without the developer tools `git` is a stub that opens a window offering to install
    // them: a person in a plain folder met that window as they typed `@`.
    let tools = Home::new();
    let (git, ran) = (tools.path().join("git"), tools.path().join("ran"));
    let stub = format!("#!/bin/sh\ntouch '{}'\nexit 128\n", ran.display());
    std::fs::write(&git, stub).unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    let path = format!("{}:{path}", tools.path().display());
    let model = Model::start(vec![Reply::done("Hi.")]);
    let mut term = Term::spawn(&model, &[], &[("PATH", &path)]);
    term.wait_for("❯", LONG);
    std::fs::write(term.file("notes.md"), "").unwrap();
    term.type_text("@not");
    term.wait_for("notes.md", LONG);
    term.press(key::TAB).type_text("say hi").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    term.type_text("/diff").press(key::ENTER);
    term.wait_for("Not a git repository here", LONG);
    assert!(!ran.exists(), "git was run");
}
