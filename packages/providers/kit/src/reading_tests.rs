use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use super::*;

/// The text of an event of this test's wire, `{"t": "…"}`, or its reasoning's, `{"r": "…"}`.
fn text(event: &Value) -> Option<Said<'_>> {
    (event["t"].as_str().map(Said::Words)).or_else(|| event["r"].as_str().map(Said::Thought))
}

/// What an event of this test's wire says of its pace, `{"p": 7}`, tokens written.
fn pace(event: &Value) -> Option<Pace> {
    let written = event["p"].as_u64()?;
    Some(Pace {
        written,
        ..Pace::default()
    })
}

/// What went on, `+text` for more, `7/s` for a pace and `!` for again.
fn read(every: Duration, attempts: &[&[&str]]) -> Vec<String> {
    let seen = Mutex::new(vec![]);
    let to = |piece: Piece<'_>| {
        let said = match piece {
            Piece::More(text) => format!("+{text}"),
            Piece::Thought(text) => format!("~{text}"),
            Piece::Pace(pace) => format!("{}/s", pace.written),
            Piece::Again => "!".into(),
        };
        seen.lock().unwrap().push(said);
    };
    let mut reading = Reading::new(text, &to).paced(pace);
    reading.held.every = every;
    for events in attempts {
        reading.attempt();
        for event in *events {
            reading.arrived(format!("data: {event}\n\n").as_bytes());
        }
        reading.ended();
    }
    seen.into_inner().unwrap()
}

#[test]
fn each_piece_goes_on_as_it_comes_when_nothing_holds_it() {
    let events: &[&str] = &[r#"{"t":"Hel"}"#, r#"{"x":"other"}"#, r#"{"t":"lo"}"#];
    assert_eq!(read(Duration::ZERO, &[events]), ["+Hel", "+lo"]);
}

#[test]
fn the_first_piece_goes_at_once_and_the_rest_together_at_the_end() {
    let events: &[&str] = &[r#"{"t":"a"}"#, r#"{"t":"b"}"#, r#"{"t":"c"}"#];
    let long = Duration::from_secs(3600);
    assert_eq!(read(long, &[events]), ["+a", "+bc"]);
}

#[test]
fn a_reply_asked_again_after_some_text_went_on_says_so_once() {
    let cut: &[&str] = &[r#"{"t":"half"}"#];
    let refused: &[&str] = &[r#"{"error":"busy"}"#];
    let whole: &[&str] = &[r#"{"t":"whole"}"#];
    assert_eq!(
        read(Duration::ZERO, &[refused, cut, refused, whole]),
        ["+half", "!", "+whole"]
    );
}

#[test]
fn a_reply_nobody_reads_parses_nothing() {
    let mut reading = Reading::none();
    reading.attempt();
    reading.arrived(b"data: {\"t\":\"x\"}\n\n");
    reading.ended();
    assert!(reading.held.text.is_empty());
}

#[test]
fn the_reasoning_goes_on_apart_and_all_of_it_before_the_words_that_follow() {
    let events: &[&str] = &[
        r#"{"r":"Weighing"}"#,
        r#"{"r":" the options"}"#,
        r#"{"t":"Use"}"#,
        r#"{"t":" a map."}"#,
    ];
    let long = Duration::from_secs(3600);
    assert_eq!(
        read(long, &[events]),
        ["~Weighing", "~ the options", "+Use", "+ a map."]
    );
}

#[test]
fn the_hosts_pace_goes_on_as_often_as_the_words_and_the_last_of_it_alone() {
    let events: &[&str] = &[r#"{"p":0}"#, r#"{"p":1,"t":"a"}"#, r#"{"p":2,"t":"b"}"#];
    assert_eq!(
        read(Duration::ZERO, &[events]),
        ["0/s", "1/s", "+a", "2/s", "+b"]
    );
    let long = Duration::from_secs(3600);
    assert_eq!(read(long, &[events]), ["0/s", "2/s", "+ab"]);
}

#[test]
fn a_pace_told_before_the_request_is_asked_again_is_void_as_its_words_are() {
    let cut: &[&str] = &[r#"{"p":5}"#];
    let whole: &[&str] = &[r#"{"t":"whole"}"#];
    assert_eq!(read(Duration::ZERO, &[cut, whole]), ["5/s", "!", "+whole"]);
}

#[test]
fn the_clock_starts_at_the_first_piece_of_the_reply_a_call_too() {
    let to = |_: Piece<'_>| {};
    let called = |event: &Value| event.get("call").map(|_| Said::Unread);
    let mut reading = Reading::new(called, &to);
    reading.attempt();
    reading.arrived(b": waiting\n\ndata: {\"p\":1}\n\n");
    reading.ended();
    assert_eq!(reading.clock(), None, "nothing of the reply came");
    reading.attempt();
    reading.asked = (reading.asked).and_then(|at| at.checked_sub(Duration::from_secs(9)));
    reading.arrived(b"data: {\"call\":1}\n\n");
    reading.begun = (reading.begun).and_then(|at| at.checked_sub(Duration::from_secs(4)));
    reading.ended();
    let (first, written) = reading.clock().unwrap();
    assert!((4_900..6_000).contains(&first), "{first}");
    assert!((4_000..5_000).contains(&written), "{written}");
}
