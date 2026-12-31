use serde_json::{Value, json};

use super::*;
use crate::mcp::pool::RESERVED;

const LIMIT: Duration = Duration::from_secs(1);

/// What an engine says to `lines`, a frame each: the programs it is brought, and after each the
/// answers to its calls.
fn session(lines: &[Value], computing: Duration) -> Vec<Value> {
    let mut input: Vec<String> = lines.iter().map(Value::to_string).collect();
    input.push(String::new());
    let input = input.join("\n");
    let mut output = vec![];
    assert!(serve(|| input.as_bytes(), || &mut output, computing));
    let lines = String::from_utf8(output).unwrap();
    (lines.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn program(source: &str) -> Value {
    json!({"servers": ["shop"], "program": source})
}

/// What the program `source` says, its calls answered by `answers` in turn.
fn said(source: &str, answers: &[Value]) -> Vec<Value> {
    let lines: Vec<Value> = std::iter::once(program(source))
        .chain(answers.iter().cloned())
        .collect();
    session(&lines, LIMIT)
}

/// What the program `source`, which calls nothing, prints, and what it failed with.
fn printed(source: &str) -> (Vec<String>, Option<String>) {
    let mut frames = said(source, &[]);
    let end = why(&frames.pop().unwrap()).map(str::to_owned);
    let print = |frame: &Value| frame["print"].as_str().unwrap().to_owned();
    (frames.iter().map(print).collect(), end)
}

/// Why the program that ended with `frame` failed, if it did.
fn why(frame: &Value) -> Option<&str> {
    frame["end"]["why"].as_str()
}

#[test]
fn a_program_calls_a_tool_as_a_function_and_reads_what_it_gave() {
    let source = "const page = await shop.list_orders({page: 2});\nprint(page.ids.length, page)";
    let all = said(source, &[json!({"id": 1, "gave": {"ids": ["a", "b"]}})]);
    let call = json!({"server": "shop", "tool": "list_orders", "arguments": {"page": 2}});
    assert_eq!(
        all,
        [
            json!({"ask": {"id": 1, "call": call}}),
            json!({"print": "2 {\"ids\":[\"a\",\"b\"]}"}),
            json!({"end": {"why": null, "left": ["page"]}}),
        ]
    );
}

#[test]
fn calls_started_together_are_all_asked_before_any_is_answered() {
    let source = "print(await Promise.all([1, 2].map((n) => shop.get({n}))))";
    let answers = [
        json!({"id": 2, "gave": "second"}),
        json!({"id": 1, "gave": "first"}),
    ];
    let all = said(source, &answers);
    let ids = [&all[0], &all[1]].map(|said| said["ask"]["id"].as_u64());
    assert_eq!(ids, [Some(1), Some(2)]);
    assert_eq!(all[2]["print"], "[\"first\",\"second\"]");
}

#[test]
fn a_failed_call_throws_and_an_error_nobody_catches_ends_the_program_with_its_line() {
    let failed = [json!({"id": 1, "failed": "no such order"})];
    let caught = "try { await shop.get() } catch (error) { print(error.message) }";
    assert_eq!(said(caught, &failed)[1]["print"], "no such order");
    // Where the program asked, and nothing of the engine's own.
    let ended = said("print(1)\nawait shop.get()", &failed);
    let told = why(ended.last().unwrap()).unwrap();
    assert!(told.starts_with("Error: no such order\n"), "{told}");
    assert!(
        told.contains("program:2") && !told.contains("eval_script"),
        "{told}"
    );
    let (said, told) = printed("print('before');\nnull.x");
    assert_eq!(said, ["before"]);
    let told = told.unwrap();
    assert!(
        told.starts_with("TypeError") && told.contains("program:2"),
        "{told}"
    );
    let (_, told) = printed("await import('node:fs')");
    let told = told.unwrap();
    let instead = "`sh` runs commands and writes files.";
    assert!(told.ends_with(instead), "{told}");
}

#[test]
fn a_program_that_failed_asks_for_nothing_more() {
    // Each branch pays for an order it read: with one unread, the others are not paid for either.
    let source = "await Promise.all([1, 2].map(async (id) => {\n\
                  await shop.get({id}); await shop.pay({id}) }))";
    let all = said(
        source,
        &[
            json!({"id": 1, "failed": "no such order"}),
            json!({"id": 2, "gave": {}}),
        ],
    );
    let asked = all.iter().filter(|frame| !frame["ask"].is_null());
    assert_eq!(asked.count(), 2, "{all:?}");
    assert!(why(&all[2]).unwrap().contains("no such order"));
}

#[test]
fn a_call_not_waited_for_is_answered_before_the_end_and_its_failure_told() {
    let forgets = "shop.close({id: 1}); print('done')";
    let all = said(forgets, &[json!({"id": 1, "gave": null})]);
    let done = json!({"end": {"why": null, "left": []}});
    assert_eq!(all.last().unwrap(), &done);
    let all = said(forgets, &[json!({"id": 1, "failed": "already closed"})]);
    let told = why(all.last().unwrap()).unwrap();
    assert!(
        told.contains("did not wait for") && told.contains("already closed"),
        "{told}"
    );
}

#[test]
fn what_is_printed_reads_as_it_was_meant() {
    for (source, expected) in [
        (
            "print('a', 1, null, undefined, [1])",
            "a 1 null undefined [1]",
        ),
        ("print(new Map([['a', 1]]), new Set([2]))", "{\"a\":1} [2]"),
        ("print([new Error('no')], 10n)", "[\"Error: no\"] 10"),
        (
            "console.log({a: '\u{1f600}'.slice(0, 1)})",
            "{\"a\":\"\u{fffd}\"}",
        ),
        // A call printed before it is answered, which would read as an empty object.
        (
            "print([Promise.resolve(1)])",
            "[\"[a promise: `await` it for what it gives]\"]",
        ),
        // A server is no data, and to print it calls nothing of its.
        (
            "print(String(shop), String(shop.get), shop, [shop])",
            "shop shop.get \"shop\" [\"shop\"]",
        ),
    ] {
        assert_eq!(
            printed(source),
            (vec![expected.to_owned()], None),
            "{source}"
        );
    }
    assert_eq!(printed("let a = 1; a"), (vec![], None));
}

#[test]
fn a_program_has_nothing_but_its_servers() {
    let (said, _) = printed(
        "print(['require', 'process', 'fetch', 'Deno', 'Bun', 'os', 'std', 'setTimeout']\
         .filter((name) => name in globalThis))",
    );
    assert_eq!(said, ["[]"]);
    // What it does to its own world changes nothing of how rig is spoken to.
    let (said, why) = printed("JSON.stringify = () => 'x'; Promise.prototype.then = 1; print([1])");
    assert_eq!((said, why), (vec!["[1]".to_owned()], None));
}

#[test]
fn what_is_no_program_or_never_ends_says_so() {
    let (_, told) = printed("let a = 1;\nconst x = ;");
    let told = told.unwrap();
    assert!(
        told.starts_with("SyntaxError") && told.contains("program:2"),
        "{told}"
    );
    let (_, told) = printed("await new Promise(() => {})");
    assert_eq!(
        told.unwrap(),
        "it waits for a promise that nothing will settle"
    );
    let (_, told) = printed("const f = () => f(); f()");
    assert!(told.unwrap().contains("stack"));
    let (_, told) = printed("let s = 'x'; while (true) s += s");
    assert!(told.is_some());
}

#[test]
fn a_program_that_computes_without_an_end_is_stopped_and_the_next_runs() {
    let began = Instant::now();
    let said = session(
        &[
            program("const n = 1; print('begun'); while (true) {}"),
            program("print(n)"),
        ],
        LIMIT,
    );
    assert_eq!(said[0]["print"], "begun");
    assert_eq!(why(&said[1]), Some("it computed for 1 s without an end"));
    assert_eq!(said[1]["end"]["left"], json!(["n"]));
    assert_eq!(said[2]["print"], "1");
    assert!(began.elapsed() < LIMIT * 5);
}

#[test]
fn one_that_queues_its_next_step_for_ever_takes_the_engine_with_it() {
    let source = "const tick = () => { queueMicrotask(tick); for (let i = 0; i < 1e5; i++); };\n\
                  tick()";
    let began = Instant::now();
    let said = session(&[program(source), program("print('never')")], LIMIT);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(why(&said[0]), Some("it computed for 1 s without an end"));
    assert_eq!(said[0]["end"]["left"], Value::Null);
    assert!(began.elapsed() < LIMIT * 5);
}

#[test]
fn an_answer_that_comes_when_its_program_is_over_is_nobodys() {
    let source =
        "await Promise.all([1, 2].map(async (id) => { await shop.get({id}); while (true) {} }))";
    let said = session(
        &[
            program(source),
            json!({"id": 1, "gave": 1}),
            json!({"id": 2, "gave": 2}),
            program("print('the next runs')"),
        ],
        LIMIT,
    );
    assert_eq!(why(&said[2]), Some("it computed for 1 s without an end"));
    assert_eq!(said[3]["print"], "the next runs");
}

#[test]
fn a_command_gives_its_stdout_and_throws_when_it_fails() {
    let ran = |code: u8| {
        let ran = json!({"code": code, "stdout": "out\n", "stderr": " not there\n"});
        json!({"id": 1, "gave": ran})
    };
    let all = said("print(await sh('cat > a.json', {a: 1}))", &[ran(0)]);
    let asked = json!({"command": "cat > a.json", "input": "{\"a\":1}"});
    assert_eq!(all[0], json!({"ask": {"id": 1, "sh": asked}}));
    assert_eq!(all[1]["print"], "out\n");
    for none in ["await sh('ls')", "await sh('ls', null)"] {
        let all = said(none, &[ran(3)]);
        assert_eq!(all[0]["ask"]["sh"]["input"], Value::Null, "{none}");
        let told = why(&all[1]).unwrap();
        let expected = "Error: the command exited 3: not there\n    at <anonymous> (program:1:";
        assert!(told.starts_with(expected), "{told}");
    }
    let caught = "try { await sh('ls') } catch ({code, stdout}) { print(code, stdout.trim()) }";
    assert_eq!(said(caught, &[ran(3)])[1]["print"], "3 out");
}

#[test]
fn a_command_can_ask_for_the_network() {
    let ran = json!({"id": 1, "gave": {"code": 0, "stdout": "ok\n", "stderr": ""}});
    let open = said(
        "await sh('curl https://example.com', null, true)",
        std::slice::from_ref(&ran),
    );
    assert_eq!(
        open[0]["ask"]["sh"],
        json!({"command": "curl https://example.com", "input": null, "network": true})
    );
    let confined = said("await sh('ls', null, false)", &[ran]);
    assert_eq!(
        confined[0]["ask"]["sh"],
        json!({"command": "ls", "input": null})
    );
}

#[test]
fn a_program_finds_the_variables_the_ones_before_it_left() {
    let said = session(
        &[
            program(
                "const all = [{id: 1}], seen = new Set([1]);\nlet n = 1, gone = 5;\n\
                 const twice = (order) => order.id * 2;\nfunction half(x) { return x / 2 }",
            ),
            // One that returns at its top leaves its own as any other does.
            program("const name = 'Ada'; gone = undefined; if (name) return; const never = 1;"),
            // Declared anew, or used and changed as they are.
            program("const all = [{id: 5}]; n += 1; print(all, seen, twice(all[0]), half(4))"),
            program("print(all, n, name, gone, typeof never)"),
        ],
        LIMIT,
    );
    let left = json!({"why": null, "left": ["all", "seen", "n", "gone", "twice", "half"]});
    assert_eq!(said[0]["end"], left);
    assert_eq!(said[1]["end"]["left"], json!(["name"]));
    assert_eq!(said[2]["print"], "[{\"id\":5}] [1] 10 2");
    assert_eq!(said[4]["print"], "[{\"id\":5}] 2 Ada undefined undefined");
}

#[test]
fn a_function_left_shares_its_variables_with_the_programs_after_it() {
    let said = session(
        &[
            program(
                "let n = 0; const add = (k) => { n += k };\nconst fixed = 1; const read = () => fixed;",
            ),
            program("add(5); print(n); n = 7; add(1); print(n); fixed = 2; print(fixed, read())"),
            program("print(n, fixed)"),
        ],
        LIMIT,
    );
    let printed: Vec<&str> = said
        .iter()
        .filter_map(|frame| frame["print"].as_str())
        .collect();
    // What cannot be set gives its name to the new value, and stays what it was to the function.
    assert_eq!(printed, ["5", "8", "2 1", "8 2"]);
}

#[test]
fn a_program_that_failed_leaves_what_it_had() {
    let source = "const got = await shop.get({});\nconst sum = got.n + 1;\nnothing.here;\n\
                  const late = 1;";
    let said = session(
        &[
            program(source),
            json!({"id": 1, "gave": {"n": 4}}),
            program("const sum = ;"),
            program("print(got.n, sum, typeof late)"),
        ],
        LIMIT,
    );
    assert_eq!(said[1]["end"]["left"], json!(["got", "sum"]));
    assert_eq!(said[2]["end"]["left"], json!([]));
    assert_eq!(said[3]["print"], "4 5 undefined");
}

#[test]
fn a_servers_name_stays_the_servers_and_a_function_left_still_calls_it() {
    let other = json!({"servers": ["bank"], "program": "print(String(bank), typeof get)"});
    let said = session(
        &[
            program("const get = (id) => shop.get({id});\nvar print = 1; const bank = 2;"),
            program("const shop = 1;"),
            program("print(await get('o1'))"),
            json!({"id": 1, "gave": "found"}),
            other,
        ],
        LIMIT,
    );
    let call = json!({"server": "shop", "tool": "get", "arguments": {"id": "o1"}});
    assert_eq!(said[2]["ask"], json!({"id": 1, "call": call}));
    assert_eq!(said[3]["print"], "found");
    assert_eq!(said[5]["print"], "bank function");
}

#[test]
fn data_that_does_not_fit_ends_the_engine_and_says_so() {
    for source in [
        "const big = []; while (true) big.push(new Array(1e6).fill(1.5))",
        "const m = new Map(); let i = 0; while (true) m.set('k' + i++, {i})",
    ] {
        let said = session(&[program(source), program("print('never')")], COMPUTING * 6);
        assert_eq!(said.len(), 1, "{source}");
        let told = why(&said[0]).unwrap();
        assert!(told.contains("did not fit in the memory"), "{told}");
        assert_eq!(said[0]["end"]["left"], Value::Null);
    }
    // A server's own words are no such thing.
    let words = [json!({"id": 1, "failed": "container killed: out of memory"})];
    let said = said("const kept = 1; await shop.get()", &words);
    assert_eq!(said[1]["end"]["left"], json!(["kept"]));
}

#[test]
fn no_server_takes_a_name_the_language_has() {
    let source = "print(Object.getOwnPropertyNames(globalThis).join(' '))";
    let names = printed(source).0.remove(0);
    let reserved = |name: &str| RESERVED.split(' ').any(|reserved| reserved == name);
    let free: Vec<&str> = (names.split(' '))
        .filter(|name| !reserved(name) && !name.starts_with("__") && *name != "shop")
        .collect();
    assert_eq!(free, [""; 0]);
    for word in ["class", "default", "in", "let", "switch"] {
        assert!(reserved(word), "{word}");
    }
}
