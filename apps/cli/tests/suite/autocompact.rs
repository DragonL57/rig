//! A conversation that comes to its size (C10), read in the requests the binary sends: trimmed
//! unless the run or the settings say otherwise, or summed up by its model.

use serde_json::{Value, json};

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply};

/// What the model is asked as a conversation is summed up.
const ASKED: &str = "A note from rig, not from the user. This conversation has come";

/// A task of so many outputs of so many rows, run with `args` and `settings`, `more` in the model's
/// script: the messages of each request the model had, as text, and the run's JSON events.
fn run(
    (reads, rows): (usize, usize),
    args: &[&str],
    settings: &Value,
    more: Vec<Reply>,
) -> (Vec<Vec<String>>, Vec<Value>) {
    let long = |n| json!({"command": format!("echo report-{n}.txt; seq {} {}", n * 100_000, n * 100_000 + rows)});
    let reads = (1..=reads).map(|n| Reply::call("bash", long(n)));
    let script = more.into_iter().chain(reads).chain([Reply::done("Done.")]);
    let model = Model::start(script.collect());
    let home = Home::new();
    home.with_settings(settings);
    let args = [&["exec", "--json"], args, &["read them all"]].concat();
    let out = home.exec(&model, &args, "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let events = text(&out.stdout);
    let events = events
        .lines()
        .map(|line| serde_json::from_str(line).unwrap());
    let requests = model.requests();
    let requests = requests.iter().map(|request| {
        let messages = request["messages"].as_array().unwrap().iter();
        messages.map(said).collect()
    });
    (requests.collect(), events.collect())
}

/// A message's role, its words and its calls: where a cache mark is on it, the words are in a part.
fn said(message: &Value) -> String {
    let content = &message["content"];
    let words = content.as_str().or_else(|| content[0]["text"].as_str());
    let words = words.unwrap_or_default();
    format!("{}: {words}{}", message["role"], message["tool_calls"])
}

/// Whether any message of `request` contains `needle`.
fn says(request: &[String], needle: &str) -> bool {
    request.iter().any(|message| message.contains(needle))
}

fn compacted(events: &[Value]) -> Vec<&Value> {
    let kind = |event: &&Value| event["type"] == "compacted";
    events.iter().filter(kind).collect()
}

/// The model of these runs takes a million tokens, and costs more for each past 100k.
#[test]
fn a_conversation_is_kept_under_where_its_model_costs_more_unless_all_of_it_is_chosen() {
    // As the scripted model counts them, a read is some 6k tokens.
    let reads = (20, 11_000);
    let (requests, events) = run(reads, &[], &json!({}), vec![]);
    let events = compacted(&events);
    let before = |event: &&Value| event["tokens_before"].as_u64().unwrap();
    let sizes: Vec<u64> = events.iter().map(before).collect();
    // Made less as it nears the size: not long before, and no request went past it.
    assert!(!sizes.is_empty(), "120k tokens were read");
    assert!(
        sizes.iter().all(|size| (80_000..110_000).contains(size)),
        "{sizes:?}"
    );
    assert_eq!(requests.len(), 21, "no model is asked");
    let (requests, events) = run(reads, &["--autocompact", "max"], &json!({}), vec![]);
    assert!(compacted(&events).is_empty(), "far under all it takes");
    assert!(!says(requests.last().unwrap(), "elided to save context"));
}

#[test]
fn a_conversation_is_compacted_at_the_size_chosen() {
    // The settings', and a run's own over them.
    for (args, settings) in [
        (&[][..], json!({"autocompact": "20k"})),
        (&["--autocompact", "20k"], json!({"autocompact": "max"})),
    ] {
        let (requests, events) = run((8, 11_000), args, &settings, vec![]);
        let compacted = compacted(&events);
        let first = compacted.first().expect("compacted");
        assert!(first["did"]["outputs"].as_u64() > Some(0), "{first}");
        assert!(
            first["tokens_after"].as_u64() < first["tokens_before"].as_u64(),
            "{first}"
        );
        assert!(
            !requests.iter().any(|request| says(request, ASKED)),
            "no model is asked"
        );
        assert_eq!(requests.len(), 9);
    }
}

#[test]
fn what_went_is_named_and_its_whole_text_is_where_the_model_is_told() {
    let (requests, _) = run((14, 2_800), &["--autocompact", "20k"], &json!({}), vec![]);
    let last = requests.last().unwrap();
    let told = last.iter().find(|message| message.contains("<taken_out>"));
    let told = told.expect("what went is told");
    // Its call is still there, so its name is not told again.
    assert!(says(last, "report-1.txt") && !told.contains("report-1.txt"));
    let file = told.split("the whole text is in ").nth(1);
    let file = file.and_then(|rest| rest.split(". What you").next());
    let kept = std::fs::read_to_string(file.unwrap()).unwrap();
    assert!(
        kept.contains("\n100000\n") && kept.contains("\n102800\n"),
        "the first output"
    );
    // The lines a pointer names are the output's own.
    let mut messages = requests.iter().flatten();
    let pointer = messages.find(|message| message.contains("elided to save context"));
    let lines = pointer
        .unwrap()
        .split("sed -n '")
        .nth(1)
        .unwrap()
        .split(['p', ',']);
    let lines: Vec<usize> = lines.take(2).map(|line| line.parse().unwrap()).collect();
    let line = |at: usize| kept.lines().nth(at - 1).unwrap();
    assert!(line(lines[0] - 1).starts_with("#### "), "after its heading");
    assert!(
        line(lines[0]).starts_with("Exit code: 0"),
        "{}",
        line(lines[0])
    );
    assert!(line(lines[1]).ends_with("02800"), "{}", line(lines[1]));
}

#[test]
fn a_conversation_is_summed_up_by_its_model_which_goes_on_from_that() {
    let words = "I read the first reports: every number from 100000 on, none out of its order. The \
                 user wants them all read. What is left: the reports I have not read yet, one after \
                 another, then to say that it is done. Nothing was changed.";
    let summary = Reply::only_for(ASKED, Reply::done(words));
    let (requests, events) = run(
        (6, 11_000),
        &["--autocompact", "20k summary"],
        &json!({}),
        vec![summary],
    );
    let asked = requests.iter().position(|request| says(request, ASKED));
    let asked = asked.expect("the model is asked");
    // The question comes after all the last request held: the cache holds that.
    let before = &requests[asked - 1];
    assert_eq!(requests[asked][..before.len()], before[..]);
    let next = &requests[asked + 1];
    assert!(
        says(next, "<summary>") && says(next, "every number from 100000 on"),
        "{next:?}"
    );
    assert!(
        says(next, "Goal: read them all"),
        "what the person said stays"
    );
    assert!(!says(next, ASKED), "the question does not");
    assert!(next.len() < requests[asked].len());
    let compacted = compacted(&events);
    let first = compacted.first().expect("compacted");
    assert!(
        first["did"]["calls summed up"].as_u64() > Some(0),
        "{first}"
    );
    // Its words are no answer of the task's.
    assert_eq!(events.last().unwrap()["answer"], "Done.");
}

#[test]
fn a_summary_that_does_not_come_leaves_the_conversation_trimmed() {
    // It calls a tool both times it is asked.
    let call = || Reply::only_for(ASKED, Reply::call("bash", json!({"command": "ls"})));
    let script = vec![call(), call()];
    let (requests, events) = run(
        (6, 11_000),
        &["--autocompact", "20k,summary"],
        &json!({}),
        script,
    );
    let asked = requests
        .iter()
        .filter(|request| says(request, ASKED))
        .count();
    assert!(asked >= 2, "{asked}");
    let compacted = compacted(&events);
    let first = compacted.first().expect("compacted");
    assert!(first["did"]["outputs"].as_u64() > Some(0), "{first}");
    assert!(!says(requests.last().unwrap(), "<summary>"));
    assert_eq!(events.last().unwrap()["answer"], "Done.");
}

#[test]
fn a_size_that_is_none_is_a_usage_error() {
    let home = Home::new();
    let out = home.run_with_key(&["exec", "--autocompact", "5k", "x"]);
    assert_eq!(out.status.code(), Some(3));
    let said = text(&out.stderr);
    assert!(
        said.contains("20k or more") && said.contains("summary"),
        "{said}"
    );
}

/// A summary ask must keep the previous request's cache marks on the shared prefix (C4): moving
/// the last mark onto the appended question makes the server re-read the recent tail.
#[test]
fn a_summary_ask_keeps_the_marked_prefix_of_the_request_before_it() {
    let words = "I read the first reports: every number from 100000 on, none out of its order. The \
                 user wants them all read. What is left: the reports I have not read yet, one after \
                 another, then to say that it is done. Nothing was changed.";
    let long = |n| json!({"command": format!("echo report-{n}.txt; seq {} {}", n * 100_000, n * 100_000 + 11_000)});
    let script = std::iter::once(Reply::only_for(ASKED, Reply::done(words)))
        .chain((1..=6).map(|n| Reply::call("bash", long(n))))
        .chain(std::iter::once(Reply::done("Done.")))
        .collect();
    let model = Model::start(script);
    let home = Home::new();
    // A catalog-known Anthropic id makes the adapter place four `cache_control` marks.
    let catalog = json!({"anthropic": {"id": "anthropic", "name": "Anthropic", "models": {
        "big": {"name": "Big", "release_date": "2026-09-01", "modalities": {"output": ["text"]},
          "capabilities": {"tools": {"supported": true},
            "reasoning": {"supported": true, "effort": ["low", "medium", "high"]}},
          "limit": {"context": 200_000, "output": 20_000},
          "api": {"chat-completions": {"base_url": "https://api.vendor.test/v1"}}}}}});
    let config = home.path().join("config/rig");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("catalog.json"), catalog.to_string()).unwrap();
    let host = json!({"name": "proxy", "url": model.base, "models": ["anthropic/big"]});
    home.with_settings(&json!({"hosts": [host]}));
    let out = home.exec_command(
        home.rig(&[
            "exec",
            "--provider",
            "proxy",
            "-m",
            "anthropic/big",
            "--autocompact",
            "20k,summary",
            "read them all",
        ]),
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let requests = model.requests();
    let asked = requests
        .iter()
        .position(|request| request.to_string().contains(ASKED))
        .expect("the model is asked");
    let before = &requests[asked - 1];
    let ask = &requests[asked];
    assert_eq!(ask["model"], before["model"]);
    assert_eq!(ask["tools"], before["tools"]);
    let sent = before["messages"].as_array().unwrap();
    let with_question = ask["messages"].as_array().unwrap();
    assert_eq!(
        before.to_string().matches("cache_control").count(),
        4,
        "the catalog-known model takes four marks: {before}"
    );
    assert_eq!(
        &with_question[..sent.len()],
        sent.as_slice(),
        "the whole preceding request, including every cache_control mark, is byte-identical"
    );
    assert_eq!(
        with_question.len(),
        sent.len() + 3,
        "only the new reply, its tool result and the question are added"
    );
    assert!(
        !with_question[sent.len()..]
            .iter()
            .any(|m| m.to_string().contains("cache_control")),
        "nothing after the shared prefix is marked"
    );
}
