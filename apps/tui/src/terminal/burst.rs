//! Keys that came at once from a console that does not mark a paste: Windows hands a pasted text over
//! as if it were typed, each line's end an Enter, which would send the first line alone. No one
//! types so fast, so such a run of keys is read as the paste it is.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use super::Input;

/// The fewest keys that are a paste.
const LEAST: usize = 4;

/// What the interface takes of `events`, which came at once.
pub(super) fn inputs(events: Vec<Event>) -> Vec<Input> {
    let mut inputs = vec![];
    let mut run = vec![];
    // What is no input (a key let go) stands between the keys of a paste.
    for input in events.into_iter().filter_map(super::input) {
        match input {
            Input::Key(key) if text(&key).is_some() => run.push(typed(key)),
            Input::Key(key) => {
                settle(&mut run, &mut inputs);
                inputs.push(Input::Key(typed(key)));
            }
            input @ (Input::Mouse(_)
            | Input::Paste(_)
            | Input::Resize(..)
            | Input::Frame(_)
            | Input::Files(_)) => {
                settle(&mut run, &mut inputs);
                inputs.push(input);
            }
        }
    }
    settle(&mut run, &mut inputs);
    inputs
}

/// `run` ended: a paste when it has more than one could type and a line's end in it, else its keys.
fn settle(run: &mut Vec<KeyEvent>, inputs: &mut Vec<Input>) {
    let pasted = run.len() >= LEAST && run.iter().any(|key| key.code == KeyCode::Enter);
    let keys = std::mem::take(run);
    match pasted {
        true => inputs.push(Input::Paste(keys.iter().filter_map(text).collect())),
        false => inputs.extend(keys.into_iter().map(Input::Key)),
    }
}

/// The character `key` writes in a text, when it writes one.
fn text(key: &KeyEvent) -> Option<char> {
    let plain = (typed(*key).modifiers - KeyModifiers::SHIFT).is_empty();
    if let KeyCode::Char(c) = key.code {
        return plain.then_some(c);
    }
    let written = [(KeyCode::Enter, '\n'), (KeyCode::Tab, '\t')];
    let found = written.iter().find(|(code, _)| *code == key.code);
    found.filter(|_| key.modifiers.is_empty()).map(|(_, c)| *c)
}

/// `key` as the person meant it: AltGr, which writes `@` or `{` on many keyboards, is told as Ctrl
/// and Alt held together.
fn typed(mut key: KeyEvent) -> KeyEvent {
    let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    if matches!(key.code, KeyCode::Char(_)) && key.modifiers.contains(altgr) {
        key.modifiers -= altgr;
    }
    key
}

#[cfg(test)]
#[path = "burst_tests.rs"]
mod tests;
