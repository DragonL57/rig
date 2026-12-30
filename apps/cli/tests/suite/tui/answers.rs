//! The answer as the interface draws it, and what the model is told so that it writes one the
//! interface can draw.

use serde_json::json;

use super::LONG;
use crate::common::home::Home;
use crate::common::model::{Model, Reply, Sent, progress, wrote};
use crate::common::term::{Term, key};

#[test]
fn a_session_tells_the_model_the_forms_and_draws_the_one_it_writes() {
    let answer = "> [!STEPS] Cut a release\n1. **Run the checks.**\n2. **Tag it.**\n";
    let model = Model::start(vec![Reply::done(answer)]);
    let mut term = Term::start(&model, &[]);
    term.type_text("how do I release").press(key::ENTER);
    let screen = term.wait_for("Tag it.", LONG);
    // Steps, not the quote and the list they were written as.
    assert!(screen.contains("Cut a release"), "{screen}");
    assert!(!screen.contains("[!STEPS]"), "{screen}");
    let sent = model.requests()[0].to_string();
    assert!(sent.contains("# Human Writing"), "{sent}");
    assert!(sent.contains("# Answer format"), "{sent}");
    assert!(sent.contains("# Native rendering"), "{sent}");
    assert!(sent.contains("> [!STEPS]") && sent.contains("> [!SOURCES]"));
}

#[test]
fn an_answer_nothing_draws_is_asked_for_as_it_is() {
    // Through a pipe the answer is printed as written: a form there would be noise.
    let home = Home::new();
    let model = Model::start(vec![Reply::done("Done.")]);
    let out = home.exec(&model, &["exec", "x"], "");
    assert_eq!(out.status.code(), Some(0));
    let sent = model.requests()[0].to_string();
    assert!(sent.contains("<environment>"), "{sent}");
    // The system prompt carries Human Writing; the context holds no native forms.
    assert!(sent.contains("# Human Writing"), "{sent}");
    assert!(
        !sent.contains("# Answer format")
            && !sent.contains("# Native rendering")
            && !sent.contains("[!STEPS]"),
        "{sent}"
    );
}

#[test]
fn a_human_answer_is_drawn_with_its_native_forms_and_no_markup() {
    let answer = "You can fix the parser in two steps.\n\n\
        > The parser reads one token at a time.\n\n\
        > [!STEPS] Fix the parser\n\
        1. **Read the tokenizer.**\n\
        2. **Add a test.**\n\n\
        Here is where your situation sits.\n\n\
        > [!TABS]\n\
        #### Best case\n\
        - Small change, one test.\n\n\
        #### Neutral case\n\
        - Two files, one check.\n\n\
        #### Worst case\n\
        - Rewrite the parser.\n\n\
        ---\n\
        Pick the best case for a small fix.\n\n\
        **What's next?** Run **Read the tokenizer**.";
    let model = Model::start(vec![Reply::done(answer)]);
    let mut term = Term::start(&model, &[]);
    term.type_text("how do I fix the parser").press(key::ENTER);
    let screen = term.wait_for("Pick the best case for a small fix.", LONG);
    assert!(
        screen.contains("You can fix the parser in two steps."),
        "{screen}"
    );
    assert!(
        screen.contains("The parser reads one token at a time."),
        "{screen}"
    );
    assert!(screen.contains("Fix the parser"), "{screen}");
    assert!(screen.contains("Best case"), "{screen}");
    assert!(screen.contains("Neutral case"), "{screen}");
    assert!(screen.contains("Worst case"), "{screen}");
    assert!(
        !screen.contains("[!STEPS]") && !screen.contains("[!TABS]") && !screen.contains("####"),
        "{screen}"
    );
    assert!(screen.contains("What's next?"), "{screen}");
    assert!(!screen.contains("**"), "{screen}");
}

#[test]
fn the_first_words_are_on_screen_before_the_model_has_written_its_reply() {
    let gate = std::env::temp_dir().join(format!("rig-held-{}", std::process::id()));
    let _ = std::fs::remove_file(&gate);
    let first = "Hash maps hash each key.\n\nThe hash picks ";
    let model = Model::start(vec![Reply::Held(
        first.into(),
        gate.clone(),
        "a bucket.\n\nThe end of the answer.".into(),
    )]);
    let mut term = Term::start(&model, &[]);
    term.type_text("explain hash maps").press(key::ENTER);
    let screen = term.wait_for("The hash picks", LONG);
    // The reply is still being written: its first words show over the working line.
    assert!(screen.contains("Hash maps hash each key."), "{screen}");
    assert!(!screen.contains("The end of the answer."), "{screen}");
    assert!(screen.contains("Working"), "{screen}");
    std::fs::write(&gate, "").unwrap();
    let screen = term.wait_for("Worked for", LONG);
    let _ = std::fs::remove_file(&gate);
    // Once said whole, each word stands once, in the answer's place.
    assert_eq!(
        screen.matches("Hash maps hash each key.").count(),
        1,
        "{screen}"
    );
    assert!(screen.contains("The hash picks a bucket."), "{screen}");
    assert!(screen.contains("The end of the answer."), "{screen}");
}

#[test]
fn a_model_on_this_machine_shows_how_fast_it_reads_and_writes() {
    let gate = |name: &str| {
        let file = std::env::temp_dir().join(format!("rig-pace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        file
    };
    let (read, written) = (gate("read"), gate("written"));
    let model = Model::start(vec![Reply::Events(vec![
        progress(1480, 896, 2_000),
        Sent::Until(read.clone()),
        wrote(&json!({"content": "The bug is "}), (17, 2900.1), None),
        Sent::Until(written.clone()),
        wrote(
            &json!({"content": "in the parser."}),
            (143, 24_200.0),
            Some("stop"),
        ),
    ])]);
    let mut term = Term::with_local(&model);
    term.type_text("/model").press(key::ENTER);
    term.wait_for("Local: box 1", LONG);
    term.press(key::BACK_TAB).press(key::ENTER);
    term.wait_for("Now box · local-model", LONG);
    term.type_text("find the bug").press(key::ENTER);
    term.wait_for("Reading 896 of 1.5k tokens · 290/s (", LONG);
    std::fs::write(&read, "").unwrap();
    let screen = term.wait_for("· 5.9 tokens/s · esc stop)", LONG);
    assert!(screen.contains("Working ("), "{screen}");
    assert!(!screen.contains("Reading"), "{screen}");
    std::fs::write(&written, "").unwrap();
    let screen = term.wait_for("Worked for", LONG);
    assert!(
        screen.contains(" · 1 turn · 5.9 tokens/s · $0.0000 ─"),
        "{screen}"
    );
    for file in [read, written] {
        let _ = std::fs::remove_file(file);
    }
}

#[test]
fn the_footer_fill_updates_live_between_two_replies_in_one_task() {
    let go = std::env::temp_dir().join(format!("rig-fill-{}", std::process::id()));
    let _ = std::fs::remove_file(&go);
    let event = |delta: serde_json::Value, usage: Option<(u64, u64)>, finish: Option<&str>| {
        let mut body = json!({"model": "anthropic/claude-haiku-5.5",
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
        if let Some((input, output)) = usage {
            body["usage"] = json!({"prompt_tokens": input, "completion_tokens": output,
                "cost": 0.001});
        }
        Sent::Event(body)
    };
    // The default model's window is 1,000,000: 15,700 / 1M = 1.57% rounds to 2%, and
    // 134,567 / 1M = 13.4567% rounds to 13% (whole percents, compact window).
    let model = Model::start(vec![
        Reply::Events(vec![
            event(
                json!({"tool_calls": [{"index": 0, "id": "c1", "type": "function",
                    "function": {"name": "bash",
                        "arguments": "{\"command\": \"echo one\"}"}}]}),
                None,
                None,
            ),
            event(json!({}), Some((15_000, 700)), Some("tool_calls")),
        ]),
        Reply::Events(vec![
            event(json!({"content": "Done."}), None, None),
            Sent::Until(go.clone()),
            event(json!({}), Some((134_000, 567)), Some("stop")),
        ]),
    ]);
    let mut term = Term::start(&model, &["-y"]);
    term.type_text("what does calc.py hold?").press(key::ENTER);
    let screen = term.wait_for("2%/1M", LONG);
    assert!(!screen.contains("context left"), "{screen}");
    assert!(!screen.contains("Worked for"), "{screen}");
    std::fs::write(&go, "").unwrap();
    let screen = term.wait_for("13%/1M", LONG);
    assert!(!screen.contains("2%/1M"), "{screen}");
    assert!(!screen.contains("context left"), "{screen}");
    term.wait_for("Worked for", LONG);
    let _ = std::fs::remove_file(&go);
}

#[test]
fn selecting_and_copying_does_not_stop_a_running_task() {
    let gate = std::env::temp_dir().join(format!("rig-copy-{}", std::process::id()));
    let _ = std::fs::remove_file(&gate);
    let model = Model::start(vec![Reply::Held(
        "Hash maps hash each key.\n\nThe hash picks ".into(),
        gate.clone(),
        "a bucket.\n\nThe end of the answer.".into(),
    )]);
    let mut term = Term::start(&model, &[]);
    term.type_text("explain hash maps").press(key::ENTER);
    let screen = term.wait_for("The hash picks", LONG);
    let row = screen
        .lines()
        .position(|line| line.contains("Hash maps hash each key."))
        .unwrap()
        + 1;
    term.type_text("keep this draft");
    let mouse = format!("\x1b[<0;1;{row}M\x1b[<32;24;{row}M\x1b[<0;24;{row}m");
    term.press(&mouse);
    assert!(term.has_inverse(), "the selected text is highlighted");
    term.press(key::CTRL_C);
    let screen = term.wait_for("Copied the selection", LONG);
    assert!(
        term.has_inverse(),
        "copying keeps the selection highlighted"
    );
    term.press(key::ESC);
    assert!(!term.has_inverse(), "Esc clears the selection");
    assert!(screen.contains("Working"), "{screen}");
    assert!(screen.contains("keep this draft"), "{screen}");
    assert!(!screen.contains("The end of the answer."), "{screen}");
    std::fs::write(&gate, "").unwrap();
    let screen = term.wait_for("The end of the answer.", LONG);
    assert!(screen.contains("Worked for"), "{screen}");
    let _ = std::fs::remove_file(&gate);
}

#[test]
fn selecting_on_a_quiet_screen_highlights_immediately() {
    let model = Model::start(vec![Reply::done("Hash maps hash each key.")]);
    let mut term = Term::start(&model, &[]);
    term.type_text("explain hash maps").press(key::ENTER);
    let screen = term.wait_for("Hash maps hash each key.", LONG);
    let row = screen
        .lines()
        .position(|line| line.contains("Hash maps hash each key."))
        .unwrap()
        + 1;
    term.press(&format!(
        "\x1b[<0;1;{row}M\x1b[<32;24;{row}M\x1b[<0;24;{row}m"
    ));
    assert!(term.has_inverse(), "the selected text is highlighted");
}
