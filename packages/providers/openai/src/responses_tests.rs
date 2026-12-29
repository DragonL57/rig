use std::sync::{Arc, Mutex};

use contracts::catalog::{Effort, ModelEntry, Pdf, Selection, Sight};
use serde_json::{Value, json};

use contracts::chat::{Calling, Ending, Message, TaskId, ToolCall};
use contracts::tool::{Image, Input, Media, Seen, ToolSpec};

use super::offer::Offer;
use super::request::items;
use super::*;
use crate::testing::{Scripted, access};
use crate::tokens::Keep;

/// A model as the catalog gives it: `gpt-6-sol` takes levels, another none.
fn entry(id: &str) -> ModelEntry {
    let efforts = match id {
        "gpt-6-sol" => vec![
            Effort::Off,
            Effort::Low,
            Effort::Medium,
            Effort::High,
            Effort::XHigh,
            Effort::Max,
        ],
        _ => vec![],
    };
    ModelEntry {
        id: id.into(),
        name: id.into(),
        default: efforts.get(2).copied().unwrap_or(Effort::Off),
        efforts,
        context: 400_000,
        output: 0,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    }
}

/// A request of `conversation` as `calling` says, with no tool, deadline, level or task.
fn asking<'a>(conversation: &'a [Message], calling: Calling<'a>) -> Request<'a> {
    Request {
        calling,
        ..Request::of(conversation)
    }
}

/// The request body as `complete` builds it, its tools offered as `texts` says.
fn request_body(selection: &Selection, request: Request, texts: Texts) -> Value {
    let offer = Offer::new(request.tools, texts, request.conversation);
    let name = route::name(&request);
    body(selection, request, &offer, &name)
}

const APP: App = App {
    name: "rig",
    slug: "rig",
    version: "0",
    site: "https://github.com/DragonL57/rig",
};

/// A store that keeps tokens in memory.
#[derive(Default)]
struct Memory {
    kept: Mutex<Option<Tokens>>,
}

impl Keep for Arc<Memory> {
    fn load(&self) -> Option<Tokens> {
        self.kept.lock().unwrap().clone()
    }

    fn save(&self, tokens: &Tokens) {
        *self.kept.lock().unwrap() = Some(tokens.clone());
    }
}

/// An `Http` the test keeps a handle on.
struct Shared(Arc<Scripted>);

impl Http for Shared {
    fn post(&self, a: &str, h: &[(&str, &str)], b: &str, d: Wait<'_>) -> Result<Reply, HttpError> {
        self.0.post(a, h, b, d)
    }
}

fn tokens(expires: u64) -> Tokens {
    Tokens {
        access: access("acct-1", expires),
        refresh: "r1".into(),
        account: "acct-1".into(),
        expires,
    }
}

const LATER: u64 = 9_999_999_999;

fn model(replies: Vec<(u16, String)>, held: Tokens) -> (ChatModel, Arc<Scripted>, Arc<Memory>) {
    model_of(Scripted::new(replies), held)
}

fn model_of(http: Scripted, held: Tokens) -> (ChatModel, Arc<Scripted>, Arc<Memory>) {
    let http = Arc::new(http);
    let memory = Arc::new(Memory::default());
    let selection = Selection::new(entry("gpt-6-sol"));
    // One script for the backend and the token endpoint: a refresh and the reply, in order.
    let model = ChatModel::on(
        Box::new(Shared(Arc::clone(&http))),
        Box::new(Shared(Arc::clone(&http))),
        Box::new(Arc::clone(&memory)),
        APP,
        held,
        selection,
    );
    let model = ChatModel {
        pause: Duration::ZERO,
        ..model
    };
    (model, http, memory)
}

#[expect(clippy::format_collect, reason = "a test's fixture, built once")]
fn streamed(events: &[Value]) -> String {
    events
        .iter()
        .map(|event| format!("event: x\ndata: {event}\n\n"))
        .collect()
}

fn completed() -> Value {
    json!({"type": "response.completed", "response": {"model": "gpt-6-sol",
        "usage": {"input_tokens": 10, "input_tokens_details": {"cached_tokens": 4}, "output_tokens": 3}}})
}

fn conversation() -> Vec<Message> {
    vec![
        Message::System("rules".into()),
        Message::User("goal".into()),
        Message::Assistant {
            text: Some("looking".into()),
            calls: vec![ToolCall {
                id: "c1".into(),
                name: "read".into(),
                arguments: json!({"path": "a"}),
            }],
            carried: vec![],
        },
        Message::ToolResult {
            id: "c1".into(),
            content: "missing".into(),
            seen: vec![],
            failed: true,
        },
    ]
}

#[test]
fn a_conversation_goes_out_as_input_items_with_the_level_chosen() {
    let spec = ToolSpec {
        name: "read".into(),
        description: "Read".into(),
        input: Input::Json(json!({"type": "object"})),
    };
    let conversation = conversation();
    let request = Request {
        tools: std::slice::from_ref(&spec),
        ..asking(&conversation, Calling::Any)
    };
    let selection = Selection::new(entry("gpt-6-sol"))
        .with_effort(Effort::High)
        .unwrap();
    let body = request_body(&selection, request, Texts::Functions);
    assert_eq!(body["model"], "gpt-6-sol");
    assert_eq!(
        (body["store"].clone(), body["stream"].clone()),
        (json!(false), json!(true))
    );
    // With its summary in words, for the person to read while it thinks.
    assert_eq!(
        body["reasoning"],
        json!({"effort": "high", "summary": "auto"})
    );
    let input = body["input"].as_array().unwrap();
    assert_eq!(input[0]["role"], "developer");
    assert_eq!(
        input[1]["content"][0],
        json!({"type": "input_text", "text": "goal"})
    );
    assert_eq!(input[2]["content"][0]["type"], "output_text");
    assert_eq!(
        input[3],
        json!({"type": "function_call", "call_id": "c1", "name": "read",
        "arguments": "{\"path\":\"a\"}"})
    );
    assert_eq!(
        input[4],
        json!({"type": "function_call_output", "call_id": "c1",
        "output": "Error: missing"})
    );
    assert_eq!(body["tools"][0]["name"], "read");
    assert_eq!(
        (
            body["tool_choice"].clone(),
            body["parallel_tool_calls"].clone()
        ),
        (json!("auto"), json!(true))
    );

    // Off is asked for by name: left out, the backend would reason at its own default.
    let off = Selection::new(entry("gpt-6-sol"))
        .with_effort(Effort::Off)
        .unwrap();
    let request = asking(&[], Calling::Any);
    assert_eq!(
        request_body(&off, request, Texts::Functions)["reasoning"],
        json!({"effort": "none"})
    );

    // The `result` call with `--schema`'s data is asked for by name: the reply is that call.
    let only = Request {
        tools: std::slice::from_ref(&spec),
        ..asking(&[], Calling::Only("result"))
    };
    assert_eq!(
        request_body(&off, only, Texts::Functions)["tool_choice"],
        json!({"type": "function", "name": "result"})
    );

    // A model with no level is sent none, and a request with no tools names none.
    let bare = asking(&[], Calling::Nothing);
    let body = request_body(&Selection::new(entry("gpt-next")), bare, Texts::Functions);
    assert!(body.get("reasoning").is_none() && body.get("tools").is_none());
}

#[test]
fn a_streamed_reply_becomes_text_calls_and_usage() {
    let reply = streamed(&[
        json!({"type": "response.output_text.delta", "delta": "ignored"}),
        json!({"type": "response.output_item.done", "item": {"type": "reasoning"}}),
        json!({"type": "response.output_item.done", "item": {"type": "message",
            "content": [{"type": "output_text", "text": " Done. "}]}}),
        json!({"type": "response.output_item.done", "item": {"type": "function_call",
            "call_id": "c2", "name": "bash", "arguments": "{\"command\": \"l"}}),
        completed(),
    ]);
    let completion = read(&reply, "fallback", "ChatGPT").unwrap();
    assert_eq!(completion.text.as_deref(), Some("Done."));
    assert_eq!(completion.calls[0].id, "c2");
    assert_eq!(
        completion.calls[0].arguments,
        json!("{\"command\": \"l"),
        "cut arguments stay text"
    );
    let usage = &completion.usage;
    assert_eq!(
        (usage.input_tokens, usage.cached_tokens, usage.output_tokens),
        (10, 4, 3)
    );
    assert_eq!(usage.model, "gpt-6-sol");
}

#[test]
fn a_refusal_is_read_apart_from_the_text() {
    let reply = streamed(&[
        json!({"type": "response.refusal.delta", "delta": "I can't"}),
        json!({"type": "response.output_item.done", "item": {"type": "message",
            "content": [{"type": "refusal", "refusal": "I can't help with that."}]}}),
        completed(),
    ]);
    let completion = read(&reply, "m", "ChatGPT").unwrap();
    assert_eq!(completion.text, None);
    assert_eq!(
        completion.refusal.as_deref(),
        Some("I can't help with that.")
    );
}

#[test]
fn a_failed_or_cut_stream_is_an_error() {
    let failed = streamed(&[
        json!({"type": "response.failed", "response": {"error": {"message": "overloaded"}}}),
    ]);
    assert!(
        matches!(read(&failed, "m", "ChatGPT"), Err(ChatError::Unavailable(m)) if m.contains("overloaded"))
    );
    let cut = streamed(&[json!({"type": "response.created"})]);
    assert!(matches!(
        read(&cut, "m", "ChatGPT"),
        Err(ChatError::Invalid(_))
    ));
}

#[test]
fn a_reply_failed_for_load_is_asked_again_and_one_past_the_window_is_not() {
    let failed = |code: &str| {
        streamed(&[json!({"type": "response.failed",
            "response": {"error": {"code": code, "message": "no"}}})])
    };
    let replies = vec![
        (200, failed("server_is_overloaded")),
        (200, streamed(&[completed()])),
    ];
    let (chat, http, _) = model(replies, tokens(LATER));
    let conversation = conversation();
    chat.complete(asking(&conversation, Calling::Nothing))
        .unwrap();
    assert_eq!(http.sent().len(), 2);

    let (chat, http, _) = model(
        vec![(200, failed("context_length_exceeded"))],
        tokens(LATER),
    );
    let error = chat
        .complete(asking(&conversation, Calling::Nothing))
        .unwrap_err();
    assert_eq!(http.sent().len(), 1);
    assert!(format!("{error:?}").contains("window"), "{error:?}");
}

#[test]
fn a_request_names_the_account_and_the_token() {
    let (model, http, _) = model(vec![(200, streamed(&[completed()]))], tokens(LATER));
    let conversation = conversation();
    let request = asking(&conversation, Calling::Nothing);
    model.complete(request).unwrap();
    let sent = &http.sent()[0];
    assert_eq!(
        sent.address,
        "https://chatgpt.com/backend-api/codex/responses"
    );
    assert_eq!(sent.header("chatgpt-account-id"), Some("acct-1"));
    assert_eq!(
        sent.header("authorization"),
        Some(format!("Bearer {}", access("acct-1", LATER)).as_str())
    );
    assert_eq!(sent.header("originator"), Some("rig"));
    assert_eq!(sent.header("accept"), Some("text/event-stream"));
}

#[test]
fn with_a_key_the_apis_own_responses_are_called_with_the_key_alone() {
    let http = Arc::new(Scripted::new(vec![
        (429, json!({"error": {"message": "slow down"}}).to_string()),
        (200, streamed(&[completed()])),
    ]));
    let model = ChatModel::keyed(
        Box::new(Shared(Arc::clone(&http))),
        APP,
        "sk-key".into(),
        "https://api.openai.com/v1/",
        Selection::new(entry("gpt-6-sol")),
        Texts::Functions,
    );
    let model = ChatModel {
        pause: Duration::ZERO,
        ..model
    };
    let conversation = conversation();
    let completion = model.complete(asking(&conversation, Calling::Any)).unwrap();
    assert_eq!(completion.usage.cached_tokens, 4);
    let sent = http.sent();
    assert_eq!(sent.len(), 2, "a key's rate limit is asked again");
    assert_eq!(sent[1].address, "https://api.openai.com/v1/responses");
    assert_eq!(sent[1].header("authorization"), Some("Bearer sk-key"));
    for backend_only in ["chatgpt-account-id", "originator", "session-id"] {
        assert_eq!(sent[1].header(backend_only), None, "{backend_only}");
    }
}

#[test]
fn with_a_key_a_reply_that_fails_names_openai_not_chatgpt() {
    let failed = streamed(&[json!({"type": "response.failed", "response": {"error": {
        "code": "context_length_exceeded", "message": "too long"}}})]);
    let filtered = streamed(&[json!({"type": "response.incomplete", "response": {
        "incomplete_details": {"reason": "content_filter"}}})]);
    let overloaded = streamed(&[json!({"type": "response.failed", "response": {"error": {
        "code": "server_is_overloaded", "message": "busy"}}})]);
    let replies = [
        failed,
        filtered,
        overloaded.clone(),
        overloaded.clone(),
        overloaded,
    ];
    let http = Arc::new(Scripted::new(replies.map(|body| (200, body)).to_vec()));
    let model = ChatModel {
        pause: Duration::ZERO,
        ..ChatModel::keyed(
            Box::new(Shared(Arc::clone(&http))),
            APP,
            "sk-key".into(),
            "https://api.openai.com/v1/",
            Selection::new(entry("gpt-6-sol")),
            Texts::Functions,
        )
    };
    let conversation = conversation();
    for _ in 0..3 {
        let error = (model.complete(asking(&conversation, Calling::Nothing)))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("OpenAI") && !error.contains("ChatGPT"),
            "{error}"
        );
    }
}

#[test]
fn with_a_key_a_status_a_wait_may_mend_names_openai_once_the_tries_run_out() {
    let body = r#"{"error": {"message": "busy"}}"#.to_string();
    let busy = |status| vec![(status, body.clone()); 10];
    let http = Arc::new(Scripted::new([busy(503), busy(429)].concat()));
    let model = ChatModel {
        pause: Duration::ZERO,
        ..ChatModel::keyed(
            Box::new(Shared(Arc::clone(&http))),
            APP,
            "sk-key".into(),
            "https://api.openai.com/v1/",
            Selection::new(entry("gpt-6-sol")),
            Texts::Functions,
        )
    };
    let conversation = conversation();
    for status in [503, 429] {
        let error = (model.complete(asking(&conversation, Calling::Nothing)))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("OpenAI answered {status}: busy"))
                && !error.contains("ChatGPT"),
            "{error}"
        );
    }
}

#[test]
fn a_refused_key_says_what_to_do_as_on_any_host() {
    let body = json!({"error": {"message": "Incorrect API key provided"}}).to_string();
    let http = Arc::new(Scripted::new(vec![(401, body)]));
    let model = ChatModel::keyed(
        Box::new(Shared(Arc::clone(&http))),
        APP,
        "sk-key".into(),
        "https://api.openai.com/v1/",
        Selection::new(entry("gpt-6-sol")),
        Texts::Functions,
    );
    let conversation = conversation();
    let error = (model.complete(asking(&conversation, Calling::Any))).unwrap_err();
    assert_eq!(
        error.to_string(),
        "OpenAI refused the key: Incorrect API key provided; type /login, or check the key's \
         variable"
    );
    assert_eq!(http.sent().len(), 1, "no second try mends a key");
}

#[test]
fn an_empty_account_is_said_at_once_and_a_rate_limits_own_wait_is_kept() {
    let empty = json!({"error": {
        "message": "You exceeded your current quota, please check your plan and billing details.",
        "code": "insufficient_quota",
    }});
    let http = Arc::new(Scripted::new(vec![(429, empty.to_string()); 10]));
    let model = ChatModel {
        pause: Duration::ZERO,
        ..ChatModel::keyed(
            Box::new(Shared(Arc::clone(&http))),
            APP,
            "sk-key".into(),
            "https://api.openai.com/v1/",
            Selection::new(entry("gpt-6-sol")),
            Texts::Functions,
        )
    };
    let refused = model.complete(asking(&conversation(), Calling::Nothing));
    assert!(refused.unwrap_err().to_string().contains("current quota"));
    assert_eq!(http.sent().len(), 1, "no wait fills an account");
    let limited = Reply {
        status: 429,
        headers: vec![("retry-after".into(), "7".into())],
        body: r#"{"error": {"message": "Rate limit reached"}}"#.into(),
    };
    let after = model.refused(&limited);
    assert!(matches!(after, Attempt::After(_, wait) if wait == Duration::from_secs(7)));
}

#[test]
fn a_token_about_to_lapse_is_refreshed_and_kept_first() {
    let refreshed = json!({"access_token": access("acct-1", LATER), "refresh_token": "r2"});
    let replies = vec![
        (200, refreshed.to_string()),
        (200, streamed(&[completed()])),
    ];
    let (model, http, memory) = model(replies, tokens(1));
    let request = asking(&[], Calling::Nothing);
    model.complete(request).unwrap();
    let sent = http.sent();
    assert_eq!(sent[0].address, "https://auth.openai.com/oauth/token");
    assert_eq!(
        sent[1].header("authorization"),
        Some(format!("Bearer {}", access("acct-1", LATER)).as_str())
    );
    assert_eq!(memory.load().map(|t| t.refresh), Some("r2".into()));
}

#[test]
fn a_refresh_the_network_or_the_issuer_failed_is_tried_again_and_one_refused_is_not() {
    // A laptop just awake: the token lapsed while it slept, and the network is not up yet.
    let answered = |status, body: String| {
        Ok(Reply {
            status,
            headers: vec![],
            body,
        })
    };
    let refreshed = json!({"access_token": access("acct-1", LATER), "refresh_token": "r2"});
    let offline = Err(HttpError::Unsent("no route to host".into()));
    for failed in [offline, answered(503, "{}".into())] {
        let (model, http, _) = model_of(
            Scripted::answering(vec![
                failed,
                answered(200, refreshed.to_string()),
                answered(200, streamed(&[completed()])),
            ]),
            tokens(1),
        );
        model.complete(asking(&[], Calling::Nothing)).unwrap();
        assert_eq!(http.sent().len(), 3);
    }
    let expired = json!({"error": {"code": "refresh_token_expired"}}).to_string();
    let (model, http, _) = model(vec![(401, expired); 2], tokens(1));
    let said = model.complete(asking(&[], Calling::Nothing)).unwrap_err();
    assert!(said.to_string().contains("/login"), "{said}");
    assert_eq!(http.sent().len(), 1, "only the person can sign in again");
}

#[test]
fn threads_that_find_the_token_stale_refresh_it_once() {
    let refreshed = json!({"access_token": access("acct-1", LATER), "refresh_token": "r2"});
    let (model, http, _) = model(vec![(200, refreshed.to_string())], tokens(1));
    let Access::SignIn(signin) = &model.access else {
        panic!("signed in");
    };
    let got: Vec<Tokens> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|i| {
                std::thread::Builder::new()
                    .name(format!("refresh-{i}"))
                    .spawn_scoped(scope, || signin.tokens(Renew::IfStale, None).unwrap())
                    .unwrap()
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(http.sent().len(), 1, "one refresh for all of them");
    assert!(got.iter().all(|t| t.refresh == "r2"));
}

#[test]
fn a_refused_token_is_refreshed_once_then_the_refusal_is_said() {
    let refreshed = json!({"access_token": access("acct-1", LATER), "refresh_token": "r2"});
    let replies = vec![
        (401, "{}".into()),
        (200, refreshed.to_string()),
        (401, r#"{"detail": "nope"}"#.into()),
    ];
    let (model, http, _) = model(replies, tokens(LATER));
    let request = asking(&[], Calling::Nothing);
    let refused = model.complete(request).unwrap_err().to_string();
    assert!(
        refused.contains("nope") && refused.contains("/login"),
        "{refused}"
    );
    assert_eq!(http.sent().len(), 3, "one refresh, no loop");
}

#[test]
fn a_usage_limit_says_so() {
    let (model, _, _) = model(
        vec![(
            429,
            r#"{"error": {"type": "usage_limit_reached", "message": "try later"}}"#.into(),
        )],
        tokens(LATER),
    );
    let request = asking(&[], Calling::Nothing);
    let refused = model.complete(request).unwrap_err().to_string();
    assert!(refused.contains("usage limit") && refused.contains("try later"));
}

#[test]
fn a_limit_of_a_moment_is_waited_out_not_taken_for_the_plans() {
    // What the backend answers when several sessions ask at once: seconds later it takes them.
    let momentary = || (429, r#"{"detail": "Rate limit exceeded"}"#.to_owned());
    let (model, http, _) = model(
        vec![momentary(), momentary(), (200, streamed(&[completed()]))],
        tokens(LATER),
    );
    assert!(model.complete(asking(&[], Calling::Nothing)).is_ok());
    assert_eq!(http.sent().len(), 3);
}

#[test]
fn a_picture_goes_in_as_a_user_message_with_an_input_image() {
    let image = Image {
        media_type: "image/jpeg".into(),
        data: "/9j/AA==".into(),
        width: 2,
        height: 1,
    };
    let item = &items(
        &Message::Image {
            caption: "The screenshot".into(),
            image,
        },
        &entry("gpt-6-sol"),
        &Offer::new(&[], Texts::Functions, &[]),
    )[0];
    assert_eq!(item["role"], "user");
    assert_eq!(item["content"][0]["text"], "The screenshot");
    assert_eq!(item["content"][1]["type"], "input_image");
    assert_eq!(
        item["content"][1]["image_url"],
        "data:image/jpeg;base64,/9j/AA=="
    );
}

#[test]
fn what_a_call_gave_to_see_is_in_its_answer_each_under_its_name() {
    let seen = vec![
        Seen {
            name: "Picture 1".into(),
            media: Media::Picture(Image {
                media_type: "image/jpeg".into(),
                data: "/9j/AA==".into(),
                width: 2,
                height: 1,
            }),
        },
        Seen {
            name: "PDF 2".into(),
            media: Media::Pdf("JVBERi0=".into()),
        },
    ];
    let answer = |failed| Message::ToolResult {
        id: "c1".into(),
        content: "[picture 1: below]".into(),
        seen: seen.clone(),
        failed,
    };
    let offer = Offer::new(&[], Texts::Functions, &[]);
    let model = ModelEntry {
        sight: Some(Sight {
            side: 2048,
            area: 2048 * 2048,
            pdf: Pdf::Taken,
        }),
        ..entry("gpt-6-sol")
    };
    let item = &items(&answer(true), &model, &offer)[0];
    let parts = item["output"].as_array().unwrap();
    let kinds: Vec<_> = parts
        .iter()
        .map(|it| it["type"].as_str().unwrap())
        .collect();
    let (text, image, file) = ("input_text", "input_image", "input_file");
    assert_eq!(kinds, [text, text, image, text, file]);
    assert_eq!(parts[0]["text"], "Error: [picture 1: below]");
    assert_eq!(parts[1]["text"], "Picture 1:");
    assert_eq!(parts[2]["image_url"], "data:image/jpeg;base64,/9j/AA==");
    assert_eq!(
        parts[4]["file_data"],
        "data:application/pdf;base64,JVBERi0="
    );
    // A model that only reads is told so, in words.
    let item = &items(&answer(false), &entry("gpt-6-sol"), &offer)[0];
    let told = item["output"].as_str().unwrap();
    assert!(told.starts_with("[picture 1: below]\n(Not shown"), "{told}");
}

#[test]
fn a_stream_that_went_out_unanswered_is_sent_a_few_times_more_and_no_further() {
    let request = asking(&[], Calling::Nothing);
    let (model, http, _) = model_of(
        Scripted::answering(vec![
            Err(HttpError::Unanswered("socket dropped".into())),
            Ok(Reply {
                status: 200,
                headers: vec![],
                body: streamed(&[completed()]),
            }),
        ]),
        tokens(LATER),
    );
    assert!(model.complete(request).is_ok());
    assert_eq!(http.sent().len(), 2);
    let (model, http, _) = model_of(
        Scripted::answering(vec![
            Err(HttpError::Unanswered("timed out".into())),
            Err(HttpError::Unanswered("timed out".into())),
            Err(HttpError::Unanswered("timed out".into())),
            Err(HttpError::Unanswered("timed out at last".into())),
            Err(HttpError::Unanswered("never read".into())),
        ]),
        tokens(LATER),
    );
    let failed = model.complete(request).unwrap_err().to_string();
    assert!(failed.contains("timed out at last"), "{failed}");
    assert_eq!(
        http.sent().len(),
        4,
        "a reply may be billed: asked three times more at most"
    );
}

#[test]
fn a_reply_cut_at_the_output_limit_stands_and_a_filtered_one_is_an_error() {
    let incomplete = |reason: &str| {
        streamed(&[json!({"type": "response.incomplete", "response": {
            "incomplete_details": {"reason": reason}, "usage": {"output_tokens": 9}}})])
    };
    let cut = read(&incomplete("max_output_tokens"), "m", "ChatGPT").unwrap();
    assert_eq!(cut.usage.output_tokens, 9);
    assert_eq!(cut.ending, Ending::Cut, "the agent goes on from it");
    let whole = read(&streamed(&[completed()]), "m", "ChatGPT").unwrap();
    assert_eq!(whole.ending, Ending::Whole);
    let filtered = read(&incomplete("content_filter"), "m", "ChatGPT");
    assert!(matches!(filtered, Err(ChatError::Invalid(m)) if m.contains("content filter")));
}

#[test]
fn a_request_that_never_went_out_is_sent_again() {
    let (model, http, _) = model_of(
        Scripted::answering(vec![
            Err(HttpError::Unsent("connection refused".into())),
            Ok(Reply {
                status: 200,
                headers: vec![],
                body: streamed(&[completed()]),
            }),
        ]),
        tokens(LATER),
    );
    let request = asking(&[], Calling::Nothing);
    assert!(model.complete(request).is_ok());
    assert_eq!(http.sent().len(), 2);
}

#[test]
fn every_session_goes_where_what_they_all_start_with_is_cached() {
    // The backend sends requests where their cache is by the `session-id` header (a proxy may drop
    // `session_id`) and the prompt cache's key. With one of its own a new session read the rules and
    // the tools from the cache 8 times of 18, with one for all 16, and three splits at once lost
    // nothing by it (2026-12-25).
    let (model, http, _) = model(vec![(200, streamed(&[completed()])); 4], tokens(LATER));
    let start = |rules: &str, goal: &str| {
        vec![
            Message::System(rules.into()),
            Message::User(format!("where to {goal}")),
            Message::User(goal.into()),
        ]
    };
    let ask = |conversation: &[Message], tools: &[ToolSpec]| {
        let request = Request {
            tools,
            ..asking(conversation, Calling::Any)
        };
        model.complete(request).unwrap();
    };
    let patch = [patch_spec()];
    let mut later = start("rules", "fix the parser");
    ask(&later, &patch);
    later.push(Message::User("and the tests".into()));
    ask(&later, &patch);
    ask(&start("rules", "write the docs"), &[]);
    ask(&start("other rules", "fix the parser"), &patch);
    let sent = http.sent();
    let name = |at: usize| {
        let body: Value = serde_json::from_str(&sent[at].body).unwrap();
        let header = sent[at].header("session-id").unwrap().to_string();
        assert_eq!(body["prompt_cache_key"], json!(header), "one name for both");
        let dropped = |(name, _): &(String, String)| name == "session_id";
        assert!(!sent[at].headers.iter().any(dropped));
        header
    };
    assert_eq!(name(1), name(0), "a session's later request");
    assert_eq!(name(2), name(0), "another session, with other tools");
    assert_ne!(name(3), name(0), "nothing to share");
}

#[test]
fn a_note_the_model_wrote_beside_its_calls_goes_back_in_its_phase() {
    // The model writes notes as it works (`commentary`) and its answer last (`final_answer`): a
    // note sent back without its phase reads, in the next request, as an answer already given.
    let note = json!({"type": "message", "id": "msg_1", "role": "assistant", "phase": "commentary",
        "content": [{"type": "output_text", "text": "Tests next."}]});
    let reply = streamed(&[
        json!({"type": "response.output_item.done", "item": note}),
        json!({"type": "response.output_item.done", "item": {"type": "function_call",
            "call_id": "c1", "name": "bash", "arguments": "{}"}}),
        completed(),
    ]);
    let completion = read(&reply, "gpt-6-sol", "ChatGPT").unwrap();
    assert_eq!(completion.text.as_deref(), Some("Tests next."));
    let conversation = vec![
        Message::User("goal".into()),
        completion.message(),
        Message::ToolResult {
            id: "c1".into(),
            content: "ok".into(),
            seen: vec![],
            failed: false,
        },
    ];
    let request = asking(&conversation, Calling::Any);
    let body = request_body(
        &Selection::new(entry("gpt-6-sol")),
        request,
        Texts::Functions,
    );
    let input = body["input"].as_array().unwrap();
    assert_eq!(input[1]["phase"], "commentary");
    assert!(input[1].get("id").is_none(), "nothing stored to name");
    assert_eq!(input[1]["content"][0]["text"], "Tests next.");
    assert_eq!(input[2]["type"], "function_call");
    assert_eq!(input.len(), 4, "the note once: {input:?}");
}

#[test]
fn the_models_reasoning_goes_back_with_the_next_request() {
    // With nothing stored at the backend, a turn's reasoning is lost unless it is sent back: the
    // model would think the task through again at every turn.
    let reasoning = json!({"type": "reasoning", "id": "rs_1", "summary": [],
        "encrypted_content": "sealed"});
    let reply = streamed(&[
        json!({"type": "response.output_item.done", "item": reasoning}),
        json!({"type": "response.output_item.done", "item": {"type": "reasoning", "id": "rs_2"}}),
        json!({"type": "response.output_item.done", "item": {"type": "function_call",
            "call_id": "c2", "name": "read", "arguments": "{}"}}),
        completed(),
    ]);
    let completion = read(&reply, "gpt-6-sol", "ChatGPT").unwrap();
    let conversation = vec![
        Message::User("goal".into()),
        completion.message(),
        Message::ToolResult {
            id: "c2".into(),
            content: "text".into(),
            seen: vec![],
            failed: false,
        },
    ];
    let request = asking(&conversation, Calling::Any);
    let body = request_body(
        &Selection::new(entry("gpt-6-sol")),
        request,
        Texts::Functions,
    );
    assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
    let input = body["input"].as_array().unwrap();
    // Only the sealed one: an item the backend did not keep cannot be named by its id alone.
    assert_eq!(input[1], reasoning);
    assert_eq!(input[2]["type"], "function_call");
    assert_eq!(input.len(), 4);

    // After `/model` switched, the reasoning another model sealed stays out: it cannot open it.
    let request = asking(&conversation, Calling::Any);
    let other = request_body(
        &Selection::new(entry("gpt-6-luna")),
        request,
        Texts::Functions,
    );
    assert_eq!(other["input"][1]["type"], "function_call");

    // A model that does not reason is asked for nothing.
    let bare = asking(&[], Calling::Any);
    assert_eq!(
        request_body(&Selection::new(entry("gpt-next")), bare, Texts::Functions)["include"],
        json!([])
    );
}

/// A tool of free text, as `apply_patch` is.
fn patch_spec() -> ToolSpec {
    ToolSpec {
        name: "apply_patch".into(),
        description: "Change files".into(),
        input: Input::Text("start: /.+/".into()),
    }
}

fn ask_with(model: &ChatModel, spec: &ToolSpec) -> Completion {
    let conversation = [Message::User("goal".into())];
    let request = Request {
        tools: std::slice::from_ref(spec),
        ..asking(&conversation, Calling::Any)
    };
    model.complete(request).unwrap()
}

#[test]
fn a_streamed_custom_call_is_the_patch_as_the_model_wrote_it() {
    let patch = "*** Begin Patch\n*** Delete File: a\n*** End Patch\n";
    let reply = streamed(&[
        json!({"type": "response.output_item.added", "item": {"type": "custom_tool_call",
            "call_id": "c1", "name": "apply_patch", "input": ""}}),
        json!({"type": "response.custom_tool_call_input.delta", "call_id": "c1",
            "delta": "*** Begin Patch"}),
        json!({"type": "response.custom_tool_call_input.done", "call_id": "c1"}),
        json!({"type": "response.output_item.done", "item": {"type": "custom_tool_call",
            "call_id": "c1", "name": "apply_patch", "input": patch}}),
        completed(),
    ]);
    let (model, http, _) = model(vec![(200, reply)], tokens(LATER));
    let model = ChatModel {
        texts: Texts::Custom,
        ..model
    };
    let completion = ask_with(&model, &patch_spec());
    assert_eq!(completion.calls.len(), 1);
    assert_eq!(completion.calls[0].name, "apply_patch");
    assert_eq!(completion.calls[0].arguments, json!(patch));
    let sent: Value = serde_json::from_str(&http.sent()[0].body).unwrap();
    assert_eq!(sent["tools"][0]["type"], "custom");
    assert_eq!(sent["tools"][0]["format"]["syntax"], "lark");
}

#[test]
fn a_patch_called_as_a_function_is_the_text_of_its_one_argument() {
    let arguments = json!({"input": "*** Begin Patch"}).to_string();
    let reply = streamed(&[
        json!({"type": "response.output_item.done", "item": {"type": "function_call",
            "call_id": "c1", "name": "apply_patch", "arguments": arguments}}),
        completed(),
    ]);
    let (model, http, _) = model(vec![(200, reply)], tokens(LATER));
    let completion = ask_with(&model, &patch_spec());
    assert_eq!(completion.calls[0].arguments, json!("*** Begin Patch"));
    let sent: Value = serde_json::from_str(&http.sent()[0].body).unwrap();
    assert_eq!(sent["tools"][0]["type"], "function");
}

/// A reply that gives the routing token `state`, or none.
fn routed(state: Option<&str>) -> Reply {
    Reply {
        status: 200,
        headers: state
            .map(|state| vec![("x-codex-turn-state".to_string(), state.to_string())])
            .unwrap_or_default(),
        body: streamed(&[completed()]),
    }
}

/// The routing tokens `asked` sent, a request of `task` each, answered by `replies` in turn.
fn tokens_sent(replies: Vec<Option<&str>>, asked: &[(&[Message], u64)]) -> Vec<Option<String>> {
    let (model, http, _) = model_of(
        Scripted::answering(replies.into_iter().map(|state| Ok(routed(state))).collect()),
        tokens(LATER),
    );
    for (conversation, task) in asked {
        model
            .complete(Request {
                task: TaskId(*task),
                words: &contracts::chat::Unread,
                ..asking(conversation, Calling::Any)
            })
            .unwrap();
    }
    (http.sent().iter())
        .map(|sent| sent.header("x-codex-turn-state").map(str::to_string))
        .collect()
}

#[test]
fn the_routing_token_a_reply_gives_goes_back_within_its_task_and_no_further() {
    // The backend names the machine that holds a task's cache in a header; sent back with the
    // task's next requests, they read their start from that cache instead of anew.
    let other = [
        Message::System("rules".into()),
        Message::User("another".into()),
    ];
    let mut next = conversation();
    next.push(Message::Assistant {
        text: Some("done".into()),
        calls: vec![],
        carried: vec![],
    });
    next.push(Message::User("a second goal".into()));
    let sent = tokens_sent(
        vec![Some("s1"), None, Some("s9"), None, Some("s2"), None],
        &[
            (&conversation()[..2], 1),
            (&conversation(), 1),
            // Another session on the same model (an agent) has a task of its own.
            (&other, 2),
            (&other, 2),
            (&next, 3),
            (&next, 3),
        ],
    );
    assert_eq!(
        sent,
        [
            None,
            Some("s1".into()),
            None,
            Some("s9".into()),
            None,
            Some("s2".into())
        ]
    );
}

#[test]
fn what_is_said_within_a_task_keeps_its_routing_token() {
    // Steering, an agent's answer or a note to go on reach the model as the person's words; the
    // task goes on, and so does its route.
    let mut task = conversation();
    task.insert(1, Message::User("<context>the place</context>".into()));
    let mut steered = task.clone();
    steered.push(Message::User("<steer>also the tests</steer>".into()));
    let sent = tokens_sent(vec![Some("s1"), None], &[(&task, 1), (&steered, 1)]);
    assert_eq!(sent, [None, Some("s1".into())]);
}

#[test]
fn a_long_task_never_pushes_another_off_its_route() {
    // An agent's task of a hundred turns, each reply naming its machine again, keeps one token:
    // the main session's task, still at work, is routed to its own cache after it.
    let main = conversation();
    let agent = [
        Message::System("rules".into()),
        Message::User("an agent's brief".into()),
    ];
    let mut replies = vec![Some("main")];
    replies.extend([Some("agent"); 100]);
    replies.push(None);
    let mut asked: Vec<(&[Message], u64)> = vec![(&main, 1)];
    asked.extend([(&agent[..], 2); 100]);
    asked.push((&main, 1));
    let sent = tokens_sent(replies, &asked);
    assert_eq!(sent.last(), Some(&Some("main".into())));
}

#[test]
fn a_task_after_a_rewind_never_takes_the_token_of_the_one_it_replaces() {
    // The same goal at the same place in the conversation, but another task.
    let goal = &conversation()[..2];
    let sent = tokens_sent(vec![Some("s1"), None], &[(goal, 1), (goal, 2)]);
    assert_eq!(sent, [None, None]);
}

#[test]
fn the_deadline_of_a_request_reaches_the_http_client() {
    let (model, http, _) = model(vec![(200, streamed(&[completed()]))], tokens(LATER));
    let conversation = conversation();
    let at = Instant::now() + Duration::from_secs(5);
    model
        .complete(Request {
            deadline: Some(at),
            ..asking(&conversation, Calling::Nothing)
        })
        .unwrap();
    assert_eq!(http.sent()[0].deadline, Some(at));
}

#[test]
fn a_refresh_is_held_to_the_deadline_of_the_request_it_comes_before() {
    // A token endpoint that hangs must not keep the request, and those waiting on it, past it.
    let refreshed = json!({"access_token": access("acct-1", LATER), "refresh_token": "r2"});
    let replies = vec![
        (200, refreshed.to_string()),
        (200, streamed(&[completed()])),
    ];
    let (model, http, _) = model(replies, tokens(1));
    let at = Instant::now() + Duration::from_secs(5);
    model
        .complete(Request {
            deadline: Some(at),
            ..asking(&[], Calling::Nothing)
        })
        .unwrap();
    let sent = http.sent();
    assert_eq!(sent[0].address, "https://auth.openai.com/oauth/token");
    assert_eq!(sent[0].deadline, Some(at));
}

#[test]
fn a_refresh_goes_to_the_token_endpoints_own_client() {
    // The backend's client waits minutes for a reply; the token endpoint's, much less.
    let refreshed = json!({"access_token": access("acct-1", LATER), "refresh_token": "r2"});
    let backend = Arc::new(Scripted::new(vec![(200, streamed(&[completed()]))]));
    let issuer = Arc::new(Scripted::new(vec![(200, refreshed.to_string())]));
    let model = ChatModel::on(
        Box::new(Shared(Arc::clone(&backend))),
        Box::new(Shared(Arc::clone(&issuer))),
        Box::new(Arc::new(Memory::default())),
        APP,
        tokens(1),
        Selection::new(entry("gpt-6-sol")),
    );
    model.complete(asking(&[], Calling::Nothing)).unwrap();
    let addresses = |http: &Scripted| -> Vec<String> {
        http.sent().into_iter().map(|sent| sent.address).collect()
    };
    assert_eq!(addresses(&issuer), ["https://auth.openai.com/oauth/token"]);
    assert_eq!(addresses(&backend), [format!("{BASE}/responses")]);
}

#[test]
fn an_old_turns_sealed_reasoning_may_go_its_messages_stay() {
    let mut reasoning = json!({"model": "gpt-6-sol",
        "item": {"type": "reasoning", "encrypted_content": "sealed", "summary": []}});
    assert!(shed(&mut reasoning));
    assert!(reasoning.is_null());
    let mut message = json!({"model": "gpt-6-sol",
        "item": {"type": "message", "phase": "commentary", "content": []}});
    let before = message.clone();
    assert!(!shed(&mut message));
    assert_eq!(message, before);
    // Another provider's: Anthropic's turn, chat completions' fields.
    for mut other in [
        json!({"model": "m", "anthropic": [{"type": "thinking", "thinking": "t", "signature": "s"}]}),
        json!({"model": "m", "fields": {"reasoning": "t"}}),
    ] {
        let before = other.clone();
        assert!(!shed(&mut other));
        assert_eq!(other, before);
    }
}

#[test]
fn headers_a_client_set_go_with_each_request_over_the_models_own() {
    let http = Arc::new(Scripted::new(vec![(200, streamed(&[completed()]))]));
    let model = ChatModel::keyed(
        Box::new(Shared(Arc::clone(&http))),
        APP,
        String::new(),
        "https://gateway.test/v1",
        Selection::new(entry("gpt-6-sol")),
        Texts::Functions,
    )
    .with_headers(vec![
        ("Authorization".into(), "Bearer routed".into()),
        ("X-Gateway".into(), "lab".into()),
    ]);
    let conversation = conversation();
    model.complete(asking(&conversation, Calling::Any)).unwrap();
    let sent = http.sent();
    assert_eq!(sent[0].header("authorization"), Some("Bearer routed"));
    assert_eq!(sent[0].header("x-gateway"), Some("lab"));
}

/// An `Http` whose first answer is cut off after the words it hands on, and whose second is
/// `whole`.
struct CutOnce {
    tries: Mutex<u32>,
    whole: String,
}

impl Http for CutOnce {
    fn post(&self, _: &str, _: &[(&str, &str)], _: &str, _: Wait<'_>) -> Result<Reply, HttpError> {
        Err(HttpError::Unsent("read as it arrives".into()))
    }

    fn post_reading(
        &self,
        _: &str,
        _: &[(&str, &str)],
        _: &str,
        _: Wait<'_>,
        arrived: &mut dyn FnMut(&[u8]),
    ) -> Result<Reply, HttpError> {
        let mut tries = self
            .tries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *tries += 1;
        if *tries == 1 {
            let half = json!({"type": "response.output_text.delta", "delta": "Half"});
            arrived(streamed(&[half]).as_bytes());
            return Err(HttpError::Unanswered("the connection dropped".into()));
        }
        arrived(self.whole.as_bytes());
        Ok(Reply {
            status: 200,
            headers: vec![],
            body: self.whole.clone(),
        })
    }
}

/// Words as the reader takes them: `+text`, and `!` for a reply asked again.
#[derive(Default)]
struct Heard(Mutex<Vec<String>>);

impl contracts::chat::Words for Heard {
    fn more(&self, text: &str) {
        self.0.lock().unwrap().push(format!("+{text}"));
    }

    fn thought(&self, text: &str) {
        self.0.lock().unwrap().push(format!("~{text}"));
    }

    fn again(&self) {
        self.0.lock().unwrap().push("!".into());
    }
}

#[test]
fn the_words_arrive_as_written_and_a_stream_asked_again_starts_them_over() {
    let whole = streamed(&[
        json!({"type": "response.reasoning_summary_text.delta", "delta": "thinking"}),
        json!({"type": "response.output_text.delta", "delta": "Whole "}),
        json!({"type": "response.output_text.delta", "delta": "answer."}),
        json!({"type": "response.output_item.done", "item": {"type": "message",
            "content": [{"type": "output_text", "text": "Whole answer."}]}}),
        completed(),
    ]);
    let http = CutOnce {
        tries: Mutex::new(0),
        whole,
    };
    let model = ChatModel::keyed(
        Box::new(http),
        APP,
        "sk-key".into(),
        "https://api.openai.com/v1/",
        Selection::new(entry("gpt-6-sol")),
        Texts::Functions,
    );
    let model = ChatModel {
        pause: Duration::ZERO,
        ..model
    };
    let heard = Heard::default();
    let conversation = conversation();
    let completion = model
        .complete(Request {
            words: &heard,
            ..asking(&conversation, Calling::Nothing)
        })
        .unwrap();
    assert_eq!(completion.text.as_deref(), Some("Whole answer."));
    let heard = heard.0.into_inner().unwrap();
    assert_eq!(heard[..2], ["+Half", "!"]);
    assert!(heard.contains(&"~thinking".to_owned()), "{heard:?}");
    let again: Vec<&str> = (heard[2..].iter())
        .filter_map(|piece| piece.strip_prefix('+'))
        .collect();
    assert_eq!(again.concat(), "Whole answer.", "{heard:?}");
}

#[test]
fn a_reply_that_broke_off_or_failed_after_its_first_words_is_asked_for_again() {
    let words = json!({"type": "response.output_text.delta", "delta": "Half"});
    let failed = json!({"type": "response.failed",
        "response": {"error": {"code": "server_error", "message": "died"}}});
    for broken in [
        streamed(std::slice::from_ref(&words)),
        streamed(&[words, failed]),
    ] {
        let replies = vec![(200, broken.clone()), (200, streamed(&[completed()]))];
        let (chat, http, _) = model(replies, tokens(LATER));
        assert!(chat.complete(asking(&[], Calling::Nothing)).is_ok());
        assert_eq!(http.sent().len(), 2);
        // What was written is billed: not for as long as an overload is.
        let (chat, http, _) = model(vec![(200, broken); 9], tokens(LATER));
        assert!(chat.complete(asking(&[], Calling::Nothing)).is_err());
        assert_eq!(http.sent().len(), 4);
    }
}

#[test]
fn a_conversation_past_the_window_is_told_from_any_other_failure() {
    let failed = streamed(&[json!({"type": "response.failed", "response": {"error": {
        "code": "context_length_exceeded", "message": "too long"}}})]);
    let refused = json!({"error": {"message": "Your input exceeds the context window"}});
    for reply in [(200, failed), (400, refused.to_string())] {
        let (chat, _, _) = model(vec![reply], tokens(LATER));
        let error = chat.complete(asking(&[], Calling::Nothing)).unwrap_err();
        assert!(matches!(error, ChatError::TooLong(_)), "{error:?}");
    }
}
