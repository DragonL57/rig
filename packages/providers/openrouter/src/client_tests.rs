use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use contracts::catalog::{Effort, ModelEntry, Selection};
use contracts::chat::{Chat, Completion, Message, Request};
use contracts::pace::{Pace, Rate};
use provider_kit::http::{HttpError, Reply};
use serde_json::json;

use super::*;

const APP: App = App {
    name: "rig",
    slug: "rig",
    version: "0",
    site: "https://github.com/DragonL57/rig",
};

/// An `Http` that gives each request the next of its answers (a reply, or why none came), and
/// keeps every request body.
struct Scripted {
    answers: Mutex<Vec<Result<Reply, HttpError>>>,
    sent: Arc<Mutex<Vec<Value>>>,
}

impl Http for Scripted {
    #[expect(
        clippy::unwrap_in_result,
        reason = "a test's fake: a poisoned lock fails the test"
    )]
    fn post(
        &self,
        _: &str,
        _: &[(&str, &str)],
        body: &str,
        _: Wait<'_>,
    ) -> Result<Reply, HttpError> {
        let body = serde_json::from_str(body).unwrap_or(Value::Null);
        self.sent.lock().unwrap().push(body);
        let next = self.answers.lock().unwrap().pop();
        next.unwrap_or_else(|| Err(HttpError::Unanswered("nothing scripted".into())))
    }
}

/// `client` on a scripted `Http` answering `answers` in order; the bodies it was sent.
fn scripted(
    client: OpenRouter,
    answers: Vec<Result<(u16, &str), HttpError>>,
) -> (OpenRouter, Arc<Mutex<Vec<Value>>>) {
    let answers = (answers.into_iter())
        .map(|answer| {
            answer.map(|(status, body)| Reply {
                status,
                headers: vec![],
                body: body.into(),
            })
        })
        .collect();
    replying(client, answers)
}

/// The same, with whole replies: their headers too.
fn replying(
    client: OpenRouter,
    answers: Vec<Result<Reply, HttpError>>,
) -> (OpenRouter, Arc<Mutex<Vec<Value>>>) {
    let answers = answers.into_iter().rev().collect();
    let sent = Arc::new(Mutex::new(vec![]));
    let http = Scripted {
        answers: Mutex::new(answers),
        sent: Arc::clone(&sent),
    };
    let client = OpenRouter {
        http: Box::new(http),
        pause: Duration::ZERO,
        ..client
    };
    (client, sent)
}

/// An `Http` that keeps the headers of each request and answers it `{}`.
struct Heard(Arc<Mutex<Vec<(String, String)>>>);

impl Http for Heard {
    #[expect(
        clippy::unwrap_in_result,
        reason = "a test's fake: a poisoned lock fails the test"
    )]
    fn post(
        &self,
        _: &str,
        headers: &[(&str, &str)],
        _: &str,
        _: Wait<'_>,
    ) -> Result<Reply, HttpError> {
        let mut heard = self.0.lock().unwrap();
        heard.extend((headers.iter()).map(|(name, value)| (name.to_string(), value.to_string())));
        Ok(Reply {
            status: 200,
            headers: vec![],
            body: "{}".into(),
        })
    }
}

#[test]
fn openrouter_is_told_which_app_calls_it_and_another_host_is_not() {
    // OpenRouter's attribution: its title makes an app's page only beside the referer.
    let heard = |client: OpenRouter| {
        let heard = Arc::new(Mutex::new(vec![]));
        let client = OpenRouter {
            http: Box::new(Heard(Arc::clone(&heard))),
            ..client
        };
        client.post("/x", &json!({}), None).unwrap();
        heard.lock().unwrap().clone()
    };
    let openrouter = heard(OpenRouter::standing_in("http://lab.test", "k".into(), APP));
    for header in [
        ("HTTP-Referer", "https://github.com/DragonL57/rig"),
        ("X-OpenRouter-Title", "rig"),
    ] {
        let header = (header.0.to_string(), header.1.to_string());
        assert!(openrouter.contains(&header), "{openrouter:?}");
    }
    let other = heard(lab());
    assert!(
        !(other.iter()).any(
            |(name, _)| ["HTTP-Referer", "X-OpenRouter-Title", "X-Title"].contains(&name.as_str())
        ),
        "{other:?}"
    );
}

fn lab() -> OpenRouter {
    OpenRouter::at("http://lab.test", "k".into(), APP, "Lab")
}

#[test]
fn a_decision_not_answered_is_asked_once_more() {
    // A decision is short and cheap: one that hangs is better asked again than waited on.
    let deciding = OpenRouter::new("k".into(), APP).deciding();
    assert_eq!(deciding.wire(), Wire::OpenRouter);
    let unanswered = || Err(HttpError::Unanswered("timed out".into()));
    let (client, sent) = scripted(deciding, vec![unanswered(), unanswered(), unanswered()]);
    let error = client.post("/x", &json!({}), None).unwrap_err();
    assert!(matches!(error, ApiError::Network(_)), "{error:?}");
    assert_eq!(sent.lock().unwrap().len(), 2, "sent twice, not more");
}

#[test]
fn openrouter_at_another_address_is_still_sent_openrouters_fields() {
    // A server standing in for OpenRouter at a local address must see its wire.
    let reply = r#"{"choices":[{"message":{"content":"hi"}}]}"#;
    let local = OpenRouter::standing_in("http://127.0.0.1:1", "k".into(), APP);
    assert_eq!(local.wire(), Wire::OpenRouter);
    assert_eq!(lab().wire(), Wire::Plain);
    let openai = OpenRouter::at("https://api.openai.com/v1/", "k".into(), APP, "OpenAI");
    assert_eq!(openai.wire(), Wire::OpenAi);
    let (client, sent) = scripted(local, vec![Ok((200, reply))]);
    let model = ModelEntry {
        id: "lab/model".into(),
        name: "Model".into(),
        efforts: vec![Effort::Low, Effort::High],
        default: Effort::High,
        context: 1000,
        output: 0,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    let chat = crate::chat::ChatModel {
        client,
        selection: Selection::new(model),
        switch: provider_kit::switch::Switch::Named,
        routing: None,
    };
    let conversation = [Message::User("goal".into())];
    let request = Request::of(&conversation);
    assert_eq!(chat.complete(request).unwrap().text.as_deref(), Some("hi"));
    let sent = sent.lock().unwrap()[0].clone();
    assert_eq!(sent["reasoning"], json!({"effort": "high"}));
    assert_eq!(sent["usage"], json!({"include": true}));
}

/// A server whose one answer promises 100 bytes, sends a few, and closes the connection.
fn cut_short() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::Builder::new().name("rig-test-cut".into());
    server
        .spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let mut length = 0;
            while reader.read_line(&mut line).unwrap_or(0) > 2 {
                let lower = line.to_ascii_lowercase();
                if let Some(value) = lower.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            // The request read whole: a close with bytes unread resets the connection, which the
            // client may meet before the cut answer (EINVAL on macOS), not the cut it tests.
            let _ = reader.read_exact(&mut vec![0; length]);
            let mut stream = stream;
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 100";
            let _ = write!(stream, "{head}\r\n\r\n{{\"choices\"");
        })
        .unwrap();
    base
}

#[test]
fn a_server_on_the_persons_machine_that_is_not_there_is_said_at_once() {
    // Nobody starts it while the task waits: the person does, once told.
    let refused = HttpError::Unsent("connection refused".into());
    let local = OpenRouter {
        wire: Wire::Local,
        ..lab()
    };
    let (client, sent) = scripted(local, vec![Err(refused), Ok((200, "{}"))]);
    let error = client.post("/x", &json!({}), None).unwrap_err();
    assert_eq!(error, ApiError::Network("connection refused".into()));
    assert_eq!(sent.lock().unwrap().len(), 1);
}

#[test]
fn an_answer_cut_short_is_said_so_not_taken_for_one_that_is_not_json() {
    let client = OpenRouter {
        resends: 0,
        ..OpenRouter::at(&cut_short(), "k".into(), APP, "Lab")
    };
    let error = client.post("/x", &json!({}), None).unwrap_err();
    let ApiError::Network(why) = &error else {
        panic!("{error:?}");
    };
    assert!(why.contains("answer"), "{why}");
}

#[test]
fn a_streamed_answer_reads_as_the_one_sent_whole_and_an_error_in_it_as_an_error() {
    let streamed = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n";
    let (client, _) = scripted(lab(), vec![Ok((200, streamed))]);
    let (value, _) = client.post("/x", &json!({}), None).unwrap();
    assert_eq!(value["choices"][0]["message"]["content"], "hi");
    let failed = "data: {\"error\":{\"code\":400,\"message\":\"bad\"}}\n\n";
    let (client, _) = scripted(lab(), vec![Ok((200, failed))]);
    let error = client.post("/x", &json!({}), None).unwrap_err();
    assert_eq!(error, ApiError::Http(400, "bad".into()));
}

#[test]
fn a_reply_with_a_null_error_is_the_completion_not_a_failure() {
    // A compatible host may say `"error": null` beside a completion that went well.
    let whole = r#"{"choices":[{"message":{"content":"Hi"}}],"error":null}"#;
    let streamed = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}],\"error\":null}\n\n\
        data: [DONE]\n\n";
    for body in [whole, streamed] {
        let (client, sent) = scripted(lab(), vec![Ok((200, body))]);
        let (completion, _) = client.post("/x", &json!({}), None).unwrap();
        assert_eq!(
            completion.pointer("/choices/0/message/content"),
            Some(&json!("Hi")),
            "{body}"
        );
        assert_eq!(sent.lock().unwrap().len(), 1, "sent once");
    }
}

#[test]
fn a_stream_that_stops_before_its_reply_ends_is_not_taken_for_the_reply() {
    // The connection closed in the middle: no reason to finish, no `[DONE]`.
    let half = "data: {\"choices\":[{\"delta\":{\"content\":\"Half an ans\"}}]}\n\n";
    let (client, sent) = scripted(lab(), vec![Ok((200, half)), Ok((200, "{}"))]);
    assert_eq!(client.post("/x", &json!({}), None).unwrap().0, json!({}));
    assert_eq!(sent.lock().unwrap().len(), 2, "asked for again");
    // A host that says either of the two ended its reply.
    let done = format!("{half}data: [DONE]\n\n");
    let finished = "data: {\"choices\":[{\"delta\":{\"content\":\"Half an ans\"},\
        \"finish_reason\":\"stop\"}]}\n\n";
    for whole in [done.as_str(), finished] {
        let (client, _) = scripted(lab(), vec![Ok((200, whole))]);
        let (value, _) = client.post("/x", &json!({}), None).unwrap();
        assert_eq!(value["choices"][0]["message"]["content"], "Half an ans");
    }
}

#[test]
fn a_local_host_takes_its_own_fields_and_a_key_only_when_it_has_one() {
    let local = OpenRouter::local("http://127.0.0.1:11434/v1/", String::new(), APP, "Ollama");
    assert_eq!(local.wire(), Wire::Local);
    assert_eq!(local.name, "Ollama");
    assert_eq!(
        local.headers(),
        [("Content-Type", "application/json".to_string())]
    );
    let keyed = OpenRouter::local("http://127.0.0.1:1/v1", "abc".into(), APP, "Rig");
    assert_eq!(
        keyed.headers()[0],
        ("Authorization", "Bearer abc".to_string())
    );
}

#[test]
fn a_field_a_host_refuses_is_left_out_and_the_request_asked_again() {
    let refused = r#"{"error": {"message": "Unsupported parameter: 'parallel_tool_calls'"}}"#;
    let renamed = r#"{"error": {"message": "'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead."}}"#;
    let answers = vec![
        Ok((400, refused)),
        Ok((400, renamed)),
        Ok((200, "{}")),
        Ok((200, "{}")),
    ];
    let (client, sent) = scripted(lab(), answers);
    let body = json!({"model": "m", "messages": [], "max_tokens": 9, "parallel_tool_calls": true});
    client
        .asked("/x", body.clone(), Wait::until(None), &mut Reading::none())
        .unwrap();
    // Asked without the field it refused, then with the limit under the name it takes.
    let mended = json!({"model": "m", "messages": [], "max_completion_tokens": 9});
    assert_eq!(sent.lock().unwrap()[2], mended);
    // And remembered: the next request goes out mended at once.
    client
        .asked("/x", body, Wait::until(None), &mut Reading::none())
        .unwrap();
    let sent = sent.lock().unwrap();
    assert_eq!((sent.len(), &sent[3]), (4, &mended));
}

#[test]
fn a_local_host_that_takes_no_word_of_its_pace_is_asked_again_without_it() {
    let refused = |field: &str| format!(r#"{{"error": {{"message": "unknown field `{field}`"}}}}"#);
    let (progress, timings) = (refused("return_progress"), refused("timings_per_token"));
    let local = OpenRouter::local("http://lab.test", String::new(), APP, "Box");
    let answers = vec![
        Ok((400, progress.as_str())),
        Ok((422, timings.as_str())),
        Ok((200, "{}")),
    ];
    let (client, sent) = scripted(local, answers);
    let body =
        json!({"model": "m", "messages": [], "return_progress": true, "timings_per_token": true});
    client
        .asked("/x", body, Wait::until(None), &mut Reading::none())
        .unwrap();
    assert_eq!(
        sent.lock().unwrap()[2],
        json!({"model": "m", "messages": []})
    );
}

#[test]
fn a_refusal_that_names_no_field_of_the_request_is_the_answer() {
    let other = r#"{"error": {"message": "messages: field required; model unknown"}}"#;
    let (client, sent) = scripted(lab(), vec![Ok((400, other))]);
    let body = json!({"model": "m", "messages": [], "stream": true});
    let error = client
        .asked("/x", body, Wait::until(None), &mut Reading::none())
        .unwrap_err();
    assert!(matches!(error, ApiError::Http(400, _)), "{error:?}");
    assert_eq!(
        sent.lock().unwrap().len(),
        1,
        "what a request cannot go without stays"
    );
    // OpenRouter's own fields are its own: nothing is taken out of a request to it.
    let refused = r#"{"error": {"message": "Unsupported parameter: 'session_id'"}}"#;
    let (client, sent) = scripted(OpenRouter::new("k".into(), APP), vec![Ok((400, refused))]);
    assert!(
        client
            .asked(
                "/x",
                json!({"session_id": "s"}),
                Wait::until(None),
                &mut Reading::none()
            )
            .is_err()
    );
    assert_eq!(sent.lock().unwrap().len(), 1);
}

#[test]
fn a_host_that_refuses_the_cache_marks_is_asked_again_without_them() {
    let refused = r#"{"error": {"message": "messages.0.content.0.cache_control: Extra inputs are not permitted"}}"#;
    let (client, sent) = scripted(lab(), vec![Ok((400, refused)), Ok((200, "{}"))]);
    let part = json!({"type": "text", "text": "hi", "cache_control": {"type": "ephemeral"}});
    let body = json!({"model": "m", "messages": [{"role": "system", "content": [part]}]});
    client
        .asked("/x", body, Wait::until(None), &mut Reading::none())
        .unwrap();
    let plain = json!([{"role": "system", "content": [{"type": "text", "text": "hi"}]}]);
    assert_eq!(sent.lock().unwrap()[1]["messages"], plain);
}

#[test]
fn headers_a_client_set_replace_their_namesakes_and_go_with_every_request() {
    let heard = Arc::new(Mutex::new(vec![]));
    let over = vec![
        ("authorization".to_string(), "Bearer routed".to_string()),
        ("X-Gateway".to_string(), "lab".to_string()),
    ];
    let client = OpenRouter {
        http: Box::new(Heard(Arc::clone(&heard))),
        ..OpenRouter::standing_in("http://lab.test", "k".into(), APP).with_headers(over)
    };
    client.post("/x", &json!({}), None).unwrap();
    let heard = heard.lock().unwrap().clone();
    let named = |name: &str| {
        (heard.iter())
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .count()
    };
    assert_eq!(named("authorization"), 1, "{heard:?}");
    assert!(heard.contains(&("authorization".into(), "Bearer routed".into())));
    assert!(heard.contains(&("X-Gateway".into(), "lab".into())));
    assert_eq!(named("HTTP-Referer"), 1);
}

#[test]
fn a_streamed_replys_words_reach_the_reader_and_a_reply_asked_again_starts_them_over() {
    let midway = "data: {\"choices\":[{\"delta\":{\"reasoning\":\"hmm\",\"content\":\"Half\"}}]}\n\n\
        data: {\"error\":{\"code\":502,\"message\":\"upstream died\"}}\n\n";
    let whole = "data: {\"choices\":[{\"delta\":{\"content\":\"Whole\"}}]}\n\ndata: [DONE]\n\n";
    let resending = OpenRouter {
        resends: 1,
        ..lab()
    };
    let (client, _) = scripted(resending, vec![Ok((200, midway)), Ok((200, whole))]);
    let heard = Mutex::new(vec![]);
    let shown = |piece: provider_kit::reading::Piece<'_>| {
        heard.lock().unwrap().push(format!("{piece:?}"));
    };
    let mut reading = Reading::new(crate::stream::text, &shown);
    let (value, _) = client
        .asked("/x", json!({}), Wait::until(None), &mut reading)
        .unwrap();
    assert_eq!(value["choices"][0]["message"]["content"], "Whole");
    assert_eq!(
        heard.into_inner().unwrap(),
        ["More(\"Half\")", "Again", "More(\"Whole\")"]
    );
}

#[test]
fn openrouters_routing_goes_only_to_openrouter() {
    let reply = r#"{"choices":[{"message":{"content":"hi"}}]}"#;
    let routing = json!({"only": ["deepinfra/fp8"], "allow_fallbacks": false});
    let sent_by = |client: OpenRouter| {
        let (client, sent) = scripted(client, vec![Ok((200, reply))]);
        let model = ModelEntry {
            id: "lab/model".into(),
            name: "Model".into(),
            efforts: vec![],
            default: Effort::Off,
            context: 1000,
            output: 0,
            marks: false,
            sight: None,
            price: contracts::catalog::Price::Even,
        };
        let chat = crate::chat::ChatModel {
            client,
            selection: Selection::new(model),
            switch: provider_kit::switch::Switch::Named,
            routing: Some(routing.clone()),
        };
        let conversation = [Message::User("goal".into())];
        let request = Request::of(&conversation);
        chat.complete(request).unwrap();
        sent.lock().unwrap()[0].clone()
    };
    let local = OpenRouter::standing_in("http://127.0.0.1:1", "k".into(), APP);
    assert_eq!(sent_by(local)["provider"], routing);
    // Another host would refuse a field it does not know.
    assert_eq!(sent_by(lab()).get("provider"), None);
}

#[test]
fn a_conversation_too_long_for_the_host_is_told_from_any_other_refusal() {
    use contracts::chat::ChatError;
    let long = r#"{"error":{"message":"maximum context length is 8192 tokens"}}"#;
    let other = r#"{"error":{"message":"no such model"}}"#;
    for (body, too_long) in [(long, true), (other, false)] {
        let (client, _) = scripted(lab(), vec![Ok((400, body))]);
        let chat = crate::chat::ChatModel {
            client,
            selection: Selection::new(ModelEntry {
                id: "lab/model".into(),
                name: "Model".into(),
                efforts: vec![],
                default: Effort::Off,
                context: 1000,
                output: 0,
                marks: false,
                sight: None,
                price: contracts::catalog::Price::Even,
            }),
            switch: provider_kit::switch::Switch::Named,
            routing: None,
        };
        let conversation = [Message::User("goal".into())];
        let request = Request::of(&conversation);
        let error = chat.complete(request).unwrap_err();
        assert_eq!(
            matches!(error, ChatError::TooLong(_)),
            too_long,
            "{error:?}"
        );
    }
}

/// What a request's words heard of its reply's pace.
#[derive(Default)]
struct Paces(Mutex<Vec<Pace>>);

impl contracts::chat::Words for Paces {
    fn more(&self, _: &str) {}
    fn thought(&self, _: &str) {}
    fn again(&self) {}
    fn pace(&self, pace: Pace) {
        self.0.lock().unwrap().push(pace);
    }
}

/// The reply `client` makes of `stream`, and what its request heard of its pace.
fn paced(client: OpenRouter, stream: &str) -> (Completion, Vec<Pace>) {
    let model = ModelEntry {
        id: "m".into(),
        name: "m".into(),
        efforts: vec![],
        default: Effort::Off,
        context: 0,
        output: 0,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    let chat = crate::chat::ChatModel {
        client: scripted(client, vec![Ok((200, stream))]).0,
        selection: Selection::new(model),
        switch: provider_kit::switch::Switch::Named,
        routing: None,
    };
    let (goal, words) = ([Message::User("goal".into())], Paces::default());
    let request = Request {
        words: &words,
        ..Request::of(&goal)
    };
    let completion = chat.complete(request).unwrap();
    (completion, words.0.into_inner().unwrap())
}

#[test]
fn a_local_host_says_how_far_it_is_and_how_fast_it_went() {
    // As llama.cpp's server streams it.
    let stream = concat!(
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":null},\"finish_reason\":null}],\"prompt_progress\":{\"total\":1480,\"cache\":320,\"processed\":896,\"time_ms\":3100}}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hi.\"},\"finish_reason\":\"stop\"}],\"timings\":{\"cache_n\":320,\"prompt_n\":1160,\"prompt_ms\":4020.5,\"prompt_per_second\":288.5,\"predicted_n\":17,\"predicted_ms\":2900.1,\"predicted_per_second\":5.86}}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":1480,\"completion_tokens\":17,\"total_tokens\":1497,\"prompt_tokens_details\":{\"cached_tokens\":320}},\"timings\":{\"cache_n\":320,\"prompt_n\":1160,\"prompt_ms\":4020.5,\"predicted_n\":17,\"predicted_ms\":2900.1}}\n\n",
        "data: [DONE]\n\n",
    );
    let rate = |tokens, millis| Rate { tokens, millis };
    let local = OpenRouter::local("http://h/v1", String::new(), APP, "Box");
    let (completion, heard) = paced(local, stream);
    let read = Pace {
        prompt: 1480,
        cached: 320,
        reading: rate(576, 3_100),
        ..Pace::default()
    };
    assert_eq!(heard[0], read);
    let whole = Pace {
        reading: rate(1160, 4_020),
        writing: rate(17, 2_900),
        ..read
    };
    assert_eq!(heard.last(), Some(&whole));
    // The host's own word stands over the clock's, which saw it all at once.
    assert_eq!(completion.usage.pace, Some(whole));
}

#[test]
fn of_a_host_that_says_no_pace_the_clock_tells_what_was_seen_to_be_written() {
    let hosted = || OpenRouter::at("http://h/v1", "k".into(), APP, "Lab");
    let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi.\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":9,\"completion_tokens\":50,\"completion_tokens_details\":{\"reasoning_tokens\":40}}}\n\ndata: [DONE]\n\n";
    let (completion, heard) = paced(hosted(), stream);
    assert!(heard.is_empty(), "{heard:?}");
    // The 40 it thought, unseen, were written before its first word.
    let pace = completion.usage.pace.unwrap();
    assert_eq!((pace.prompt, pace.writing.tokens), (0, 10));
    // A reply sent whole was not seen to be written.
    let whole = r#"{"choices":[{"message":{"content":"Hi."}}],"usage":{"completion_tokens":50}}"#;
    assert_eq!(paced(hosted(), whole).0.usage.pace, None);
}

/// A signed reasoning goes back with its turn, and its host refuses it once what came before it has
/// changed (a conversation come to its size): the turn is asked once more without it, and it is
/// never sent again.
#[test]
fn a_signed_reasoning_the_conversation_no_longer_matches_is_let_go_of() {
    let refused = json!({"error": {"code": 400, "message": "Provider returned error", "metadata": {
        "provider_name": "Anthropic", "raw": json!({"type": "error", "error": {
            "type": "invalid_request_error", "message": "messages.1.content.0: Invalid `signature` \
             in `thinking` block. The block is bound to a different conversation."}}).to_string()}}})
    .to_string();
    let fine = json!({"choices": [{"message": {"content": "fine"}}]}).to_string();
    let answers = vec![
        Ok((400, refused.as_str())),
        Ok((200, fine.as_str())),
        Ok((200, fine.as_str())),
    ];
    let (client, sent) = scripted(OpenRouter::new("k".into(), APP), answers);
    let signed = |signature: &str| {
        json!([{"type": "reasoning.text", "text": "so", "signature": signature,
            "format": "anthropic-claude-v1"}])
    };
    let turn = |signature: &str| json!({"role": "assistant", "content": "ok", "reasoning_details": signed(signature)});
    let ask = |messages: Value| {
        let body = json!({"model": "m", "messages": messages});
        client.asked(
            "/chat/completions",
            body,
            Wait::until(None),
            &mut Reading::none(),
        )
    };
    let user = json!({"role": "user", "content": "go"});
    ask(json!([user, turn("old"), user])).unwrap();
    // One written since is of the conversation as it is now, and goes back.
    ask(json!([user, turn("old"), user, turn("new"), user])).unwrap();
    let sent = sent.lock().unwrap();
    assert_eq!(sent[0]["messages"][1]["reasoning_details"], signed("old"));
    assert!(
        sent[1]["messages"][1].get("reasoning_details").is_none(),
        "{}",
        sent[1]
    );
    assert_eq!(sent[1]["messages"][1]["content"], "ok");
    assert!(
        sent[2]["messages"][1].get("reasoning_details").is_none(),
        "{}",
        sent[2]
    );
    assert_eq!(sent[2]["messages"][3]["reasoning_details"], signed("new"));
}
