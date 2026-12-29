//! §6 (fixed locations, missing locations), §4.1 for the locations, §4.3 (portable assets), §7's
//! unsupported component types, §8.2 (extension directories) and §11.3 (failures isolated to a
//! component type).

use serde_json::json;

use super::kit::{
    HOOKS_SCHEMA, Lab, MCP_SCHEMA, Plugin, Says, answering, connect, ok, program, stderr,
};
use crate::common::model::{Model, Reply, said};
use crate::common::window::Window;

/// A SessionStart handler on `plugin` that adds `context`: what shows its hooks loaded.
fn session_context(lab: &Lab, plugin: &Plugin, context: &str) -> super::kit::Handler {
    let handler = lab.handler("session-context");
    let says = Says::always(&json!({ "additional_context": context }).to_string());
    plugin.on(&[("SessionStart", &handler, &says)]);
    handler
}

#[test]
fn core_6_2_missing_locations_are_not_errors() {
    // §6.2: "If a fixed component location is absent, the client MUST NOT treat that as an
    // error."
    let lab = Lab::new();
    let empty = lab.plugin("empty");
    let other = lab.plugin("other");
    other.skill("other-skill", "OTHER-SKILL-MARK");
    let model = answering("All good.");
    let out = lab.exec(&model, &[&empty, &other], &[], "go");
    ok(&out);
    assert_eq!(crate::common::home::text(&out.stdout), "All good.\n");
    assert!(said(&model, 0).contains("OTHER-SKILL-MARK"));
}

#[test]
fn core_6_2_skills_that_is_not_a_folder_invalidates_only_skills() {
    // §6.2: "If a fixed component location is present but does not resolve to the expected
    // filesystem kind ... the client MUST treat that component type as invalid and continue
    // loading other supported component types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write("skills", "not a folder");
    let hook = session_context(&lab, &plugin, "HOOKS-STILL-LOAD");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert_eq!(hook.runs(), 1);
    assert!(said(&model, 0).contains("HOOKS-STILL-LOAD"));
}

#[test]
fn core_6_2_hooks_json_that_is_a_folder_invalidates_only_hooks() {
    // §6.2: "... or `mcp.json` or `hooks.json` does not resolve to a regular file — the client
    // MUST treat that component type as invalid and continue loading other supported component
    // types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.dir("hooks.json");
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let server = lab.server("still-served");
    plugin.servers(&[("still-served", &server)]);
    let model = Model::start(vec![connect("still-served"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
    assert!(server.started());
}

#[test]
fn core_6_2_mcp_json_that_is_a_folder_invalidates_only_mcp() {
    // §6.2, as above, for `mcp.json`.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.dir("mcp.json");
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let hook = session_context(&lab, &plugin, "HOOKS-STILL-LOAD");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(first.contains("HOOKS-STILL-LOAD"), "{first}");
    assert_eq!(hook.runs(), 1);
}

#[test]
fn core_4_1_a_skills_location_resolving_outside_the_root_is_invalid() {
    // §4.1: "If a fixed component location does not resolve within the plugin root, the client
    // MUST treat that component type as invalid under §6.2."
    let lab = Lab::new();
    let elsewhere = lab.folder("elsewhere");
    elsewhere.skill("far-skill", "FAR-SKILL-MARK");
    let plugin = lab.plugin("probe");
    plugin.link("skills", &elsewhere.root.join("skills"));
    let hook = session_context(&lab, &plugin, "HOOKS-STILL-LOAD");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("HOOKS-STILL-LOAD"), "{first}");
    assert!(!first.contains("FAR-SKILL-MARK"), "{first}");
    assert_eq!(hook.runs(), 1);
}

#[test]
fn core_4_1_a_hooks_location_resolving_outside_the_root_is_invalid() {
    // §4.1, as above, for `hooks.json`.
    let lab = Lab::new();
    let elsewhere = lab.folder("elsewhere");
    let outside = lab.handler("outside-hook");
    elsewhere.on(&[("SessionStart", &outside, &Says::nothing())]);
    let plugin = lab.plugin("probe");
    // The handler's command resolves inside the plugin: only `hooks.json` is outside.
    plugin.handler(&outside, &Says::nothing());
    plugin.link("hooks.json", &elsewhere.root.join("hooks.json"));
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
    assert_eq!(outside.runs(), 0);
}

#[test]
fn core_4_1_a_location_linked_inside_the_root_is_used() {
    // §4.1: "Symlinks ... MAY resolve to targets within the plugin root".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write(
        "library/linked/SKILL.md",
        "---\nname: linked\ndescription: LINKED-SKILL-MARK\n---\nBody.\n",
    );
    plugin.link("skills", &plugin.root.join("library"));
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert!(said(&model, 0).contains("LINKED-SKILL-MARK"));
}

#[test]
fn core_7_component_types_it_does_not_support_are_ignored() {
    // §7: "Clients MUST ignore component types they do not support."; §11.3: "Clients MUST ignore
    // unsupported component types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write("agents/reviewer.md", "---\nname: reviewer\n---\nReview.\n");
    plugin.write("commands/deploy.md", "Deploy it.\n");
    plugin.write("lsp.json", "{\"servers\": 1}");
    plugin.write("settings.json", "not json at all");
    plugin.write("monitors/monitors.json", "[");
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let hook = session_context(&lab, &plugin, "HOOKS-STILL-LOAD");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(first.contains("HOOKS-STILL-LOAD"), "{first}");
    assert_eq!(hook.runs(), 1);
}

#[test]
fn core_8_2_extension_directories_hold_no_portable_components() {
    // §8: "Client-specific files MUST be represented under a top-level directory named for that
    // namespace."; §8.2 and §6.1: components are discovered from their fixed locations only.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let foreign = lab.handler("foreign-hook");
    let entry = plugin.handler(&foreign, &Says::nothing());
    let hooks = json!({"$schema": HOOKS_SCHEMA, "hooks": {"SessionStart": [entry]}});
    plugin.write("com.example.client/hooks.json", &hooks.to_string());
    plugin.write("com.example.client/hooks/hooks.json", &hooks.to_string());
    plugin.write(
        "com.example.client/skills/foreign/SKILL.md",
        "---\nname: foreign\ndescription: FOREIGN-SKILL-MARK\n---\nBody.\n",
    );
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(!first.contains("FOREIGN-SKILL-MARK"), "{first}");
    assert_eq!(foreign.runs(), 0);
}

#[test]
fn core_4_3_unrecognized_assets_are_ignored() {
    // §4.3: "Clients MUST ignore unrecognized contents." of `assets/`.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    plugin.write(
        "assets/skills/hidden/SKILL.md",
        "---\nname: hidden\ndescription: ASSET-SKILL-MARK\n---\nBody.\n",
    );
    plugin.write("assets/hooks.json", "{");
    plugin.write("assets/notes/readme.txt", "notes");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(!first.contains("ASSET-SKILL-MARK"), "{first}");
}

#[test]
fn core_4_3_1_an_unusable_icon_does_not_invalidate_the_plugin() {
    // §4.3.1: "Icon discovery or rendering failure MUST NOT invalidate the plugin or affect
    // component discovery, loading, or execution."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write("assets/icon.png", "this is not a PNG");
    plugin.write(
        "assets/icon.svg",
        "<svg onload=\"alert(1)\"><script>x()</script>",
    );
    plugin.dir("assets/icon.webp");
    plugin.skill("probe-skill", "PROBE-SKILL-MARK");
    let hook = session_context(&lab, &plugin, "HOOKS-STILL-LOAD");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(first.contains("HOOKS-STILL-LOAD"), "{first}");
    assert_eq!(hook.runs(), 1);
}

#[test]
fn core_11_3_a_broken_component_type_leaves_the_others_and_other_plugins_loading() {
    // §11.3: "A failure isolated to a component type, component entry, or component process MUST
    // NOT prevent the client from loading independently valid components."
    let lab = Lab::new();
    let broken = lab.plugin("broken");
    broken.write("hooks.json", "{ not json");
    broken.write("mcp.json", "[]");
    broken.skill("broken-skill", "BROKEN-PLUGIN-SKILL-MARK");
    let other = lab.plugin("other");
    let hook = session_context(&lab, &other, "OTHER-PLUGIN-HOOK");
    let model = answering("Done.");
    let out = lab.exec(&model, &[&broken, &other], &[], "go");
    ok(&out);
    let first = said(&model, 0);
    assert!(first.contains("BROKEN-PLUGIN-SKILL-MARK"), "{first}");
    assert!(first.contains("OTHER-PLUGIN-HOOK"), "{first}");
    assert_eq!(hook.runs(), 1);
    // §7.2.2, §7.3.2: the client SHOULD report the invalid configuration.
    let stderr = stderr(&out);
    assert!(
        stderr.contains("hooks.json") && stderr.contains("mcp.json"),
        "{stderr}"
    );
}

#[test]
fn core_6_1_mcp_json_is_the_only_mcp_location() {
    // §7.2.1: "MCP configuration MUST NOT be declared inline in `plugin.json` or loaded from any
    // alternative core path."; §7.2.2: "Clients that support MCP servers MUST load configuration
    // only from `mcp.json` at the plugin root."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let right = lab.server("right-place");
    let wrong = lab.server("wrong-place");
    plugin.servers(&[("right-place", &right)]);
    plugin.serve("servers/wrong", &wrong, &[]);
    let alternative = json!({"$schema": MCP_SCHEMA, "mcpServers": {
        "wrong-place": {"type": "stdio", "command": "./servers/wrong"}}});
    plugin.write(".mcp.json", &alternative.to_string());
    plugin.write("mcp/mcp.json", &alternative.to_string());
    let model = Model::start(vec![
        connect("wrong-place"),
        connect("right-place"),
        Reply::done("Done."),
    ]);
    ok(&lab.exec(&model, &[&plugin], &["-y"], "go"));
    assert!(right.started());
    assert!(!wrong.started());
}

#[test]
fn core_6_1_hooks_json_is_the_only_hooks_location() {
    // §7.3.1: "Hook configuration MUST NOT be declared inline in `plugin.json` or loaded from any
    // alternative core path."; §7.3.2: "... only from `hooks.json` at the plugin root."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let right = lab.handler("right-place");
    let wrong = lab.handler("wrong-place");
    let wrong_entry = plugin.handler(&wrong, &Says::nothing());
    plugin.on(&[("SessionStart", &right, &Says::nothing())]);
    let alternative = json!({"$schema": HOOKS_SCHEMA, "hooks": {"SessionStart": [wrong_entry]}});
    plugin.write("hooks/hooks.json", &alternative.to_string());
    plugin.write(".hooks.json", &alternative.to_string());
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert_eq!(right.runs(), 1);
    assert_eq!(wrong.runs(), 0);
}

#[test]
fn core_11_3_a_data_folder_that_cannot_be_made_leaves_the_skills() {
    // §11.3: "A failure isolated to a component type ... MUST NOT prevent the client from loading
    // independently valid components." §9.1 asks for `PLUGIN_DATA` where the client launches the
    // plugin's processes, so without its data folder its stdio servers and hooks are not loaded
    // and said so, while its skills and its remote servers, which run nothing, are.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.skill("kept", "KEPT-SKILL-MARK");
    plugin.on(&[("SessionStart", &lab.handler("start"), &Says::nothing())]);
    let window = Window::start();
    let remote = json!({"type": "streamable-http", "url": window.address});
    plugin.mcp(&json!({"$schema": MCP_SCHEMA, "mcpServers": {"window": remote}}));
    let settings = lab.root.join("config/rig");
    std::fs::create_dir_all(settings.join("plugins")).unwrap();
    // A file where the plugins' data folders go: none can be made under it.
    std::fs::write(settings.join("plugins/data"), "not a folder").unwrap();
    let model = Model::start(vec![
        program("print(await window.greet())"),
        Reply::done("Done."),
    ]);
    let out = lab.exec(&model, &[&plugin], &["-y"], "go");
    ok(&out);
    assert!(
        said(&model, 0).contains("KEPT-SKILL-MARK"),
        "{}",
        said(&model, 0)
    );
    assert!(
        said(&model, 1).contains("WINDOW-REPLY"),
        "{}",
        said(&model, 1)
    );
    let told = stderr(&out);
    assert!(told.contains("data folder"), "{told}");
}
