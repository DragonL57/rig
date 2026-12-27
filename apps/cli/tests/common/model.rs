//! A scripted model behind a real HTTP server: the binary under test calls it as it calls
//! OpenRouter (`OPENROUTER_BASE_URL`), it answers each chat completion from a script, and it keeps
//! every request for the test to read. No network. A session's title is asked for beside its
//! tasks: those requests are answered apart (with the title set, else the task itself), never from
//! the script, and kept apart. What `llx decide` asks of the decision model (`/systemone`) is a
//! request as any other: a task that asked for one would be seen to.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::eventually;

/// One answer of the model: text, a tool call, or an HTTP error with its status.
pub(crate) enum Reply {
    Text(String),
    Call(String, Value),
    Refused(u16),
    /// The reply given once the file exists: a lane's request waits while another works.
    After(std::path::PathBuf, Box<Reply>),
    /// A decision model's answer to `/systemone`: the key it picked, with each key's probability.
    Decided(String, Vec<(String, f64)>),
    /// A reply the output limit cut off while it wrote a call to `name`: its arguments as far as
    /// they got (not JSON).
    Cut(String, String),
    /// The reply given only to a request whose text contains the needle: one agent's answers,
    /// whatever order agents running side by side ask in. Others skip it.
    For(String, Box<Reply>),
    /// An answer streamed in two parts: the first written at once, the rest only once the file
    /// exists, so a test sees what is on screen while the model is still writing.
    Held(String, std::path::PathBuf, String),
    /// A stream's events as a server on the person's machine writes them, each sent as it comes.
    Events(Vec<Sent>),
}

/// One step of [`Reply::Events`].
pub(crate) enum Sent {
    Event(Value),
    /// What follows is sent once the file exists.
    Until(std::path::PathBuf),
}

/// How far a local server is with the prompt: `read` of `total` tokens, 320 of them from its
/// cache, `ms` after it began.
pub(crate) fn progress(total: u64, read: u64, ms: u64) -> Sent {
    Sent::Event(
        json!({"choices": [{"index": 0, "delta": {"role": "assistant", "content": null},
            "finish_reason": null}],
        "prompt_progress": {"total": total, "cache": 320, "processed": read, "time_ms": ms}}),
    )
}

/// `delta` as a local server writes it, `n` tokens written in `ms` after a prompt of 1,480 read at
/// 288.5 a second; the last one ends the reply with `why`.
pub(crate) fn wrote(delta: &Value, (n, ms): (u64, f64), why: Option<&str>) -> Sent {
    Sent::Event(
        json!({"choices": [{"index": 0, "delta": delta, "finish_reason": why}],
        "usage": {"prompt_tokens": 1480, "completion_tokens": n},
        "timings": {"cache_n": 320, "prompt_n": 1160, "prompt_ms": 4020.5,
            "predicted_n": n, "predicted_ms": ms}}),
    )
}

impl Reply {
    /// `reply`, given only to a request whose text contains `needle`.
    pub(crate) fn only_for(needle: &str, reply: Self) -> Self {
        Self::For(needle.into(), Box::new(reply))
    }

    /// The model calls `name` with `arguments`.
    pub(crate) fn call(name: &str, arguments: Value) -> Self {
        Self::Call(name.into(), arguments)
    }

    /// The model ends the task: a message with no call, its answer.
    pub(crate) fn done(answer: &str) -> Self {
        Self::Text(answer.into())
    }

    /// A decision model's answer: `choice`, with each key's probability in `odds`.
    pub(crate) fn decided(choice: &str, odds: &[(&str, f64)]) -> Self {
        let odds = odds.iter().map(|(key, p)| ((*key).to_string(), *p));
        Self::Decided(choice.into(), odds.collect())
    }

    /// The output limit cuts the reply off while it calls `name`, at `written` of its arguments.
    pub(crate) fn cut(name: &str, written: &str) -> Self {
        Self::Cut(name.into(), written.into())
    }

    /// The `result` call of `--schema`, with `data`.
    pub(crate) fn data(data: &Value) -> Self {
        Self::call("result", json!({ "data": data }))
    }

    /// The model makes the file `path` holding `text`, with a patch.
    pub(crate) fn create(path: &str, text: &str) -> Self {
        let lines: String = text.lines().flat_map(|line| ["+", line, "\n"]).collect();
        let patch = format!("*** Begin Patch\n*** Add File: {path}\n{lines}*** End Patch");
        Self::call("apply_patch", json!({ "input": patch }))
    }
}

#[derive(Default)]
struct Shared {
    script: VecDeque<Reply>,
    requests: Vec<Value>,
    /// The title a title's request is answered with; `None` echoes the task.
    title: Option<String>,
    /// The tasks titles were asked for.
    titled: Vec<String>,
    /// Whether a completion's usage leaves out what it cost, as most hosts' does.
    unbilled: bool,
    /// Every OpenRouter sign-in code exchanged for a key.
    exchanged: Vec<Value>,
    /// The headers of each request in `requests`, in order.
    heard: Vec<Headers>,
    /// The key without which the list of models is refused; `None` asks for none.
    key: Option<String>,
}

/// How the title's request starts (`meta::title::INSTRUCTIONS`), its task after `User prompt:\n`:
/// both mirror `apps/server/src/meta/title.rs`, and change with it.
const TITLE: &str = "Generate a concise, single-line task title";

/// The key the server issues for OpenRouter's sign-in.
pub(crate) const ISSUED_KEY: &str = "sk-or-v1-issued-by-the-test-server";

/// The model the server says it runs, asked as a server on the person's machine is.
pub(crate) const LOCAL_MODEL: &str = "local-model";

/// The server; it stops with the test process.
pub(crate) struct Model {
    pub(crate) base: String,
    shared: Arc<Mutex<Shared>>,
}

impl Model {
    /// A model that answers `script` in order, then "Done." to anything more.
    pub(crate) fn start(script: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let shared = Arc::new(Mutex::new(Shared {
            script: script.into(),
            ..Shared::default()
        }));
        let serving = Arc::clone(&shared);
        let server = std::thread::Builder::new().name("model".into());
        server
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let shared = Arc::clone(&serving);
                    let answering = std::thread::Builder::new().name("model-answer".into());
                    answering.spawn(move || answer(stream, &shared)).unwrap();
                }
            })
            .unwrap();
        Self { base, shared }
    }

    /// The same, its completions saying no cost: a host that bills elsewhere.
    pub(crate) fn unbilled(script: Vec<Reply>) -> Self {
        let model = Self::start(script);
        model.shared.lock().unwrap().unbilled = true;
        model
    }

    /// The same, answering a title's request with `title`.
    pub(crate) fn titling(script: Vec<Reply>, title: &str) -> Self {
        let model = Self::start(script);
        model.shared.lock().unwrap().title = Some(title.into());
        model
    }

    /// The same, as a host that lists its models only to who holds `key`.
    pub(crate) fn keyed(script: Vec<Reply>, key: &str) -> Self {
        let model = Self::start(script);
        model.shared.lock().unwrap().key = Some(key.into());
        model
    }

    /// The tasks a title was asked for, in order.
    pub(crate) fn titled(&self) -> Vec<String> {
        self.shared.lock().unwrap().titled.clone()
    }

    /// Every request the model received but the titles', as JSON, in order.
    pub(crate) fn requests(&self) -> Vec<Value> {
        self.shared.lock().unwrap().requests.clone()
    }

    /// The headers of each request [`Model::requests`] holds, names in lower case, in order.
    pub(crate) fn heard(&self) -> Vec<Headers> {
        self.shared.lock().unwrap().heard.clone()
    }

    /// The OpenRouter sign-in codes exchanged, in order.
    pub(crate) fn exchanged(&self) -> Vec<Value> {
        self.shared.lock().unwrap().exchanged.clone()
    }
}

/// An HTTP request's headers, names in lower case.
type Headers = Vec<(String, String)>;

/// An HTTP request's first line, its headers and its body.
fn read(stream: &TcpStream) -> Option<(String, Headers, Vec<u8>)> {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let (mut length, mut headers) = (0, vec![]);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim().to_string());
            if name == "content-length" {
                length = value.parse().unwrap_or(0);
            }
            headers.push((name, value));
        }
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body);
    Some((line, headers, body))
}

/// The script's next reply for a request reading `text`: the first one not kept for another.
fn take(script: &mut VecDeque<Reply>, text: &str) -> Option<Reply> {
    let kept =
        |reply: &Reply| matches!(reply, Reply::For(needle, _) if !text.contains(needle.as_str()));
    let at = script.iter().position(|reply| !kept(reply))?;
    let reply = script.remove(at)?;
    Some(if let Reply::For(_, reply) = reply {
        *reply
    } else {
        reply
    })
}

/// The models a host lists at `path`, only to who sends `key` when it asks for one.
fn listed(path: &str, headers: &Headers, key: Option<String>) -> (u16, Value) {
    let bearer = key.map(|key| ("authorization".to_string(), format!("Bearer {key}")));
    if bearer.is_some_and(|bearer| !headers.contains(&bearer)) {
        return (401, json!({"error": "no such key"}));
    }
    match path.starts_with("/v1/models ") {
        true => (200, json!({"data": [{"id": LOCAL_MODEL}]})),
        false => (404, json!({"error": "not found"})),
    }
}

fn answer(stream: TcpStream, shared: &Mutex<Shared>) {
    let Some((line, headers, body)) = read(&stream) else {
        return;
    };
    // What a server on the person's machine is asked: the models it runs, and nothing else.
    if let Some(path) = line.strip_prefix("GET ") {
        let key = shared.lock().unwrap().key.clone();
        let (status, body) = listed(path, &headers, key);
        return respond(stream, status, &body);
    }
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    // OpenRouter's sign-in: the code the browser brought back, exchanged for a key.
    if line.starts_with("POST ") && line.contains("/auth/keys ") {
        shared.lock().unwrap().exchanged.push(request);
        return respond(stream, 200, &json!({"key": ISSUED_KEY}));
    }
    if content(&request["messages"][0]).starts_with(TITLE) {
        let asked = content(&request["messages"][1]);
        let task = asked
            .split_once("User prompt:\n")
            .map_or("", |(_, task)| task);
        let title = {
            let mut shared = shared.lock().unwrap();
            shared.titled.push(task.to_string());
            shared.title.clone().unwrap_or_else(|| task.to_string())
        };
        return respond(
            stream,
            200,
            &completion(&json!({"role": "assistant", "content": title}), 0, &request),
        );
    }
    let (mut next, n) = {
        let mut shared = shared.lock().unwrap();
        shared.heard.push(headers);
        shared.requests.push(request.clone());
        let next = take(&mut shared.script, &request.to_string());
        (next, shared.requests.len())
    };
    if let Some(Reply::Events(events)) = next {
        return respond_events(stream, &events);
    }
    let held = holding(&mut next);
    let (status, mut body) = loop {
        let message = match next {
            Some(Reply::After(file, reply)) => {
                let (wait, every) = (Duration::from_secs(30), Duration::from_millis(20));
                let _ = eventually(wait, every, || file.exists().then_some(()));
                next = Some(*reply);
                continue;
            }
            Some(Reply::For(_, reply)) => {
                next = Some(*reply);
                continue;
            }
            Some(Reply::Refused(status)) => {
                let error = json!({"code": status, "message": "No auth credentials found"});
                break (status, json!({ "error": error }));
            }
            Some(Reply::Decided(choice, probabilities)) => {
                break (200, decision(&request, &choice, &probabilities));
            }
            // Answered before, as it is (`respond_events`).
            Some(Reply::Events(_)) => return,
            // A held reply was made its whole text before (`holding`).
            Some(Reply::Text(text) | Reply::Held(text, ..)) => {
                json!({"role": "assistant", "content": text})
            }
            Some(Reply::Call(name, arguments)) => {
                let call = json!({"id": format!("call_{n}"), "type": "function",
                    "function": {"name": name, "arguments": arguments.to_string()}});
                json!({"role": "assistant", "content": null, "tool_calls": [call]})
            }
            Some(Reply::Cut(name, written)) => {
                let call = json!({"id": format!("call_{n}"), "type": "function",
                    "function": {"name": name, "arguments": written}});
                let message = json!({"role": "assistant", "content": null, "tool_calls": [call]});
                let mut body = completion(&message, n, &request);
                body["choices"][0]["finish_reason"] = json!("length");
                break (200, body);
            }
            // Past the script: the task ends with an answer.
            None => json!({"role": "assistant", "content": "Done."}),
        };
        break (200, completion(&message, n, &request));
    };
    if shared.lock().unwrap().unbilled
        && let Some(usage) = body["usage"].as_object_mut()
    {
        usage.remove("cost");
    }
    if let Some((first, file, rest)) = held {
        return respond_held(stream, &body, [&first, &rest], &file);
    }
    if status == 200 && request["stream"] == json!(true) {
        return respond_streamed(stream, &body);
    }
    respond(stream, status, &body);
}

/// A held reply's parts and its file, the reply then its whole text; any other is left as it is.
fn holding(next: &mut Option<Reply>) -> Option<(String, std::path::PathBuf, String)> {
    match next.take() {
        Some(Reply::Held(first, file, rest)) => {
            *next = Some(Reply::Text(format!("{first}{rest}")));
            Some((first, file, rest))
        }
        other => {
            *next = other;
            None
        }
    }
}

/// A message's text: a string, or the text of its parts (a cache mark makes it parts).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test picks out the variant it checks"
)]
fn content(message: &Value) -> String {
    match &message["content"] {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect(),
        _ => String::new(),
    }
}

fn respond(mut stream: TcpStream, status: u16, body: &Value) {
    let text = body.to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{text}",
        text.len()
    );
}

/// `completion` as OpenRouter streams it: its text and each call's arguments in two pieces, the
/// usage and the reason it ended in the last event.
fn respond_streamed(mut stream: TcpStream, completion: &Value) {
    let message = &completion["choices"][0]["message"];
    let halves = |text: &str| {
        let at = text
            .char_indices()
            .nth(text.chars().count() / 2)
            .map_or(0, |(at, _)| at);
        [text[..at].to_string(), text[at..].to_string()]
    };
    let event = |delta: Value| json!({"model": completion["model"], "choices": [{"index": 0, "delta": delta}]});
    let mut events = vec![];
    if let Some(text) = message["content"].as_str() {
        events.extend(halves(text).map(|part| event(json!({"content": part}))));
    }
    for (index, call) in message["tool_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let [first, rest] = halves(call["function"]["arguments"].as_str().unwrap_or(""));
        events.push(event(json!({"tool_calls": [{"index": index, "id": call["id"],
            "type": "function", "function": {"name": call["function"]["name"], "arguments": first}}]})));
        events.push(event(json!({"tool_calls": [{"index": index,
            "function": {"arguments": rest}}]})));
    }
    let called = if message["tool_calls"].is_array() {
        "tool_calls"
    } else {
        "stop"
    };
    let reason = completion["choices"][0]["finish_reason"]
        .as_str()
        .unwrap_or(called);
    events.push(
        json!({"model": completion["model"], "usage": completion["usage"],
        "choices": [{"index": 0, "delta": {}, "finish_reason": reason}]}),
    );
    let mut body = String::from(": OPENROUTER PROCESSING\n\n");
    for event in events {
        let _ = std::fmt::Write::write_fmt(&mut body, format_args!("data: {event}\n\n"));
    }
    body.push_str("data: [DONE]\n\n");
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
}

/// `completion` streamed as a host writes it, chunk by chunk: the first part of its text, then,
/// once `file` exists, the rest and the end.
fn respond_held(stream: TcpStream, completion: &Value, parts: [&str; 2], file: &Path) {
    let event = |delta: Value, end: Value| {
        Sent::Event(
            json!({"model": completion["model"], "usage": completion["usage"],
            "choices": [{"index": 0, "delta": delta, "finish_reason": end}]}),
        )
    };
    let events = [
        event(json!({"content": parts[0]}), Value::Null),
        Sent::Until(file.into()),
        event(json!({"content": parts[1]}), Value::Null),
        event(json!({}), json!("stop")),
    ];
    respond_events(stream, &events);
}

/// `events` streamed chunk by chunk, then the stream's end.
fn respond_events(mut stream: TcpStream, events: &[Sent]) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
    let _ = stream.write_all(head.as_bytes());
    let mut chunk = |text: &str| {
        let _ = write!(stream, "{:x}\r\n{text}\r\n", text.len());
        let _ = stream.flush();
    };
    for sent in events {
        match sent {
            Sent::Event(event) => chunk(&format!("data: {event}\n\n")),
            Sent::Until(file) => {
                let (wait, every) = (Duration::from_secs(30), Duration::from_millis(20));
                let _ = eventually(wait, every, || file.exists().then_some(()));
            }
        }
    }
    chunk("data: [DONE]\n\n");
    chunk("");
}

/// The chat completion carrying `message` (the `n`th request).
fn completion(message: &Value, n: usize, request: &Value) -> Value {
    let model = request["model"].as_str().unwrap_or("test/model");
    json!({"id": format!("c{n}"), "model": model, "choices": [{"index": 0, "message": message}],
        "usage": {"prompt_tokens": 1000, "completion_tokens": 20, "cost": 0.0001}})
}

/// `/systemone`'s answer: every question asked gets `choice`, with `probabilities`.
fn decision(request: &Value, choice: &str, probabilities: &[(String, f64)]) -> Value {
    let odds: serde_json::Map<String, Value> = (probabilities.iter())
        .map(|(key, p)| (key.clone(), json!(p)))
        .collect();
    let answers: serde_json::Map<String, Value> = (request["questions"].as_object().unwrap())
        .keys()
        .map(|key| {
            let answer = json!({"type": "choice", "choice": choice, "probabilities": odds,
                "confidence": 0.9});
            (key.clone(), answer)
        })
        .collect();
    json!({"model": request["model"], "answers": answers,
        "usage": {"cost": 0.00002, "input_tokens": 300, "output_tokens": 1}})
}

/// A task that runs `command`, then answers.
pub(crate) fn running(command: &str) -> Model {
    Model::start(vec![
        Reply::call("bash", json!({"command": command})),
        Reply::done("Done."),
    ])
}

/// What the model was asked in its `at`th request, as one text: its messages' contents.
pub(crate) fn said(model: &Model, at: usize) -> String {
    model.requests()[at]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["content"].to_string())
        .collect::<Vec<_>>()
        .join("\n")
}
