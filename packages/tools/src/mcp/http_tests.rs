use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use contracts::web::{Method, WebError};
use serde_json::json;

use crate::mcp::failure::Failure;
use crate::mcp::fakes::{
    JSON, SOON, STREAM, Says, Scripted, Sent, connect, head, initialized, json_result, list, never,
    opened, pause, serving, tools,
};
use crate::mcp::peer::{LATE, STOPPED};

/// The server has the handshake's end before any request: rig waits for its notification to be
/// taken, as slow as the server is to take it.
#[test]
fn no_request_goes_before_the_server_took_the_end_of_the_handshake() {
    let web = Arc::new(Scripted::new(|sent| match sent.rpc() {
        "initialize" => json_result(sent, &initialized()),
        "notifications/initialized" => {
            vec![Says::Pause(Duration::from_millis(300)), head(202, &[])]
        }
        _ => json_result(sent, &tools()),
    }));
    let peer = connect(&web).unwrap();
    peer.request(list(), Instant::now() + SOON, &never).unwrap();
    let sent = web.sent();
    let at = |rpc: &str| sent.iter().find(|sent| sent.rpc() == rpc).unwrap().at;
    let waited = at("tools/list") - at("notifications/initialized");
    assert!(waited >= Duration::from_millis(300), "{waited:?}");
}

/// Each message a POST of its own with the editor's headers; the session's id and the version the
/// handshake agreed on go on every message after it, never on the handshake itself.
#[test]
fn the_session_and_the_version_go_on_every_message_after_the_handshake() {
    let web = serving(|sent| json_result(sent, &tools()));
    let peer = connect(&web).unwrap();
    let listed = peer.request(list(), Instant::now() + SOON, &never).unwrap();
    assert_eq!(listed, tools());
    let sent = web.sent();
    let rpcs: Vec<_> = sent.iter().map(Sent::rpc).collect();
    assert_eq!(
        rpcs,
        ["initialize", "notifications/initialized", "tools/list"]
    );
    for each in &sent {
        assert_eq!(each.method, Method::Post);
        assert_eq!(each.header("authorization"), Some("Bearer t0k3n"));
        assert_eq!(
            each.header("accept"),
            Some("application/json, text/event-stream")
        );
        assert_eq!(each.header("content-type"), Some("application/json"));
    }
    assert_eq!(sent[0].header("mcp-session-id"), None);
    assert_eq!(sent[0].header("mcp-protocol-version"), None);
    for after in &sent[1..] {
        assert_eq!(after.header("mcp-session-id"), Some("s-1"));
        assert_eq!(after.header("mcp-protocol-version"), Some("2025-11-25"));
    }
    drop(peer);
    let ended = web.sent().pop().unwrap();
    assert_eq!(ended.method, Method::Delete);
    assert_eq!(ended.header("mcp-session-id"), Some("s-1"));
}

/// An answer that comes as an event stream is read event by event; a request of the server's in
/// it (a ping) is answered on the spot, with a POST of its own.
#[test]
fn an_event_stream_is_read_and_the_servers_own_request_in_it_answered() {
    let web = serving(|sent| {
        let answer = json!({"jsonrpc":"2.0","id":sent.body["id"],"result":tools()});
        vec![
            head(200, &[("Content-Type", "text/event-stream")]),
            Says::Event(
                json!({"jsonrpc":"2.0","method":"notifications/message","params":{}}).to_string(),
            ),
            Says::Event(json!({"jsonrpc":"2.0","id":"p-1","method":"ping"}).to_string()),
            Says::Event(answer.to_string()),
            Says::Closed(None, None),
        ]
    });
    let peer = connect(&web).unwrap();
    assert_eq!(
        peer.request(list(), Instant::now() + SOON, &never).unwrap(),
        tools()
    );
    let pong = (web.sent().into_iter())
        .find(|sent| sent.body["id"] == "p-1")
        .unwrap();
    assert_eq!(pong.body, json!({"jsonrpc":"2.0","id":"p-1","result":{}}));
    assert_eq!(pong.header("mcp-session-id"), Some("s-1"));
}

/// A stream the server closed after an event with an id, before the answer, is resumed from that
/// event: a GET with `Last-Event-ID`, no sooner than the stream's `retry` asked.
#[test]
fn a_stream_closed_before_the_answer_is_resumed_after_its_retry() {
    let web = serving(|sent| match sent.method {
        Method::Post => vec![
            head(200, &[("Content-Type", "text/event-stream")]),
            Says::Closed(Some("e-0".into()), Some(300)),
        ],
        Method::Get | Method::Delete => {
            // The handshake was the first request, the listing the second.
            let answer = json!({"jsonrpc":"2.0","id":2,"result":tools()});
            vec![
                head(200, &[("Content-Type", "text/event-stream")]),
                Says::Event(answer.to_string()),
                Says::Closed(Some("e-1".into()), None),
            ]
        }
    });
    let peer = connect(&web).unwrap();
    assert_eq!(
        peer.request(list(), Instant::now() + SOON, &never).unwrap(),
        tools()
    );
    let sent = web.sent();
    let post = sent.iter().find(|sent| sent.rpc() == "tools/list").unwrap();
    let get = sent.iter().find(|sent| sent.method == Method::Get).unwrap();
    assert_eq!(get.header("last-event-id"), Some("e-0"));
    assert_eq!(get.header("accept"), Some("text/event-stream"));
    assert_eq!(get.header("mcp-session-id"), Some("s-1"));
    assert!(
        get.at - post.at >= Duration::from_millis(300),
        "{:?}",
        get.at - post.at
    );
}

/// A call the person stops is given up at once and the server told so; the exchange still held
/// by a silent server ends with the session, joined, by its deadline at the latest.
#[test]
fn a_stopped_call_is_cancelled_and_its_silent_exchange_joined_with_the_session() {
    let web = serving(|_| {
        vec![
            head(200, &[("Content-Type", "text/event-stream")]),
            Says::Hang,
        ]
    });
    let peer = connect(&web).unwrap();
    let stop = AtomicBool::new(false);
    let started = Instant::now();
    let failed = std::thread::scope(|scope| {
        let stopper = std::thread::Builder::new().name("stopper".into());
        stopper
            .spawn_scoped(scope, || {
                while web.sent().iter().all(|sent| sent.rpc() != "tools/list") {
                    std::hint::spin_loop();
                }
                stop.store(true, Ordering::Relaxed);
            })
            .unwrap();
        let stopped = || stop.load(Ordering::Relaxed);
        peer.request(list(), Instant::now() + Duration::from_secs(2), &stopped)
    });
    assert_eq!(failed, Err(Failure::Abandoned(STOPPED)));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    drop(peer);
    // The silent exchange held the session's end until its own deadline, and no longer; every
    // exchange was joined, the cancellation's among them.
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    let cancelled = (web.sent().into_iter())
        .find(|sent| sent.rpc() == "notifications/cancelled")
        .unwrap();
    assert_eq!(cancelled.body["params"]["requestId"], 2);
}

/// The handshake ends only once the server took its last notification: anything but 202, or no
/// answer at all, fails the connection, and no request follows.
#[test]
fn a_handshake_whose_end_the_server_did_not_take_fails() {
    let cases: [(Vec<Says>, &str); 5] = [
        (
            vec![head(500, &[])],
            "MCP server did not take the notification",
        ),
        (
            vec![head(200, &[JSON]), Says::Body("{}".into())],
            "MCP server did not take the notification",
        ),
        (vec![head(404, &[])], "MCP session expired"),
        (
            vec![Says::Fail(WebError::Unsent("refused".into()))],
            "MCP server could not be reached",
        ),
        // Taken is 202 with no body.
        (
            vec![head(202, &[JSON]), Says::Body("{}".into())],
            "MCP server did not take the notification",
        ),
    ];
    for (taken, why) in cases {
        let web = Arc::new(Scripted::new(move |sent| match sent.rpc() {
            "initialize" => opened(sent),
            "notifications/initialized" => taken.clone(),
            _ => json_result(sent, &tools()),
        }));
        assert_eq!(connect(&web).err(), Some(Failure::Broken(why)), "{why}");
        assert!(web.sent().iter().all(|sent| sent.rpc() != "tools/list"));
    }
}

/// A request given up is not resumed: its stream, closed with an event to resume from and a long
/// wait before it, is left as it is, and the wait ends with it, so the session ends at once.
#[test]
fn a_request_given_up_is_not_resumed() {
    let web = serving(|sent| match sent.method {
        Method::Post => vec![
            head(200, &[STREAM]),
            Says::Closed(Some("e-0".into()), Some(3000)),
        ],
        Method::Get | Method::Delete => vec![head(405, &[])],
    });
    let peer = connect(&web).unwrap();
    let stopped = || web.sent().iter().any(|sent| sent.rpc() == "tools/list");
    let failed = peer.request(list(), Instant::now() + SOON, &stopped);
    assert_eq!(failed, Err(Failure::Abandoned(STOPPED)));
    let ending = Instant::now();
    drop(peer);
    assert!(
        ending.elapsed() < Duration::from_secs(1),
        "{:?}",
        ending.elapsed()
    );
    assert!(web.sent().iter().all(|sent| sent.method != Method::Get));
}

/// The cancellation never reaches the server before the request it names, however slow that is
/// to arrive, longer than any grace: it goes once the server has the request (its answer begins).
#[test]
fn a_cancellation_never_overtakes_its_request() {
    let answer = |sent: &Sent| match sent.rpc() {
        "initialize" => opened(sent),
        "notifications/initialized" | "notifications/cancelled" => vec![head(202, &[])],
        _ => json_result(sent, &tools()),
    };
    let travel = |sent: &Sent| match sent.rpc() {
        "tools/list" => Duration::from_millis(2500),
        _ => Duration::ZERO,
    };
    let slow = Arc::new(Scripted::new(answer).travelling(travel));
    let peer = connect(&slow).unwrap();
    let started = Instant::now();
    let stopped = || started.elapsed() > Duration::from_millis(50);
    let failed = peer.request(list(), Instant::now() + SOON, &stopped);
    assert_eq!(failed, Err(Failure::Abandoned(STOPPED)));
    drop(peer);
    let rpcs: Vec<_> = slow
        .sent()
        .iter()
        .map(|sent| sent.rpc().to_owned())
        .collect();
    let at = |rpc: &str| rpcs.iter().position(|sent| sent == rpc).unwrap();
    assert!(at("tools/list") < at("notifications/cancelled"), "{rpcs:?}");
    // Nothing goes after the session's end: its DELETE is the last message.
    assert_eq!(
        slow.sent().last().unwrap().method,
        Method::Delete,
        "{rpcs:?}"
    );
}

/// A session the server ended while rig answered its request (404) ends the request with it, and
/// nothing goes on it again, its DELETE neither.
#[test]
fn a_session_the_server_ended_ends_every_use_of_it() {
    let web = Arc::new(Scripted::new(|sent| match sent.rpc() {
        "initialize" => opened(sent),
        "notifications/initialized" => vec![head(202, &[])],
        _ if sent.body["id"] == "p-1" => vec![head(404, &[])],
        _ => vec![
            head(200, &[STREAM]),
            Says::Event(json!({"jsonrpc":"2.0","id":"p-1","method":"ping"}).to_string()),
            Says::Event(json!({"jsonrpc":"2.0","id":2,"result":tools()}).to_string()),
        ],
    }));
    let peer = connect(&web).unwrap();
    let failed = peer.request(list(), Instant::now() + SOON, &never);
    assert_eq!(failed, Err(Failure::Broken("MCP session expired")));
    let before = web.sent().len();
    let again = peer.request(list(), Instant::now() + SOON, &never);
    assert_eq!(again, Err(Failure::Broken("MCP session expired")));
    drop(peer);
    assert_eq!(web.sent().len(), before);
}

/// A server asked too often refuses that one request: it is told as its answer, and the session goes
/// on.
#[test]
fn a_server_asked_too_often_says_so_and_its_session_stays() {
    let web = serving(|sent| match sent.body["id"] == 2 {
        true => vec![head(429, &[])],
        false => json_result(sent, &tools()),
    });
    let peer = connect(&web).unwrap();
    let ask = || peer.request(list(), Instant::now() + SOON, &never);
    let refused = ask().unwrap_err();
    assert!(
        matches!(&refused, Failure::Rejected(why) if why["code"] == 429),
        "{refused:?}"
    );
    assert!(ask().is_ok());
}

/// The session is the one the handshake's answer opened: an id another answer names is not taken.
#[test]
fn the_session_is_the_one_the_handshake_opened() {
    let web = serving(|sent| {
        let mut answer = json_result(sent, &tools());
        answer[0] = head(200, &[JSON, ("Mcp-Session-Id", "s-2")]);
        answer
    });
    let peer = connect(&web).unwrap();
    for _ in 0..2 {
        peer.request(list(), Instant::now() + SOON, &never).unwrap();
    }
    let last = web.sent().pop().unwrap();
    assert_eq!(last.rpc(), "tools/list");
    assert_eq!(last.header("mcp-session-id"), Some("s-1"));
}

/// A handshake whose answer names its session twice, or by an id that is not visible ASCII, opens
/// none.
#[test]
fn a_session_id_must_be_one_and_visible() {
    let cases = [
        (vec!["s-1", "s-2"], "ambiguous MCP session id"),
        (vec!["s 1"], "invalid MCP session id"),
        (vec![""], "invalid MCP session id"),
    ];
    for (ids, why) in cases {
        let web = Arc::new(Scripted::new(move |sent| {
            let mut answer = json_result(sent, &initialized());
            let named = ids.iter().map(|id| ("Mcp-Session-Id", *id));
            answer[0] = head(200, &[JSON].into_iter().chain(named).collect::<Vec<_>>());
            answer
        }));
        assert_eq!(connect(&web).err(), Some(Failure::Broken(why)), "{why}");
    }
}

/// A request given up that never reached the server is not cancelled: there is nothing to cancel,
/// and a cancellation is never sent ahead of the request it names.
#[test]
fn a_request_that_never_went_out_is_not_cancelled() {
    let answer = |sent: &Sent| match sent.rpc() {
        "initialize" => opened(sent),
        "tools/list" => vec![Says::Fail(WebError::Unsent("refused".into()))],
        _ => vec![head(202, &[])],
    };
    let travel = |sent: &Sent| match sent.rpc() {
        "tools/list" => Duration::from_millis(300),
        _ => Duration::ZERO,
    };
    let web = Arc::new(Scripted::new(answer).travelling(travel));
    let peer = connect(&web).unwrap();
    let started = Instant::now();
    let stopped = || started.elapsed() > Duration::from_millis(50);
    let failed = peer.request(list(), Instant::now() + SOON, &stopped);
    assert_eq!(failed, Err(Failure::Abandoned(STOPPED)));
    drop(peer);
    let sent = web.sent();
    assert!(
        sent.iter()
            .all(|sent| sent.rpc() != "notifications/cancelled"),
        "{sent:?}"
    );
}

/// rig's answer to the server's own request, not taken (anything but 202), fails the request it
/// came in: the server is left waiting for it.
#[test]
fn an_answer_the_server_did_not_take_fails_the_request() {
    let web = Arc::new(Scripted::new(|sent| match sent.rpc() {
        "initialize" => opened(sent),
        "notifications/initialized" => vec![head(202, &[])],
        _ if sent.body["id"] == "p-1" => vec![head(500, &[])],
        _ => vec![
            head(200, &[STREAM]),
            Says::Event(json!({"jsonrpc":"2.0","id":"p-1","method":"ping"}).to_string()),
            Says::Event(json!({"jsonrpc":"2.0","id":2,"result":tools()}).to_string()),
        ],
    }));
    let peer = connect(&web).unwrap();
    let failed = peer.request(list(), Instant::now() + SOON, &never);
    assert_eq!(
        failed,
        Err(Failure::Broken("MCP server did not take rig's answer"))
    );
}

/// A stream that asks for a wait past the request's deadline leaves the request to run out of
/// time as any other: cancelled, then pinged, and the server kept, as it answers the ping.
#[test]
fn a_wait_past_the_deadline_makes_a_late_request() {
    let web = serving(|sent| match sent.rpc() {
        "ping" => json_result(sent, &json!({})),
        _ => vec![
            head(200, &[STREAM]),
            Says::Closed(Some("e-0".into()), Some(5000)),
        ],
    });
    let peer = connect(&web).unwrap();
    let deadline = Instant::now() + Duration::from_millis(500);
    let failed = peer.request(list(), deadline, &never);
    assert_eq!(failed, Err(Failure::Abandoned(LATE)));
    drop(peer);
    let cancelled = web
        .sent()
        .iter()
        .any(|sent| sent.rpc() == "notifications/cancelled");
    assert!(cancelled);
}

/// A server too slow to take even the ping after a late request is ended, and its session's
/// DELETE still goes after every message it was sent, the ping still on its way among them.
#[test]
fn a_stuck_servers_session_ends_after_every_message_it_was_sent() {
    let answer = |sent: &Sent| match sent.rpc() {
        "initialize" => opened(sent),
        "tools/list" => vec![head(200, &[STREAM]), Says::Hang],
        "ping" => json_result(sent, &json!({})),
        _ => vec![head(202, &[])],
    };
    let travel = |sent: &Sent| match sent.rpc() {
        "ping" => Duration::from_millis(2500),
        _ => Duration::ZERO,
    };
    let web = Arc::new(Scripted::new(answer).travelling(travel));
    let peer = connect(&web).unwrap();
    let deadline = Instant::now() + Duration::from_millis(300);
    let failed = peer.request(list(), deadline, &never);
    assert_eq!(failed, Err(Failure::Broken(LATE)));
    drop(peer);
    let sent = web.sent();
    let rpcs: Vec<_> = sent.iter().map(Sent::rpc).collect();
    assert_eq!(sent.last().unwrap().method, Method::Delete, "{rpcs:?}");
    assert!(rpcs.contains(&"ping"), "{rpcs:?}");
}

/// A call stopped while the server works on it, answering only when done, is cancelled as soon as
/// the request went out, not once the server answers: it has the cancellation while it works.
#[test]
fn a_call_the_server_works_on_long_is_cancelled_while_it_works() {
    let web = serving(|sent| {
        let mut answer = vec![Says::Sent, Says::Pause(Duration::from_secs(3))];
        answer.extend(json_result(sent, &tools()));
        answer
    });
    let peer = connect(&web).unwrap();
    let started = Instant::now();
    let stopped = || started.elapsed() > Duration::from_millis(50);
    let failed = peer.request(list(), Instant::now() + SOON, &stopped);
    assert_eq!(failed, Err(Failure::Abandoned(STOPPED)));
    let cancelled = || {
        web.sent()
            .into_iter()
            .find(|sent| sent.rpc() == "notifications/cancelled")
    };
    let waited = Instant::now();
    while cancelled().is_none() && waited.elapsed() < Duration::from_secs(5) {
        pause(Duration::from_millis(10));
    }
    let at = cancelled().unwrap().at - started;
    assert!(
        at < Duration::from_secs(1),
        "the cancellation went at {at:?}"
    );
}

/// A stream resumed while the session ends, its GET still on its way, reaches the server before
/// the session's DELETE: nothing goes after it.
#[test]
fn a_resumption_on_its_way_goes_before_the_sessions_end() {
    let answer = |sent: &Sent| match (sent.method, sent.rpc()) {
        (Method::Post, "initialize") => opened(sent),
        (Method::Post, "tools/list") => vec![
            head(200, &[STREAM]),
            Says::Closed(Some("e-0".into()), Some(10)),
        ],
        (Method::Get, _) => vec![head(200, &[STREAM]), Says::Closed(None, None)],
        _ => vec![head(202, &[])],
    };
    let travel = |sent: &Sent| match sent.method {
        Method::Get => Duration::from_millis(2500),
        Method::Post | Method::Delete => Duration::ZERO,
    };
    let web = Arc::new(Scripted::new(answer).travelling(travel));
    let peer = connect(&web).unwrap();
    let started = Instant::now();
    let stopped = || started.elapsed() > Duration::from_millis(300);
    let failed = peer.request(list(), Instant::now() + SOON, &stopped);
    assert_eq!(failed, Err(Failure::Abandoned(STOPPED)));
    drop(peer);
    let sent = web.sent();
    let methods: Vec<_> = sent.iter().map(|sent| sent.method).collect();
    assert_eq!(methods.last(), Some(&Method::Delete), "{methods:?}");
    assert!(methods.contains(&Method::Get), "{methods:?}");
}

/// An exchange that breaks off just short of its deadline, as a transport's timer may, is a late
/// request as any other: cancelled, then pinged, the server kept.
#[test]
fn an_exchange_that_times_out_at_its_deadline_makes_a_late_request() {
    let web = serving(|sent| match sent.rpc() {
        "ping" => json_result(sent, &json!({})),
        _ => vec![
            head(200, &[STREAM]),
            Says::Pause(Duration::from_millis(480)),
            Says::Fail(WebError::Unanswered("timed out".into())),
        ],
    });
    let peer = connect(&web).unwrap();
    let deadline = Instant::now() + Duration::from_millis(500);
    let failed = peer.request(list(), deadline, &never);
    assert_eq!(failed, Err(Failure::Abandoned(LATE)));
}
