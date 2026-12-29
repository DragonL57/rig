//! What a client learns of and sets about how rig reaches its models, on ACP v2's draft methods:
//! `auth/status` (whether a session can start, and the accounts rig holds, no secret in them),
//! `auth/status_update` when that changes, and `providers/list`, `providers/set` and
//! `providers/disable` (where a provider's requests go, with what headers, for this process).

use serde_json::{Value, json};

use super::{Client, prompt, root};
use crate::common::home::Home;
use crate::common::model::{Model, Reply};

/// A key only the client knows: it must never come back on the wire.
const ROUTED_KEY: &str = "sk-routed-by-the-client";

fn v2(home: &Home, key: Option<&str>) -> Client {
    let mut command = home.rig(&["acp"]);
    if let Some(key) = key {
        command.env("OPENROUTER_API_KEY", key);
    }
    let mut agent = Client::spawn(command);
    agent.initialize(2);
    agent
}

fn provider<'a>(list: &'a Value, id: &str) -> &'a Value {
    let providers = list["providers"].as_array().unwrap();
    providers.iter().find(|p| p["providerId"] == id).unwrap()
}

#[test]
fn v2_advertises_auth_status_and_providers_and_v1_neither() {
    let (home, model) = (Home::new(), Model::start(vec![]));
    let mut agent = Client::start(&home, &model);
    let capabilities = agent.initialize(2)["result"]["capabilities"].clone();
    assert_eq!(capabilities["auth"]["status"], json!({}));
    assert_eq!(capabilities["providers"], json!({}));
    agent.finish();
    let mut agent = Client::start(&home, &model);
    let capabilities = agent.initialize(1)["result"]["agentCapabilities"].clone();
    assert!(capabilities["providers"].is_null(), "{capabilities}");
    assert!(capabilities["auth"]["status"].is_null(), "{capabilities}");
    agent.call(2, "auth/status", json!({}));
    assert_eq!(agent.response(2)["error"]["code"], -32601);
    agent.finish();
}

#[test]
fn auth_status_says_whether_a_session_can_start_and_names_each_account_without_its_key() {
    let home = Home::new();
    let mut agent = v2(&home, None);
    agent.call(2, "auth/status", json!({}));
    let status = agent.response(2)["result"].clone();
    assert_eq!(status["state"], "unauthenticated");
    assert!(
        status["accounts"].as_array().is_none_or(Vec::is_empty),
        "{status}"
    );
    agent.finish();

    let mut agent = v2(&home, Some("sk-or-v1-in-the-environment"));
    agent.call(2, "auth/status", json!({}));
    let status = agent.response(2)["result"].clone();
    assert_eq!(status["state"], "authenticated");
    let accounts = status["accounts"].as_array().unwrap();
    let openrouter = accounts
        .iter()
        .find(|a| a["label"] == "OpenRouter")
        .unwrap();
    assert!(
        openrouter["description"]
            .as_str()
            .unwrap()
            .contains("OPENROUTER_API_KEY"),
        "{openrouter}"
    );
    assert_eq!(openrouter["active"], true);
    assert!(!status.to_string().contains("sk-or-v1-in-the-environment"));
    agent.finish();
}

#[test]
fn providers_list_says_each_providers_protocol_and_where_its_requests_go() {
    let home = Home::new();
    // OpenRouter's own address: no stand-in for it in the environment (nothing is called).
    let mut command = home.rig(&["acp"]);
    command.env_remove("OPENROUTER_BASE_URL");
    let mut agent = Client::spawn(command);
    agent.initialize(2);
    agent.call(2, "providers/list", json!({}));
    let list = agent.response(2)["result"].clone();
    let openrouter = provider(&list, "openrouter");
    assert_eq!(openrouter["supported"], json!(["openai"]));
    assert_eq!(openrouter["required"], false);
    assert_eq!(openrouter["current"]["apiType"], "openai");
    assert_eq!(
        openrouter["current"]["baseUrl"],
        "https://openrouter.ai/api/v1"
    );
    assert_eq!(
        provider(&list, "anthropic")["supported"],
        json!(["anthropic"])
    );
    agent.finish();
}

#[test]
fn a_provider_set_by_the_client_takes_the_sessions_requests_with_its_headers_until_disabled() {
    let home = Home::new();
    let model = Model::start(vec![Reply::done("Routed.")]);
    let mut agent = v2(&home, None);
    agent.call(2, "session/new", root(&home));
    assert_eq!(agent.response(2)["error"]["code"], -32000);

    let headers = json!({"Authorization": format!("Bearer {ROUTED_KEY}"), "X-Gateway": "lab"});
    let set = json!({"providerId":"openrouter","apiType":"openai","baseUrl":model.base,
        "headers":headers});
    agent.call(3, "providers/set", set);
    assert_eq!(agent.response(3)["result"], json!({}));
    let update = agent.wait(|m| m["method"] == "auth/status_update");
    assert_eq!(update["params"]["state"], "authenticated");

    agent.call(4, "providers/list", json!({}));
    let list = agent.response(4)["result"].clone();
    let current = &provider(&list, "openrouter")["current"];
    assert_eq!(current["baseUrl"], json!(model.base));
    assert!(!list.to_string().contains(ROUTED_KEY), "{list}");
    agent.call(5, "auth/status", json!({}));
    assert!(!agent.response(5).to_string().contains(ROUTED_KEY));

    agent.call(6, "session/new", root(&home));
    let session = agent.response(6)["result"]["sessionId"]
        .as_str()
        .unwrap()
        .to_string();
    agent.call(7, "session/prompt", prompt(&session, "Say it", "k1"));
    assert!(agent.response(7)["result"]["messageId"].is_string());
    let ended = agent.wait(|m| !m["params"]["update"]["stopReason"].is_null());
    assert_eq!(
        ended["params"]["update"]["stopReason"], "end_turn",
        "{ended}"
    );
    let heard = model.heard();
    let header = |name: &str| {
        let found = heard[0].iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.clone())
    };
    assert_eq!(
        header("authorization"),
        Some(format!("Bearer {ROUTED_KEY}"))
    );
    assert_eq!(header("x-gateway").as_deref(), Some("lab"));

    agent.call(8, "providers/disable", json!({"providerId":"openrouter"}));
    assert_eq!(agent.response(8)["result"], json!({}));
    let update = agent.wait(|m| m["method"] == "auth/status_update");
    assert_eq!(update["params"]["state"], "unauthenticated");
    agent.call(9, "providers/list", json!({}));
    assert!(provider(&agent.response(9)["result"], "openrouter")["current"].is_null());
    agent.call(10, "session/new", root(&home));
    assert_eq!(agent.response(10)["error"]["code"], -32000);
    agent.finish();
}

#[test]
fn a_provider_set_that_rig_cannot_route_is_refused() {
    let home = Home::new();
    let mut agent = v2(&home, None);
    let cases = [
        json!({"providerId":"openrouter","apiType":"bedrock","baseUrl":"https://x.example/v1"}),
        json!({"providerId":"openrouter","apiType":"anthropic","baseUrl":"https://x.example/v1"}),
        json!({"providerId":"no-such-provider","apiType":"openai","baseUrl":"https://x.example"}),
        json!({"providerId":"openrouter","apiType":"openai","baseUrl":"not a url"}),
        json!({"providerId":"openrouter","apiType":"openai"}),
    ];
    for (id, params) in (2..).zip(cases) {
        agent.call(id, "providers/set", params.clone());
        assert_eq!(agent.response(id)["error"]["code"], -32602, "{params}");
    }
    agent.call(
        9,
        "providers/disable",
        json!({"providerId":"no-such-provider"}),
    );
    assert_eq!(agent.response(9)["error"]["code"], -32602);
    agent.finish();
}
