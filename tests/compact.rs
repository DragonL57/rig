use serde_json::{json, Value};

use rig::compact::{
    build_summary_prompt, estimate_context_tokens, plan_compaction, project_messages,
    should_compact, CompactionPlan, CompactionSettings, SummaryKind, SummaryPrompt,
    COMPACTION_PROMPT_VERSION,
};
use rig::config::Limits;
use rig::message::{CompactionState, Message, ToolCall, ToolFunction};

fn cfg(window: u64, reserve: u64, keep: u64) -> CompactionSettings {
    CompactionSettings {
        context_window_tokens: window,
        reserve_tokens: reserve,
        keep_tokens: keep,
    }
}

fn text(role: &str, chars: usize) -> Message {
    let content = "a".repeat(chars);
    match role {
        "system" => Message::system(content),
        "user" => Message::user(content),
        "assistant" => Message::assistant(Some(content), Vec::new(), json!({})),
        _ => panic!("unsupported role {role}"),
    }
}

fn tool_call(id: &str, name: &str, arguments: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        kind: "function".to_string(),
        function: ToolFunction {
            name: name.to_string(),
            arguments: arguments.to_string(),
        },
    }
}

fn identity(text: &str) -> String {
    text.to_string()
}

fn with_reasoning(message: Message, reasoning: Value) -> Message {
    let mut value = serde_json::to_value(message).expect("message json");
    value
        .as_object_mut()
        .expect("message object")
        .insert("reasoning_content".to_string(), reasoning);
    serde_json::from_value(value).expect("message with reasoning")
}

#[test]
fn estimate_uses_last_usage_baseline_plus_trailing_messages() {
    let mut messages = vec![
        Message::system("sys"),
        Message::user("hello"),
        Message::assistant(
            Some("ok".into()),
            Vec::new(),
            json!({"usage": {"prompt_tokens": 100, "completion_tokens": 20}}),
        ),
        Message::user("abcd"),
    ];
    assert_eq!(estimate_context_tokens(&messages), 121);

    messages.push(Message::assistant(
        Some("zz".into()),
        Vec::new(),
        json!({"usage": {"prompt_tokens": 200, "completion_tokens": 50}}),
    ));
    messages.push(Message::user("abcdefgh"));
    messages.push(Message::exit("Submitted", "done", "ignored exit content"));
    assert_eq!(estimate_context_tokens(&messages), 252);

    let zero_usage = vec![
        Message::system("abcd"),
        Message::user("12345678"),
        Message::assistant(
            Some("zz".into()),
            Vec::new(),
            json!({"usage": {"prompt_tokens": 0, "completion_tokens": 0}}),
        ),
    ];
    assert_eq!(estimate_context_tokens(&zero_usage), 1 + 2 + 1, "zero usage falls back to estimates");
}

#[test]
fn estimate_falls_back_to_all_messages_including_system_without_usage() {
    let messages = vec![
        Message::system("abcd"),
        Message::user("12345678"),
        Message::assistant(
            None,
            vec![tool_call("call_1", "bash", "{}")],
            json!({}),
        ),
        Message::tool("call_1", "ok", json!({})),
        Message::exit("Submitted", "done", "ignored"),
    ];
    // 1 (system) + 2 (user) + 8 (serialized tool call) + 1 (tool content) + 2 (tool_call_id) = 14
    assert_eq!(estimate_context_tokens(&messages), 14);

    let malformed_usage = vec![
        Message::system("abcd"),
        Message::user("12345678"),
        Message::assistant(
            Some("x".into()),
            Vec::new(),
            json!({"usage": {"prompt_tokens": 10}}),
        ),
    ];
    assert_eq!(estimate_context_tokens(&malformed_usage), 4);
}

#[test]
fn should_compact_triggers_only_strictly_above_window_minus_reserve() {
    let settings = cfg(100, 20, 10);
    let at_threshold = vec![Message::system("abcd"), Message::user("x".repeat(316))];
    assert_eq!(estimate_context_tokens(&at_threshold), 80);
    assert!(!should_compact(&at_threshold, &settings));

    let over_threshold = vec![Message::system("abcd"), Message::user("x".repeat(317))];
    assert_eq!(estimate_context_tokens(&over_threshold), 81);
    assert!(should_compact(&over_threshold, &settings));

    assert!(!should_compact(&over_threshold, &cfg(0, 0, 0)));
    assert!(!should_compact(&over_threshold, &cfg(50, 50, 10)));
    assert!(!should_compact(&[], &settings));
}

#[test]
fn plan_compaction_reports_history_and_kept_boundaries() {
    let mut messages = vec![Message::system("sys")];
    for index in 1..=9 {
        let role = if index % 2 == 1 { "user" } else { "assistant" };
        messages.push(text(role, 40));
    }
    let settings = cfg(100, 20, 10);
    assert!(should_compact(&messages, &settings));

    let plan = plan_compaction(&messages, &settings, None).expect("plan");
    assert_eq!(
        plan,
        CompactionPlan {
            history_start_index: 1,
            history_end_index: 9,
            first_kept_index: 9,
            turn_start_index: None,
            split_turn: false,
            tokens_before: 91,
            prompt_version: "compaction-1",
        }
    );

    let keep_25 = plan_compaction(&messages, &cfg(100, 20, 25), None).expect("plan");
    assert_eq!(keep_25.first_kept_index, 7);
    assert_eq!(keep_25.history_end_index, 7);
    assert!(!keep_25.split_turn);
    assert_eq!(keep_25.turn_start_index, None);

    let keep_35 = plan_compaction(&messages, &cfg(100, 20, 35), None).expect("plan");
    assert_eq!(keep_35.first_kept_index, 6);
    assert!(keep_35.split_turn);
    assert_eq!(keep_35.turn_start_index, Some(5));
    assert_eq!(keep_35.history_end_index, 5);
}

#[test]
fn plan_compaction_never_cuts_at_a_tool_message() {
    let messages = vec![
        Message::system("sys"),
        text("user", 40),
        text("assistant", 40),
        text("user", 40),
        Message::assistant(
            Some("a".repeat(40)),
            vec![tool_call("id1", "bash", "{}")],
            json!({}),
        ),
        Message::tool("id1", "a".repeat(40), json!({})),
        text("user", 40),
    ];
    let plan = plan_compaction(&messages, &cfg(100, 20, 15), None).expect("plan");
    assert_eq!(plan.first_kept_index, 4);
    assert_ne!(plan.first_kept_index, 5);

    let trailing_tool = vec![
        Message::system("sys"),
        text("user", 40),
        text("assistant", 40),
        text("user", 40),
        text("assistant", 40),
        Message::tool("id1", "a".repeat(40), json!({})),
    ];
    let plan = plan_compaction(&trailing_tool, &cfg(100, 20, 5), None).expect("plan");
    assert_eq!(plan.first_kept_index, 4);
}

#[test]
fn plan_compaction_splits_a_turn_when_the_cut_is_an_assistant_message() {
    let messages = vec![
        Message::system("sys"),
        text("user", 40),
        text("assistant", 40),
        text("user", 40),
        text("assistant", 40),
        Message::tool("id1", "a".repeat(40), json!({})),
    ];
    let plan = plan_compaction(&messages, &cfg(100, 20, 15), None).expect("plan");
    assert!(plan.split_turn);
    assert_eq!(plan.turn_start_index, Some(3));
    assert_eq!(plan.history_start_index, 1);
    assert_eq!(plan.history_end_index, 3);
    assert_eq!(plan.first_kept_index, 4);
    assert_eq!(plan.tokens_before, 52);

    let no_user = vec![
        Message::system("sys"),
        text("assistant", 40),
        text("assistant", 40),
    ];
    let plan = plan_compaction(&no_user, &cfg(100, 20, 10), None).expect("plan");
    assert!(!plan.split_turn);
    assert_eq!(plan.turn_start_index, None);
    assert_eq!(plan.history_start_index, 1);
    assert_eq!(plan.history_end_index, 2);
    assert_eq!(plan.first_kept_index, 2);
}

#[test]
fn repeat_compaction_starts_at_previous_first_kept_index() {
    let mut messages = vec![Message::system("sys")];
    for index in 1..=9 {
        let role = if index % 2 == 1 { "user" } else { "assistant" };
        messages.push(text(role, 40));
    }
    let previous = CompactionState {
        summary: "old summary".into(),
        first_kept_index: 7,
    };
    let plan = plan_compaction(&messages, &cfg(100, 20, 10), Some(&previous)).expect("plan");
    assert_eq!(plan.history_start_index, 7);
    assert_eq!(plan.history_end_index, 9);
    assert_eq!(plan.first_kept_index, 9);
    assert_eq!(plan.tokens_before, 91);

    let at_start = CompactionState {
        summary: "old summary".into(),
        first_kept_index: 9,
    };
    assert!(plan_compaction(&messages, &cfg(100, 20, 10), Some(&at_start)).is_none());

    let past_end = CompactionState {
        summary: "old summary".into(),
        first_kept_index: 10,
    };
    assert!(plan_compaction(&messages, &cfg(100, 20, 10), Some(&past_end)).is_none());
    let beyond_end = CompactionState {
        summary: "old summary".into(),
        first_kept_index: 99,
    };
    assert!(plan_compaction(&messages, &cfg(100, 20, 10), Some(&beyond_end)).is_none());
}

#[test]
fn project_messages_wraps_summary_and_keeps_suffix_without_exit() {
    let messages = vec![
        Message::system("sys"),
        Message::user("u1"),
        Message::assistant(Some("a1".into()), Vec::new(), json!({})),
        Message::user("u2"),
        Message::exit("Submitted", "done", "exit content"),
    ];
    let raw = project_messages(&messages, None);
    assert_eq!(raw.len(), 4);
    assert_eq!(raw[0].role, "system");
    assert_eq!(raw[3].content.as_deref(), Some("u2"));

    let state = CompactionState {
        summary: "SUM".into(),
        first_kept_index: 3,
    };
    let projected = project_messages(&messages, Some(&state));
    assert_eq!(projected.len(), 3);
    assert_eq!(projected[0], messages[0]);
    assert_eq!(projected[1].role, "user");
    assert_eq!(
        projected[1].content.as_deref(),
        Some(
            "The conversation history before this point was compacted into the following summary:\n\n<summary>\nSUM\n</summary>"
        )
    );
    assert_eq!(projected[2], messages[3]);

    let clamped = CompactionState {
        summary: "SUM".into(),
        first_kept_index: 99,
    };
    let projected = project_messages(&messages, Some(&clamped));
    assert_eq!(projected.len(), 2);
    assert_eq!(projected[0], messages[0]);
    assert_eq!(projected[1].role, "user");

    assert!(project_messages(&[], Some(&state)).is_empty());
    assert!(project_messages(&[], None).is_empty());
}

#[test]
fn tool_results_truncate_at_2000_chars_with_marker() {
    let long = Message::tool("id1", "x".repeat(2500), json!({}));
    let prompt = build_summary_prompt(None, &[long], SummaryKind::History, &identity);
    let expected = format!("[Tool result]: {}...[truncated 500 chars]", "x".repeat(2000));
    assert_eq!(prompt.user, expected);

    let exact = Message::tool("id1", "y".repeat(2000), json!({}));
    let prompt = build_summary_prompt(None, &[exact], SummaryKind::History, &identity);
    assert_eq!(prompt.user, format!("[Tool result]: {}", "y".repeat(2000)));

    let one_over = Message::tool("id1", "z".repeat(2001), json!({}));
    let prompt = build_summary_prompt(None, &[one_over], SummaryKind::History, &identity);
    assert_eq!(
        prompt.user,
        format!("[Tool result]: {}...[truncated 1 chars]", "z".repeat(2000))
    );
}

#[test]
fn prompts_carry_version_sections_and_plain_ascii() {
    assert_eq!(COMPACTION_PROMPT_VERSION, "compaction-1");
    for kind in [SummaryKind::History, SummaryKind::Update, SummaryKind::TurnPrefix] {
        let SummaryPrompt { system, user } =
            build_summary_prompt(None, &[Message::user("hi")], kind, &identity);
        for needle in [
            "compaction-1",
            "Goal",
            "Constraints & Preferences",
            "Progress",
            "Done",
            "In Progress",
            "Blocked",
            "Key Decisions",
            "Next Steps",
            "Critical Context",
        ] {
            assert!(system.contains(needle), "missing {needle} in {system}");
        }
        assert!(system.is_ascii());
        assert!(user.is_ascii());
    }
}

#[test]
fn summary_kinds_differ_and_update_carries_previous_summary() {
    let messages = vec![Message::user("hello")];
    let history = build_summary_prompt(None, &messages, SummaryKind::History, &identity);
    let update = build_summary_prompt(Some("prev"), &messages, SummaryKind::Update, &identity);
    let turn = build_summary_prompt(None, &messages, SummaryKind::TurnPrefix, &identity);

    assert_ne!(history.system, update.system);
    assert_ne!(history.system, turn.system);
    assert_ne!(update.system, turn.system);
    assert_eq!(history.user, "[User]: hello");
    assert_eq!(turn.user, "[User]: hello");
    assert!(!history.user.contains("<previous-summary>"));
    assert!(update
        .user
        .starts_with("<previous-summary>\nprev\n</previous-summary>\n\n[User]: hello"));

    let turn_with_previous =
        build_summary_prompt(Some("prev"), &messages, SummaryKind::TurnPrefix, &identity);
    assert!(!turn_with_previous.user.contains("<previous-summary>"));
}

#[test]
fn redact_closure_applies_to_messages_tool_calls_and_previous_summary() {
    let messages = vec![
        Message::user("token SECRET"),
        Message::assistant(
            Some("reply SECRET".into()),
            vec![tool_call("c1", "SECRET_tool", "{\"k\":\"SECRET\"}")],
            json!({}),
        ),
        Message::tool("c1", "SECRET result", json!({})),
    ];
    let redact = |text: &str| text.replace("SECRET", "[R]");
    let prompt = build_summary_prompt(Some("old SECRET"), &messages, SummaryKind::Update, &redact);
    assert!(!prompt.user.contains("SECRET"));
    assert!(prompt.user.contains("[User]: token [R]"));
    assert!(prompt.user.contains("[Assistant]: reply [R]"));
    assert!(prompt
        .user
        .contains("[Assistant tool calls]: [R]_tool {\"k\":\"[R]\"}"));
    assert!(prompt.user.contains("[Tool result]: [R] result"));
    assert!(prompt
        .user
        .contains("<previous-summary>\nold [R]\n</previous-summary>"));
}

#[test]
fn plan_compaction_returns_none_for_unplannable_inputs() {
    let settings = cfg(100, 20, 10);
    assert!(plan_compaction(&[], &settings, None).is_none());
    assert!(plan_compaction(&[Message::system("sys")], &settings, None).is_none());
    assert!(plan_compaction(
        &[Message::user("u"), text("assistant", 40)],
        &settings,
        None
    )
    .is_none());
    assert!(plan_compaction(
        &[Message::system("sys"), text("user", 40)],
        &cfg(0, 0, 0),
        None
    )
    .is_none());

    let no_cut = vec![
        Message::system("sys"),
        Message::tool("id1", "a".repeat(40), json!({})),
        Message::tool("id2", "a".repeat(40), json!({})),
    ];
    assert!(plan_compaction(&no_cut, &settings, None).is_none());

    let nothing_to_summarize = vec![Message::system("sys"), text("user", 40), text("assistant", 40)];
    assert!(plan_compaction(&nothing_to_summarize, &cfg(100, 20, 100), None).is_none());

    let single_turn = vec![
        Message::system("sys"),
        text("user", 40),
        text("assistant", 40),
        Message::tool("id1", "a".repeat(40), json!({})),
    ];
    let plan = plan_compaction(&single_turn, &cfg(100, 20, 15), None).expect("single turn plan");
    assert!(!plan.split_turn);
    assert_eq!(plan.turn_start_index, None);
    assert_eq!(plan.history_start_index, 1);
    assert_eq!(plan.history_end_index, 2);
    assert_eq!(plan.first_kept_index, 2);
}

#[test]
fn thousand_message_conversation_estimates_and_plans() {
    let mut messages = vec![Message::system("sys")];
    for index in 1..1000 {
        let role = if index % 2 == 1 { "user" } else { "assistant" };
        messages.push(text(role, 40));
    }
    assert_eq!(estimate_context_tokens(&messages), 9991);

    let settings = cfg(10000, 100, 100);
    assert!(should_compact(&messages, &settings));
    let plan = plan_compaction(&messages, &settings, None).expect("plan");
    assert_eq!(plan.history_start_index, 1);
    assert_eq!(plan.history_end_index, 989);
    assert_eq!(plan.first_kept_index, 990);
    assert_eq!(plan.turn_start_index, Some(989));
    assert!(plan.split_turn);
    assert_eq!(plan.tokens_before, 9991);
    assert_eq!(plan.prompt_version, "compaction-1");

    assert!(!should_compact(&messages, &cfg(20000, 100, 100)));
    assert!(plan_compaction(&messages, &cfg(10000, 100, 10000), None).is_none());
}

#[test]
fn settings_from_limits_and_enabled() {
    let defaults = CompactionSettings::from_limits(&Limits::default());
    assert_eq!(defaults, cfg(200000, 16384, 20000));
    assert!(defaults.enabled());

    let disabled = CompactionSettings::from_limits(&Limits {
        context_window_tokens: 0,
        ..Limits::default()
    });
    assert!(!disabled.enabled());

    let custom = CompactionSettings::from_limits(&Limits {
        context_window_tokens: 50000,
        compact_reserve_tokens: 1000,
        compact_keep_tokens: 2000,
        ..Limits::default()
    });
    assert_eq!(custom, cfg(50000, 1000, 2000));
    assert!(custom.enabled());
}

#[test]
fn exit_messages_are_excluded_from_prompts() {
    let messages = vec![
        Message::system("abcd"),
        Message::user("12345678"),
        Message::exit("Submitted", "done", "exit body"),
    ];
    assert_eq!(estimate_context_tokens(&messages), 3);
    let prompt = build_summary_prompt(None, &messages, SummaryKind::History, &identity);
    assert_eq!(prompt.user, "[User]: 12345678");
}

#[test]
fn reasoning_content_compaction_and_projection() {
    let reasoning = json!("r".repeat(10_000));
    let no_usage = with_reasoning(
        Message::assistant(None, Vec::new(), json!({})),
        reasoning.clone(),
    );
    assert_eq!(estimate_context_tokens(&[no_usage]), 2_500);

    let final_usage = with_reasoning(
        Message::assistant(
            None,
            Vec::new(),
            json!({"usage": {"prompt_tokens": 100, "completion_tokens": 20}}),
        ),
        reasoning.clone(),
    );
    assert_eq!(estimate_context_tokens(&[final_usage]), 120);

    let trailing = vec![
        Message::assistant(
            None,
            Vec::new(),
            json!({"usage": {"prompt_tokens": 100, "completion_tokens": 20}}),
        ),
        // Five two-byte chars pin ceiling division and char-versus-byte counting.
        with_reasoning(
            Message::assistant(Some("abcd".into()), Vec::new(), json!({})),
            json!("\u{00e9}".repeat(5)),
        ),
    ];
    assert_eq!(estimate_context_tokens(&trailing), 123);

    let kept = with_reasoning(
        Message::assistant(None, Vec::new(), json!({})),
        reasoning,
    );
    let messages = vec![
        Message::system("sys"),
        Message::user("a"),
        text("assistant", 1),
        Message::user("c"),
        kept,
        Message::user("abcd"),
    ];
    let plan = plan_compaction(&messages, &cfg(10_000, 0, 2_501), None).expect("plan");
    assert_eq!(plan.first_kept_index, 4);
    assert_eq!(plan.turn_start_index, Some(3));
    assert_eq!(plan.history_end_index, 3);
    assert_eq!(plan.tokens_before, 2_505);

    let state = CompactionState {
        summary: "SUM".into(),
        first_kept_index: 4,
    };
    let projected = project_messages(&messages, Some(&state));
    let kept = projected
        .iter()
        .find(|message| message.role == "assistant")
        .expect("kept assistant");
    assert_eq!(kept.api_value()["reasoning_content"], "r".repeat(10_000));
}
