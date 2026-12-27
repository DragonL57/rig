use std::sync::Arc;

use contracts::gate::{Effect, Gate, Open, Verdict};
use contracts::inbox::Inbox;

use super::*;
use crate::jobs::Jobs;
use crate::testing::{Captured, quiet, with_jobs};

/// What a session is offered: the one tool `name`.
fn offering(name: &str) -> Mutex<Vec<ToolSpec>> {
    Mutex::new(vec![ToolSpec {
        name: name.into(),
        description: String::new(),
        input: contracts::tool::Input::Text(String::new()),
    }])
}

/// The main agent's inbox on `output`, with exec's jobs, in a task.
fn with_inbox(output: &Output, work: impl FnOnce(&MainInbox, &Registry, &Jobs)) {
    let jobs_output = quiet();
    let queue = Arc::new(crate::arrivals::queue(None));
    queue.begin();
    let registry = Registry::new(Arc::clone(&queue));
    with_jobs("s", &Open, &jobs_output, &queue, false, |jobs, _| {
        let inbox = MainInbox {
            registry: &registry,
            jobs,
            output,
            stopped: &|| false,
            plugins: Plugins::none(),
            session: "s".into(),
            cwd: "/w".into(),
            splits: Splits::Yes,
            offered: &offering(NAME),
            gate: &Open,
        };
        work(&inbox, &registry, jobs);
    });
}

fn answer(registry: &Registry, text: &str) {
    (registry.queue).post(crate::arrivals::report("a", "s1", "done", text));
}

#[test]
fn the_person_comes_first_then_the_queue_in_arrival_order() {
    let (ui, peer, _frames) = crate::testing::fake_peer();
    let ui = ui.for_lane("lane");
    peer.inputs.open("lane");
    // The person said it to the task running.
    let input = protocol::Input {
        session: "lane".into(),
        text: "stop, use the other file".into(),
        ..protocol::Input::default()
    };
    peer.inputs.input(input, true);
    let output = quiet().in_ui(Some(ui));
    with_inbox(&output, |inbox, registry, jobs| {
        jobs.queue().post(crate::arrivals::monitor(
            "m",
            "met after 1 check (0 s)",
            "up",
        ));
        answer(registry, "found");
        let came = inbox.take();
        assert!(came[0].starts_with("stop, use"), "{came:?}");
        // Then the queue, in the order things came: the monitor first here.
        assert!(came[1].contains("<monitor job=\"m\""), "{came:?}");
        assert!(came[2].starts_with("<agent_result"), "{came:?}");
    });
}

#[test]
fn the_waiting_line_is_said_once_until_the_task_ends() {
    let said = Captured::default();
    let output = Output::with(
        false,
        false,
        Box::new(Captured::default()),
        Box::new(said.clone()),
    );
    with_inbox(&output, |inbox, registry, _| {
        let rendered = |text: &str| crate::arrivals::report("a", "s1", "done", text).render();
        answer(registry, "one");
        assert_eq!(inbox.wait(), [rendered("one")]);
        answer(registry, "two");
        assert_eq!(inbox.wait(), [rendered("two")]);
        assert_eq!(said.text().matches("Waiting").count(), 1, "{}", said.text());
        // The task ends however it ends (stopped, out of turns, done): the next one says it again.
        registry.settle();
        answer(registry, "three");
        assert_eq!(inbox.wait(), [rendered("three")]);
        assert_eq!(said.text().matches("Waiting").count(), 2, "{}", said.text());
    });
}

/// A gate that settles a patch and a command as told, and asks the person where it is told nothing.
struct Settles(Option<Verdict>, Option<Verdict>);

impl Gate for Settles {
    fn check(&self, _: Effect) -> Verdict {
        Verdict::Allow
    }

    fn settled(&self, effect: Effect) -> Option<Verdict> {
        match effect.tool {
            "apply_patch" => self.0.clone(),
            _ => self.1.clone(),
        }
    }
}

#[test]
fn the_model_is_asked_how_many_pieces_there_are_only_where_parts_can_work_with_nobody_asked() {
    let output = quiet();
    let asked_with = |tool: &str, gate: &dyn Gate, splits: Splits| {
        let mut said = None;
        with_inbox(&output, |inbox, registry, jobs| {
            let inbox = MainInbox {
                registry,
                jobs,
                output: &output,
                stopped: &|| false,
                plugins: Plugins::none(),
                session: inbox.session.clone(),
                cwd: inbox.cwd.clone(),
                splits,
                offered: &offering(tool),
                gate,
            };
            said = inbox.aside();
        });
        said.is_some()
    };
    let asked = |gate: &dyn Gate, splits: Splits| asked_with(NAME, gate, splits);
    let workspace = || Some(Verdict::Workspace);
    assert!(asked(&Settles(workspace(), workspace()), Splits::Yes));
    // Where commands may only read, a part still reads its files and changes them with patches.
    assert!(asked(
        &Settles(workspace(), Some(Verdict::ReadOnly)),
        Splits::Yes
    ));
    // Every command of every part would be a question (no sandbox, a mode that asks).
    assert!(!asked(&Settles(workspace(), None), Splits::Yes));
    assert!(!asked(&Settles(None, workspace()), Splits::Yes));
    // Nothing may be written (`plan`), or the person wants no split.
    assert!(!asked(
        &Settles(Some(Verdict::ReadOnly), Some(Verdict::ReadOnly)),
        Splits::Yes
    ));
    assert!(!asked(&Settles(workspace(), workspace()), Splits::No));
    // Asked the lean way it has no `agents` to split with (K10).
    let settled = Settles(workspace(), workspace());
    assert!(!asked_with("bash", &settled, Splits::Yes));
}
