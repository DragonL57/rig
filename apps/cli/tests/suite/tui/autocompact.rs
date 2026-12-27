//! `/autocompact`: the size a conversation is compacted at, chosen on a scale or typed.

use super::LONG;
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

/// What the settings of `term`'s home hold; nothing before they are written.
fn settings(term: &Term) -> serde_json::Value {
    let file = term.home().join("config/llx/settings.json");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

#[test]
fn a_size_and_a_way_are_chosen_on_one_screen_and_auto_takes_the_size_back() {
    let mut term = Term::start(&Model::start(vec![Reply::done("Hi.")]), &[]);
    term.type_text("/autocompact").press(key::ENTER);
    let screen = term.wait_for("enter apply", LONG);
    assert!(screen.contains("Current setting for"), "{screen}");
    assert!(screen.contains("❯ trim "), "{screen}");
    term.press(key::RIGHT).press(key::RIGHT).press(key::DOWN);
    term.wait_for("❯ summary ", LONG);
    term.press(key::ENTER);
    term.wait_for("100k tokens, summary, from the next request on", LONG);
    assert_eq!(settings(&term)["autocompact"], "100k summary");

    // Esc leaves it as it is; the screen opens on what was chosen.
    term.type_text("/autocompact").press(key::ENTER);
    term.wait_for("Window: 100k tokens", LONG);
    term.press(key::RIGHT).press(key::TAB).press(key::ESC);
    term.wait_for("Nothing changed.", LONG);
    assert_eq!(settings(&term)["autocompact"], "100k summary");

    term.type_text("/autocompact auto trim").press(key::ENTER);
    term.wait_for("trim, from the next request on", LONG);
    assert!(settings(&term).get("autocompact").is_none());
}

#[test]
fn a_size_is_typed_and_one_that_is_none_changes_nothing() {
    let mut term = Term::start(&Model::start(vec![Reply::done("Hi.")]), &[]);
    term.type_text("/autocompact 120k").press(key::ENTER);
    term.wait_for("120k tokens, trim, from the next request on", LONG);
    assert_eq!(settings(&term)["autocompact"], "120k");
    term.type_text("/autocompact 5k").press(key::ENTER);
    term.wait_for("20k or more", LONG);
    // What is not said stays.
    term.type_text("/autocompact summary").press(key::ENTER);
    term.wait_for("120k tokens, summary", LONG);
    assert_eq!(settings(&term)["autocompact"], "120k summary");
    term.type_text("/status").press(key::ENTER);
    term.wait_for("compact    120k tokens, summary", LONG);
}
