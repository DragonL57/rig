//! Signing in through the client's own screens (ACP elicitation): an API key typed into its form,
//! and a browser sign-in whose address the client opens. Every message is held to the schema by
//! the wire check.

use serde_json::{Value, json};

use super::auth::{callback, get, with_opener};
use super::{Client, root};
use crate::common::home::Home;
use crate::common::model::Model;

/// `rig acp` with no key in its environment, its browser opener stood in for, as a v2 client
/// with `elicitation` capabilities.
fn signed_out(home: &Home, model: &Model, elicitation: &Value) -> Client {
    let mut command = home.rig(&["acp"]);
    command
        .env("PATH", with_opener(home.path()))
        .env("OPENED", home.path().join("opened"))
        .env("OPENROUTER_BASE_URL", &model.base);
    let mut agent = Client::spawn(command);
    agent.call(
        1,
        "initialize",
        json!({"protocolVersion":2,"info":{"name":"t","version":"1"},
            "capabilities":{"elicitation":elicitation}}),
    );
    agent.response(1);
    agent
}

fn asked(agent: &Client) -> Value {
    agent.wait(|message| message["method"] == "elicitation/create")
}

fn answer(agent: &mut Client, asked: &Value, result: &Value) {
    agent.send(&json!({"jsonrpc":"2.0","id":asked["id"],"result":result}));
}

#[test]
fn a_key_typed_into_the_clients_form_signs_in_with_it() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = signed_out(&home, &model, &json!({"form":{}}));
    agent.call(2, "session/new", root(&home));
    assert_eq!(agent.response(2)["error"]["code"], -32000);
    agent.call(3, "auth/login", json!({"methodId":"openrouter:key"}));
    let ask = asked(&agent);
    assert_eq!(ask["params"]["mode"], "form");
    assert_eq!(
        ask["params"]["requestId"], 3,
        "scoped to the login it serves"
    );
    assert_eq!(ask["params"]["requestedSchema"]["required"], json!(["key"]));
    answer(
        &mut agent,
        &ask,
        &json!({"action":"accept","content":{"key":"sk-or-typed"}}),
    );
    assert_eq!(agent.response(3)["result"], json!({}));
    agent.call(4, "session/new", root(&home));
    assert!(agent.response(4)["result"]["sessionId"].is_string());
    agent.finish();
}

#[test]
fn a_declined_key_form_signs_nothing_in() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = signed_out(&home, &model, &json!({"form":{}}));
    agent.call(2, "auth/login", json!({"methodId":"openrouter:key"}));
    let ask = asked(&agent);
    answer(&mut agent, &ask, &json!({"action":"decline"}));
    assert_eq!(agent.response(2)["error"]["code"], -32000);
    agent.call(3, "session/new", root(&home));
    assert_eq!(agent.response(3)["error"]["code"], -32000);
    agent.finish();
}

#[test]
fn a_key_form_cancelled_is_withdrawn_and_ends_with_request_cancelled() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = signed_out(&home, &model, &json!({"form":{}}));
    agent.call(2, "auth/login", json!({"methodId":"openrouter:key"}));
    let ask = asked(&agent);
    agent.send(&json!({"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":2}}));
    let withdrawn = agent.wait(|message| message["method"] == "$/cancel_request");
    assert_eq!(withdrawn["params"]["requestId"], ask["id"]);
    assert_eq!(agent.response(2)["error"]["code"], -32800);
    agent.finish();
}

#[test]
fn a_client_without_forms_is_told_to_sign_in_from_the_terminal() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = signed_out(&home, &model, &json!({}));
    agent.call(2, "auth/login", json!({"methodId":"openrouter:key"}));
    let error = agent.response(2)["error"].clone();
    assert_eq!(error["code"], -32000);
    assert!(
        error["message"].as_str().unwrap().contains("terminal"),
        "{error}"
    );
    agent.finish();
}

#[test]
fn a_client_that_opens_links_is_given_the_browser_sign_in_and_told_when_it_ends() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = signed_out(&home, &model, &json!({"url":{}}));
    agent.call(2, "auth/login", json!({"methodId":"openrouter"}));
    let ask = asked(&agent);
    assert_eq!(ask["params"]["mode"], "url");
    assert_eq!(ask["params"]["requestId"], 2);
    answer(&mut agent, &ask, &json!({"action":"accept"}));
    let address = ask["params"]["url"].as_str().unwrap().to_string();
    get(&format!(
        "{}?code=code-from-the-browser",
        callback(&address)
    ));
    let complete = agent.wait(|message| message["method"] == "elicitation/complete");
    assert_eq!(
        complete["params"]["elicitationId"],
        ask["params"]["elicitationId"]
    );
    assert_eq!(agent.response(2)["result"], json!({}));
    assert_eq!(model.exchanged()[0]["code"], "code-from-the-browser");
    assert!(
        !home.path().join("opened").exists(),
        "the client opened it, not this machine"
    );
    agent.finish();
}

#[test]
fn a_link_declined_ends_the_browser_sign_in() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = signed_out(&home, &model, &json!({"url":{}}));
    agent.call(2, "auth/login", json!({"methodId":"openrouter"}));
    let ask = asked(&agent);
    answer(&mut agent, &ask, &json!({"action":"decline"}));
    assert_eq!(agent.response(2)["error"]["code"], -32000);
    assert!(model.exchanged().is_empty());
    agent.finish();
}
