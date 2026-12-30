use serde_json::json;

use super::*;
use crate::testing::{fake_ui, quiet};
use protocol::ToClient;

/// The `Total` frames told so far to the session the agent works for.
fn totals(frames: &std::sync::mpsc::Receiver<ToClient>) -> Vec<protocol::Total> {
    frames
        .try_iter()
        .filter_map(|frame| match frame {
            ToClient::Event {
                event: Event::Total(total),
                ..
            } => Some(total),
            ToClient::Event { .. }
            | ToClient::Ask { .. }
            | ToClient::Resolved { .. }
            | ToClient::Done { .. } => None,
        })
        .collect()
}

/// The steps told so far to the session the agent works for.
fn steps(frames: &std::sync::mpsc::Receiver<ToClient>) -> Vec<String> {
    frames
        .try_iter()
        .filter_map(|frame| match frame {
            ToClient::Event {
                event: Event::Step(line),
                ..
            } => Some(line),
            ToClient::Event { .. }
            | ToClient::Ask { .. }
            | ToClient::Resolved { .. }
            | ToClient::Done { .. } => None,
        })
        .collect()
}

#[test]
fn a_command_of_an_agents_is_said_to_have_run_once_it_did() {
    // The bug: `scout: Ran make` as the command began, and still while it ran.
    let (ui, frames) = fake_ui();
    let output = quiet().in_ui(Some(ui));
    let watch = Watch {
        output: &output,
        id: "s1",
        name: "scout",
        written: Written::default(),
        patches: AtomicUsize::new(0),
    };
    let call = ToolCall {
        id: "c1".into(),
        name: "bash".into(),
        arguments: json!({"command": "make"}),
    };
    watch.call(&call);
    assert!(steps(&frames).is_empty(), "it runs still");
    watch.result(&call, &Ok(ToolOutput::from("Exit code: 0".to_string())));
    assert_eq!(steps(&frames), ["scout: Ran make"]);
}

#[test]
fn a_subagents_turn_does_not_take_over_the_sessions_context_fill() {
    let (ui, frames) = fake_ui();
    let output = quiet().in_ui(Some(ui));
    output.set_context_window(983_040);
    output.set_context_used(12_345);
    let watch = Watch {
        output: &output,
        id: "s1",
        name: "scout",
        written: Written::default(),
        patches: AtomicUsize::new(0),
    };
    watch.turn(&Usage {
        input_tokens: 99_999,
        output_tokens: 1,
        cost: 0.001,
        ..Usage::default()
    });
    let told = totals(&frames);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].context_used, 12_345);
    assert_eq!(told[0].context_window, 983_040);
}
