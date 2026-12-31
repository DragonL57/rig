//! Plugins stay cheap (the loop's goal: "plugins add little to startup and to each tool call"):
//! each bound is measured against a run without plugins on the same build, the runs interleaved
//! and the fastest of each kept, so a loaded machine slows both sides alike. The bounds are
//! generous; they catch work done per plugin or per call that should not be done at all.

use std::time::{Duration, Instant};

use serde_json::json;

use super::kit::{Lab, MCP_SCHEMA, Plugin, Says, bash, ok};
use crate::common::model::{Model, Reply, said};

const ROUNDS: usize = 3;

/// The fastest of `ROUNDS` runs of `exec` with `plugins` and of the same without them, made
/// alternately; `script` makes each run's model.
fn fastest(
    lab: &Lab,
    plugins: &[&Plugin],
    script: &dyn Fn() -> Model,
) -> (Duration, Duration, Model) {
    let (mut bare, mut with) = (Duration::MAX, Duration::MAX);
    let mut last = None;
    for _ in 0..ROUNDS {
        let model = script();
        let started = Instant::now();
        ok(&lab.exec(&model, &[], &[], "go"));
        bare = bare.min(started.elapsed());
        let model = script();
        let started = Instant::now();
        ok(&lab.exec(&model, plugins, &[], "go"));
        with = with.min(started.elapsed());
        last = Some(model);
    }
    (bare, with, last.unwrap())
}

/// Fifty plugins, each with two skills, a server and hooks for tool calls.
fn fifty(lab: &Lab) -> Vec<Plugin> {
    (0..50)
        .map(|at| {
            let plugin = lab.plugin(&format!("plugin-{at}"));
            plugin.skill(&format!("first-{at}"), &format!("First skill of plugin {at}. FIRST-{at}-MARK"));
            plugin.skill(&format!("second-{at}"), &format!("Second skill of plugin {at}."));
            plugin.script("servers/idle", "#!/bin/sh\nwhile read -r line; do :; done\n");
            plugin.mcp(&json!({"$schema": MCP_SCHEMA,
                "mcpServers": {format!("idle-{at}"): {"type": "stdio", "command": "./servers/idle"}}}));
            plugin.script("hooks/noop", "#!/bin/sh\nwhile read -r line; do :; done\n");
            plugin.hooks(&json!({"$schema": super::kit::HOOKS_SCHEMA, "hooks": {
                "PreToolUse": [{"command": "./hooks/noop"}],
                "PostToolUse": [{"command": "./hooks/noop"}]
            }}));
            plugin
        })
        .collect()
}

#[test]
fn perf_fifty_plugins_add_little_to_startup() {
    // Fifty plugins with skills, servers and hooks add under 750 ms to an `exec` that answers at
    // once (none of their processes need to start).
    let lab = Lab::new();
    let plugins = fifty(&lab);
    let plugins: Vec<&Plugin> = plugins.iter().collect();
    let (bare, with, model) = fastest(&lab, &plugins, &|| Model::start(vec![Reply::done("Done.")]));
    let first = said(&model, 0);
    assert!(
        first.contains("FIRST-0-MARK") && first.contains("FIRST-49-MARK"),
        "{first}"
    );
    let added = with.saturating_sub(bare);
    assert!(
        added < Duration::from_millis(750),
        "{added:?} added ({bare:?} without)"
    );
}

/// A task of ten commands.
fn ten_calls() -> Model {
    let mut script: Vec<Reply> = (0..10).map(|at| bash(&format!("echo call-{at}"))).collect();
    script.push(Reply::done("Done."));
    Model::start(script)
}

#[test]
fn perf_a_no_op_pre_tool_hook_adds_little_to_each_call() {
    // A PreToolUse handler that has no opinion adds under 150 ms to each tool call.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let pre = lab.handler("pre");
    plugin.on(&[("PreToolUse", &pre, &Says::nothing())]);
    let (bare, with, _) = fastest(&lab, &[&plugin], &ten_calls);
    assert_eq!(pre.runs(), 10 * ROUNDS);
    let added = with.saturating_sub(bare) / 10;
    assert!(
        added < Duration::from_millis(150),
        "{added:?} a call ({bare:?} without)"
    );
}

#[test]
fn perf_plugins_without_tool_hooks_add_nothing_to_each_call() {
    // Fifty plugins with skills and servers but no tool hooks add under 30 ms to each tool call.
    let lab = Lab::new();
    let plugins: Vec<Plugin> = (0..50)
        .map(|at| {
            let plugin = lab.plugin(&format!("quiet-{at}"));
            plugin.skill(&format!("skill-{at}"), &format!("QUIET-{at}-MARK"));
            plugin
        })
        .collect();
    let plugins: Vec<&Plugin> = plugins.iter().collect();
    let (bare_one, with_one, _) =
        fastest(&lab, &plugins, &|| Model::start(vec![Reply::done("Done.")]));
    let (bare_ten, with_ten, model) = fastest(&lab, &plugins, &ten_calls);
    assert!(said(&model, 0).contains("QUIET-49-MARK"));
    let startup = with_one.saturating_sub(bare_one);
    let added = with_ten.saturating_sub(bare_ten).saturating_sub(startup) / 10;
    assert!(added < Duration::from_millis(30), "{added:?} a call");
}
