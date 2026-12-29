//! Signing in through ACP: the methods offered, a browser sign-in end to end (the browser
//! stood in for by a fake opener and a request to the callback), and signing out.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Client, root};
use crate::common::home::{Home, output};
use crate::common::model::Model;

fn ids(methods: &Value, key: &str) -> Vec<String> {
    methods
        .as_array()
        .unwrap()
        .iter()
        .map(|method| method[key].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_sign_in_methods_follow_the_clients_terminal_capability_on_both_versions() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let cases = [
        (
            json!({"protocolVersion":1,"clientCapabilities":{"auth":{"terminal":true}}}),
            "id",
            true,
        ),
        (json!({"protocolVersion":1}), "id", false),
        (
            json!({"protocolVersion":2,"info":{"name":"t","version":"1"},
                "capabilities":{"auth":{"terminal":{}}}}),
            "methodId",
            true,
        ),
        (
            json!({"protocolVersion":2,"info":{"name":"t","version":"1"}}),
            "methodId",
            false,
        ),
    ];
    for (params, key, terminal) in cases {
        let mut agent = Client::start(&home, &model);
        agent.call(1, "initialize", params.clone());
        let result = agent.response(1)["result"].clone();
        let methods = &result["authMethods"];
        let ids = ids(methods, key);
        // The browser sign-ins first, a key for each popular provider, the terminal one last.
        assert_eq!(ids[..2], ["chatgpt", "openrouter"], "{params}");
        let keys = if terminal {
            &ids[2..ids.len() - 1]
        } else {
            &ids[2..]
        };
        assert!(keys.iter().all(|id| id.ends_with(":key")), "{ids:?}");
        assert!(keys.contains(&"openai:key".to_string()), "{ids:?}");
        assert_eq!(
            ids.last().map(String::as_str) == Some("terminal"),
            terminal,
            "{ids:?}"
        );
        if terminal {
            let last = &methods[ids.len() - 1];
            assert_eq!(last["type"], "terminal");
            assert_eq!(last["args"], json!(["--login"]));
        }
        if params["protocolVersion"] == 1 {
            assert_eq!(result["agentCapabilities"]["auth"]["logout"], json!({}));
        } else {
            assert_eq!(methods[0]["type"], "agent");
        }
        agent.finish();
    }
    // The terminal method's command is one rig takes.
    assert!(home.run(&["acp", "--login", "--help"]).status.success());
}

#[test]
fn a_browser_sign_in_saves_the_issued_key_and_signing_out_forgets_it() {
    let home = Home::new();
    let model = Model::start(vec![]);
    let opened = home.path().join("opened");
    let mut command = home.rig(&["acp"]);
    command
        .env("PATH", with_opener(home.path()))
        .env("OPENED", &opened)
        .env("OPENROUTER_BASE_URL", &model.base);
    let mut agent = Client::spawn(command);
    agent.initialize(2);
    agent.call(2, "session/new", root(&home));
    assert_eq!(agent.response(2)["error"]["code"], -32000);
    agent.call(3, "auth/login", json!({"methodId":"nowhere"}));
    assert_eq!(agent.response(3)["error"]["code"], -32602);

    agent.call(4, "auth/login", json!({"methodId":"openrouter"}));
    let address = read_when_written(&opened);
    let callback = callback(&address);
    get(&format!("{callback}?code=code-from-the-browser"));
    assert_eq!(agent.response(4)["result"], json!({}));
    assert_eq!(model.exchanged()[0]["code"], "code-from-the-browser");
    // No key in the environment: the session opens on the key the sign-in saved.
    agent.call(5, "session/new", root(&home));
    assert!(agent.response(5)["result"]["sessionId"].is_string());

    agent.call(6, "auth/logout", json!({}));
    assert_eq!(agent.response(6)["result"], json!({}));
    agent.call(7, "session/new", root(&home));
    assert_eq!(agent.response(7)["error"]["code"], -32000);
    agent.finish();
}

#[test]
fn v1_authenticate_with_the_terminal_method_says_whether_the_sign_in_took() {
    let home = Home::new();
    let mut agent = Client::spawn(home.rig(&["acp"]));
    agent.call(
        1,
        "initialize",
        json!({"protocolVersion":1,"clientCapabilities":{"auth":{"terminal":true}}}),
    );
    agent.response(1);
    agent.call(2, "authenticate", json!({"methodId":"terminal"}));
    assert_eq!(agent.response(2)["error"]["code"], -32000);
    agent.call(3, "logout", json!({}));
    assert_eq!(agent.response(3)["result"], json!({}));
    agent.finish();
}

#[test]
fn v2_login_with_the_terminal_method_is_refused_as_invalid_params() {
    // v2 authentication: "Clients MUST NOT pass a `terminal` method"; "If `methodId` is not an
    // advertised method whose type uses `auth/login`, the Agent responds with `-32602`".
    let home = Home::new();
    let mut agent = Client::spawn(home.rig(&["acp"]));
    agent.call(
        1,
        "initialize",
        json!({"protocolVersion":2,"info":{"name":"t","version":"1"},
            "capabilities":{"auth":{"terminal":{}}}}),
    );
    agent.response(1);
    agent.call(2, "auth/login", json!({"methodId":"terminal"}));
    assert_eq!(agent.response(2)["error"]["code"], -32602);
    agent.finish();
}

#[test]
fn a_browser_sign_in_cancelled_ends_with_request_cancelled_and_signs_nothing_in() {
    // v2 authentication: "A login cancelled with `$/cancel_request` gets `-32800`." The browser
    // that comes back after it signs nothing in, and the request gets no second answer.
    let home = Home::new();
    let model = Model::start(vec![]);
    let opened = home.path().join("opened");
    let mut command = home.rig(&["acp"]);
    command
        .env("PATH", with_opener(home.path()))
        .env("OPENED", &opened)
        .env("OPENROUTER_BASE_URL", &model.base);
    let mut agent = Client::spawn(command);
    agent.initialize(2);
    agent.call(2, "auth/login", json!({"methodId":"openrouter"}));
    let address = read_when_written(&opened);
    agent.send(&json!({"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":2}}));
    assert_eq!(agent.response(2)["error"]["code"], -32800);
    // The browser comes back late: its page may still answer, but nothing is exchanged.
    let _ = std::panic::catch_unwind(|| get(&format!("{}?code=late", callback(&address))));
    agent.call(3, "session/new", root(&home));
    let reply = agent.wait(|msg| msg["id"] == 2 || msg["id"] == 3);
    assert_eq!(
        reply["id"], 3,
        "a second answer to the cancelled sign-in: {reply}"
    );
    assert_eq!(reply["error"]["code"], -32000, "{reply}");
    assert!(model.exchanged().is_empty(), "{:?}", model.exchanged());
    agent.finish();
}

/// `PATH` with a directory first whose `open` and `xdg-open` write the address they are given
/// to `$OPENED` instead of opening a browser.
pub(super) fn with_opener(home: &Path) -> String {
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in ["open", "xdg-open"] {
        let path = bin.join(name);
        std::fs::write(&path, "#!/bin/sh\nprintf '%s' \"$1\" > \"$OPENED\"\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::var("PATH").unwrap_or_default();
    format!("{}:{path}", bin.display())
}

pub(super) fn read_when_written(path: &Path) -> String {
    let (wait, every) = (Duration::from_secs(20), Duration::from_millis(20));
    let read = || {
        std::fs::read_to_string(path)
            .ok()
            .filter(|text| !text.is_empty())
    };
    let written = crate::common::eventually(wait, every, read);
    assert!(written.is_some(), "the sign-in opened no address");
    written.unwrap_or_default()
}

/// The callback address in the sign-in address, decoded.
pub(super) fn callback(address: &str) -> String {
    let (_, query) = address.split_once('?').unwrap();
    let encoded = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("callback_url="))
        .unwrap();
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap();
            decoded.push(u8::from_str_radix(hex, 16).unwrap());
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).unwrap()
}

/// A GET of `url` as the browser makes it; the response is read to its end.
pub(super) fn get(url: &str) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
}

/// What `rig acp --login` waits for at most: a step of the sign-in, or its end.
const STEP: Duration = Duration::from_secs(10);

/// `rig acp --login` at a terminal, as an editor's terminal sign-in runs it, `env` over the
/// test's (which signs in to OpenRouter by a key).
fn terminal_login(env: &[(&str, &str)]) -> crate::common::term::Term {
    let model = Model::start(vec![]);
    let term = crate::common::term::Term::spawn(&model, &["acp", "--login"], env);
    term.wait_for("Login › Provider", STEP);
    term
}

#[test]
fn terminal_sign_in_saves_the_key_and_model_then_ends_with_zero() {
    use crate::common::term::key;
    let mut term = terminal_login(&[]);
    term.type_text("deeps").press(key::ENTER);
    term.wait_for("Login › DeepSeek › API key", STEP);
    term.type_text("sk-test-deepseek").press(key::ENTER);
    term.wait_for("Login › DeepSeek › Model", STEP);
    term.press(key::ENTER);
    // Back to the client that asked: the process ends instead of opening a session.
    assert_eq!(term.exited(STEP), Some(0), "{}", term.screen());
    let key = std::fs::read_to_string(term.home().join("config/rig/key-deepseek")).unwrap();
    assert_eq!(key.trim(), "sk-test-deepseek");
    let settings = std::fs::read_to_string(term.home().join("config/rig/settings.json")).unwrap();
    assert!(settings.contains("deepseek"), "{settings}");
}

#[test]
fn cancelling_the_terminal_sign_in_ends_it_with_three_when_still_signed_out() {
    use crate::common::term::key;
    // A provider with no key anywhere: cancelling leaves it signed out.
    let mut term = terminal_login(&[("RIG_PROVIDER", "deepseek"), ("RIG_MODEL", "deepseek-chat")]);
    term.press(key::ESC);
    assert_eq!(term.exited(STEP), Some(3), "{}", term.screen());
    // Already signed in (the test's OpenRouter key): cancelling changes nothing, and is 0.
    let mut term = terminal_login(&[]);
    term.press(key::ESC);
    assert_eq!(term.exited(STEP), Some(0), "{}", term.screen());
}

#[test]
fn the_terminal_sign_in_without_a_terminal_says_how_to_sign_in() {
    let home = Home::new();
    let out = output(
        home.rig(&["acp", "--login"])
            .stdin(std::process::Stdio::null()),
    );
    assert_eq!(out.status.code(), Some(3));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("rig acp --login signs in at a terminal"),
        "{said}"
    );
}

#[test]
fn signing_out_names_a_host_whose_key_stays_in_the_settings_on_stderr() {
    let home = Home::new();
    let host = json!({"name": "work", "url": "https://llm.example/v1", "key": "sk-of-the-host"});
    home.with_settings(&json!({"hosts": [host]}));
    let said = home.path().join("said");
    let mut command = home.rig(&["acp"]);
    command.stderr(std::fs::File::create(&said).unwrap());
    let mut agent = Client::spawn(command);
    agent.initialize(2);
    agent.call(2, "auth/logout", json!({}));
    assert_eq!(agent.response(2)["result"], json!({}));
    agent.finish();
    let said = std::fs::read_to_string(said).unwrap();
    assert!(said.contains("work's key is still in"), "{said}");
    assert!(!said.contains("sk-of-the-host"), "{said}");
}
