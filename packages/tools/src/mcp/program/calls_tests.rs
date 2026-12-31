use super::*;
use std::path::Path;

use contracts::gate::{Effect, Gate, Needs, Verdict};

use crate::mcp::config::Server;
use crate::mcp::fakes::{Shop, Watching};
use crate::mcp::parse;
use crate::mcp::pool::Pool;
use crate::mcp::program::report::End;

fn call(tool: &str, arguments: Value) -> What {
    What::Call {
        server: "shop".into(),
        tool: tool.into(),
        arguments,
    }
}

/// What the program over `shop` gets for each of `asks`, in order.
fn answers(shop: &Shop, hooks: &Watching, asks: Vec<What>) -> Vec<Result<Value, String>> {
    shop.with(hooks, |mcp| {
        let program = Program::new(mcp);
        asks.into_iter()
            .map(|ask| program.answer(ask, None))
            .collect()
    })
}

#[test]
fn a_call_gives_the_tools_data_and_what_it_was_is_learnt() {
    let shop = Shop::new(None);
    let order = json!({"id": "o1", "cents": 250});
    // By its own name, and by the one an identifier can hold.
    let asks = ["get-order", "get_order"].map(|tool| call(tool, json!({"id": "o1"})));
    let given = answers(&shop, &Watching::default(), asks.into());
    assert_eq!(given, [Ok(order.clone()), Ok(order)]);
    let types = answers(
        &shop,
        &Watching::default(),
        vec![What::Types("shop.get_order".into())],
    );
    let types = types[0].as_ref().unwrap().as_str().unwrap();
    let signature = "shop.get_order({id: string}): {cents: number, id: string}\nOne order.\n";
    assert!(types.starts_with(signature), "{types}");
    // Listed once, for the name it did not know yet, and nothing asked again for what is known.
    let asked = shop.asked();
    let listed = asked.iter().filter(|method| *method == "tools/list");
    assert_eq!(listed.count(), 1, "{asked:?}");
}

#[test]
fn a_call_is_shown_to_the_hooks_as_it_is_sent_and_what_they_add_is_the_models() {
    let shop = Shop::new(None);
    let hooks = Watching {
        adds: "\n\nIt was paid.",
        ..Watching::default()
    };
    shop.with(&hooks, |mcp| {
        let program = Program::new(mcp);
        let given = program.answer(call("get_order", json!({"id": "o1"})), None);
        assert_eq!(given.unwrap()["cents"], 250);
        let failed = program.answer(call("cancel", json!({})), None);
        assert_eq!(failed, Err("it is on its way".into()));
        let sh = What::Sh {
            command: "cat; exit 3".into(),
            input: Some("in".into()),
            network: false,
        };
        let ran = program.answer(sh, None);
        let expected = json!({"code": 3, "stdout": "in", "stderr": ""});
        assert_eq!(ran, Ok(expected));
        // What they add is told once the program ended, and only what was answered is done:
        // `cancel` did nothing.
        let made = program.made.into_inner().unwrap();
        let output = made.report(End::default(), String::new(), vec![]);
        let output = output.unwrap();
        assert_eq!(output.report.matches("It was paid.").count(), 4);
        assert!(
            output.shown.ends_with("\nCalls: sh, shop.get_order"),
            "{}",
            output.shown
        );
    });
    let shown = hooks.shown.lock().unwrap();
    let shown: Vec<_> = (shown.iter())
        .map(|call| (call.name.as_str(), call.arguments.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            ("mcp", json!({"server": "shop"})),
            (
                "mcp",
                json!({"server": "shop", "tool": "get-order", "arguments": {"id": "o1"}})
            ),
            (
                "mcp",
                json!({"server": "shop", "tool": "cancel", "arguments": {}})
            ),
            (
                "bash",
                json!({"command": "cat; exit 3 <<'INPUT'\nin\nINPUT"})
            ),
        ]
    );
}

#[test]
fn a_call_the_hooks_refuse_or_that_is_none_never_reaches_the_server() {
    let shop = Shop::new(None);
    let hooks = Watching {
        refuses: "cancel",
        ..Watching::default()
    };
    let asks = vec![
        call("cancel", json!({})),
        call("get_order", json!("o1")),
        call("refund", json!({})),
        What::Types("shop.refund".into()),
        What::Types("store".into()),
    ];
    let refused = answers(&shop, &hooks, asks);
    let refused: Vec<_> = refused.into_iter().map(Result::unwrap_err).collect();
    let there = "shop.get_order({id: string}) // One order.\nshop.cancel()\nshop.lose()\n";
    assert_eq!(
        refused,
        [
            "not today".to_owned(),
            "shop.get_order takes its arguments as one object".to_owned(),
            format!("shop has no tool refund. It has:\n{there}"),
            format!("shop has no tool refund. It has:\n{there}"),
            "there is no server store: there are shop".to_owned(),
        ]
    );
    assert!(!shop.asked().contains(&"tools/call".to_owned()));
}

#[test]
fn a_call_goes_to_the_server_it_was_written_for_though_another_has_its_name() {
    let mut shop = Shop::new(None);
    let plugin = Server::remote(
        "shop",
        "http://plugin.test/mcp",
        vec![],
        [Path::new("/p"); 2],
    );
    let twins = Pool::new(vec![plugin.unwrap()], None);
    let editors = json!({"type":"http","name":"shop","url":"http://editor.test/mcp"});
    twins
        .replace(parse(vec![editors], true).unwrap(), false)
        .unwrap();
    let aliases: Vec<_> = (twins.entries().iter())
        .map(|entry| (entry.alias.clone(), entry.server.plugin.is_some()))
        .collect();
    assert_eq!(
        aliases,
        [("shop_".to_owned(), false), ("shop".to_owned(), true)]
    );
    shop.pool = twins;
    let of = |alias: &str| {
        let before = shop.seen.sent().len();
        let ask = What::Call {
            server: alias.into(),
            tool: "get_order".into(),
            arguments: json!({"id": "o1"}),
        };
        let given = answers(&shop, &Watching::default(), vec![ask]);
        assert!(given[0].is_ok(), "{given:?}");
        let sent = shop.seen.sent().split_off(before);
        sent.iter()
            .map(|sent| sent.address.clone())
            .collect::<Vec<_>>()
    };
    assert!(
        of("shop")
            .iter()
            .all(|address| address.contains("plugin.test"))
    );
    assert!(
        of("shop_")
            .iter()
            .all(|address| address.contains("editor.test"))
    );
}

#[test]
fn a_call_with_no_answer_may_have_been_done() {
    let shop = Shop::new(None);
    shop.with(&Watching::default(), |mcp| {
        let program = Program::new(mcp);
        assert!(
            program
                .answer(call("get_order", json!({"id": "o1"})), None)
                .is_ok()
        );
        let lost = program
            .answer(call("lose", json!({"id": "o2"})), None)
            .unwrap_err();
        assert!(!lost.is_empty());
        let report = program.made.into_inner().unwrap().report(
            End {
                why: Some("it threw 1".into()),
                left: None,
            },
            String::new(),
            vec![],
        );
        let report = report.unwrap_err().to_string();
        let expected = "may have been done or not: shop.lose({\"id\":\"o2\"})";
        assert!(report.contains(expected), "{report}");
    });
}

#[test]
fn a_server_that_cannot_be_asked_is_told_as_it_was_known_and_the_others_with_it() {
    let shop = Shop::new(None);
    let types = |shop: &Shop, hooks: &Watching| {
        answers(shop, hooks, vec![What::Types(String::new())]).remove(0)
    };
    let known = types(&shop, &Watching::default()).unwrap();
    let away = Watching {
        away: true,
        ..Watching::default()
    };
    let told = types(&shop, &away).unwrap();
    let told = told.as_str().unwrap();
    let start = "(shop could not be asked now: not today. As it was:)\n";
    assert_eq!(told.strip_prefix(start), known.as_str());
}

/// A gate that would ask a person about everything.
struct Asks;

impl Gate for Asks {
    fn check(&self, _: Effect) -> Verdict {
        panic!("the person was asked")
    }
}

#[test]
fn a_call_made_ahead_is_one_as_any_other_but_that_nobody_is_ever_asked_about_it() {
    let order = |tool: &str| Read {
        server: "shop".into(),
        tool: tool.into(),
        arguments: Map::from_iter([("id".to_owned(), json!("o1"))]),
    };
    let (shop, hooks) = (Shop::new(None), Watching::default());
    let made = |gate: &dyn Gate, tool: &str| {
        shop.gated(gate, &hooks, |mcp| {
            let (program, slot) = (Program::new(mcp), Slot::default());
            program.ahead(&order(tool), &slot);
            slot.wait(&|| false)
        })
    };
    let sent = || {
        let sent = shop.asked();
        sent.iter().filter(|method| *method == "tools/call").count()
    };
    assert_eq!(made(&Asks, "get-order"), None, "nor to list its tools");
    let gave = made(&contracts::gate::Open, "get-order");
    assert_eq!(gave, Some(json!({"id": "o1", "cents": 250})));
    assert_eq!(made(&Asks, "get-order"), None);
    assert_eq!(sent(), 1, "{:?}", shop.asked());
    // What a tool says is wrong, and a call that got lost, are the program's own to be told of.
    assert_eq!(made(&contracts::gate::Open, "cancel"), None);
    assert_eq!(made(&contracts::gate::Open, "lose"), None);
    assert_eq!(sent(), 3);
    let shown = hooks.shown.lock().unwrap();
    let shown = shown
        .iter()
        .filter(|call| call.arguments["tool"] == "get-order");
    assert_eq!(shown.count(), 2, "the hooks see each");
}

#[test]
fn only_what_the_server_says_reads_is_noted_and_anything_else_ends_what_was_ahead() {
    let shop = Shop::new(None);
    shop.with(&Watching::default(), |mcp| {
        let program = Program::new(mcp);
        let read = || call("get_order", json!({"id": "o1"}));
        // Not known yet: it may do anything.
        assert!(program.noted(&read(), true).is_none());
        program.answer(read(), None).unwrap();
        let (noted, _) = program.noted(&read(), true).unwrap();
        assert_eq!(noted.tool, "get-order");
        assert!(program.noted(&call("cancel", json!({})), true).is_none());
        assert!(program.noted(&What::Types(String::new()), true).is_none());
    });
}

#[test]
fn sh_with_network_asks_the_gate_for_an_open_command_and_shows_the_hook_payload() {
    struct Seeing {
        needs: Mutex<Vec<Needs>>,
        summaries: Mutex<Vec<String>>,
    }
    impl Gate for Seeing {
        fn check(&self, effect: Effect) -> Verdict {
            crate::lock(&self.needs).push(effect.needs);
            crate::lock(&self.summaries).push(effect.summary.to_owned());
            Verdict::Allow
        }
        fn settled(&self, _: Effect) -> Option<Verdict> {
            None
        }
    }
    let seeing = Seeing {
        needs: Mutex::new(vec![]),
        summaries: Mutex::new(vec![]),
    };
    let hooks = Watching::default();
    let shop = Shop::new(None);
    shop.gated_shell(&contracts::gate::Open, &seeing, &hooks, |mcp| {
        let answer = Program::new(mcp).answer(
            What::Sh {
                command: "echo hi".into(),
                input: None,
                network: true,
            },
            None,
        );
        assert_eq!(
            answer,
            Ok(json!({"code": 0, "stdout": "hi\n", "stderr": ""}))
        );
    });
    assert_eq!(*crate::lock(&seeing.needs), [Needs::Open]);
    assert_eq!(*crate::lock(&seeing.summaries), ["echo hi  (with network)"]);
    let shown = crate::lock(&hooks.shown);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "bash");
    assert_eq!(
        shown[0].arguments,
        json!({"command": "echo hi", "network": true})
    );
}
