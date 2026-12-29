use contracts::chat::{Message, ToolCall};
use contracts::tool::{Image, Media, Seen, ToolOutput};
use serde_json::{Value, json};

use super::pointer::MARKER;
use super::*;
use crate::fakes::{Mute, tool_results};

/// A conversation of `reads` calls, each reading `fN.rs` with a command and getting `chars`
/// characters back.
fn reading(reads: usize, chars: usize) -> Conversation {
    reading_of(reads, &"x".repeat(chars))
}

/// `reading`, each read getting `report` back.
fn reading_of(reads: usize, report: &str) -> Conversation {
    let commands: Vec<String> = (0..reads).map(|n| format!("cat f{n}.rs")).collect();
    running(&commands, report)
}

/// A conversation of one call per command, each getting `report` back.
fn running(commands: &[String], report: &str) -> Conversation {
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User("Goal: look".into()));
    for (n, command) in commands.iter().enumerate() {
        conversation.push(Message::Assistant {
            text: None,
            calls: vec![ToolCall {
                id: format!("c{n}"),
                name: "shell".into(),
                arguments: json!({"command": command}),
            }],
            carried: vec![],
        });
        conversation.result(&format!("c{n}"), report);
    }
    conversation
}

/// Ten reads of 4,000 characters, those at `rules` of `rules.md`, which the pipeline keeps.
fn reading_rules_at(rules: &[usize]) -> (Pipeline, Conversation) {
    let commands: Vec<String> = (0..10)
        .map(|n| match rules.contains(&n) {
            true => "cat sub/rules.md".to_string(),
            false => format!("cat f{n}.rs"),
        })
        .collect();
    let keep = |call: &ToolCall, _: &str| call.arguments["command"] == json!("cat sub/rules.md");
    let pipeline = Pipeline {
        tail: 2_000,
        ..Pipeline::shedding(Box::new(keep), Box::new(|_| false))
    };
    (pipeline, running(&commands, &"x".repeat(4_000)))
}

fn elided(conversation: &Conversation) -> Vec<bool> {
    tool_results(conversation.messages())
        .iter()
        .map(|content| content.contains(MARKER))
        .collect()
}

/// A ceiling of 20k under a model limit of 40k.
const WIDE: Limits = Limits {
    ceiling: 20_000,
    limit: 40_000,
};

/// A ceiling that is the model's own limit too.
fn at(ceiling: u64) -> Limits {
    Limits {
        ceiling,
        limit: ceiling,
    }
}

/// `conversation` with `reads` more calls after its last, each getting `chars` characters back.
fn read_more(conversation: &mut Conversation, reads: usize, chars: usize) {
    let first = conversation.messages().len();
    for n in first..first + reads {
        conversation.push(Message::Assistant {
            text: None,
            calls: vec![ToolCall {
                id: format!("c{n}"),
                name: "shell".into(),
                arguments: json!({"command": format!("cat f{n}.rs")}),
            }],
            carried: vec![],
        });
        conversation.result(&format!("c{n}"), &"x".repeat(chars));
    }
}

/// Words no stage elides (the goal, say) of about 15k tokens, then `reads` reads of 1k tokens.
fn heavy(reads: usize) -> Conversation {
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User(format!("Goal: {}", "x".repeat(60_000))));
    read_more(&mut conversation, reads, 4_000);
    conversation
}

#[test]
fn a_pass_that_could_not_reach_its_target_does_not_open_again_at_every_request() {
    let pipeline = Pipeline {
        tail: 2_000,
        ..Pipeline::default()
    };
    // 20k: the gate opens at 18k, a pass stops at 6k, under what no stage elides.
    let mut conversation = heavy(5);
    let first = pipeline.prepare(&mut conversation, WIDE, 1.0, &Mute);
    assert!(!first.is_empty(), "past the gate: {first:?}");
    // A read more each turn: no pass until a pass's headroom (12k) has grown.
    for turn in 0..11 {
        read_more(&mut conversation, 1, 4_000);
        let report = pipeline.prepare(&mut conversation, WIDE, 1.0, &Mute);
        assert!(report.is_empty(), "turn {turn}: {report:?}");
    }
    read_more(&mut conversation, 2, 4_000);
    let report = pipeline.prepare(&mut conversation, WIDE, 1.0, &Mute);
    assert!(
        report.did.first().is_some_and(|(_, elided)| *elided >= 5),
        "the grown part goes at once: {report:?}"
    );
}

#[test]
fn past_the_ceiling_but_under_the_models_limit_the_latest_steps_stay() {
    // 15k of the person's words, which never go, and 10 reads (10k) against a ceiling of 20k and a
    // limit of 40k. What the gate leaves (15k and a tail of 5k) is past the ceiling, not the limit.
    let mut conversation = heavy(10);
    Pipeline::default().prepare(&mut conversation, WIDE, 1.0, &Mute);
    assert!(matches!(&conversation.messages()[1], Message::User(said) if said.len() > 60_000));
    let marks = elided(&conversation);
    let (old, latest) = marks.split_at(marks.len() - 4);
    assert!(old.iter().all(|elided| *elided), "{marks:?}");
    assert!(
        latest.iter().all(|elided| !elided),
        "a quarter of the ceiling: {marks:?}"
    );
}

/// The ceiling of a model with `window` tokens at `price`, the person having chosen `size` and `way`.
fn ceiling(size: Size, way: Way, window: u64, price: Price) -> u64 {
    let pipeline = Pipeline::default().choosing(Box::new(move || Choice { size, way }));
    let limits = pipeline.limits(window, price);
    assert!(limits.ceiling <= limits.limit, "{limits:?}");
    limits.ceiling
}

#[test]
fn all_of_a_window_is_what_it_takes_less_a_reserve() {
    let all = |window| ceiling(Size::All, Way::Trim, window, Price::Even);
    assert_eq!(all(0), 128_000 - 16_384, "unknown: 128k assumed");
    assert_eq!(all(32_000), 32_000 - 6_400, "small: 20% reserved");
    assert_eq!(all(200_000), 200_000 - 20_000, "10% above 160k");
    assert_eq!(all(1_000_000), 1_000_000 - 100_000, "a long one whole");
}

#[test]
fn unless_the_person_chose_a_conversation_is_kept_to_the_size_that_pays_best() {
    let all = |window| ceiling(Size::All, Way::Trim, window, Price::Even);
    let best = |way, window, price| ceiling(Size::Best, way, window, price);
    // Of a long window a part, less of it trimmed than summed up; of a small one all.
    let trimmed = best(Way::Trim, 1_000_000, Price::Even);
    let summed = best(Way::Summary, 1_000_000, Price::Even);
    assert!(
        trimmed < summed && summed < all(1_000_000),
        "{trimmed} {summed}"
    );
    assert_eq!(best(Way::Trim, 32_000, Price::Even), all(32_000));
    // Never past where the price goes up, and a price that goes up further on changes nothing.
    for way in [Way::Trim, Way::Summary] {
        assert_eq!(best(way, 1_000_000, Price::DearerPast(100_000)), 100_000);
    }
    let far = Price::DearerPast(500_000);
    assert_eq!(best(Way::Trim, 1_000_000, far), trimmed);
    // Nor does one that goes up before a session is long.
    let early = Price::DearerPast(32_000);
    assert_eq!(best(Way::Trim, 1_000_000, early), trimmed);
    // On the person's own machine only what is read anew costs, and a pass has the rest read anew.
    assert_eq!(best(Way::Trim, 1_000_000, Price::Own), all(1_000_000));
    // What they choose goes over all of it, but not over what the model takes.
    let chosen = |window, price| ceiling(Size::Tokens(200_000), Way::Trim, window, price);
    assert_eq!(chosen(1_000_000, Price::DearerPast(100_000)), 200_000);
    assert_eq!(chosen(128_000, Price::Even), all(128_000));
}

#[test]
fn under_the_gate_nothing_changes_for_the_cache() {
    let mut conversation = reading(10, 4_000);
    let before = tool_results(conversation.messages());
    // About 10k tokens against a 20k ceiling: under 90%.
    let report = Pipeline::default().prepare(&mut conversation, at(20_000), 1.0, &Mute);
    assert!(report.is_empty());
    assert_eq!(tool_results(conversation.messages()), before);
}

#[test]
fn past_the_gate_old_outputs_go_down_to_the_target_and_the_tail_stays() {
    let pipeline = Pipeline {
        tail: 2_000,
        ..Pipeline::default()
    };
    let mut conversation = reading(10, 4_000);
    let report = pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    assert_eq!(report.did, [("outputs", 8)]);
    // The oldest go first, only as many as the target needs; the newest stay whole.
    let marks = elided(&conversation);
    assert!(
        marks[..8].iter().all(|e| *e) && marks[8..].iter().all(|e| !*e),
        "{marks:?}"
    );
    assert!(conversation.tokens() <= 4_400, "{}", conversation.tokens());
    assert!(report.before > 10_000 && report.after == conversation.tokens());
}

#[test]
fn what_was_elided_stays_elided_and_a_second_pass_changes_nothing() {
    let pipeline = Pipeline {
        tail: 2_000,
        ..Pipeline::default()
    };
    let mut conversation = reading(10, 4_000);
    pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    let after = tool_results(conversation.messages());
    let report = pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    assert!(report.is_empty(), "under the gate now: {report:?}");
    assert_eq!(
        tool_results(conversation.messages()),
        after,
        "the prefix is the same for the cache"
    );
}

#[test]
fn an_output_that_quotes_the_marker_is_elided_as_any_other() {
    // A read of this very module, or of rig's own log, says "elided to save context" too.
    let quoting = format!("history.rs: {MARKER}\n{}", "x".repeat(4_000));
    let mut conversation = reading_of(10, &quoting);
    let pipeline = Pipeline {
        tail: 2_000,
        ..Pipeline::default()
    };
    let report = pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    assert_eq!(report.did, [("outputs", 8)]);
    let results = tool_results(conversation.messages());
    assert!(
        results[0].starts_with("[output elided"),
        "{}",
        results[0].len()
    );
}

#[test]
fn a_pointer_is_never_worth_eliding_again() {
    let read = format!(
        "`sed -n '{0},{0}p' /tmp/{1}/1-1.log`",
        usize::MAX,
        "x".repeat(80)
    );
    for read in [None, Some(read.as_str())] {
        assert!(!worth(&pointer(usize::MAX, read)));
        assert!(!worth(&argument(usize::MAX, read)));
    }
}

#[test]
fn large_arguments_go_when_outputs_are_not_enough() {
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User("Goal: write".into()));
    for n in 0..10 {
        conversation.push(Message::Assistant {
            text: None,
            calls: vec![ToolCall {
                id: format!("w{n}"),
                name: "shell".into(),
                arguments: json!({"command": format!("cat > f{n} <<'EOF'\n{}", "y".repeat(4_000))}),
            }],
            carried: vec![],
        });
        conversation.result(&format!("w{n}"), "");
    }
    let pipeline = Pipeline {
        tail: 1_000,
        ..Pipeline::default()
    };
    let report = pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    assert_eq!(report.did[0].0, "call arguments");
    let first = &conversation.messages()[2];
    assert!(matches!(first, Message::Assistant { calls, .. }
            if calls[0].arguments["command"] == json!("[elided to save context: 4017 characters]")));
}

#[test]
fn a_patch_written_as_text_goes_as_large_arguments_do() {
    // A text tool's arguments are the text itself, not an object.
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User("Goal: write".into()));
    for n in 0..10 {
        conversation.push(Message::Assistant {
            text: None,
            calls: vec![ToolCall {
                id: format!("p{n}"),
                name: "patch".into(),
                arguments: json!(format!("*** Begin Patch\n{}", "+y\n".repeat(1_300))),
            }],
            carried: vec![],
        });
        conversation.result(&format!("p{n}"), "");
    }
    let pipeline = Pipeline {
        tail: 1_000,
        ..Pipeline::default()
    };
    let report = pipeline.prepare(&mut conversation, at(14_000), 1.0, &Mute);
    assert_eq!(report.did[0].0, "call arguments");
    let first = &conversation.messages()[2];
    assert!(matches!(first, Message::Assistant { calls, .. }
            if calls[0].arguments == json!("[elided to save context: 3916 characters]")));
}

#[test]
fn the_real_size_counts() {
    // The estimate is 10k, under the gate of a 21k ceiling...
    let mut estimated = reading(10, 4_000);
    let report = Pipeline::default().prepare(&mut estimated, at(21_000), 1.0, &Mute);
    assert!(report.is_empty(), "{report:?}");
    // ...but the model said the real size is twice that: the oldest outputs go.
    let mut conversation = reading(10, 4_000);
    let report = Pipeline::default().prepare(&mut conversation, at(21_000), 2.0, &Mute);
    let marks = elided(&conversation);
    let gone = marks.iter().filter(|e| **e).count();
    assert_eq!(report.did, [("outputs", gone)], "{marks:?}");
    assert!(gone > 0, "{marks:?}");
    assert!(
        marks[..gone].iter().all(|e| *e) && !marks[9],
        "the oldest went, the newest stays: {marks:?}"
    );
}

/// A conversation of `turns` reads, each turn carrying back `model`'s reasoning of `chars`
/// characters.
fn reasoning(turns: usize, model: &str, chars: usize) -> Conversation {
    let mut conversation = Conversation::new("rules");
    conversation.push(Message::User("Goal: look".into()));
    for n in 0..turns {
        conversation.push(Message::Assistant {
            text: None,
            calls: vec![ToolCall {
                id: format!("c{n}"),
                name: "shell".into(),
                arguments: json!({"command": format!("cat f{n}.rs")}),
            }],
            carried: vec![
                json!({"model": model, "item": {"type": "reasoning", "encrypted_content": "x".repeat(chars)}}),
                json!({"model": model, "item": {"type": "message", "phase": "commentary"}}),
            ],
        });
        conversation.result(&format!("c{n}"), &"y".repeat(4_000));
    }
    conversation
}

/// A shed as a provider's: its reasoning items go, its other items stay.
fn reasoning_items(kept: &mut Value) -> bool {
    match kept["item"]["type"] == "reasoning" {
        true => {
            *kept = Value::Null;
            true
        }
        false => false,
    }
}

/// How many reasoning items each turn still carries.
fn sealed(conversation: &Conversation) -> Vec<usize> {
    (conversation.messages().iter())
        .filter_map(|message| {
            let Message::Assistant { carried, .. } = message else {
                return None;
            };
            Some(
                (carried.iter())
                    .filter(|kept| kept["item"]["type"] == "reasoning")
                    .count(),
            )
        })
        .collect()
}

#[test]
fn the_last_turn_keeps_its_reasoning_however_far_its_results_pushed_it() {
    let pipeline = Pipeline::shedding(Box::new(|_, _| false), Box::new(reasoning_items));
    // The last turn made six calls whose results are past the whole tail; even past the limit.
    let mut conversation = reasoning(3, "sol", 40_000);
    conversation.push(Message::Assistant {
        text: None,
        calls: (0..6)
            .map(|n| ToolCall {
                id: format!("p{n}"),
                name: "shell".into(),
                arguments: json!({"command": format!("cat p{n}.rs")}),
            })
            .collect(),
        carried: vec![json!({"model": "sol", "item": {"type": "reasoning", "encrypted_content": "x".repeat(40_000)}})],
    });
    for n in 0..6 {
        conversation.result(&format!("p{n}"), &"y".repeat(16_000));
    }
    pipeline.prepare(&mut conversation, at(100_000), 1.0, &Mute);
    assert_eq!(sealed(&conversation).last(), Some(&1));
    pipeline.prepare(&mut conversation, at(30_000), 1.0, &Mute);
    assert_eq!(sealed(&conversation), [1], "of the steps left, the last");
}

#[test]
fn what_a_turn_carries_back_counts_but_only_for_its_model() {
    let mut conversation = reasoning(4, "sol", 40_000);
    let carrying = conversation.tokens();
    assert!(
        carrying > 40_000,
        "the reasoning is sent, and counts: {carrying}"
    );
    // The same model: nothing goes.
    conversation.for_model("sol");
    assert_eq!(conversation.tokens(), carrying);
    // Another: no provider would send it.
    conversation.for_model("sonnet");
    assert!(conversation.tokens() < 6_000, "{}", conversation.tokens());
    assert_eq!(sealed(&conversation), [0, 0, 0, 0]);
}

#[test]
fn old_reasoning_goes_first_and_the_outputs_stay_while_that_is_enough() {
    let pipeline = Pipeline {
        tail: 2_000,
        ..Pipeline::shedding(Box::new(|_, _| false), Box::new(reasoning_items))
    };
    // Ten turns of 15k reasoning and a 1k output each: about 160k, as much as the ceiling.
    let mut conversation = reasoning(10, "sol", 60_000);
    let report = pipeline.prepare(&mut conversation, at(160_000), 1.0, &Mute);
    assert_eq!(
        report.did.first().map(|(stage, _)| *stage),
        Some("thoughts"),
        "{report:?}"
    );
    assert!(
        report.did.iter().all(|(stage, _)| *stage == "thoughts"),
        "{report:?}"
    );
    let left = sealed(&conversation);
    assert_eq!(left[0], 0, "the oldest went: {left:?}");
    assert_eq!(left[9], 1, "the newest stays: {left:?}");
    assert!(elided(&conversation).iter().all(|e| !e), "no output went");
    // What was not reasoning stays with its turn.
    assert!(conversation.messages().iter().all(|message| {
        let Message::Assistant { carried, .. } = message else {
            return true;
        };
        carried.iter().any(|kept| kept["item"]["type"] == "message")
    }));
}

#[test]
fn an_output_the_app_keeps_stays_while_the_others_around_it_go() {
    let (pipeline, mut conversation) = reading_rules_at(&[1]);
    let report = pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    // The one kept is passed over: the next one goes in its place.
    assert_eq!(report.did, [("outputs", 7)]);
    let marks = elided(&conversation);
    assert_eq!(
        marks,
        [
            true, false, true, true, true, true, true, true, false, false
        ]
    );
}

#[test]
fn of_the_same_call_only_the_newest_output_is_kept() {
    let (pipeline, mut conversation) = reading_rules_at(&[0, 2]);
    pipeline.prepare(&mut conversation, at(11_000), 1.0, &Mute);
    let marks = elided(&conversation);
    assert!(marks[0] && !marks[2], "{marks:?}");
}

/// The ids of the calls whose outputs are there, whole or not.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test picks out the variant it checks"
)]
fn answered(conversation: &Conversation) -> Vec<&str> {
    let ids = conversation.messages().iter();
    ids.filter_map(|message| match message {
        Message::ToolResult { id, .. } => Some(id.as_str()),
        _ => None,
    })
    .collect()
}

#[test]
fn past_the_limit_itself_a_kept_output_gives_way_too() {
    let (pipeline, mut conversation) = reading_rules_at(&[0]);
    pipeline.prepare(&mut conversation, at(5_000), 1.0, &Mute);
    assert_eq!(answered(&conversation)[0], "c0", "in force, it stays");
    let (pipeline, mut conversation) = reading_rules_at(&[0]);
    // Below what the kept output (1,000 tokens) and the last two steps take together.
    pipeline.prepare(&mut conversation, at(2_600), 1.0, &Mute);
    assert_eq!(answered(&conversation), ["c8", "c9"]);
}

#[test]
fn the_last_two_steps_stay_whole_however_little_the_model_takes() {
    let mut conversation = reading(10, 4_000);
    Pipeline::default().prepare(&mut conversation, at(4_400), 1.0, &Mute);
    let left = tool_results(conversation.messages());
    assert!(
        left[left.len() - 2..]
            .iter()
            .all(|left| left.len() == 4_000)
    );
    assert!(conversation.tokens() <= 4_400, "{}", conversation.tokens());
}

#[test]
fn a_message_longer_than_the_model_takes_is_cut_and_the_model_told_where_the_rest_is() {
    let mut conversation = Conversation::new("rules");
    let pasted: Vec<String> = (0..6_000).map(|n| format!("row {n}")).collect();
    let pasted = pasted.join("\n");
    conversation.push(Message::User(format!(
        "Goal: what is wrong here?\n{pasted}"
    )));
    let shelve = |_: Option<&Shelf>, text: &str| {
        Some(Shelf {
            file: "/tmp/shelf".into(),
            lines: text.lines().count(),
        })
    };
    let pipeline = Pipeline::default().at(Desk {
        shelve: Box::new(shelve),
        ..Desk::default()
    });
    let report = pipeline.prepare(&mut conversation, at(8_000), 1.0, &Mute);
    assert_eq!(report.did, [("long messages cut", 1)]);
    let [_, Message::User(said)] = conversation.messages() else {
        panic!("{:?}", conversation.messages().len())
    };
    assert!(
        said.starts_with("Goal: what is wrong here?\nrow 0\n"),
        "{said}"
    );
    assert!(said.trim_end().ends_with("row 5999"), "{said}");
    assert!(said.contains("/tmp/shelf`"), "{said}");
    assert!(conversation.tokens() < 8_000);
}

#[test]
fn what_the_model_said_is_not_spent_on_a_target_the_latest_steps_alone_are_past() {
    // The last step's output is more than a pass is to leave: taking the few words of the ones
    // before it would free nothing worth them.
    let mut conversation = reading(6, 4_000);
    conversation.push(Message::Assistant {
        text: Some("The fault is in f3.rs: the sort is the wrong way round.".into()),
        calls: vec![],
        carried: vec![],
    });
    conversation.push(Message::User("Goal: read the log".into()));
    read_more(&mut conversation, 1, 60_000);
    let limits = Limits {
        ceiling: 10_000,
        limit: 60_000,
    };
    let report = Pipeline::default().prepare(&mut conversation, limits, 1.0, &Mute);
    assert_eq!(report.did[0].0, "outputs", "{report:?}");
    let said = |message: &Message| matches!(message, Message::Assistant { text: Some(text), .. } if text.contains("f3.rs"));
    assert!(conversation.messages().iter().any(said), "{report:?}");
}

#[test]
fn what_a_pass_did_reads_as_words_one_of_a_thing_too() {
    let report = Report {
        did: vec![("outputs", 12), ("long messages cut", 1), ("steps", 1)],
        ..Report::default()
    };
    assert_eq!(report.to_string(), "12 outputs, 1 long message cut, 1 step");
}

#[test]
fn what_the_model_has_not_read_yet_is_never_put_away_however_much_it_asked_for_at_once() {
    let mut conversation = reading(6, 4_000);
    let ids: Vec<String> = (0..9).map(|n| format!("n{n}")).collect();
    let call = |id: &String| ToolCall {
        id: id.clone(),
        name: "shell".into(),
        arguments: json!({"command": format!("cat {id}.rs")}),
    };
    conversation.push(Message::Assistant {
        text: None,
        calls: ids.iter().map(call).collect(),
        carried: vec![],
    });
    for id in &ids {
        conversation.result(id, &"y".repeat(2_000));
    }
    Pipeline::default().prepare(&mut conversation, at(8_000), 1.0, &Mute);
    let marks = elided(&conversation);
    assert!(
        marks[marks.len() - 9..].iter().all(|elided| !elided),
        "{marks:?}"
    );
    assert!(conversation.tokens() <= 8_000, "{}", conversation.tokens());
}

/// A session of a person who asks `goals` things, each in `words` characters, on a model that takes
/// `limit` tokens: every request checked, and how many of them began anew.
fn asking(goals: usize, words: usize, limit: u64) -> (Conversation, usize) {
    let pipeline = Pipeline::default().at(Desk {
        shelve: Box::new(|shelf, text| {
            Some(Shelf {
                file: "/tmp/shelf".into(),
                lines: shelf.map_or(0, |shelf| shelf.lines) + text.lines().count(),
            })
        }),
        changes: Box::new(|_| vec!["src/of_a_long_name/written.rs".into()]),
        ..Desk::default()
    });
    let mut conversation = Conversation::new("rules");
    let mut anew = 0;
    for goal in 0..goals {
        conversation.push(Message::User(format!(
            "Goal: {goal}, {}",
            "why ".repeat(words / 4)
        )));
        for _ in 0..2 {
            read_more(&mut conversation, 1, 6_000);
            let before = conversation.messages().to_vec();
            let report = pipeline.prepare(&mut conversation, at(limit), 1.0, &Mute);
            anew += usize::from(!conversation.messages().starts_with(&before));
            let size = conversation.tokens();
            assert!(size <= limit, "goal {goal}: {size} > {limit}: {report:?}");
            let said = |message: &Message| matches!(message, Message::User(text) if text.starts_with(&format!("Goal: {goal}, ")));
            assert!(
                conversation.messages().iter().any(said),
                "goal {goal} stays"
            );
        }
        conversation.push(Message::Assistant {
            text: Some(format!("Goal {goal} is done.")),
            calls: vec![],
            carried: vec![],
        });
    }
    (conversation, anew)
}

#[test]
fn a_session_of_many_short_words_of_the_persons_goes_on_too() {
    let (conversation, anew) = asking(300, 400, 13_000);
    // Room is made for several requests at once, each a ninth of the window here.
    assert!(anew <= 600 / 3, "{anew} of 600 requests began anew");
    let said =
        |message: &&Message| matches!(message, Message::User(text) if text.starts_with("Goal: "));
    let stays = conversation.messages().iter().filter(said).count();
    assert!(stays >= 20, "the latest of what they said stay: {stays}");
    let told = conversation
        .messages()
        .iter()
        .find_map(|message| match message {
            Message::User(text) if text.starts_with("<taken_out>") => Some(text.as_str()),
            Message::User(_)
            | Message::System(_)
            | Message::Assistant { .. }
            | Message::ToolResult { .. }
            | Message::Image { .. } => None,
        });
    assert!(
        told.is_some_and(|told| told.contains("messages of the user's")),
        "{told:?}"
    );
}

#[test]
fn a_pasted_text_a_quarter_of_the_window_long_leaves_room_for_what_is_said_of_what_went() {
    asking(3, 14_000, 13_000);
}

/// A long dialogue through the agent's own loop: a model that reads files (some again), writes
/// some and says what it is at, against windows from small to large, each request recorded and
/// checked.
mod dialogue {
    use std::collections::HashSet;
    use std::sync::Mutex;

    use contracts::chat::{Chat, ChatError, Completion, Request, Usage};
    use contracts::tool::{Input, Tool, ToolError, ToolSpec};
    use serde_json::Value;

    use super::*;
    use crate::agent::Agent;
    use crate::context::Context;

    const TURNS: usize = 400;
    /// Real tokens per estimated one, as the model reports them.
    const REAL: f64 = 1.3;

    /// A model that reads a file (or writes one) with a command for `TURNS` turns, then answers;
    /// it reports the real size of each request and keeps a copy of it. Asked to sum up, it does.
    #[derive(Default)]
    struct Model {
        requests: Mutex<Vec<Vec<Message>>>,
        summed: Mutex<usize>,
        /// How many times it says the same in a summary: one asked for few words may write many.
        wordy: usize,
    }

    impl Chat for Model {
        #[expect(
            clippy::unwrap_in_result,
            reason = "a test's fake: a poisoned lock fails the test"
        )]
        fn complete(&self, request: Request) -> Result<Completion, ChatError> {
            let estimate: u64 = request.conversation.iter().map(tokens).sum();
            let usage = Usage {
                // The specs go with every request, and count.
                input_tokens: whole((estimate + specs(request.tools)) as f64 * REAL),
                ..Usage::default()
            };
            let mut requests = self.requests.lock().unwrap();
            if let Some(Message::User(asked)) = request.conversation.last()
                && asked.starts_with("A note from rig")
            {
                let mut summed = self.summed.lock().unwrap();
                *summed += 1;
                let words = format!("Summary {summed}: I have read {} files.", requests.len());
                return Ok(Completion {
                    usage,
                    ..crate::fakes::says(&format!("{words} {}", "And so on. ".repeat(self.wordy)))
                });
            }
            let turn = requests.len();
            requests.push(request.conversation.to_vec());
            if turn >= TURNS {
                return Ok(Completion {
                    usage,
                    ..crate::fakes::done("Done.")
                });
            }
            // A file of 37 read in turn: some are read again.
            let path = format!("src/f{}.rs", turn * 7 % 37);
            let command = match turn % 7 {
                6 => format!("cat > {path} <<'EOF'\n{}", "w".repeat(3_000)),
                _ => format!("cat {path}"),
            };
            let call = ToolCall {
                id: format!("t{turn}"),
                name: "shell".into(),
                arguments: json!({ "command": command }),
            };
            Ok(Completion {
                text: turn
                    .is_multiple_of(3)
                    .then(|| format!("Step {turn}: on to {path}, as planned.")),
                calls: vec![call],
                usage,
                ..Completion::default()
            })
        }
    }

    /// Reads give 3,000 to 6,000 characters; writes say nothing. Described at length, as real
    /// tools are.
    struct Shell {
        described: usize,
    }

    impl Tool for Shell {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "shell".into(),
                description: "d".repeat(self.described),
                input: Input::Json(json!({"type": "object"})),
            }
        }

        fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
            let command = arguments["command"].as_str().unwrap_or("");
            let report = match command.strip_prefix("cat ") {
                Some(path) if !path.starts_with('>') => {
                    format!("{path}\n{}", "r".repeat(3_000 + path.len() * 97 % 3_000))
                }
                _ => String::new(),
            };
            Ok(ToolOutput {
                report,
                ..ToolOutput::default()
            })
        }
    }

    /// The ids of a request's calls and those of its results, each with whether it was elided.
    fn paired(request: &[Message]) -> (Vec<&str>, Vec<(&str, bool)>) {
        let (mut calls, mut results) = (vec![], vec![]);
        for message in request {
            match message {
                Message::Assistant { calls: made, .. } => {
                    calls.extend(made.iter().map(|call| call.id.as_str()));
                }
                Message::ToolResult { id, content, .. } => {
                    results.push((id.as_str(), content.contains(MARKER)));
                }
                Message::System(_) | Message::User(_) | Message::Image { .. } => {}
            }
        }
        (calls, results)
    }

    /// A dialogue of `TURNS` turns after `context` on a `window` made less in `way`, every request
    /// checked: how often the cache was broken, and how often the model summed up.
    fn dialogue(window: u64, described: usize, context: &str, way: Way) -> (usize, usize) {
        telling(window, described, context, way, 40)
    }

    /// `dialogue`, each summary `wordy` sentences long.
    fn telling(
        window: u64,
        described: usize,
        context: &str,
        way: Way,
        wordy: usize,
    ) -> (usize, usize) {
        let model = Model {
            wordy,
            ..Model::default()
        };
        let shell = Shell { described };
        let tools: [&dyn Tool; 1] = [&shell];
        let pipeline = Pipeline::default().choosing(Box::new(move || Choice {
            size: Size::All,
            way,
        }));
        let agent = Agent {
            rules: crate::agent::Rules::Lean,
            context: Context {
                lasting: "",
                now: context,
            },
            max_turns: TURNS + 5,
            window,
            strategy: &pipeline,
            ..crate::fakes::agent(&model, &tools)
        };
        let run = agent.run(None, "read the project", &[]);
        assert_eq!(run.answer, "Done.");
        let summed = model.summed.into_inner().unwrap();
        let requests = model.requests.into_inner().unwrap();
        assert_eq!(requests.len(), TURNS + 1);
        let ceiling = pipeline.limits(window, Price::Even).ceiling;
        let (mut breaks, mut peak) = (0, 0);
        let mut gone = HashSet::new();
        let fixed = specs(&[shell.spec()]);
        for (at, request) in requests.iter().enumerate() {
            // It fits: the real size is under the model's limit, always.
            let real = whole((request.iter().map(tokens).sum::<u64>() + fixed) as f64 * REAL);
            assert!(real <= ceiling, "request {at}: {real} > {ceiling}");
            peak = peak.max(real);
            // It opens as it did, and what the person asked stays.
            assert_eq!(request[..3], requests[0][..3], "request {at}");
            assert_eq!(request[2], Message::User("Goal: read the project".into()));
            // A host takes it: every call has its result, right after it, and no result is alone.
            let (calls, results) = paired(request);
            let answered: Vec<&str> = results.iter().map(|(id, _)| *id).collect();
            assert_eq!(calls, answered, "request {at}");
            // The latest steps are whole.
            assert!(
                results.iter().rev().take(2).all(|(_, elided)| !elided),
                "request {at}"
            );
            // What went is told in one message.
            let notes = request.iter().filter(
                |message| matches!(message, Message::User(text) if text.contains("<taken_out>")),
            );
            assert!(notes.count() <= 1, "request {at}");
            // The ratchet: what went stays gone.
            for (id, elided) in &results {
                assert!(
                    *elided || !gone.contains(*id),
                    "request {at}: {id} came back"
                );
            }
            let whole: HashSet<&str> = (results.iter())
                .filter_map(|(id, elided)| (!elided).then_some(*id))
                .collect();
            let made = (0..at).map(|turn| format!("t{turn}"));
            gone.extend(made.filter(|id| !whole.contains(id.as_str())));
            // The cache: each request starts with the one before it, but at a pass.
            if at > 0 {
                let before = &requests[at - 1];
                breaks += usize::from(request.get(..before.len()) != Some(&before[..]));
            }
        }
        assert!(
            peak * 100 >= ceiling * 75,
            "the limit is used: peak {peak} of {ceiling}"
        );
        println!("{window} {way:?}: {breaks} breaks, {summed} summaries, peak {peak} of {ceiling}");
        (breaks, summed)
    }

    /// On every window a session goes on as long as it is asked to, one of a model on the person's
    /// machine too, and one pass buys many turns.
    #[test]
    fn a_long_dialogue_goes_on_whatever_the_window_and_keeps_the_cache() {
        for (window, described, most) in [
            (16_384, 1_500, TURNS / 3),
            (32_768, 4_000, TURNS / 6),
            (60_000, 16_000, TURNS / 8),
            (200_000, 16_000, TURNS / 40),
        ] {
            let (breaks, summed) =
                dialogue(window, described, "Working directory: /work", Way::Trim);
            assert!(breaks > 0 && breaks <= most, "{window}: {breaks} breaks");
            assert_eq!(summed, 0, "no model is asked");
        }
    }

    #[test]
    fn a_long_dialogue_summed_up_goes_on_as_well() {
        for (window, described, most) in [
            (16_384, 1_500, TURNS / 3),
            (60_000, 16_000, TURNS / 8),
            (200_000, 16_000, TURNS / 40),
        ] {
            let (breaks, summed) =
                dialogue(window, described, "Working directory: /work", Way::Summary);
            assert!(breaks > 0 && breaks <= most, "{window}: {breaks} breaks");
            assert_eq!(summed, breaks, "one summary a pass");
        }
    }

    #[test]
    fn a_summary_far_longer_than_it_was_asked_to_be_takes_no_more_room() {
        for window in [16_384, 32_768] {
            // 8,000 words, of the 300 to 700 asked for.
            let (breaks, _) = telling(
                window,
                1_500,
                "Working directory: /work",
                Way::Summary,
                2_700,
            );
            assert!(breaks <= TURNS / 3, "{window}: {breaks} breaks");
        }
    }

    /// A size was once counted rounded down, twice (the conversation's, the specs'): with a
    /// context of these lengths a request went a token past the limit.
    #[test]
    fn the_limit_holds_to_the_token_whatever_the_conversation_starts_with() {
        for longer in [88, 204, 376] {
            let context = format!("Working directory: /work{}", "x".repeat(longer));
            dialogue(60_000, 16_000, &context, Way::Trim);
        }
    }
}

#[test]
fn an_old_output_lets_its_pictures_go_with_its_words() {
    let picture = || {
        let media = Media::Picture(Image {
            media_type: "image/png".into(),
            data: "AAAA".into(),
            width: 1500,
            height: 1500,
        });
        let name = "Picture 1".into();
        vec![Seen { name, media }]
    };
    let mut conversation = Conversation::new("rules");
    // Words of a few characters, each with 3,000 tokens to see.
    for _ in 0..8 {
        read_more(&mut conversation, 1, 7);
        conversation.see(picture());
    }
    let pipeline = Pipeline {
        tail: 4_000,
        ..Pipeline::default()
    };
    let report = pipeline.prepare(&mut conversation, at(20_000), 1.0, &Mute);
    // All but the last two steps, which are left alone.
    assert_eq!(report.did, [("outputs", 6)]);
    assert!(conversation.tokens() < 7_000, "{}", conversation.tokens());
    let marks = elided(&conversation);
    assert_eq!(
        (&marks[..6], &marks[6..]),
        (&[true; 6][..], &[false; 2][..])
    );
}
