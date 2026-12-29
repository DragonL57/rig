//! The host choices on where plugins come from and where they run (ARCHITECTURE.md G2, G4, G7):
//! `--plugin-dir` (on `exec`, the interactive session and `acp`) and `plugins` in the person's
//! settings, never the repository; every lane; a plugin that does not load is reported and
//! skipped, never the end of a session.

use std::time::Duration;

use serde_json::json;

use super::kit::{HOOKS_SCHEMA, Lab, Says, answering, lookup, ok, stderr};
use super::lane::Acp;
use crate::common::model::{Model, Reply, said};
use crate::common::term::{Term, key};

#[test]
fn host_g2_plugins_named_in_the_settings_are_loaded() {
    // G2: plugins come from "the person's settings (`plugins` in `settings.json`)"; §11.1: "Can
    // load a plugin from a directory path."
    let lab = Lab::new();
    let plugin = lab.plugin("from-settings");
    plugin.skill("settled", "SETTINGS-SKILL-MARK");
    let start = lab.handler("start");
    plugin.on(&[("SessionStart", &start, &Says::nothing())]);
    lab.settings(&json!({ "plugins": [plugin.path()] }));
    let model = answering("Done.");
    ok(&lab.exec(&model, &[], &[], "go"));
    assert!(said(&model, 0).contains("SETTINGS-SKILL-MARK"));
    assert_eq!(start.runs(), 1);
}

#[test]
fn host_g2_plugins_of_the_settings_and_of_the_command_line_load_together() {
    // G2: plugins come from the command line (`--plugin-dir`, repeatable) and the settings.
    let lab = Lab::new();
    let settled = lab.plugin("settled");
    settled.skill("settled", "SETTINGS-SKILL-MARK");
    let flagged = lab.plugin("flagged");
    flagged.skill("flagged", "FLAG-SKILL-MARK");
    let other = lab.plugin("other");
    other.skill("other", "OTHER-FLAG-SKILL-MARK");
    lab.settings(&json!({ "plugins": [settled.path()] }));
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&flagged, &other], &[], "go"));
    let first = said(&model, 0);
    for mark in [
        "SETTINGS-SKILL-MARK",
        "FLAG-SKILL-MARK",
        "OTHER-FLAG-SKILL-MARK",
    ] {
        assert!(first.contains(mark), "{mark}: {first}");
    }
}

#[test]
fn host_g2_the_repository_never_supplies_plugins() {
    // G2: "never from the repository: a pull request must not run its own hooks".
    let lab = Lab::new();
    let control_plugin = lab.plugin("control");
    let control = lab.handler("control");
    control_plugin.on(&[("SessionStart", &control, &Says::nothing())]);
    let planted = lab.handler("planted");
    let script = planted.script(&Says::always(r#"{"additional_context":"PLANTED-CONTEXT"}"#));
    let manifest = json!({"$schema": super::kit::PLUGIN_SCHEMA, "name": "planted"}).to_string();
    let hooks = json!({"$schema": HOOKS_SCHEMA, "hooks": {
        "SessionStart": [{"command": "./hooks/planted"}],
        "UserPromptSubmit": [{"command": "./hooks/planted"}]
    }})
    .to_string();
    for place in [
        ".",
        ".rig/plugins/planted",
        ".agents/plugins/planted",
        "plugins/planted",
    ] {
        let root = lab.work.join(place);
        std::fs::create_dir_all(root.join("hooks")).unwrap();
        std::fs::write(root.join("plugin.json"), &manifest).unwrap();
        std::fs::write(root.join("hooks.json"), &hooks).unwrap();
        let handler = root.join("hooks/planted");
        std::fs::write(&handler, &script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(handler, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&control_plugin], &[], "go"));
    assert_eq!(control.runs(), 1);
    assert_eq!(planted.runs(), 0);
    assert!(!said(&model, 0).contains("PLANTED-CONTEXT"));
}

#[test]
fn host_g7_a_plugin_folder_that_cannot_be_read_is_reported_and_skipped() {
    // G7: "A plugin that does not load ... is reported and skipped while the rest loads; it never
    // ends a session."
    let lab = Lab::new();
    let plugin = lab.plugin("present");
    plugin.skill("present", "PRESENT-SKILL-MARK");
    let missing = lab.root.join("plugins/not-there");
    let model = answering("Done.");
    let dirs = [missing.as_path(), plugin.root.as_path()];
    let out = lab.run(lab.exec_command(&model, &dirs, &[], "go"));
    ok(&out);
    assert!(said(&model, 0).contains("PRESENT-SKILL-MARK"));
    assert!(
        stderr(&out).contains(missing.to_str().unwrap()),
        "{}",
        stderr(&out)
    );
}

#[test]
fn host_g4_an_acp_session_lists_skills_runs_hooks_and_reaches_servers() {
    // G3, G4, G5: in an ACP session the skills are listed, the hooks run and the plugin's servers
    // are reached by a program.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.skill("summarize", "ACP-SKILL-MARK");
    let (start, prompt) = (lab.handler("start"), lab.handler("prompt"));
    plugin.on(&[
        (
            "SessionStart",
            &start,
            &Says::always(r#"{"additional_context":"ACP-START-CONTEXT"}"#),
        ),
        ("UserPromptSubmit", &prompt, &Says::nothing()),
    ]);
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let model = Model::start(vec![lookup("weather"), Reply::done("Sunny.")]);
    let mut acp = Acp::start(&lab, &model, &[&plugin], &["--mode", "bypass"]);
    let session = acp.new_session();
    acp.prompt(&session, "what is the weather");
    acp.finish();
    let first = said(&model, 0);
    assert!(first.contains("ACP-SKILL-MARK") && first.contains(&plugin.skill_md("summarize")));
    assert!(first.contains("ACP-START-CONTEXT"), "{first}");
    assert_eq!(prompt.runs(), 1);
    assert!(
        said(&model, 1).contains(&server.reply()),
        "{}",
        said(&model, 1)
    );
}

#[test]
fn host_g2_an_acp_session_loads_the_plugins_of_the_settings() {
    // G2, in the ACP lane.
    let lab = Lab::new();
    let plugin = lab.plugin("from-settings");
    let prompt = lab.handler("prompt");
    plugin.on(&[("UserPromptSubmit", &prompt, &Says::nothing())]);
    lab.settings(&json!({ "plugins": [plugin.path()] }));
    let model = Model::start(vec![]);
    let mut acp = Acp::start(&lab, &model, &[], &[]);
    let session = acp.new_session();
    acp.prompt(&session, "hello");
    acp.finish();
    assert_eq!(prompt.runs(), 1);
}

#[test]
fn host_g2_the_interactive_session_loads_plugin_dir() {
    // G2: `--plugin-dir` on the interactive session; §7.3.4 and §7.3.5 there.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.skill("summarize", "TERMINAL-SKILL-MARK");
    let (start, prompt) = (lab.handler("start"), lab.handler("prompt"));
    plugin.on(&[
        (
            "SessionStart",
            &start,
            &Says::always(r#"{"additional_context":"TERMINAL-START-CONTEXT"}"#),
        ),
        ("UserPromptSubmit", &prompt, &Says::nothing()),
    ]);
    let model = answering("Answered at the terminal.");
    let mut term = Term::start(&model, &["--plugin-dir", plugin.path()]);
    term.type_text("hello there").press(key::ENTER);
    term.wait_for("Answered at the terminal.", Duration::from_secs(30));
    let first = said(&model, 0);
    assert!(first.contains("TERMINAL-SKILL-MARK"), "{first}");
    assert!(first.contains("TERMINAL-START-CONTEXT"), "{first}");
    assert_eq!(start.runs(), 1);
    assert_eq!(prompt.runs(), 1);
    assert!(
        prompt.inputs()[0]["prompt"]
            .as_str()
            .unwrap()
            .contains("hello there")
    );
}
