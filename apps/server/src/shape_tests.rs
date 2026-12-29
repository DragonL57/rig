use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::json;

use super::*;

#[test]
fn what_the_check_cannot_hold_data_to_is_said_once_as_the_run_starts() {
    let schema = Checked::new(json!({"type": "object", "properties": {
        "id": {"type": "string", "pattern": "^(?!x)[a-z]+$"},
        "at": {"type": "string", "format": "idn-email"},
        "tag": {"pattern": "(?=y)"},
        "day": {"type": "string", "format": "date", "pattern": "^[0-9-]+$"}
    }}));
    let note = schema.unchecked_note().unwrap();
    assert!(
        note.starts_with("rig: --schema: format, pattern are not checked (the model is told them;"),
        "{note}"
    );
    let one = Checked::new(json!({"pattern": "(a)\\1"}))
        .unchecked_note()
        .unwrap();
    assert!(
        one.starts_with("rig: --schema: pattern is not checked (the model is told it;"),
        "{one}"
    );
    assert_eq!(
        Checked::new(json!({"type": "object"})).unchecked_note(),
        None
    );
    // A field named as a keyword is a field.
    assert_eq!(
        Checked::new(json!({"properties": {"format": {"type": "string"}}})).unchecked_note(),
        None
    );
}

#[test]
fn the_agent_is_told_the_schema_and_every_way_data_breaks_it() {
    let schema = Checked::new(
        json!({"type": "object", "required": ["n"], "properties": {"n": {"type": "integer", "minimum": 1}}}),
    );
    assert_eq!(schema.schema()["required"], json!(["n"]));
    assert!(schema.mismatches(&json!({"n": 3})).is_empty());
    assert_eq!(
        schema.mismatches(&json!({"n": 0})),
        ["data.n must be >= 1 (is 0)"]
    );
}

/// Each level names the next one twice: 30 of them ask the last 2^30 times when no answer is kept.
#[test]
fn a_small_schema_that_doubles_at_every_level_does_not_hold_the_run() {
    let mut defs = serde_json::Map::new();
    for level in 0..30 {
        let next = json!({"$ref": format!("#/$defs/d{}", level + 1)});
        defs.insert(format!("d{level}"), json!({"allOf": [next, next]}));
    }
    defs.insert("d30".into(), json!({"type": "string"}));
    let schema = json!({"$defs": defs, "$ref": "#/$defs/d0"});
    let (answer, answered) = mpsc::sync_channel(1);
    let check = move || {
        let checked = Checked::new(schema);
        let (fits, breaks) = (
            checked.mismatches(&json!("a")),
            checked.mismatches(&json!(1)),
        );
        let _ = answer.send((fits, breaks));
    };
    thread::Builder::new()
        .name("doubling schema".into())
        .spawn(check)
        .unwrap();
    let (fits, breaks) = answered
        .recv_timeout(Duration::from_secs(20))
        .expect("the check answers");
    assert!(fits.is_empty(), "{fits:?}");
    assert_eq!(breaks[0], "data must be string (is integer)");
}
