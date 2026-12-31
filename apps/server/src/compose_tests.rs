use serde_json::json;

use contracts::history::History;

use super::*;
use crate::choice::Choice;
use crate::testing::{answers, composed};

#[test]
fn ask_is_offered_in_a_session_only() {
    let names = |rig: &Rig| -> Vec<String> {
        rig.agent
            .tools
            .iter()
            .map(|tool| tool.spec().name)
            .collect()
    };
    // After what every session has: up to there all of them read one prompt from the cache (C4).
    composed(true, vec![], |rig| {
        assert_eq!(
            names(rig),
            [
                "bash",
                "apply_patch",
                "agents",
                "jobs",
                "web_search",
                "web_fetch",
                "find_similar",
                "ask"
            ]
        );
        0
    });
    composed(false, vec![], |rig| {
        assert_eq!(
            names(rig),
            [
                "bash",
                "apply_patch",
                "agents",
                "jobs",
                "web_search",
                "web_fetch",
                "find_similar"
            ]
        );
        0
    });
}

/// Web search is a read-only exchange beyond the sandbox: the gate allows it without a rule
/// (B1a, B6). The fake web port keeps the test offline whatever `EXA_API_KEY` the machine has, so
/// it fails only on the key or the exchange (C5).
#[test]
fn web_search_needs_no_rule_or_person() {
    use crate::testing::{Scratch, ScriptedChat, quiet, setup};

    type Sent = Arc<Mutex<Vec<(String, Vec<u8>)>>>;
    struct Recording(Sent);

    impl contracts::web::Web for Recording {
        fn exchange(
            &self,
            request: &contracts::web::Request<'_>,
            _: &mut dyn FnMut(contracts::web::Part<'_>) -> bool,
        ) -> Result<(), contracts::web::WebError> {
            self.0
                .lock()
                .map_err(|poisoned| contracts::web::WebError::Unsent(poisoned.to_string()))?
                .push((request.address.to_owned(), request.body.to_vec()));
            Err(contracts::web::WebError::Unsent("offline".into()))
        }
    }

    let mut replies = vec![crate::testing::call(
        "w",
        "web_search",
        json!({"query": "rust"}),
    )];
    replies.extend(answers(1));
    let scratch = Scratch::new();
    let (mut shared, seat) = setup(&scratch, false);
    let sent = Arc::new(Mutex::new(Vec::new()));
    shared.web = Arc::new(Recording(Arc::clone(&sent)));
    let chat = ScriptedChat::new(replies);
    let models = Models {
        chat: &chat,
        live: None,
        namer: None,
    };
    let output = quiet();
    let mut report = String::new();
    assemble(&shared, seat, models, &output, &Interrupt::new(), |rig| {
        rig.task("search");
        report.clone_from(&crate::testing::results(rig)[0].1);
        assert!(!report.contains("not allowed"), "{report}");
        assert!(!report.contains("read-only"), "{report}");
        0
    });
    let sent = sent.lock().unwrap();
    assert!(sent.len() <= 1, "{sent:?}");
    if sent.is_empty() {
        assert!(report.contains("EXA_API_KEY"), "{report}");
    } else {
        let (address, body) = &sent[0];
        assert_eq!(address, "https://api.exa.ai/search");
        assert!(
            String::from_utf8_lossy(body).contains("\"query\":\"rust\""),
            "{body:?}"
        );
        assert!(report.contains("Exa search failed"), "{report}");
    }
}

#[test]
fn a_session_that_panics_ends_its_background_work_and_does_not_hang() {
    let begun = std::time::Instant::now();
    let unwound = std::panic::catch_unwind(|| {
        composed(true, vec![], |_| panic!("a bug in a task"));
    });
    assert!(unwound.is_err());
    assert!(begun.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn commands_never_see_the_key_of_the_provider_in_use() {
    use crate::testing::{Scratch, ScriptedChat, quiet, setup};
    let scratch = Scratch::new();
    let (mut shared, seat) = setup(&scratch, false);
    let provider = crate::providers::Provider::named("deepseek").unwrap();
    shared.choice = Choice::new(provider, "deepseek-flash");
    let chat = ScriptedChat::new(vec![]);
    let models = Models {
        chat: &chat,
        live: None,
        namer: None,
    };
    let output = quiet();
    assemble(&shared, seat, models, &output, &Interrupt::new(), |rig| {
        let hidden = lock(rig.hidden).clone();
        assert!(hidden.contains(&"DEEPSEEK_API_KEY".into()), "{hidden:?}");
        assert!(hidden.contains(&"OPENROUTER_API_KEY".into()), "{hidden:?}");
        assert!(hidden.contains(&"EXA_API_KEY".into()), "{hidden:?}");
        0
    });
}

/// A provider chosen with `/login` after the session began has its key kept from commands too:
/// the variables are read at each command, not fixed when the session starts.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the key must be in the process's environment, where the commands inherit it"
)]
fn a_provider_chosen_later_has_its_key_kept_from_commands_too() {
    // SAFETY: no other test reads or sets this variable.
    unsafe { std::env::set_var("CEREBRAS_API_KEY", "csk-test") };
    let probe = crate::testing::call(
        "b",
        "bash",
        json!({"command": "echo key=${CEREBRAS_API_KEY:-none}"}),
    );
    let mut replies = vec![probe];
    replies.extend(answers(1));
    composed(false, replies, |rig| {
        let cerebras = crate::providers::Provider::named("cerebras").unwrap();
        rig.hide_for(&cerebras);
        assert!(lock(rig.hidden).contains(&"CEREBRAS_API_KEY".into()));
        rig.task("after");
        let shown: Vec<String> = crate::testing::results(rig)
            .into_iter()
            .map(|(_, report)| report)
            .collect();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert!(shown[0].contains("key=none"), "{shown:?}");
        0
    });
}

#[test]
fn two_lanes_over_one_shared_share_the_workspace_but_keep_their_own() {
    use crate::testing::{Scratch, ScriptedChat, quiet, setup};
    let scratch = Scratch::new();
    let (shared, seat) = setup(&scratch, true);
    let other = shared.seat(shared.history.start(), None).unwrap();
    let chat = ScriptedChat::new(vec![]);
    let models = || Models {
        chat: &chat,
        live: None,
        namer: None,
    };
    let output = quiet();
    let names =
        |rig: &Rig| -> Vec<String> { rig.agent.tools.iter().map(|t| t.spec().name).collect() };
    assemble(&shared, seat, models(), &output, &Interrupt::new(), |a| {
        assemble(&shared, other, models(), &output, &Interrupt::new(), |b| {
            assert!(
                std::ptr::eq(a.shared, b.shared),
                "the lanes share one setup"
            );
            assert!(
                !std::ptr::addr_eq(a.agents, b.agents),
                "agents are a lane's own"
            );
            assert!(!std::ptr::eq(a.jobs, b.jobs));
            assert_ne!(a.session.id, b.session.id);
            assert_eq!(names(a), names(b));
            assert_eq!(
                names(b),
                [
                    "bash",
                    "apply_patch",
                    "agents",
                    "jobs",
                    "web_search",
                    "web_fetch",
                    "find_similar",
                    "ask"
                ]
            );
            0
        })
    });
}

/// A lane's end is told once all of it ended: a monitor still running as the lane closes is
/// stopped, and what its thread tells last (the jobs left: none) comes before the lane's end, so
/// the ring keeps nothing of a lane gone.
#[test]
fn a_lanes_end_is_told_after_its_monitors_last_word() {
    use crate::test_support::{call, gated, says, served};
    use protocol::{Command, Event, ToClient, ToServer};
    use std::time::{Duration, Instant};
    let (to_chat, chat) = gated();
    let monitor = json!({"action": "monitor", "command": "sleep 30", "name": "wait"});
    to_chat.send(call("jobs", monitor)).unwrap();
    to_chat.send(says("Watching.")).unwrap();
    served(&[&chat], Some("watch"), &|| {}, |link, _| {
        type Told = [(Option<String>, Event)];
        let mut told: Vec<(Option<String>, Event)> = vec![];
        let listen = |told: &mut Vec<_>, within: Duration, done: &dyn Fn(&Told) -> bool| {
            let deadline = Instant::now() + within;
            while !done(told) && Instant::now() < deadline {
                let frame = link.frames.recv_timeout(Duration::from_millis(20));
                if let Ok(ToClient::Event { session, event, .. }) = frame {
                    told.push((session, event));
                }
            }
        };
        let watching = |told: &Told| {
            told.iter()
                .any(|(_, event)| matches!(event, Event::TaskEnded(_)))
                && told
                    .iter()
                    .any(|(_, event)| matches!(event, Event::Jobs(rows) if !rows.is_empty()))
        };
        listen(&mut told, Duration::from_secs(10), &watching);
        let lane = told
            .iter()
            .find(|(_, event)| matches!(event, Event::TaskEnded(_)))
            .and_then(|(session, _)| session.clone())
            .unwrap();
        let session = lane.clone();
        let command = Command::Close { session };
        link.to_server
            .send(ToServer::Call { id: 1, command })
            .unwrap();
        // Until the lane's end, then a moment more for anything told after it.
        let ended = |told: &Told| {
            told.iter()
                .any(|(_, event)| matches!(event, Event::LaneEnded))
        };
        listen(&mut told, Duration::from_secs(10), &ended);
        listen(&mut told, Duration::from_millis(500), &|_| false);
        let of_lane = |is: &dyn Fn(&Event) -> bool| {
            told.iter()
                .rposition(|(session, event)| session.as_deref() == Some(&lane) && is(event))
        };
        let (jobs_at, ended_at) = (
            of_lane(&|event| matches!(event, Event::Jobs(_))),
            of_lane(&|event| matches!(event, Event::LaneEnded)),
        );
        assert!(
            ended_at.is_some() && jobs_at < ended_at,
            "the lane's jobs were told after its end: {told:#?}"
        );
        let last_jobs = jobs_at.map(|at| &told[at].1);
        assert!(
            matches!(last_jobs, Some(Event::Jobs(rows)) if rows.is_empty()),
            "{last_jobs:?}"
        );
    });
}
