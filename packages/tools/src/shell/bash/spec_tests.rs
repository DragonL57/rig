use super::super::super::background::{MAX_BACKGROUND_MS, WAIT_MS};
use super::super::{DEFAULT_TIMEOUT_MS, MAX_TIMEOUT_MS};
use super::*;

#[test]
fn the_times_it_says_are_those_it_is_held_to() {
    let timeout = arguments().schema()["properties"]["timeout_ms"].clone();
    assert_eq!(timeout["maximum"], MAX_BACKGROUND_MS);
    for time in [WAIT_MS, MAX_TIMEOUT_MS, MAX_BACKGROUND_MS] {
        let said = timeout["description"].to_string();
        assert!(said.contains(&time.to_string()), "{time}: {said}");
    }
    // In few words, of a command that no job takes over.
    let few = brief("sh", 100);
    assert!(few.contains(&format!(
        "default {DEFAULT_TIMEOUT_MS}, at most {MAX_TIMEOUT_MS}"
    )));
    let limit = Input::stated(include_str!("told/brief.json"), None).schema();
    assert_eq!(limit["properties"]["timeout_ms"]["maximum"], MAX_TIMEOUT_MS);
}

#[test]
fn the_network_parameter_is_what_the_model_is_told_about() {
    let full = arguments().schema();
    assert_eq!(full["properties"]["network"]["type"], "boolean");
    assert!(full["properties"].get("escalate").is_none());
    let few = Input::stated(include_str!("told/brief.json"), None).schema();
    assert_eq!(few["properties"]["network"]["type"], "boolean");
    let told = description("sh", 10000);
    assert!(told.contains("`network: true`"), "{told}");
    assert!(!told.contains("person is asked"), "{told}");
}

#[test]
fn the_guards_are_told_in_the_full_and_short_descriptions() {
    for told in [description("sh", 10000), brief("sh", 10000)] {
        assert!(
            told.contains("Refused") || told.contains("refused"),
            "{told}"
        );
        assert!(told.contains("script file"), "{told}");
        assert!(told.contains("destructive delete"), "{told}");
        assert!(told.contains("exact same `bash` command again"), "{told}");
    }
}
