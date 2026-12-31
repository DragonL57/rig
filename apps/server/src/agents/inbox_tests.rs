use std::sync::Arc;

use contracts::gate::Open;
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

#[test]
fn the_agents_aside_is_offered_only_where_splitting_is_available() {
    let output = quiet();
    let asked_with = |tool: &str, splits: Splits, splitting: bool| {
        let mut said = None;
        with_inbox(&output, |inbox, registry, jobs| {
            registry.split.store(splitting, Ordering::SeqCst);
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
            };
            said = inbox.aside();
        });
        said.is_some()
    };
    assert!(asked_with(NAME, Splits::Yes, false));
    // The person wants no split, a split is already running, or `agents` is not offered.
    assert!(!asked_with(NAME, Splits::No, false));
    assert!(!asked_with(NAME, Splits::Yes, true));
    // Asked the lean way it has no `agents` to split with (K10).
    assert!(!asked_with("bash", Splits::Yes, false));
}
