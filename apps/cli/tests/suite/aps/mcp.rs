//! §7.2 MCP servers, with §4.1 and §9 as they bear on them. Host choice (G4): a plugin's server
//! is reached by the programs of `mcp`, in `exec` too, under the key it has in `mcpServers`.
//! A server is seen to be loaded when it was started; a valid server beside the ones a case checks
//! must start, so a case fails when plugin servers are not reached at all.

use std::process::Output;

use serde_json::{Value, json};

use super::kit::{
    Lab, MCP_SCHEMA, PLUGIN_SCHEMA, Plugin, Says, Server, connect, lookup, ok, program, stderr,
};
use super::lane::Acp;
use crate::common::model::{Model, Reply, said};
use crate::common::window::{Window, header};

/// `server`'s script at `servers/<its name>`, recording `env`; its entry, `fields` added (a
/// `null` field taken out).
fn entry(plugin: &Plugin, server: &Server, env: &[&str], fields: &Value) -> Value {
    let rel = format!("servers/{}", server.name);
    plugin.serve(&rel, server, env);
    let mut entry = json!({"type": "stdio", "command": format!("./{rel}")});
    for (key, value) in fields.as_object().unwrap() {
        if value.is_null() {
            entry.as_object_mut().unwrap().remove(key);
        } else {
            entry[key] = value.clone();
        }
    }
    entry
}

/// `mcp.json` holding `servers` (key, entry).
fn config(plugin: &Plugin, servers: &[(&str, Value)]) {
    let servers: serde_json::Map<String, Value> = (servers.iter())
        .map(|(key, entry)| ((*key).to_string(), entry.clone()))
        .collect();
    plugin.mcp(&json!({"$schema": MCP_SCHEMA, "mcpServers": servers}));
}

/// A run in which the model connects to each server of `keys`, then answers.
fn connecting(lab: &Lab, plugins: &[&Plugin], keys: &[&str], extra: &[&str]) -> (Model, Output) {
    let mut script: Vec<Reply> = keys.iter().map(|key| connect(key)).collect();
    script.push(Reply::done("Done."));
    let model = Model::start(script);
    let out = lab.exec(&model, plugins, extra, "use the servers");
    ok(&out);
    (model, out)
}

/// The control server every case has beside what it checks: `control`, which must start.
fn control(lab: &Lab, plugin: &Plugin) -> (Server, Value) {
    let server = lab.server("control");
    let entry = entry(plugin, &server, &[], &json!({}));
    (server, entry)
}

#[test]
fn core_7_2_a_plugin_server_is_reached_by_a_program_in_exec() {
    // §7.2: "Agent Plugins defines the `mcp.json` configuration format used to locate and connect
    // to MCP servers in a plugin." G4: reached by the programs of `mcp` in every lane.
    let lab = Lab::new();
    let plugin = lab.plugin("weather-tools");
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let model = Model::start(vec![
        connect("weather"),
        lookup("weather"),
        Reply::done("It is sunny."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "what is the weather"));
    let listed = said(&model, 1);
    assert!(listed.contains("weather.lookup("), "{listed}");
    let answer = said(&model, 2);
    assert!(answer.contains(&server.reply()), "{answer}");
}

#[test]
fn host_g4_the_trace_draws_a_program_with_what_it_printed_and_the_calls_it_made() {
    let lab = Lab::new();
    let plugin = lab.plugin("weather-tools");
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let twice = "const got = await Promise.all([1, 2].map((q) => weather.lookup({q})));\n\
                 print(got.length, \"answers\");";
    let model = Model::start(vec![program(twice), Reply::done("It is sunny.")]);
    let out = lab.exec(&model, &[&plugin], &["-y"], "what is the weather");
    ok(&out);
    let trace = stderr(&out);
    let drawn = "• Ran const got = await Promise.all([1, 2].map((q) => weather.lookup({q})))";
    assert!(trace.contains(drawn), "{trace}");
    let under = "  └ 2 answers\n    Calls: weather.lookup ×2\n";
    assert!(trace.contains(under), "{trace}");
    // What the person alone reads.
    assert!(!said(&model, 1).contains("Calls:"), "{}", said(&model, 1));
}

#[test]
fn core_7_2_1_a_relative_command_resolves_against_the_root_which_is_its_directory() {
    // §7.2.1: "Clients ... MUST resolve plugin-relative paths against the plugin root."; "When
    // `cwd` is omitted, clients MUST use the plugin root as the subprocess working directory."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("rooted");
    config(
        &plugin,
        &[("rooted", entry(&plugin, &server, &[], &json!({})))],
    );
    connecting(&lab, &[&plugin], &["rooted"], &["-y"]);
    let starts = server.starts();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].get("cwd"), plugin.path());
}

#[test]
fn core_7_2_1_a_bare_command_is_found_by_the_executable_search() {
    // §7.2.1: "It MUST be either a bare executable name or a plugin-relative path ... Clients MUST
    // resolve bare names using the platform's executable search rules".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("bare");
    plugin.serve("servers/bare", &server, &[]);
    let bare = json!({"type": "stdio", "command": "sh", "args": ["${PLUGIN_ROOT}/servers/bare"]});
    config(&plugin, &[("bare", bare)]);
    let (model, _) = connecting(&lab, &[&plugin], &["bare"], &["-y"]);
    assert!(server.started(), "{}", said(&model, 1));
    assert_eq!(server.starts()[0].get("cwd"), plugin.path());
}

#[test]
fn core_7_2_1_the_command_is_one_token_never_split() {
    // §7.2.1: "The `command` field MUST contain a single executable token, not a shell command
    // string."; "MUST preserve `command` as one token and pass `args` separately."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let spaced = lab.server("spaced");
    plugin.serve("bin/my server", &spaced, &[]);
    let split = lab.server("split");
    plugin.serve("servers/split", &split, &[]);
    config(
        &plugin,
        &[
            (
                "spaced",
                json!({"type": "stdio", "command": "./bin/my server"}),
            ),
            (
                "split",
                json!({"type": "stdio", "command": "./servers/split --verbose"}),
            ),
        ],
    );
    connecting(&lab, &[&plugin], &["split", "spaced"], &["-y"]);
    assert!(spaced.started());
    assert!(!split.started());
}

#[test]
fn core_7_2_1_placeholders_are_not_expanded_in_the_command() {
    // §7.2.1: "Clients MUST NOT perform placeholder expansion in `command`."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (control, control_entry) = control(&lab, &plugin);
    let placed = lab.server("placed");
    plugin.serve("servers/placed", &placed, &[]);
    let placed_entry = json!({"type": "stdio", "command": "${PLUGIN_ROOT}/servers/placed"});
    config(
        &plugin,
        &[("placed", placed_entry), ("control", control_entry)],
    );
    connecting(&lab, &[&plugin], &["placed", "control"], &["-y"]);
    assert!(control.started());
    assert!(!placed.started());
}

#[test]
fn core_7_2_1_each_cwd_form_selects_its_directory() {
    // §7.2.1: "When present, `cwd` MUST have one of these forms: 1. A plugin-relative path
    // beginning with `./`. 2. Exactly `${PLUGIN_ROOT}` or a path beginning with `${PLUGIN_ROOT}/`.
    // 3. Exactly `${PLUGIN_DATA}` or a path beginning with `${PLUGIN_DATA}/`."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let data = plugin.dir("data");
    let forms = [
        ("relative", "./data"),
        ("root", "${PLUGIN_ROOT}"),
        ("under-root", "${PLUGIN_ROOT}/data"),
        ("plugin-data", "${PLUGIN_DATA}"),
    ];
    let servers: Vec<Server> = forms.iter().map(|(key, _)| lab.server(key)).collect();
    let entries: Vec<(&str, Value)> = (forms.iter().zip(&servers))
        .map(|((key, cwd), server)| (*key, entry(&plugin, server, &[], &json!({ "cwd": cwd }))))
        .collect();
    config(&plugin, &entries);
    let keys: Vec<&str> = forms.iter().map(|(key, _)| *key).collect();
    connecting(&lab, &[&plugin], &keys, &["-y"]);
    let cwd = |at: usize| servers[at].starts()[0].get("cwd").to_string();
    let data = data.to_str().unwrap();
    assert_eq!(cwd(0), data);
    assert_eq!(cwd(1), plugin.path());
    assert_eq!(cwd(2), data);
    let own = servers[3].starts()[0].get("data").to_string();
    let own = std::path::Path::new(&own).canonicalize().unwrap();
    assert_eq!(cwd(3), own.to_str().unwrap());
}

#[test]
fn core_7_2_1_a_cwd_of_any_other_form_makes_the_entry_invalid() {
    // §7.2.1: "Any other form or any post-resolution escape makes that server entry invalid".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.dir("data");
    let (control, control_entry) = control(&lab, &plugin);
    let forms = [
        ("bare", "data"),
        ("absolute", "/tmp"),
        ("home", "${HOME}"),
        ("unbraced", "$PLUGIN_ROOT/data"),
        ("tilde", "~/data"),
        ("glued", "${PLUGIN_ROOT}data"),
    ];
    let servers: Vec<Server> = forms.iter().map(|(key, _)| lab.server(key)).collect();
    let mut entries: Vec<(&str, Value)> = (forms.iter().zip(&servers))
        .map(|((key, cwd), server)| (*key, entry(&plugin, server, &[], &json!({ "cwd": cwd }))))
        .collect();
    entries.push(("control", control_entry));
    config(&plugin, &entries);
    let mut keys: Vec<&str> = forms.iter().map(|(key, _)| *key).collect();
    keys.push("control");
    connecting(&lab, &[&plugin], &keys, &["-y"]);
    assert!(control.started());
    for (server, (key, _)) in servers.iter().zip(&forms) {
        assert!(!server.started(), "{key} started");
    }
}

#[test]
fn core_7_2_1_a_cwd_that_escapes_its_root_makes_the_entry_invalid() {
    // §7.2.1: "A plugin-relative or `${PLUGIN_ROOT}`-rooted value MUST remain within the
    // filesystem-resolved plugin root. A `${PLUGIN_DATA}`-rooted value MUST remain within the
    // filesystem-resolved plugin data directory."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.dir("data");
    plugin.link("out-link", &lab.root);
    let (control, control_entry) = control(&lab, &plugin);
    let forms = [
        ("up", "./.."),
        ("up-through", "./data/../.."),
        ("root-up", "${PLUGIN_ROOT}/.."),
        ("data-up", "${PLUGIN_DATA}/.."),
        ("linked-out", "./out-link"),
    ];
    let servers: Vec<Server> = forms.iter().map(|(key, _)| lab.server(key)).collect();
    let mut entries: Vec<(&str, Value)> = (forms.iter().zip(&servers))
        .map(|((key, cwd), server)| (*key, entry(&plugin, server, &[], &json!({ "cwd": cwd }))))
        .collect();
    entries.push(("control", control_entry));
    config(&plugin, &entries);
    let mut keys: Vec<&str> = forms.iter().map(|(key, _)| *key).collect();
    keys.push("control");
    connecting(&lab, &[&plugin], &keys, &["-y"]);
    assert!(control.started());
    for (server, (key, _)) in servers.iter().zip(&forms) {
        assert!(!server.started(), "{key} started");
    }
}

#[test]
fn core_4_1_a_command_resolving_outside_the_root_makes_the_entry_invalid() {
    // §4.1: "If an MCP server `command` or `cwd` fails containment, the client MUST treat that
    // server entry as invalid under §7.2.2."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let outside = lab.folder("outside");
    let (control, control_entry) = control(&lab, &plugin);
    let names = ["parent", "through", "linked"];
    let servers: Vec<Server> = names.iter().map(|name| lab.server(name)).collect();
    for (name, server) in names.iter().zip(&servers) {
        outside.serve(&format!("servers/{name}"), server, &[]);
    }
    plugin.link("servers/linked", &outside.root.join("servers/linked"));
    config(
        &plugin,
        &[
            (
                "parent",
                json!({"type": "stdio", "command": "../outside/servers/parent"}),
            ),
            (
                "through",
                json!({"type": "stdio", "command": "./servers/../../outside/servers/through"}),
            ),
            (
                "linked",
                json!({"type": "stdio", "command": "./servers/linked"}),
            ),
            ("control", control_entry),
        ],
    );
    connecting(
        &lab,
        &[&plugin],
        &["parent", "through", "linked", "control"],
        &["-y"],
    );
    assert!(control.started());
    for (server, name) in servers.iter().zip(names) {
        assert!(!server.started(), "{name} started");
    }
}

#[test]
fn core_9_2_placeholders_expand_in_args_env_and_cwd() {
    // §9.2: "For a stdio MCP server, expansion applies to every string element of `args`, every
    // string value in `env`, and the `cwd` string."; "a single, non-recursive textual replacement
    // of every exact occurrence of either placeholder."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.dir("conf");
    let server = lab.server("expanded");
    let fields = json!({
        "args": ["${PLUGIN_ROOT}/config.json", "--data=${PLUGIN_DATA}/cache", "${PLUGIN_ROOT}|${PLUGIN_ROOT}"],
        "env": {"CONFIG": "${PLUGIN_ROOT}/c.json", "CACHE": "${PLUGIN_DATA}"},
        "cwd": "${PLUGIN_ROOT}/conf"
    });
    config(
        &plugin,
        &[(
            "expanded",
            entry(&plugin, &server, &["CONFIG", "CACHE"], &fields),
        )],
    );
    connecting(&lab, &[&plugin], &["expanded"], &["-y"]);
    let start = &server.starts()[0];
    let (root, data) = (plugin.path(), start.get("data"));
    assert_eq!(
        start.args,
        [
            format!("{root}/config.json"),
            format!("--data={data}/cache"),
            format!("{root}|{root}")
        ]
    );
    assert_eq!(start.get("env.CONFIG"), format!("{root}/c.json"));
    assert_eq!(start.get("env.CACHE"), data);
    assert_eq!(start.get("cwd"), format!("{root}/conf"));
}

#[test]
fn core_9_2_only_the_two_placeholders_expand() {
    // §9.2: "Unrecognized placeholder-like text MUST remain literal. Clients MUST NOT perform any
    // other placeholder or environment-variable expansion."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("literal");
    let literal = [
        "$PLUGIN_ROOT",
        "${HOME}",
        "$HOME",
        "${PLUGIN_NAME}",
        "${plugin_root}",
        "%PLUGIN_ROOT%",
        "${PLUGIN_ROOT",
        "$(echo hi)",
    ];
    let fields = json!({"args": literal, "env": {"LITERAL": "${USER}:$PATH"}});
    config(
        &plugin,
        &[("literal", entry(&plugin, &server, &["LITERAL"], &fields))],
    );
    connecting(&lab, &[&plugin], &["literal"], &["-y"]);
    let start = &server.starts()[0];
    assert_eq!(start.args, literal);
    assert_eq!(start.get("env.LITERAL"), "${USER}:$PATH");
}

#[test]
fn core_9_2_expansion_is_not_recursive() {
    // §9.2: "Text introduced by a replacement MUST NOT be scanned for further placeholders."
    let lab = Lab::new();
    let plugin = lab.folder("p-${PLUGIN_DATA}-q");
    plugin.manifest(&json!({"$schema": PLUGIN_SCHEMA, "name": "probe"}));
    let server = lab.server("once");
    let fields = json!({"args": ["${PLUGIN_ROOT}/x"], "env": {"WHERE": "${PLUGIN_ROOT}"}});
    config(
        &plugin,
        &[("once", entry(&plugin, &server, &["WHERE"], &fields))],
    );
    connecting(&lab, &[&plugin], &["once"], &["-y"]);
    let start = &server.starts()[0];
    assert_eq!(start.args, [format!("{}/x", plugin.path())]);
    assert_eq!(start.get("env.WHERE"), plugin.path());
    assert_eq!(start.get("root"), plugin.path());
}

#[test]
fn core_9_1_configured_env_overlays_and_the_plugin_variables_are_set_last() {
    // §9.1: "entries in the server's `env` object MUST overlay the base environment and replace
    // same-name entries ... the client MUST then set `PLUGIN_ROOT` and `PLUGIN_DATA` to the values
    // defined above, replacing any entries with equivalent names".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("overlaid");
    let fields = json!({"env": {"GREETING": "hi there", "HOME": "/custom-home"}});
    config(
        &plugin,
        &[(
            "overlaid",
            entry(&plugin, &server, &["GREETING", "HOME"], &fields),
        )],
    );
    let model = Model::start(vec![connect("overlaid"), Reply::done("Done.")]);
    let mut command = lab.exec_command(&model, &[plugin.root.as_path()], &["-y"], "go");
    command
        .env("PLUGIN_ROOT", "/bogus-root")
        .env("PLUGIN_DATA", "/bogus-data");
    ok(&lab.run(command));
    let start = &server.starts()[0];
    assert_eq!(start.get("env.GREETING"), "hi there");
    assert_eq!(start.get("env.HOME"), "/custom-home");
    assert_eq!(start.get("root"), plugin.path());
    assert_ne!(start.get("data"), "/bogus-data");
    assert_eq!(start.get("writable"), "yes");
}

#[test]
fn core_9_2_env_naming_a_plugin_variable_makes_the_entry_invalid() {
    // §9.2: "An MCP server's `env` object MUST NOT contain entries named `PLUGIN_ROOT` or
    // `PLUGIN_DATA`. Such an entry makes that server configuration invalid under §7.2.2."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (control, control_entry) = control(&lab, &plugin);
    let root = lab.server("sets-root");
    let data = lab.server("sets-data");
    config(
        &plugin,
        &[
            (
                "sets-root",
                entry(&plugin, &root, &[], &json!({"env": {"PLUGIN_ROOT": "/x"}})),
            ),
            (
                "sets-data",
                entry(&plugin, &data, &[], &json!({"env": {"PLUGIN_DATA": "/y"}})),
            ),
            ("control", control_entry),
        ],
    );
    connecting(
        &lab,
        &[&plugin],
        &["sets-root", "sets-data", "control"],
        &["-y"],
    );
    assert!(control.started());
    assert!(!root.started());
    assert!(!data.started());
}

/// Which of the entries made of `fields` start, beside a valid one that must.
fn starting(cases: &[(&str, Value)]) -> Vec<bool> {
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (control, control_entry) = control(&lab, &plugin);
    let servers: Vec<Server> = cases.iter().map(|(key, _)| lab.server(key)).collect();
    let mut entries: Vec<(&str, Value)> = (cases.iter().zip(&servers))
        .map(|((key, fields), server)| (*key, entry(&plugin, server, &[], fields)))
        .collect();
    entries.push(("control", control_entry));
    config(&plugin, &entries);
    let mut keys: Vec<&str> = cases.iter().map(|(key, _)| *key).collect();
    keys.push("control");
    connecting(&lab, &[&plugin], &keys, &["-y"]);
    assert!(control.started(), "the valid server starts");
    servers.iter().map(Server::started).collect()
}

#[test]
fn core_7_2_1_an_entry_with_a_field_it_does_not_define_is_invalid() {
    // §7.2.1: "An unknown field, an unknown `type` value, or a field belonging to another variant
    // makes that server entry invalid."
    let cases = [
        ("timeout", json!({"timeout": 5})),
        ("with-url", json!({"url": "http://localhost/mcp"})),
        ("with-headers", json!({"headers": {"X-A": "b"}})),
        ("disabled", json!({"disabled": false})),
    ];
    assert_eq!(starting(&cases), [false; 4]);
}

#[test]
fn core_7_2_1_an_entry_needs_a_known_type() {
    // §7.2.1: "Each server configuration MUST contain a `type` field and match exactly one of the
    // closed variants below."
    let cases = [
        ("untyped", json!({"type": null})),
        ("socket", json!({"type": "websocket"})),
        ("shouted", json!({"type": "STDIO"})),
        ("numbered", json!({"type": 1})),
    ];
    assert_eq!(starting(&cases), [false; 4]);
}

#[test]
fn core_7_2_1_stdio_fields_have_their_types() {
    // §7.2.1, stdio: `command` string (required), `args` string[], `env` object of strings, `cwd`
    // string; mcp.schema.json: `command` has `minLength: 1`.
    let cases = [
        ("no-command", json!({"command": null})),
        ("empty-command", json!({"command": ""})),
        ("args-string", json!({"args": "--x"})),
        ("args-numbers", json!({"args": [1]})),
        ("env-array", json!({"env": ["A=b"]})),
        ("env-number", json!({"env": {"A": 1}})),
        ("cwd-number", json!({"cwd": 5})),
    ];
    assert_eq!(starting(&cases), [false; 7]);
}

#[test]
fn core_8_1_server_extensions_are_objects_whose_unknown_namespaces_are_not_validated() {
    // §8.1: "A client MUST ignore members of `extensions` for namespaces it does not implement,
    // without validating the contents of their object values."; Appendix A: "Skip a server with a
    // non-object `extensions` field without affecting other servers or components".
    let cases = [
        (
            "foreign",
            json!({"extensions": {"com.example.client": {"any": [1, null]}}}),
        ),
        ("not-object", json!({"extensions": "com.example.client"})),
        (
            "member-not-object",
            json!({"extensions": {"com.example.client": 1}}),
        ),
    ];
    assert_eq!(starting(&cases), [true, false, false]);
}

#[test]
fn core_7_2_2_an_mcp_json_that_is_not_json_disables_only_mcp() {
    // §7.2.2: "If `mcp.json` is not valid JSON ... the client MUST disable MCP for that plugin and
    // continue loading other component types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("never");
    plugin.serve("servers/never", &server, &[]);
    plugin.write(
        "mcp.json",
        "{\"$schema\": \"x\", \"mcpServers\": {\"never\": ",
    );
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let hook = lab.handler("context");
    let says = Says::always(r#"{"additional_context":"HOOKS-STILL-LOAD"}"#);
    plugin.on(&[("SessionStart", &hook, &says)]);
    let (model, _) = connecting(&lab, &[&plugin], &["never"], &["-y"]);
    let first = said(&model, 0);
    assert!(first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(first.contains("HOOKS-STILL-LOAD"), "{first}");
    assert!(!server.started());
}

#[test]
fn core_7_2_1_the_top_level_is_closed_and_complete() {
    // §7.2.1: "`mcp.json` MUST be a JSON object containing the required `$schema` and `mcpServers`
    // fields, with no other top-level fields. `mcpServers` MUST be an object"; §7.2.2: otherwise
    // the client MUST disable MCP for that plugin.
    let lab = Lab::new();
    let control_plugin = lab.plugin("control-plugin");
    let control = lab.server("control");
    control_plugin.servers(&[("control", &control)]);
    let tops = [
        ("no-schema", json!({})),
        ("hooks-schema", json!({"$schema": super::kit::HOOKS_SCHEMA})),
        ("extra-field", json!({"$schema": MCP_SCHEMA, "inputs": []})),
        (
            "servers-array",
            json!({"$schema": MCP_SCHEMA, "mcpServers": []}),
        ),
        (
            "no-servers",
            json!({"$schema": MCP_SCHEMA, "mcpServers": null}),
        ),
    ];
    let mut plugins = vec![];
    let mut servers = vec![];
    for (key, top) in &tops {
        let plugin = lab.plugin(key);
        let server = lab.server(key);
        let mut mcp = json!({"$schema": MCP_SCHEMA,
            "mcpServers": {*key: entry(&plugin, &server, &[], &json!({}))}});
        for (field, value) in top.as_object().unwrap() {
            if value.is_null() {
                mcp.as_object_mut().unwrap().remove(field);
            } else {
                mcp[field] = value.clone();
            }
        }
        if top.as_object().unwrap().is_empty() {
            mcp.as_object_mut().unwrap().remove("$schema");
        }
        plugin.mcp(&mcp);
        plugins.push(plugin);
        servers.push(server);
    }
    let mut all: Vec<&Plugin> = plugins.iter().collect();
    all.push(&control_plugin);
    let mut keys: Vec<&str> = tops.iter().map(|(key, _)| *key).collect();
    keys.push("control");
    connecting(&lab, &all, &keys, &["-y"]);
    assert!(control.started());
    for (server, (key, _)) in servers.iter().zip(&tops) {
        assert!(!server.started(), "{key} started");
    }
}

#[test]
fn core_10_1_an_mcp_json_of_another_version_disables_mcp() {
    // §10.1: "When `mcp.json` or `hooks.json` is present, the version in that file's `$schema`
    // value MUST match the version declared by `plugin.json`. A mismatch makes that component's
    // configuration invalid under §7.2.2".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("older");
    let older = json!({"$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json",
        "mcpServers": {"older": entry(&plugin, &server, &[], &json!({}))}});
    plugin.mcp(&older);
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let (model, _) = connecting(&lab, &[&plugin], &["older"], &["-y"]);
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
    assert!(!server.started());
}

#[test]
fn core_7_2_1_an_empty_server_object_is_valid() {
    // §7.2.1: "An empty `mcpServers` object is valid."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.mcp(&json!({"$schema": MCP_SCHEMA, "mcpServers": {}}));
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = super::kit::answering("Done.");
    let out = lab.exec(&model, &[&plugin], &[], "go");
    ok(&out);
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
    assert!(!stderr(&out).contains("mcp.json"), "{}", stderr(&out));
}

#[test]
fn core_7_2_2_a_transport_it_does_not_support_is_skipped_and_the_rest_load() {
    // §7.2.2: "If the client does not support the transport declared by an otherwise valid server
    // entry, it MUST skip that server and continue loading other servers and component types.";
    // "A client ... MUST support at least one of `stdio` or `streamable-http`".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let local = lab.server("local");
    config(
        &plugin,
        &[
            (
                "legacy",
                json!({"type": "sse", "url": "https://legacy.example.com/sse"}),
            ),
            (
                "remote",
                json!({"type": "streamable-http", "url": "https://127.0.0.1:9/mcp"}),
            ),
            ("local", entry(&plugin, &local, &[], &json!({}))),
        ],
    );
    let model = Model::start(vec![lookup("local"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(
        said(&model, 1).contains(&local.reply()),
        "{}",
        said(&model, 1)
    );
}

#[test]
fn core_7_2_2_a_server_that_fails_to_start_leaves_the_others() {
    // §7.2.2: "If a server fails to start, connect, authenticate, or complete the MCP handshake,
    // the client MUST continue loading other servers and component types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.script("servers/dies", "#!/bin/sh\nexit 3\n");
    plugin.script(
        "servers/mute",
        "#!/bin/sh\nwhile read -r line; do :; done\n",
    );
    let good = lab.server("good");
    config(
        &plugin,
        &[
            (
                "missing",
                json!({"type": "stdio", "command": "./servers/missing"}),
            ),
            (
                "dies",
                json!({"type": "stdio", "command": "./servers/dies"}),
            ),
            (
                "mute",
                json!({"type": "stdio", "command": "./servers/mute"}),
            ),
            ("good", entry(&plugin, &good, &[], &json!({}))),
        ],
    );
    let model = Model::start(vec![
        connect("missing"),
        connect("dies"),
        connect("mute"),
        lookup("good"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(
        said(&model, 4).contains(&good.reply()),
        "{}",
        said(&model, 4)
    );
}

#[test]
fn core_7_2_2_an_invalid_entry_is_reported() {
    // §7.2.2: "The client SHOULD report the invalid entry." (G7: reported and skipped.)
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (control, control_entry) = control(&lab, &plugin);
    let odd = lab.server("odd");
    config(
        &plugin,
        &[
            (
                "odd-entry-key",
                entry(&plugin, &odd, &[], &json!({"retries": 2})),
            ),
            ("control", control_entry),
        ],
    );
    let (_, out) = connecting(&lab, &[&plugin], &["control"], &["-y"]);
    assert!(control.started());
    assert!(stderr(&out).contains("odd-entry-key"), "{}", stderr(&out));
}

#[test]
fn core_4_1_5_args_and_env_values_are_opaque() {
    // §4.1: "Configuration values not defined as paths, including command arguments and
    // environment variable values, are opaque strings. Clients MUST NOT interpret them as package
    // paths for the purpose of enforcing this section."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("opaque");
    let args = [
        "../../etc/hosts",
        "/elsewhere/entirely",
        "./x",
        "a b",
        "c;d",
        "",
    ];
    let fields = json!({"args": args, "env": {"UP": "../up"}});
    config(
        &plugin,
        &[("opaque", entry(&plugin, &server, &["UP"], &fields))],
    );
    connecting(&lab, &[&plugin], &["opaque"], &["-y"]);
    let start = &server.starts()[0];
    assert_eq!(start.get("argc"), "6");
    assert_eq!(start.args, args);
    assert_eq!(start.get("env.UP"), "../up");
}

#[test]
fn core_9_1_each_plugin_has_its_own_writable_data_folder_for_its_servers() {
    // §9.1: "`PLUGIN_DATA` is the absolute path to a client-managed persistent data directory
    // dedicated to that installed plugin instance."; "It MUST create the directory before
    // launching a plugin subprocess, MUST make it writable to that subprocess".
    let lab = Lab::new();
    let first = lab.plugin("first");
    let second = lab.plugin("second");
    let one = lab.server("one");
    let two = lab.server("two");
    first.servers(&[("one", &one)]);
    second.servers(&[("two", &two)]);
    connecting(&lab, &[&first, &second], &["one", "two"], &[]);
    let (a, b) = (&one.starts()[0], &two.starts()[0]);
    assert!(std::path::Path::new(a.get("data")).is_absolute(), "{a:?}");
    assert_eq!(a.get("writable"), "yes", "{a:?}");
    assert_eq!(b.get("writable"), "yes", "{b:?}");
    assert_ne!(a.get("data"), b.get("data"));
    assert_eq!(a.get("root"), first.path());
}

#[test]
fn core_9_1_configured_env_overlays_names_the_client_would_otherwise_set_or_keep() {
    // §9.1: "entries in the server's `env` object MUST overlay the base environment and replace
    // same-name entries". The temporary folder the client chose and a name the client keeps from
    // other servers' configuration are still the plugin's to set.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let server = lab.server("tmp");
    let fields = json!({"env": {"TMPDIR": "${PLUGIN_DATA}/tmp", "ENV": "/plugin-env"}});
    config(
        &plugin,
        &[("tmp", entry(&plugin, &server, &["TMPDIR", "ENV"], &fields))],
    );
    let model = Model::start(vec![connect("tmp"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    let start = &server.starts()[0];
    assert_eq!(
        start.get("env.TMPDIR"),
        format!("{}/tmp", start.get("data"))
    );
    assert_eq!(start.get("env.ENV"), "/plugin-env");
}

#[test]
fn core_7_2_two_plugins_naming_a_server_alike_each_reach_their_own() {
    // §7.2: each plugin's servers are its own; a name two plugins share leaves both reachable,
    // the later one by its plugin's name.
    let lab = Lab::new();
    let (first, second) = (lab.plugin("first"), lab.plugin("second"));
    let (one, two) = (lab.server("one"), lab.server("two"));
    config(&first, &[("db", entry(&first, &one, &[], &json!({})))]);
    config(&second, &[("db", entry(&second, &two, &[], &json!({})))]);
    connecting(&lab, &[&first, &second], &["db", "second:db"], &["-y"]);
    assert_eq!(one.starts().len(), 1);
    assert_eq!(two.starts().len(), 1);
}

#[test]
fn core_7_2_1_a_streamable_http_server_is_reached_with_its_fixed_headers() {
    // §7.2.1: "`streamable-http` selects the current MCP Streamable HTTP transport"; a client
    // "SHOULD support both" stdio and Streamable HTTP; `headers` are "Fixed HTTP headers sent when
    // connecting to the configured origin"; "Clients MUST NOT perform placeholder or
    // environment-variable expansion in `url`, header names, or header values."; "Headers
    // generated by the client to implement HTTP, MCP, or authorization take precedence over
    // configured headers with the same case-insensitive name."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let window = Window::start();
    let headers = json!({"X-Tenant": "${PLUGIN_ROOT}", "accept": "text/plain"});
    config(
        &plugin,
        &[(
            "window",
            json!({"type": "streamable-http", "url": window.address, "headers": headers}),
        )],
    );
    let model = Model::start(vec![
        program("print(await window.greet())"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(
        said(&model, 1).contains("WINDOW-REPLY"),
        "{}",
        said(&model, 1)
    );
    let heard = window.heard();
    assert!(heard.len() >= 3, "{heard:?}");
    for request in &heard {
        assert_eq!(
            header(request, "x-tenant"),
            Some("${PLUGIN_ROOT}"),
            "{request:?}"
        );
        // rig's own Accept, never the plugin's: a message's names both answers MCP allows.
        let accept = header(request, "accept").unwrap_or_default();
        assert_ne!(accept, "text/plain", "{request:?}");
        if request.0 == "POST" {
            assert!(accept.contains("text/event-stream"), "{request:?}");
        }
    }
}

#[test]
fn core_7_2_1_a_remote_address_or_header_out_of_bounds_makes_the_entry_invalid() {
    // §7.2.1: "The `url` value MUST be an absolute HTTP or HTTPS URL and MUST NOT contain user
    // information or a fragment. Non-loopback endpoints MUST use HTTPS. HTTP MAY be used when the
    // URL host is exactly `localhost` or an IP literal in a loopback range."; "Header names and
    // values MUST be valid HTTP header fields. ... an entry containing the same header name more
    // than once under different casing is invalid." §7.2.2: such an entry is skipped and reported.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (control, control_entry) = control(&lab, &plugin);
    let remote = |url: &str| json!({"type": "streamable-http", "url": url});
    let headed = |headers: Value| json!({"type": "streamable-http", "url": "https://mcp.example.com/mcp", "headers": headers});
    let invalid = [
        ("plain-http-far", remote("http://mcp.example.com/mcp")),
        (
            "plain-http-near-name",
            remote("http://localhost.example.com/mcp"),
        ),
        ("user-info", remote("https://me:pw@mcp.example.com/mcp")),
        ("fragment", remote("https://mcp.example.com/mcp#top")),
        ("relative", remote("/mcp")),
        ("other-scheme", remote("ftp://mcp.example.com/mcp")),
        ("twice", headed(json!({"X-Tenant": "a", "x-tenant": "b"}))),
        ("bad-name", headed(json!({"X Tenant": "a"}))),
        ("bad-value", headed(json!({"X-Tenant": "a\r\nX-Other: b"}))),
    ];
    let mut servers: Vec<(&str, Value)> = invalid.to_vec();
    servers.push(("control", control_entry));
    config(&plugin, &servers);
    let (_, out) = connecting(&lab, &[&plugin], &["control"], &["-y"]);
    assert!(control.started());
    let told = stderr(&out);
    for (key, _) in &invalid {
        // Skipped as invalid, for what is wrong with it: not as a transport rig does not speak.
        let line = (told.lines())
            .find(|line| line.contains(&format!("the server {key} is skipped")))
            .unwrap_or_else(|| panic!("{key} not reported: {told}"));
        assert!(!line.contains("transport"), "{key}: {line}");
    }
}

#[test]
fn core_7_2_1_http_is_taken_at_a_loopback_address() {
    // §7.2.1: "HTTP MAY be used when the URL host is exactly `localhost` or an IP literal in a
    // loopback range." Each such entry loads (nothing is said of it), whether or not it answers.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let (control, control_entry) = control(&lab, &plugin);
    let remote = |url: &str| json!({"type": "streamable-http", "url": url});
    config(
        &plugin,
        &[
            ("named", remote("http://localhost:9/mcp")),
            ("four", remote("http://127.0.0.2:9/mcp")),
            ("six", remote("http://[::1]:9/mcp")),
            ("control", control_entry),
        ],
    );
    let (_, out) = connecting(&lab, &[&plugin], &["control"], &["-y"]);
    assert!(control.started());
    for key in ["named", "four", "six"] {
        assert!(
            !stderr(&out).contains(&format!("the server {key} ")),
            "{key}: {}",
            stderr(&out)
        );
    }
}

#[test]
fn core_7_2_1_a_remote_server_is_the_gates_to_allow_at_each_use() {
    // Host choice (G4, B6): a plugin's remote server reaches the network, so each use is asked of
    // the gate as an editor's is; a read-only mode refuses it, and nothing is sent.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let window = Window::start();
    config(
        &plugin,
        &[(
            "window",
            json!({"type": "streamable-http", "url": window.address}),
        )],
    );
    let model = Model::start(vec![
        program("print(await window.greet())"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["--mode", "plan"], "go"));
    assert!(window.heard().is_empty(), "{:?}", window.heard());
    assert!(said(&model, 1).contains("read-only"), "{}", said(&model, 1));
}

#[test]
fn core_7_2_a_remote_server_stays_through_an_acp_sessions_setup() {
    // G4: a plugin's servers are reached in every lane that runs the plugin. An ACP client
    // replaces its own servers with each session's setup (here: none); a plugin's remote server
    // is the plugin's, not the client's, so it stays.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let window = Window::start();
    config(
        &plugin,
        &[(
            "window",
            json!({"type": "streamable-http", "url": window.address}),
        )],
    );
    let model = Model::start(vec![
        program("print(await window.greet())"),
        Reply::done("Done."),
    ]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &["--mode", "bypass"]);
    let session = acp.new_session();
    acp.prompt(&session, "use the window");
    acp.finish();
    assert!(
        said(&model, 1).contains("WINDOW-REPLY"),
        "{}",
        said(&model, 1)
    );
}
