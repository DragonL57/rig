//! What model and reasoning level a run starts with: the choice saved with `/login` or `/model`
//! inherits into new sessions, while explicit flags and one-task runs keep their own precedence.

use serde_json::{Value, json};

use crate::common::home::{Home, output, text};
use crate::common::model::Model;

/// The choice saved with `/login`: OpenRouter's Claude Haiku at high reasoning.
fn saved() -> Value {
    json!({
        "provider": "openrouter",
        "model": "anthropic/claude-haiku-5.5",
        "reasoning": "high"
    })
}

/// The requests `doctor` sent to check the agent model, not its decision-model `/systemone`
/// request (which reaches the same scripted server, in an order that may change).
fn agent_requests(model: &Model) -> Vec<Value> {
    model
        .requests()
        .into_iter()
        .filter(|request| {
            request["messages"]
                .to_string()
                .contains("Reply with the word ready.")
        })
        .collect()
}

#[test]
fn a_saved_choice_wins_over_all_three_ambient_model_variables() {
    let home = Home::new();
    home.with_settings(&saved());
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["doctor"]);
    command
        .env("RIG_PROVIDER", "deepseek")
        .env("RIG_MODEL", "deepseek/deepseek-v4.1-flash")
        .env("RIG_REASONING", "low");
    let out = output(&mut command);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stdout));
    let requests = agent_requests(&model);
    assert!(!requests.is_empty(), "no agent request reached the model");
    let first = &requests[0];
    assert_eq!(first["model"], "anthropic/claude-haiku-5.5");
    assert_eq!(first["reasoning"]["effort"], "high");
    // OpenRouter's own wire shape: the saved provider, not the ambient `deepseek` one.
    assert_eq!(first["usage"]["include"], true, "{first}");
    assert!(first.get("session_id").is_some(), "{first}");
}

#[test]
fn an_ambient_reasoning_level_does_not_reset_the_saved_level() {
    let home = Home::new();
    home.with_settings(&saved());
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["doctor"]);
    command.env("RIG_REASONING", "off");
    let out = output(&mut command);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stdout));
    let requests = agent_requests(&model);
    assert!(!requests.is_empty(), "no agent request reached the model");
    assert_eq!(
        requests[0]["reasoning"]["effort"], "high",
        "{}",
        requests[0]
    );
}

#[test]
fn an_explicit_model_flag_still_overrides_the_saved_choice() {
    let home = Home::new();
    home.with_settings(&saved());
    let model = Model::start(vec![]);
    let mut command = home.with_model(
        &model,
        &["doctor", "--model", "deepseek/deepseek-v4.1-flash"],
    );
    // An ambient provider does not redirect an explicit `-m`: it resolves against the saved
    // provider, whose wire shape still carries the model.
    command.env("RIG_PROVIDER", "deepseek");
    let out = output(&mut command);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stdout));
    let requests = agent_requests(&model);
    assert!(!requests.is_empty(), "no agent request reached the model");
    assert_eq!(requests[0]["model"], "deepseek/deepseek-v4.1-flash");
    assert_eq!(requests[0]["usage"]["include"], true, "{}", requests[0]);
}

#[test]
fn an_ambient_model_variable_is_used_when_nothing_is_saved() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["doctor"]);
    command.env("RIG_MODEL", "deepseek/deepseek-v4.1-flash");
    let out = output(&mut command);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stdout));
    let requests = agent_requests(&model);
    assert!(!requests.is_empty(), "no agent request reached the model");
    assert_eq!(requests[0]["model"], "deepseek/deepseek-v4.1-flash");
}

#[test]
fn an_ambient_model_variable_still_sets_a_one_task_run() {
    let home = Home::new();
    home.with_settings(&saved());
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["exec", "hi"]);
    command.env("RIG_MODEL", "deepseek/deepseek-v4.1-flash");
    let out = home.exec_command(command, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(model.requests()[0]["model"], "deepseek/deepseek-v4.1-flash");
}

#[test]
fn an_ambient_model_variable_still_sets_a_print_run() {
    let home = Home::new();
    home.with_settings(&saved());
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["-p", "hi"]);
    command.env("RIG_MODEL", "deepseek/deepseek-v4.1-flash");
    let out = home.exec_command(command, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(model.requests()[0]["model"], "deepseek/deepseek-v4.1-flash");
}
