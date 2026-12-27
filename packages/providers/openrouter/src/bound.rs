//! A model's signed reasoning is bound to the conversation it was written in. Once what came before
//! it has changed (old outputs taken out as a conversation came to its size, C10; other tools), its
//! host refuses the whole request for it. The parts a refused request sent are let go of, and never
//! sent again, so one change costs one request more; what the model writes since is of the
//! conversation as it is, and goes back.

use std::collections::HashSet;

use serde_json::Value;

/// Where a turn's reasoning goes back (`carry`).
const DETAILS: &str = "reasoning_details";

/// Whether a refusal is of reasoning a changed conversation no longer matches.
pub(crate) fn refused(message: &str) -> bool {
    message.contains("bound to a different conversation")
        || message.contains("`signature`") && message.contains("`thinking`")
}

/// The reasoning `body` sends, by what each part is known by.
pub(crate) fn sent(body: &Value) -> Vec<String> {
    let turns = body["messages"].as_array().into_iter().flatten();
    let parts = turns.filter_map(|turn| turn[DETAILS].as_array()).flatten();
    parts.filter_map(known).map(str::to_string).collect()
}

/// `body` without the turns' reasoning that holds a part of `gone`.
pub(crate) fn without(body: &mut Value, gone: &HashSet<String>) {
    if gone.is_empty() {
        return;
    }
    let turns = body["messages"].as_array_mut().into_iter().flatten();
    for turn in turns.filter_map(Value::as_object_mut) {
        let parts = turn.get(DETAILS).and_then(Value::as_array);
        // One turn's parts are signed together: all of them go, or none.
        if parts
            .into_iter()
            .flatten()
            .filter_map(known)
            .any(|part| gone.contains(part))
        {
            turn.remove(DETAILS);
        }
    }
}

/// What a part is known by: its signature, or the data it is sealed in.
fn known(part: &Value) -> Option<&str> {
    part["signature"].as_str().or_else(|| part["data"].as_str())
}
