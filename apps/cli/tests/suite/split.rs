//! The pieces of a job done at the same time (`agents` `split`), as a script runs it: what the
//! model reads once its work has begun, what each part is sent and when it ends, and what comes
//! back of the whole.

use serde_json::{Value, json};

use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply};

/// A part named `name`: the file `name.txt`, right once it says `done`.
fn part(name: &str) -> Value {
    json!({
        "name": name, "files": [format!("{name}.txt")], "check": format!("grep done {name}.txt"),
    })
}

/// The messages of a request, each by its role and its text, which comes in blocks where the prompt
/// cache is marked.
fn messages(request: &Value) -> Vec<(String, String)> {
    let said = |content: &Value| match content.as_array() {
        Some(blocks) => (blocks.iter().filter_map(|block| block["text"].as_str())).collect(),
        None => content.as_str().unwrap_or_default().to_string(),
    };
    (request["messages"].as_array().unwrap().iter())
        .map(|message| {
            (
                message["role"].as_str().unwrap().to_string(),
                said(&message["content"]),
            )
        })
        .collect()
}

#[test]
fn the_pieces_of_a_job_are_written_at_once_each_in_one_turn_and_checked_together() {
    let home = Home::new();
    std::fs::write(home.path().join("b.txt"), "to do\n").unwrap();
    let for_part = |name: &str, reply| Reply::only_for(&format!("You are `{name}`,"), reply);
    let mend = "*** Begin Patch\n*** Update File: b.txt\n@@\n-to do\n+done\n*** End Patch";
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "ls"})),
        Reply::call(
            "agents",
            json!({
                "action": "split", "task": "make it say done", "then": "cat a.txt b.txt",
                "parts": [part("a"), part("b")],
            }),
        ),
        for_part("a", Reply::create("a.txt", "done")),
        for_part("b", Reply::call("apply_patch", json!({"input": mend}))),
        Reply::only_for("All the parts have ended", Reply::done("Both say done.")),
    ]);
    // With no one to ask and nothing allowed: the parts change the workspace's files, and their
    // checks run, in the sandbox the mode gives any command.
    let out = home.exec(&model, &["exec", "finish the two files"], "");
    let trace = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{trace}");
    assert_eq!(text(&out.stdout), "Both say done.\n");
    let written = |name: &str| std::fs::read_to_string(home.path().join(name)).unwrap();
    assert_eq!(
        (written("a.txt"), written("b.txt")),
        ("done\n".into(), "done\n".into())
    );

    let requests = model.requests();
    let asked: Vec<_> = requests.iter().map(messages).collect();
    assert_eq!(
        asked.len(),
        5,
        "two turns to name the parts, one for each, one to answer"
    );
    // Once its work has begun, and not before, the model is asked how many pieces it is.
    let asks = |request: &[(String, String)]| {
        let aside = "how many pieces need nothing";
        request
            .iter()
            .filter(|(_, said)| said.contains(aside))
            .count()
    };
    assert_eq!((asks(&asked[0]), asks(&asked[1])), (0, 1));
    assert!(asked[1].last().unwrap().1.contains("`agents` `split`"));
    // Each part goes on from the main request, word for word: the provider's cache holds that.
    let of = |name: &str| {
        let brief = format!("You are `{name}`,");
        let own = |request: &&Vec<(String, String)>| {
            request.iter().any(|(_, said)| said.starts_with(&brief))
        };
        asked.iter().find(own).unwrap()
    };
    for name in ["a", "b"] {
        assert_eq!(of(name)[..asked[1].len()], asked[1][..], "{name}");
    }
    let begun = &of("b").last().unwrap().1;
    assert!(begun.contains("=== b.txt\nto do\n"), "{begun}");
    assert!(
        begun.contains("Your check (`grep done b.txt`), as things are:"),
        "{begun}"
    );
    // What each did, in the order they were named, then what the check of the whole says.
    let came = &asked[4].last().unwrap().1;
    let at = |what: &str| {
        came.find(what)
            .unwrap_or_else(|| panic!("no {what} in {came}"))
    };
    assert!(at("Its check passes: `grep done a.txt`") < at("Its check passes: `grep done b.txt`"));
    assert!(came.ends_with("Output:\ndone\ndone"), "{came}");
    // The person sees what each part did.
    assert!(
        trace.contains("a: ") && trace.contains("grep done b.txt"),
        "{trace}"
    );
}

#[test]
fn a_person_who_turned_the_split_off_is_never_split_for() {
    let home = Home::new();
    home.with_settings(&json!({"split": false}));
    // One that would split all the same, from what it learnt elsewhere, is told no.
    let split = json!({"action": "split", "task": "write it", "parts": [part("a"), part("b")]});
    let model = Model::start(vec![
        Reply::call("bash", json!({"command": "ls"})),
        Reply::call("agents", split),
        Reply::done("Done."),
    ]);
    let out = home.exec(&model, &["exec", "write two pages"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let requests = model.requests();
    assert_eq!(requests.len(), 3, "no part was begun");
    let refused = messages(&requests[2]).pop().unwrap().1;
    assert!(
        refused.contains("the person has turned splitting off"),
        "{refused}"
    );
    for request in requests.iter().take(2) {
        let messages = messages(request);
        assert!(
            !messages.iter().any(|(_, said)| said.contains("`split`")),
            "{messages:#?}"
        );
        let tools = request["tools"].as_array().unwrap();
        let agents = tools
            .iter()
            .find(|tool| tool["function"]["name"] == "agents")
            .unwrap();
        assert!(!agents.to_string().contains("split"), "{agents:#}");
    }
}
