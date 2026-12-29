//! The editor setups people copy are what this rig runs: every example file and every JSON
//! block of `docs/editors.md` parses, the docs show the example files as they are, and every
//! launch command they give is one `rig` accepts.

use serde_json::Value;

use super::root;
use crate::common::home::Home;

const EXAMPLES: [&str; 1] = ["examples/editors/zed.settings.json"];

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|why| panic!("{path}: {why}"))
}

/// Each fenced `json` block of `markdown`, with the list indentation around it taken off.
fn json_blocks(markdown: &str) -> Vec<Value> {
    let mut blocks = vec![];
    let mut open: Option<(usize, String)> = None;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        match &mut open {
            None if trimmed == "```json" => open = Some((indent, String::new())),
            Some(_) if trimmed == "```" => {
                let (_, text) = open.take().unwrap();
                let value = serde_json::from_str(&text)
                    .unwrap_or_else(|why| panic!("docs/editors.md: a json block: {why}\n{text}"));
                blocks.push(value);
            }
            Some((by, text)) => {
                text.push_str(line.get(*by..).unwrap_or(trimmed));
                text.push('\n');
            }
            None => {}
        }
    }
    assert!(
        open.is_none(),
        "docs/editors.md: a json block is not closed"
    );
    blocks
}

/// The words after `rig` of every agent entry of an editor's settings.
fn launches(settings: &Value) -> Vec<Vec<String>> {
    ["agent_servers", "acp.agents"]
        .iter()
        .filter_map(|key| settings.get(key)?.as_object())
        .flat_map(|agents| agents.values())
        .map(|agent| {
            let command = agent["command"].as_str().unwrap();
            assert!(command.ends_with("/rig"), "an agent runs rig: {command}");
            let args = agent["args"].as_array().unwrap();
            args.iter()
                .map(|arg| arg.as_str().unwrap().to_string())
                .collect()
        })
        .collect()
}

/// `rig` with these words parses: clap refuses an unknown command or flag before `--help`.
fn accepted(home: &Home, words: &[String]) {
    let mut argv: Vec<&str> = words.iter().map(String::as_str).collect();
    argv.push("--help");
    let out = home.run(&argv);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "rig {}: {said}", words.join(" "));
}

#[test]
fn every_editor_example_is_in_the_docs_and_launches_a_command_rig_accepts() {
    let docs = json_blocks(&read("docs/editors.md"));
    let home = Home::new();
    let mut seen = 0;
    for path in EXAMPLES {
        let example: Value = serde_json::from_str(&read(path)).unwrap();
        assert!(
            docs.contains(&example),
            "docs/editors.md does not show {path} as it is"
        );
        for words in launches(&example) {
            assert_eq!(words.first().map(String::as_str), Some("acp"), "{path}");
            accepted(&home, &words);
            seen += 1;
        }
    }
    assert_eq!(seen, EXAMPLES.len(), "each example has one agent entry");
    for block in &docs {
        for words in launches(block) {
            accepted(&home, &words);
        }
    }
}

#[test]
fn every_terminal_launch_the_docs_give_is_one_rig_accepts() {
    let home = Home::new();
    let mut seen = 0;
    for path in [
        "examples/editors/acpx.sh",
        "docs/editors.md",
        "docs/reference.md",
        "README.md",
    ] {
        for quoted in read(path).split('\'').skip(1).step_by(2) {
            let Some(rest) = quoted.strip_prefix("rig acp") else {
                continue;
            };
            let mut words = vec!["acp".to_string()];
            words.extend(rest.split_whitespace().map(str::to_string));
            accepted(&home, &words);
            seen += 1;
        }
        for code in read(path).split('`').skip(1).step_by(2) {
            let Some(rest) = code.strip_prefix("rig acp") else {
                continue;
            };
            if rest.is_empty() || rest.starts_with(' ') {
                let mut words = vec!["acp".to_string()];
                words.extend(rest.split_whitespace().map(str::to_string));
                accepted(&home, &words);
                seen += 1;
            }
        }
    }
    assert!(seen >= 4, "the docs give `rig acp` launches: found {seen}");
}
