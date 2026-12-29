//! The client the official MCP conformance suite runs (`conformance/mcp`, run by
//! `scripts/checks/mcp.sh`): the session's servers as the calls of a program reach them, with the
//! one the suite starts. The suite passes that server's URL as the last argument and names
//! its scenario in `MCP_CONFORMANCE_SCENARIO`. What this client does comes from the scenario, as
//! the suite's own reference client does; nothing in rig's MCP client knows of the suite.

use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;

use contracts::gate::Open;
use contracts::web::Web;
use serde_json::{Value, json};
use tools::mcp::{Pool, Servers, parse};
use tools::workspace::Workspace;

/// The server's name in the session.
const SERVER: &str = "suite";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            // The suite keeps the client's standard error beside each scenario's checks.
            let _ = writeln!(std::io::stderr(), "mcp-conformance: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let usage = "usage: MCP_CONFORMANCE_SCENARIO=<scenario> mcp_conformance <server-url>";
    let url = std::env::args().nth(1).ok_or(usage)?;
    let scenario = std::env::var("MCP_CONFORMANCE_SCENARIO").map_err(|_unset| usage)?;
    // The server as an editor hands it over in an ACP session (`mcpServers`), parsed the same way.
    let server = json!({"type":"http","name":SERVER,"url":url,"headers":[]});
    let pool = Pool::default();
    pool.replace(parse(vec![server], true)?, false)?;
    let here = std::env::current_dir().map_err(|error| error.to_string())?;
    let workspace = Workspace::new(here).map_err(|error| error.to_string())?;
    let hidden = Vec::new;
    let stopped = || false;
    // The network as the app reaches it: the provider kit's client, through the web port.
    let web: Arc<dyn Web> = Arc::new(rig::web::Mcp::new());
    let servers = Servers {
        pool: &pool,
        workspace: &workspace,
        gate: &Open,
        web: &web,
        hidden: &hidden,
        stopped: &stopped,
    };
    match scenario.as_str() {
        // The handshake alone: the server offers no tools, so rig asks it for none, and says so.
        "initialize" => match listed(&servers) {
            Err(why) if why.contains("does not expose tools") => Ok(()),
            Err(why) => Err(format!("not connected: {why}")),
            Ok(tools) => Err(format!("a server with no tools listed some: {tools:?}")),
        },
        // The server's one tool adds the numbers: what comes back must be their sum.
        "tools_call" => {
            let result = call(&servers, "add_numbers", &json!({"a":2,"b":3}))?;
            let sum = |item: &Value| item["text"].as_str().is_some_and(|text| text.contains('5'));
            match result["content"].as_array() {
                Some(content) if content.iter().any(sum) => Ok(()),
                Some(_) | None => Err(format!("no sum in the tool's result: {result}")),
            }
        }
        // Connects, lists the tools and calls the first, as the suite's reference client does.
        "sse-retry" => basic(&servers),
        _ if scenario.starts_with("auth/") => basic(&servers),
        // A tool whose schema names a URI: listed, never fetched (SEP-2106).
        "json-schema-ref-no-deref" => listed(&servers).map(drop),
        // The tool that asks the client a question with defaults; the person accepts them.
        "elicitation-sep1034-client-defaults" => {
            call(&servers, "test_client_elicitation_defaults", &json!({})).map(drop)
        }
        _ => Err(format!("no flow for the scenario {scenario}")),
    }
}

/// The server's tools listed, then the first called with the numbers the suite's tools add.
fn basic(servers: &Servers<'_>) -> Result<(), String> {
    let listed = listed(servers)?;
    let first = (listed.first()).and_then(|tool| tool.get("name")?.as_str());
    match first {
        Some(name) => call(servers, name, &json!({"a":2,"b":3})).map(drop),
        None => Ok(()),
    }
}

fn listed(servers: &Servers<'_>) -> Result<Vec<Value>, String> {
    let listed = servers.tools(SERVER).map_err(|why| why.to_string())?;
    let tools = listed.as_array().cloned();
    tools.ok_or_else(|| format!("the tools' listing is no list: {listed}"))
}

fn call(servers: &Servers<'_>, tool: &str, arguments: &Value) -> Result<Value, String> {
    let arguments = arguments.as_object().cloned().unwrap_or_default();
    let called = servers.call(SERVER, tool, &arguments);
    called.map_err(|why| why.to_string())
}
