//! §4.1, §5 and §8.1 of the manifest: `plugin.json` read and validated before anything of the
//! plugin is discovered; a plugin that fails it is rejected whole, an unknown field is reported and
//! ignored. A plugin is seen to load when its skill is listed to the model; a valid plugin beside
//! the one a case checks is always listed, so a case fails when plugins do not load at all.

use std::net::TcpListener;

use serde_json::{Value, json};

use super::kit::{Lab, PLUGIN_SCHEMA, Says, answering, connect, ok, stderr};
use crate::common::model::{Model, Reply, said};

/// The minimal manifest named `probe`, with `fields` added (or replaced).
fn manifest(fields: &Value) -> String {
    let mut manifest = json!({"$schema": PLUGIN_SCHEMA, "name": "probe"});
    for (key, value) in fields.as_object().unwrap() {
        manifest[key] = value.clone();
    }
    manifest.to_string()
}

/// For each text, whether a plugin whose `plugin.json` is that text loads, all given in one run
/// beside a valid plugin that must load; and the run's stderr.
fn loading(texts: &[String]) -> (Vec<bool>, String) {
    let lab = Lab::new();
    let control = lab.plugin("control");
    control.skill("control-skill", "CONTROL-SKILL-MARK");
    let probes: Vec<_> = (texts.iter().enumerate())
        .map(|(at, text)| {
            let probe = lab.folder(&format!("probe-{at}"));
            probe.write("plugin.json", text);
            probe.skill(&format!("probe-skill-{at}"), &format!("PROBE-{at}-MARK"));
            probe
        })
        .collect();
    let model = answering("Done.");
    let mut plugins: Vec<_> = probes.iter().collect();
    plugins.push(&control);
    let out = lab.exec(&model, &plugins, &[], "go");
    ok(&out);
    let first = said(&model, 0);
    assert!(
        first.contains("CONTROL-SKILL-MARK"),
        "the valid plugin is listed: {first}"
    );
    let loaded = (0..texts.len())
        .map(|at| first.contains(&format!("PROBE-{at}-MARK")))
        .collect();
    (loaded, stderr(&out))
}

/// Whether each manifest of `fields` loads (see [`loading`]), each named `probe-<at>` unless its
/// fields name it: plugins of one run never share a name.
fn loads(each: &[Value]) -> Vec<bool> {
    let texts: Vec<String> = (each.iter().enumerate())
        .map(|(at, fields)| {
            let mut named = json!({ "name": format!("probe-{at}") });
            for (key, value) in fields.as_object().unwrap() {
                named[key] = value.clone();
            }
            manifest(&named)
        })
        .collect();
    loading(&texts).0
}

#[test]
fn core_5_1_a_minimal_manifest_loads_the_plugin() {
    // §5.2: "Example: minimal manifest" — `$schema` and `name` alone.
    let minimal = json!({"$schema": PLUGIN_SCHEMA, "name": "minimal-plugin"}).to_string();
    assert_eq!(loading(&[minimal]).0, [true]);
}

#[test]
fn core_5_2_the_full_manifest_example_loads() {
    // §5.2: "Example: full manifest" — every permitted field.
    let full = json!({
        "$schema": PLUGIN_SCHEMA, "name": "plugin-name", "displayName": "Plugin Name",
        "version": "1.2.0", "description": "Brief plugin description",
        "author": {"name": "Author Name", "email": "author@example.com", "url": "https://example.com"},
        "homepage": "https://docs.example.com/plugin", "repository": "https://github.com/example/plugin",
        "license": "MIT", "privacyPolicyUrl": "https://example.com/privacy",
        "termsOfServiceUrl": "https://example.com/terms", "keywords": ["keyword1", "keyword2"],
        "extensions": {"com.example.client": {"setting": true}}
    });
    assert_eq!(loading(&[full.to_string()]).0, [true]);
}

#[test]
fn core_4_1_2_a_folder_without_plugin_json_is_rejected_and_reported() {
    // §4.1: "A plugin MUST include a manifest at `plugin.json` in the plugin root." G7: a plugin
    // that does not load is reported and skipped.
    let lab = Lab::new();
    let control = lab.plugin("control");
    control.skill("control-skill", "CONTROL-SKILL-MARK");
    let bare = lab.folder("no-manifest");
    bare.skill("bare-skill", "BARE-SKILL-MARK");
    bare.write("manifest.json", &manifest(&json!({})));
    let model = answering("Done.");
    let out = lab.exec(&model, &[&bare, &control], &[], "go");
    ok(&out);
    let first = said(&model, 0);
    assert!(first.contains("CONTROL-SKILL-MARK"), "{first}");
    assert!(!first.contains("BARE-SKILL-MARK"), "{first}");
    assert!(stderr(&out).contains(bare.path()), "{}", stderr(&out));
}

#[test]
fn core_5_1_a_plugin_json_that_is_a_folder_is_no_manifest() {
    // §5.1: "Clients MUST check for a manifest at `plugin.json` in the plugin root."; §5.2: "The
    // manifest MUST be JSON and MUST contain a top-level object."
    let lab = Lab::new();
    let control = lab.plugin("control");
    control.skill("control-skill", "CONTROL-SKILL-MARK");
    let probe = lab.folder("probe");
    probe.dir("plugin.json");
    probe.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&probe, &control], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("CONTROL-SKILL-MARK"), "{first}");
    assert!(!first.contains("PROBE-SKILL-MARK"), "{first}");
}

#[test]
fn core_5_2_a_manifest_that_is_not_json_is_rejected() {
    // §5.2: "The manifest MUST be JSON".
    let texts = ["{\"$schema\": \"x\", name: probe}", "", "{"].map(String::from);
    assert_eq!(loading(&texts).0, [false, false, false]);
}

#[test]
fn core_5_2_a_manifest_that_is_not_an_object_is_rejected() {
    // §5.2: "The manifest MUST be JSON and MUST contain a top-level object."
    let array = json!([{"$schema": PLUGIN_SCHEMA, "name": "probe"}]).to_string();
    let texts = [array, "\"probe\"".into(), "null".into()];
    assert_eq!(loading(&texts).0, [false, false, false]);
}

#[test]
fn core_5_2_unknown_top_level_fields_are_reported_and_ignored() {
    // §5.2: "Clients MUST report and ignore each unknown field and MUST continue loading the
    // plugin if the manifest otherwise satisfies this section."
    let text = manifest(&json!({"category": "tools", "bundleTarget": ["x"]}));
    let (loaded, stderr) = loading(&[text]);
    assert_eq!(loaded, [true]);
    for field in ["category", "bundleTarget"] {
        assert!(stderr.contains(field), "{field} is reported: {stderr}");
    }
}

#[test]
fn core_5_2_unknown_fields_are_given_no_meaning() {
    // §5.2: "Clients MUST NOT assign semantics to unknown fields."; §6.1: "`plugin.json` cannot
    // override these locations or contain inline component configuration."
    let lab = Lab::new();
    let probe = lab.folder("probe");
    let inline_hook = lab.handler("inline-hook");
    let entry = probe.handler(&inline_hook, &Says::nothing());
    let server = lab.server("inline-server");
    probe.serve("servers/inline", &server, &[]);
    probe.manifest(&json!({
        "$schema": PLUGIN_SCHEMA, "name": "probe",
        "skills": "./more-skills",
        "hooks": {"SessionStart": [entry], "UserPromptSubmit": [entry]},
        "mcpServers": {"inline-server": {"type": "stdio", "command": "./servers/inline"}}
    }));
    probe.skill("probe-skill", "PROBE-SKILL-MARK");
    probe.write(
        "more-skills/other/SKILL.md",
        "---\nname: other\ndescription: OTHER-SKILL-MARK\n---\nBody.\n",
    );
    let model = Model::start(vec![connect("inline-server"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&probe], &[], "go"));
    let first = said(&model, 0);
    assert!(
        first.contains("PROBE-SKILL-MARK"),
        "the plugin loads: {first}"
    );
    assert!(!first.contains("OTHER-SKILL-MARK"), "{first}");
    assert_eq!(inline_hook.runs(), 0, "an inline hook never runs");
    assert!(!server.started(), "an inline server never starts");
}

#[test]
fn core_5_2_a_manifest_of_an_unsupported_version_is_rejected_and_reported() {
    // §5.2: "If a client does not support the declared Agent Plugins version or an explicitly
    // recognized compatible version, it MUST reject the plugin and SHOULD report the unsupported
    // version."
    let future = "https://agent-plugins.org/schemas/9.4.0/plugin.schema.json";
    let (loaded, stderr) = loading(&[manifest(&json!({"$schema": future}))]);
    assert_eq!(loaded, [false]);
    assert!(stderr.contains("9.4.0"), "{stderr}");
}

#[test]
fn core_5_2_schema_must_be_the_canonical_identifier() {
    // §5.2: "For Agent Plugins 1.1.0, its value MUST be the canonical identifier
    // `https://agent-plugins.org/schemas/1.1.0/plugin.schema.json`."
    let each = [
        json!({"$schema": "https://agent-plugins.org/schemas/1.1.0/mcp.schema.json"}),
        json!({"$schema": "http://agent-plugins.org/schemas/1.1.0/plugin.schema.json"}),
        json!({"$schema": "https://agent-plugins.org/schemas/1.1/plugin.schema.json"}),
        json!({"$schema": "plugin.schema.json"}),
        json!({"$schema": 1.1}),
    ];
    assert_eq!(loads(&each), [false; 5]);
}

#[test]
fn core_5_2_a_schema_is_never_retrieved_while_loading() {
    // §5.2: "Clients MUST NOT retrieve a schema while loading a plugin."
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!(
        "http://{}/schemas/1.1.0/plugin.schema.json",
        listener.local_addr().unwrap()
    );
    assert_eq!(loads(&[json!({"$schema": url})]), [false]);
    assert!(
        listener.accept().is_err(),
        "the schema's address was connected to"
    );
}

#[test]
fn core_5_3_a_manifest_without_schema_is_rejected_and_the_field_reported() {
    // §5.3: "If a required field is missing ... Clients MUST reject the plugin ... Clients SHOULD
    // report which required field is invalid."
    let text = json!({"name": "probe"}).to_string();
    let (loaded, stderr) = loading(&[text]);
    assert_eq!(loaded, [false]);
    assert!(stderr.contains("$schema"), "{stderr}");
}

#[test]
fn core_5_3_a_name_missing_empty_or_not_a_string_is_rejected() {
    // §5.3: "If a required field is missing, has the wrong type, is empty, or otherwise violates
    // its requirements, the manifest is invalid. Clients MUST reject the plugin".
    let missing = json!({"$schema": PLUGIN_SCHEMA}).to_string();
    let texts = [
        missing,
        manifest(&json!({"name": ""})),
        manifest(&json!({"name": 7})),
        manifest(&json!({"name": ["probe"]})),
    ];
    assert_eq!(loading(&texts).0, [false; 4]);
}

#[test]
fn core_5_5_valid_names_load() {
    // §5.5: "Valid names: `my-plugin`, `acme.tools`, `lint3r`, `a`"; "Periods are allowed".
    let each = ["my-plugin", "acme.tools", "lint3r", "a", "9", "v1.2-beta.3"]
        .map(|name| json!({ "name": name }));
    assert_eq!(loads(&each), [true; 6]);
}

#[test]
fn core_5_5_a_name_is_at_most_64_characters() {
    // §5.5: "The name MUST be between 1 and 64 characters inclusive."
    let each = [
        json!({"name": "a".repeat(64)}),
        json!({"name": "b".repeat(65)}),
    ];
    assert_eq!(loads(&each), [true, false]);
}

#[test]
fn core_5_5_a_name_holds_only_lowercase_letters_digits_hyphens_and_periods() {
    // §5.5: "Lowercase alphanumeric characters, hyphens, and periods only." Invalid:
    // "`My-Plugin` (uppercase)".
    let each = [
        "My-Plugin",
        "my_plugin",
        "my plugin",
        "pl\u{fc}gin",
        "my/plugin",
        "my+plugin",
    ]
    .map(|name| json!({ "name": name }));
    assert_eq!(loads(&each), [false; 6]);
}

#[test]
fn core_5_5_a_name_starts_and_ends_alphanumeric() {
    // §5.5: "The first and last characters MUST be alphanumeric." Invalid: "`-start` (leading
    // hyphen)".
    let each = ["-start", "end-", ".start", "end."].map(|name| json!({ "name": name }));
    assert_eq!(loads(&each), [false; 4]);
}

#[test]
fn core_5_5_a_name_has_no_consecutive_hyphens_or_periods() {
    // §5.5: "Consecutive hyphens and consecutive periods are not allowed." Invalid: "`has--double`
    // (consecutive hyphens), `too.many..dots` (consecutive periods)".
    let each = ["has--double", "too.many..dots", "a---b"].map(|name| json!({ "name": name }));
    assert_eq!(loads(&each), [false; 3]);
}

#[test]
fn core_5_4_string_metadata_of_another_type_rejects_the_plugin() {
    // §5.2: "Every permitted field MUST match the type and constraints defined below. Any schema
    // violation other than an unknown top-level field is fatal"; §5.4: each of these is a string.
    let each = [
        json!({"version": 1}),
        json!({"displayName": true}),
        json!({"description": 3}),
        json!({"homepage": {}}),
        json!({"repository": ["https://example.com"]}),
        json!({"license": 2}),
        json!({"privacyPolicyUrl": 1}),
        json!({"termsOfServiceUrl": null}),
    ];
    assert_eq!(loads(&each), [false; 8]);
}

#[test]
fn core_5_4_keywords_are_an_array_of_strings() {
    // §5.4: "`keywords` | string[]".
    let each = [
        json!({"keywords": ["a", "b"]}),
        json!({"keywords": []}),
        json!({"keywords": "a"}),
        json!({"keywords": [1]}),
        json!({"keywords": ["a", null]}),
    ];
    assert_eq!(loads(&each), [true, true, false, false, false]);
}

#[test]
fn core_5_4_author_is_a_closed_object_of_strings() {
    // §5.4: "The `author` object MAY contain only the `name`, `email`, and `url` fields, each with
    // a string value. Any other field or value type makes the manifest invalid."
    let each = [
        json!({"author": {}}),
        json!({"author": {"name": "N", "email": "e@x", "url": "https://x"}}),
        json!({"author": "Jane"}),
        json!({"author": {"name": 1}}),
        json!({"author": {"name": "N", "twitter": "@n"}}),
        json!({"author": [{"name": "N"}]}),
    ];
    assert_eq!(loads(&each), [true, true, false, false, false, false]);
}

#[test]
fn core_5_4_metadata_is_validated_only_by_type() {
    // §5.4: "Clients MUST NOT reject a manifest solely because `version` is not valid Semantic
    // Versioning; `homepage`, `repository`, `author.url`, `privacyPolicyUrl`, or
    // `termsOfServiceUrl` is not a recognized URL; `author.email` is not a recognized email
    // address; or `license` is not an SPDX identifier."; §10.2: semver is a SHOULD.
    let each = [json!({
        "version": "banana", "homepage": "not a url", "repository": "somewhere else",
        "author": {"name": "", "email": "nope", "url": "::"}, "license": "Mine, all mine",
        "privacyPolicyUrl": "ftp://x", "termsOfServiceUrl": "later", "displayName": "   ",
        "description": ""
    })];
    assert_eq!(loads(&each), [true]);
}

#[test]
fn core_8_1_unknown_extension_namespaces_are_ignored_without_validation() {
    // §8.1: "A client MUST ignore members of `extensions` for namespaces it does not implement,
    // without validating the contents of their object values."
    let each = [json!({"extensions": {
        "com.example.client": {"setting": true, "nested": [1, {"x": null}], "hooks": "./x"},
        "org.other.tool": {}
    }})];
    assert_eq!(loads(&each), [true]);
}

#[test]
fn core_8_1_extensions_is_an_object_whose_members_are_objects() {
    // §8.1: "An `extensions` field MUST be an object whose member names are client extension
    // namespaces and whose member values are objects."; §5.2: any other violation is fatal.
    let each = [
        json!({"extensions": []}),
        json!({"extensions": "com.example.client"}),
        json!({"extensions": {"com.example.client": 1}}),
        json!({"extensions": {"com.example.client": [true]}}),
        json!({"extensions": {"com.example.client": null}}),
    ];
    assert_eq!(loads(&each), [false; 5]);
}

#[test]
fn core_5_2_a_rejected_plugin_runs_none_of_its_components() {
    // §5.2: "the client MUST reject the plugin and MUST NOT discover or execute any of its
    // components."
    let lab = Lab::new();
    let control = lab.plugin("control");
    control.skill("control-skill", "CONTROL-SKILL-MARK");
    let probe = lab.folder("probe");
    probe.manifest(&json!({"$schema": PLUGIN_SCHEMA, "name": "Probe"}));
    probe.skill("probe-skill", "PROBE-SKILL-MARK");
    let hook = lab.handler("rejected-hook");
    let context = Says::always(r#"{"additional_context":"REJECTED-CONTEXT"}"#);
    probe.on(&[
        ("SessionStart", &hook, &context),
        ("UserPromptSubmit", &hook, &context),
    ]);
    let server = lab.server("rejected-server");
    probe.servers(&[("rejected-server", &server)]);
    let model = Model::start(vec![connect("rejected-server"), Reply::done("Done.")]);
    ok(&lab.exec(&model, &[&probe, &control], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("CONTROL-SKILL-MARK"), "{first}");
    assert!(!first.contains("PROBE-SKILL-MARK"), "{first}");
    assert!(!first.contains("REJECTED-CONTEXT"), "{first}");
    assert_eq!(hook.runs(), 0);
    assert!(!server.started());
}

#[test]
fn core_4_1_a_manifest_resolving_outside_the_root_rejects_the_plugin() {
    // §4.1: "If `plugin.json` does not resolve within the plugin root, the client MUST reject the
    // plugin."
    let lab = Lab::new();
    let control = lab.plugin("control");
    control.skill("control-skill", "CONTROL-SKILL-MARK");
    let outside = lab.root.join("outside-manifest.json");
    std::fs::write(&outside, manifest(&json!({}))).unwrap();
    let probe = lab.folder("probe");
    probe.link("plugin.json", &outside);
    probe.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&probe, &control], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("CONTROL-SKILL-MARK"), "{first}");
    assert!(!first.contains("PROBE-SKILL-MARK"), "{first}");
}

#[test]
fn core_4_1_a_manifest_linked_inside_the_root_loads() {
    // §4.1: "Symlinks ... MAY resolve to targets within the plugin root".
    let lab = Lab::new();
    let probe = lab.folder("probe");
    probe.write("meta/manifest.json", &manifest(&json!({})));
    probe.link("plugin.json", &probe.root.join("meta/manifest.json"));
    probe.skill("probe-skill", "PROBE-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&probe], &[], "go"));
    assert!(said(&model, 0).contains("PROBE-SKILL-MARK"));
}

#[test]
fn core_5_2_unknown_fields_are_reported_when_another_violation_rejects_the_plugin() {
    // §5.2: "Clients MUST report and ignore each unknown field"; "Any other `plugin.json` schema
    // violation is fatal to the plugin" (§11.3). Both are said: the rejection does not swallow
    // the report of the unknown field.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.manifest(&json!({"$schema": PLUGIN_SCHEMA, "name": "probe",
        "flavour": "extra", "version": 7}));
    let model = answering("Done.");
    let out = lab.exec(&model, &[&plugin], &[], "go");
    ok(&out);
    let told = stderr(&out);
    assert!(told.contains("flavour"), "{told}");
    assert!(told.contains("not loaded"), "{told}");
}
