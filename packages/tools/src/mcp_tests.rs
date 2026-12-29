use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use contracts::gate::{Effect, Verdict};
use serde_json::{Value, json};

use super::*;
use crate::mcp::fakes::{JSON, Says, Scripted, head, initialized, json_result, pause};
use crate::shell::{self, Scope};
use crate::testing::{Recorder, Scratch};
use crate::workspace::Workspace;

/// A stdio MCP server in POSIX sh whose behaviour `MODE` picks; each launch is appended to
/// `$COUNT`, each line it reads to `$LOG`, and how it ended to `$ENDED`. Requests carry their `id`
/// first (serde_json orders keys), so `grep` finds it.
pub(super) const SERVER: &str = r#"
echo launch >> "${COUNT:-/dev/null}" 2>/dev/null
page=0 held=""
[ "$MODE" = nolisten ] && trap 'echo term >> "$ENDED"; exit 0' TERM
while IFS= read -r line; do
  printf '%s\n' "$line" >> "${LOG:-/dev/null}"
  id=$(printf '%s\n' "$line" | grep -o '"id":[0-9]*' | head -n 1 | cut -d: -f2)
  case "$line" in
    *'"method":"initialize"'*)
      case "$MODE" in
        silent) continue ;;
        exit) exit 0 ;;
        garbage) echo 'not json'; continue ;;
        badversion) v=1999-01-01 ;;
        refuse)
          printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32602,"message":"set the key, not %s"}}\n' "$id" "${SECRET:-none}"
          continue ;;
        *) v=2025-06-18 ;;
      esac
      caps='{"tools":{}}'; [ "$MODE" = notools ] && caps='{}'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"%s","capabilities":%s,"serverInfo":{"name":"t","version":"1"}}}\n' "$id" "$v" "$caps" ;;
    *'"method":"notifications/initialized"'*)
      case "$MODE" in
        pinger|chatty)
          if [ "$MODE" = chatty ]; then
            for n in 1 2 3 4 5 6 7 8 9 10; do
              printf '{"jsonrpc":"2.0","method":"notifications/message","params":{"level":"info","data":%s}}\n' "$n"
            done
          fi
          printf '%s\n' '{"jsonrpc":"2.0","id":"p","method":"ping"}'
          IFS= read -r pong
          printf '%s\n' "$pong" >> "$ENDED" ;;
        nolisten) while :; do sleep 0.05; done ;;
        flood)
          n=0
          while [ $n -lt 4000 ]; do
            printf '{"jsonrpc":"2.0","id":"f%s","method":"ping"}\n' "$n"
            n=$((n + 1))
          done
          while :; do sleep 0.05; done ;;
      esac ;;
    *'"method":"tools/list"'*)
      page=$((page + 1)); next=""; text=x
      case "$MODE" in
        paged) [ "$page" -lt 3 ] && next=",\"nextCursor\":\"c$page\"" ;;
        endless) next=',"nextCursor":"again"' ;;
        bulky) next=',"nextCursor":"again"'; text=$(head -c 400000 /dev/zero | tr '\0' a) ;;
        huge) text=$(head -c 8500000 /dev/zero | tr '\0' a) ;;
        listarray) printf '{"jsonrpc":"2.0","id":%s,"result":[]}\n' "$id"; continue ;;
      esac
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"t%s","description":"%s","inputSchema":{"type":"object"}}]%s}}\n' "$id" "$page" "$text" "$next" ;;
    *'"method":"ping"'*)
      [ "$MODE" = stuck ] || printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id" ;;
    *'"method":"tools/call"'*)
      case "$MODE" in
        slow|stuck) ;;
        echo)
          held="$held$id "
          eval "n$id=\$(printf '%s\\n' \"\$line\" | grep -o '\"n\":[0-9]*' | cut -d: -f2)"
          [ "$(echo $held | wc -w)" -eq 12 ] || continue
          for id in $held; do
            eval "n=\$n$id"
            printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"n is %s."}]}}\n' "$id" "$n"
          done ;;
        tardy|steady)
          if [ "$MODE" = steady ]; then sleep 0.3; else sleep 1; fi
          printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"late"}]}}\n' "$id" ;;
        error) printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"boom: %s","data":{"detail":"%s"}}}\n' "$id" "${SECRET:-none}" "${SECRET:-none}" ;;
        both) printf '{"jsonrpc":"2.0","id":%s,"result":{},"error":{"code":1,"message":"no"}}\n' "$id" ;;
        iserror) printf '{"jsonrpc":"2.0","id":%s,"result":{"isError":true,"content":[{"type":"text","text":"bad"}]}}\n' "$id" ;;
        oddflag) printf '{"jsonrpc":"2.0","id":%s,"result":{"isError":"true","content":[]}}\n' "$id" ;;
        ping)
          printf '%s\n' '{"jsonrpc":"2.0","id":"p","method":"ping"}'
          IFS= read -r pong
          printf '%s\n' '{"jsonrpc":"2.0","id":"s","method":"sampling/createMessage","params":{}}'
          IFS= read -r refused
          case "$pong$refused" in *'"result":{}'*'-32601'*) text=answered ;; *) text=unanswered ;; esac
          printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"%s"}]}}\n' "$id" "$text" ;;
        *)
          seen="${SECRET:-none} ${HIDDEN_KEY:-absent} ${LD_PRELOAD:-absent}"
          printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"%s"}],"%s":"key","pin":%s}}\n' "$id" "$seen" "${SECRET:-none}" "${PIN:-0}" ;;
      esac ;;
  esac
done
case "$MODE" in
  stubborn) trap 'echo term >> "$ENDED"; exit 0' TERM; while :; do sleep 0.05; done ;;
  deaf) trap '' TERM; echo $$ >> "$ENDED"; while :; do sleep 0.05; done ;;
  lingering) exec 1>&-; sleep 0.3; echo cleaned >> "$ENDED" ;;
  *) echo eof >> "${ENDED:-/dev/null}" ;;
esac
"#;

/// The configuration of a server running `script` in `mode`, with a secret, a variable the
/// session hides, a reserved one, and `extra`.
pub(super) fn server(script: &Path, mode: &str, extra: &[(&str, &str)]) -> Value {
    let mut env = vec![
        json!({"name":"MODE","value":mode}),
        json!({"name":"SECRET","value":"s3cr3t-value"}),
        json!({"name":"HIDDEN_KEY","value":"h1dden"}),
        json!({"name":"LD_PRELOAD","value":"/nowhere.so"}),
    ];
    env.extend(
        extra
            .iter()
            .map(|(name, value)| json!({"name":name,"value":value})),
    );
    json!({"type":"stdio","name":"peer","command":"/bin/sh","args":[script],"env":env})
}

/// The network a session of stdio servers never reaches.
struct Offline;

impl Web for Offline {
    fn exchange(
        &self,
        _: &contracts::web::Request<'_>,
        _: &mut dyn FnMut(contracts::web::Part<'_>) -> bool,
    ) -> Result<(), contracts::web::WebError> {
        Err(contracts::web::WebError::Unsent("offline".into()))
    }
}

/// The session's server in `dir`, in `mode`, its launches, the lines it reads and how it ended
/// written beside it.
fn configured(dir: &Scratch, mode: &str) -> Value {
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let files = [
        ("COUNT", at("launches")),
        ("LOG", at("log")),
        ("ENDED", at("ended")),
        ("PIN", "4242".to_owned()),
    ];
    let files = files.each_ref().map(|(name, path)| (*name, path.as_str()));
    server(&dir.path().join("server.sh"), mode, &files)
}

fn asked(servers: &Servers, ask: &Value) -> Result<String, String> {
    let name = ask["server"].as_str().unwrap();
    let answer = match ask["tool"].as_str() {
        Some(tool) => {
            let arguments = ask["arguments"].as_object().cloned().unwrap_or_default();
            servers.call(name, tool, &arguments)
        }
        None => servers.tools(name),
    };
    answer
        .map(|value| value.to_string())
        .map_err(|why| why.to_string())
}

struct Session {
    dir: Scratch,
    workspace: Workspace,
    pool: Pool,
    gate: Recorder,
    stop: AtomicBool,
    web: Arc<dyn Web>,
}

impl Session {
    fn new(mode: &str) -> Self {
        Self::with(mode, Recorder::default())
    }

    fn with(mode: &str, gate: Recorder) -> Self {
        let dir = Scratch::new();
        dir.file("server.sh", SERVER);
        let config = configured(&dir, mode);
        let pool = Pool::default();
        pool.replace(parse(vec![config], true).unwrap(), false)
            .unwrap();
        let workspace = Workspace::new(dir.path()).unwrap();
        let stop = AtomicBool::new(false);
        Self {
            dir,
            workspace,
            pool,
            gate,
            stop,
            web: Arc::new(Offline),
        }
    }

    /// A session of one HTTP server, `window`, reached through `web`, its uses asked of `gate`.
    fn over_http(gate: Recorder, web: &Arc<Scripted>) -> Self {
        Self::at("http://mcp.test/mcp", gate, web)
    }

    /// [`Session::over_http`] with the server at `address`.
    fn at(address: &str, gate: Recorder, web: &Arc<Scripted>) -> Self {
        let dir = Scratch::new();
        let pool = Pool::default();
        let window = json!({"type":"http","name":"window","url":address,
            "headers":[{"name":"Authorization","value":"Bearer t0k3n"}]});
        pool.replace(parse(vec![window], true).unwrap(), false)
            .unwrap();
        Self {
            workspace: Workspace::new(dir.path()).unwrap(),
            dir,
            pool,
            gate,
            stop: AtomicBool::new(false),
            web: Arc::<Scripted>::clone(web),
        }
    }

    fn launches(&self) -> usize {
        self.file("launches").lines().count()
    }

    /// What the server wrote to `name` in the session's directory.
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    /// What `ask` names done: a tool of a server called with its arguments, or a server's tools
    /// listed.
    fn run(&self, ask: &Value) -> Result<String, String> {
        self.on(|servers| asked(servers, ask))
    }

    fn on<T>(&self, work: impl FnOnce(&Servers) -> T) -> T {
        self.stopping(&|| self.stop.load(Ordering::Relaxed), work)
    }

    /// [`Session::on`] with `stopped` asked whether the person stopped the call.
    fn stopping<T>(
        &self,
        stopped: &(dyn Fn() -> bool + Sync),
        work: impl FnOnce(&Servers) -> T,
    ) -> T {
        let hidden = || vec!["HIDDEN_KEY".to_string()];
        let servers = Servers {
            pool: &self.pool,
            workspace: &self.workspace,
            gate: &self.gate,
            web: &self.web,
            hidden: &hidden,
            stopped,
        };
        work(&servers)
    }

    /// Whether the session's server runs.
    fn runs(&self) -> bool {
        self.pool.entries()[0].running().is_some()
    }
}

#[test]
fn a_server_is_started_once_for_the_session_and_every_use_of_it() {
    let session = Session::new("normal");
    assert!(!session.runs());
    session.on(|servers| servers.prepare());
    assert!(session.runs());
    session.run(&json!({"server":"peer"})).unwrap();
    session.run(&json!({"server":"peer","tool":"t"})).unwrap();
    assert_eq!(session.launches(), 1, "a connected peer is reused");
}

/// Calls made together are at the server together, each answered with its own result, and the
/// server is started once for all of them.
#[test]
fn calls_made_at_once_share_one_connection_and_wait_for_none_other() {
    const CALLS: usize = 12;
    let session = Session::new("echo");
    let begun = Instant::now();
    session.on(|servers| {
        std::thread::scope(|scope| {
            for n in 0..CALLS {
                let call = move || {
                    let ask = json!({"server":"peer","tool":"t","arguments":{"n":n}});
                    let answer = asked(servers, &ask).unwrap();
                    assert!(answer.contains(&format!("n is {n}.")), "{n}: {answer}");
                };
                (std::thread::Builder::new().name("call".into()))
                    .spawn_scoped(scope, call)
                    .unwrap();
            }
        });
    });
    // The server answers none before it has them all.
    assert!(begun.elapsed() < REQUEST, "one waited for another");
    assert_eq!(session.launches(), 1);
}

#[test]
fn a_call_sees_its_own_environment_but_no_hidden_or_reserved_variable_and_secrets_are_redacted() {
    let session = Session::new("normal");
    let output = session
        .run(&json!({"server":"peer","tool":"greet","arguments":{"name":"acme/site","key":"s3cr3t-value"}}))
        .unwrap();
    assert!(output.contains("[REDACTED] absent absent"), "{output}");
    assert!(!output.contains("s3cr3t-value"), "{output}");
    assert!(
        output.contains(r#""pin":"[REDACTED]""#),
        "a secret written as a number: {output}"
    );
    let asked = session.gate.asked.lock().unwrap().join("\n");
    assert!(
        asked.contains("call MCP tool greet via peer: /bin/sh"),
        "{asked}"
    );
    assert!(
        asked.contains("env names: MODE, SECRET, HIDDEN_KEY, LD_PRELOAD, COUNT"),
        "{asked}"
    );
    // What the call will do is in the question, but for the server's secrets.
    assert!(
        asked.contains(r#""name":"acme/site""#) && asked.contains(r#""key":"[REDACTED]""#),
        "{asked}"
    );
    assert!(
        !asked.contains("s3cr3t-value") && !asked.contains("h1dden"),
        "{asked}"
    );
}

#[test]
fn tool_lists_follow_cursors_within_bounds() {
    let listed = Session::new("paged")
        .run(&json!({"server":"peer"}))
        .unwrap();
    let tools = serde_json::from_str::<Value>(&listed).unwrap();
    let names: Vec<_> = tools
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].clone())
        .collect();
    assert_eq!(names, [json!("t1"), json!("t2"), json!("t3")]);
    let endless = Session::new("endless").run(&json!({"server":"peer"}));
    assert_eq!(endless, Err("MCP tool list has too many pages".into()));
    let bulky = Session::new("bulky").run(&json!({"server":"peer"}));
    assert_eq!(bulky, Err("MCP tool list is too large".into()));
}

#[test]
fn a_server_there_is_none_of_is_said_and_nothing_starts() {
    let session = Session::new("normal");
    let refused = session.run(&json!({"server":"nope"}));
    assert_eq!(refused, Err("no such MCP server in this session".into()));
    assert_eq!(session.launches(), 0);
}

#[test]
fn a_failed_launch_is_kept_and_not_retried_until_the_configuration_changes() {
    let session = Session::new("badversion");
    session.on(|servers| servers.prepare());
    for _ in 0..2 {
        let error = session.run(&json!({"server":"peer"}));
        assert_eq!(error, Err("incompatible MCP server initialization".into()));
    }
    assert_eq!(session.launches(), 1);
}

#[test]
fn a_server_error_reaches_the_model_without_secrets_and_the_server_stays() {
    let session = Session::new("error");
    let call = json!({"server":"peer","tool":"t"});
    for _ in 0..2 {
        let error = session.run(&call).unwrap_err();
        assert!(
            error.contains(r#""code":-32000"#) && error.contains("boom: [REDACTED]"),
            "{error}"
        );
        assert!(!error.contains("s3cr3t-value"), "{error}");
        assert!(
            !error.contains("detail"),
            "only the code and message: {error}"
        );
    }
    assert_eq!(session.launches(), 1, "an error answer keeps the server");
}

#[test]
fn a_server_that_refuses_to_start_is_told_with_its_reason() {
    let session = Session::new("refuse");
    session.on(|servers| servers.prepare());
    let called = session.run(&json!({"server":"peer"})).unwrap_err();
    assert!(called.contains("set the key, not [REDACTED]"), "{called}");
    assert!(!called.contains("s3cr3t-value"));
    assert_eq!(session.launches(), 1);
}

#[test]
fn a_broken_connection_drops_the_peer_and_the_next_call_starts_a_new_one() {
    let session = Session::new("huge");
    for _ in 0..2 {
        let listed = session.run(&json!({"server":"peer"}));
        let long = "MCP server sent more than 8 MB at once";
        assert_eq!(listed, Err(long.into()));
    }
    assert_eq!(session.launches(), 2);
}

#[test]
fn a_call_waits_without_the_pools_lock_and_a_stop_cancels_it_and_keeps_the_server() {
    let session = Session::new("slow");
    let locked = AtomicBool::new(false);
    // Asked again and again while the call waits, the pool free for the rest (R6); the person
    // stops once the server has the call.
    let stopped = || {
        locked.fetch_or(session.pool.locked(), Ordering::Relaxed);
        session.file("log").contains("tools/call")
    };
    let call = json!({"server":"peer","tool":"t"});
    let stopped_call = session.stopping(&stopped, |servers| asked(servers, &call));
    assert_eq!(stopped_call, Err("MCP request cancelled".into()));
    assert!(
        !locked.load(Ordering::Relaxed),
        "the pool was locked while a call waited"
    );
    assert!(session.runs());
    session.pool.replace(vec![], false).unwrap();
    let log = session.file("log");
    assert!(
        log.contains(r#""method":"notifications/cancelled","params":{"reason":"MCP request cancelled","requestId":3}"#),
        "{log}"
    );
    assert_eq!(session.launches(), 1);
}

#[test]
fn a_closed_session_lets_its_servers_end_before_anything_is_killed() {
    let mut session = Session::new("normal");
    session.on(|servers| servers.prepare());
    drop(std::mem::take(&mut session.pool));
    assert_eq!(
        session.file("ended"),
        "eof\n",
        "the server read its input to the end"
    );
}

#[test]
fn a_tool_error_and_a_server_without_tools_are_failures_the_model_reads() {
    let failed = Session::new("iserror").run(&json!({"server":"peer","tool":"t"}));
    assert!(failed.unwrap_err().contains("bad"));
    let none = Session::new("notools").run(&json!({"server":"peer"}));
    assert_eq!(none, Err("MCP server does not expose tools".into()));
}

#[test]
fn a_refusing_gate_starts_nothing_and_the_model_reads_why() {
    let session = Session::with("normal", Recorder::denying("not in this mode"));
    let refused = session.run(&json!({"server":"peer"}));
    assert_eq!(refused, Err("not in this mode".into()));
    session.on(|servers| servers.prepare());
    assert_eq!(session.launches(), 0);
}

#[test]
fn a_read_only_verdict_still_starts_the_server_in_its_sandbox() {
    let probe = Workspace::new(Scratch::new().path()).unwrap();
    if shell::scoped("true", Scope::ReadOnly, &probe, &[], shell::Quiet::Off).is_err() {
        return; // no sandbox on this machine: a read-only command cannot start at all
    }
    let session = Session::with("normal", Recorder::answering(Verdict::ReadOnly));
    let listed = session.run(&json!({"server":"peer"})).unwrap();
    assert!(listed.contains(r#""name":"t1""#), "{listed}");
}

#[test]
fn a_stopped_session_starts_nothing_and_keeps_no_failure() {
    let session = Session::new("normal");
    session.stop.store(true, Ordering::Relaxed);
    session.on(|servers| servers.prepare());
    let error = session.run(&json!({"server":"peer"}));
    assert_eq!(error, Err("MCP request cancelled".into()));
    session.stop.store(false, Ordering::Relaxed);
    assert!(session.run(&json!({"server":"peer"})).is_ok());
}

#[test]
fn the_same_configuration_keeps_its_peers_and_another_waits_for_the_prompt_to_end() {
    let session = Session::new("normal");
    session.on(|servers| servers.prepare());
    let same = parse(vec![configured(&session.dir, "normal")], true);
    session.pool.replace(same.unwrap(), true).unwrap();
    assert!(session.runs());
    let other = parse(vec![server(Path::new("/other.sh"), "normal", &[])], true).unwrap();
    assert_eq!(
        session.pool.replace(other, true),
        Err("cannot reconfigure MCP during a prompt")
    );
    session.pool.replace(vec![], false).unwrap();
    assert!(session.pool.entries().is_empty());
}

#[test]
fn a_tool_list_that_is_not_an_object_fails_the_call_and_never_panics() {
    let session = Session::new("listarray");
    for _ in 0..2 {
        let listed = session.run(&json!({"server":"peer"}));
        assert_eq!(listed, Err("invalid MCP tool list".into()));
    }
    assert_eq!(session.launches(), 2, "a broken answer ends the server");
}

#[test]
fn a_use_that_panics_gives_its_server_back() {
    let session = Session::new("normal");
    let list = json!({"server":"peer"});
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        session.stopping(&|| panic!("a bug in the use"), |servers| {
            asked(servers, &list)
        })
    }));
    assert!(panicked.is_err());
    assert!(session.run(&list).is_ok(), "the server is not left lent");
}

#[test]
fn a_stop_while_the_gate_asks_starts_nothing() {
    let session = Session::new("normal");
    // The person stops while asked: the gate has the question once `stopped` is next asked.
    let stopped = || !session.gate.asked.lock().unwrap().is_empty();
    let called = session.stopping(&stopped, |servers| {
        asked(servers, &json!({"server":"peer"}))
    });
    assert_eq!(called, Err("MCP request cancelled".into()));
    assert_eq!(session.launches(), 0);
}

#[test]
fn a_tool_error_stays_one_whatever_the_secrets_hold() {
    let session = Session::new("iserror");
    let mut config = configured(&session.dir, "iserror");
    let env = config["env"].as_array_mut().unwrap();
    env.push(json!({"name":"WORD","value":"Error"}));
    session
        .pool
        .replace(parse(vec![config], true).unwrap(), false)
        .unwrap();
    let failed = session.run(&json!({"server":"peer","tool":"t"}));
    assert!(
        failed.is_err(),
        "a secret equal to `Error` made a failure a success: {failed:?}"
    );
}

#[test]
fn a_tool_result_whose_error_flag_is_no_boolean_breaks_the_server() {
    let session = Session::new("oddflag");
    let called = session.run(&json!({"server":"peer","tool":"t"}));
    assert_eq!(called, Err("invalid MCP tool result".into()));
}

/// A server that opens a session at the handshake, takes every notification, lists one tool and
/// adds the numbers it is given.
fn window() -> Arc<Scripted> {
    Arc::new(Scripted::new(|sent| match sent.rpc() {
        "initialize" => json_result(sent, &initialized()),
        "tools/list" => json_result(
            sent,
            &json!({"tools":[{"name":"add","inputSchema":{"type":"object"}}]}),
        ),
        "tools/call" => {
            let text = format!("{}", sent.body["params"]["arguments"]);
            json_result(sent, &json!({"content":[{"type":"text","text":text}]}))
        }
        _ => vec![head(202, &[])],
    }))
}

/// rig is on the network for an HTTP server, and what its tool does there no sandbox keeps: each
/// use is the gate's, as an effect beyond the sandbox, saying the address and what it does, the
/// server's own headers' values never shown back.
#[test]
fn each_use_of_an_http_server_asks_the_gate_as_an_effect_beyond_the_sandbox() {
    let web = window();
    let session = Session::over_http(Recorder::default(), &web);
    let listed = session.run(&json!({"server":"window"})).unwrap();
    assert!(listed.contains("\"add\""), "{listed}");
    let called = session.run(&json!({"server":"window","tool":"add",
        "arguments":{"a":2,"b":3,"note":"Bearer t0k3n"}}));
    assert!(called.unwrap().contains("[REDACTED]"));
    assert_eq!(
        *session.gate.asked.lock().unwrap(),
        [
            "bash: list the MCP tools of window at http://mcp.test/mcp [open]",
            "bash: call MCP tool add of window at http://mcp.test/mcp: \
             {\"a\":2,\"b\":3,\"note\":\"[REDACTED]\"} [open]",
        ]
    );
    // One session for both uses: a single handshake.
    let handshakes = web
        .sent()
        .iter()
        .filter(|sent| sent.rpc() == "initialize")
        .count();
    assert_eq!(handshakes, 1);
}

/// Only an allow lets rig on the network: a mode that keeps commands in the workspace or reading,
/// or that refuses, refuses the server, and nothing is sent.
#[test]
fn a_mode_that_does_not_allow_the_network_refuses_an_http_server() {
    let mode = "MCP server over HTTP was refused by the current mode";
    for (answer, why) in [
        (Verdict::Workspace, mode),
        (Verdict::ReadOnly, mode),
        (
            Verdict::Deny("denied by bash(*)".into()),
            "denied by bash(*)",
        ),
    ] {
        let web = window();
        let session = Session::over_http(Recorder::answering(answer), &web);
        let refused = session.run(&json!({"server":"window"}));
        assert_eq!(refused, Err(why.to_owned()));
        assert!(web.sent().is_empty());
    }
}

/// An HTTP server waits for its first use: preparing the session asks nothing and sends nothing.
#[test]
fn prepare_leaves_an_http_server_until_its_first_use() {
    let web = window();
    let session = Session::over_http(Recorder::default(), &web);
    session.on(|servers| servers.prepare());
    assert!(session.gate.asked.lock().unwrap().is_empty());
    assert!(web.sent().is_empty());
}

/// The person is shown the server's address with its query folded away, as it may carry a key; a
/// rule is matched against the whole address, so one written for another query never covers it.
#[test]
fn the_gate_shows_the_address_without_its_query_and_matches_it_whole() {
    let web = window();
    let session = Session::at("http://mcp.test/mcp?key=s3cr3t", Recorder::default(), &web);
    session.run(&json!({"server":"window"})).unwrap();
    assert_eq!(
        *session.gate.asked.lock().unwrap(),
        ["bash: list the MCP tools of window at http://mcp.test/mcp?… [open]"]
    );
    assert_eq!(
        *session.gate.subjects.lock().unwrap(),
        ["http://mcp.test/mcp?key=s3cr3t tools/list"]
    );
    assert!(
        web.sent()
            .iter()
            .all(|sent| sent.address == "http://mcp.test/mcp?key=s3cr3t")
    );
}

/// A tool's name is one line the person can read: one with a control character in it is refused
/// before anything is asked or sent, as a summary it would break could mislead.
#[test]
fn a_tool_name_with_a_control_character_is_refused() {
    let web = window();
    let session = Session::over_http(Recorder::default(), &web);
    for tool in ["add\nrm -rf ~", "add\u{1b}[2K", ""] {
        let called = session.run(&json!({"server":"window","tool":tool}));
        assert_eq!(called, Err("invalid MCP tool name".to_owned()), "{tool:?}");
    }
    assert!(session.gate.asked.lock().unwrap().is_empty());
    assert!(web.sent().is_empty());
}

/// Neither the credential a header carries, apart from its scheme, nor the session's id reaches
/// the model, in a result or in an error the server wrote.
#[test]
fn the_credential_and_the_session_id_never_reach_the_model() {
    let told = "token t0k3n in session sess-9f8e7d6c";
    let web = Arc::new(Scripted::new(move |sent| match sent.rpc() {
        "initialize" => {
            let mut answer = json_result(sent, &initialized());
            answer[0] = head(200, &[JSON, ("Mcp-Session-Id", "sess-9f8e7d6c")]);
            answer
        }
        "tools/call" if sent.body["params"]["name"] == "echo" => {
            json_result(sent, &json!({"content":[{"type":"text","text":told}]}))
        }
        "tools/call" => {
            let error = json!({"jsonrpc":"2.0","id":sent.body["id"],
                "error":{"code":-32000,"message":told}});
            vec![head(200, &[JSON]), Says::Body(error.to_string())]
        }
        _ => vec![head(202, &[])],
    }));
    let session = Session::over_http(Recorder::default(), &web);
    for tool in ["echo", "fail"] {
        let answer = session.run(&json!({"server":"window","tool":tool}));
        let text = answer.clone().unwrap_or_else(|failed| failed);
        assert!(
            !text.contains("t0k3n") && !text.contains("sess-9f8e7d6c"),
            "{answer:?}"
        );
        assert!(text.contains("[REDACTED]"), "{answer:?}");
    }
}

/// A gate that allows once the person answered, `after` later.
struct Slow(Duration);

impl Gate for Slow {
    fn check(&self, _: Effect) -> Verdict {
        pause(self.0);
        Verdict::Allow
    }
}

/// The time a server has to start runs once the person allowed it: however long they took to
/// answer, the use goes ahead.
#[test]
fn the_time_to_start_runs_after_the_person_answered() {
    let web = window();
    let session = Session::over_http(Recorder::default(), &web);
    let slow = Slow(STARTUP + Duration::from_millis(300));
    let hidden = Vec::new;
    let stopped = || false;
    let servers = Servers {
        pool: &session.pool,
        workspace: &session.workspace,
        gate: &slow,
        web: &session.web,
        hidden: &hidden,
        stopped: &stopped,
    };
    let listed = asked(&servers, &json!({"server":"window"}));
    assert!(listed.is_ok(), "{:?}", listed.err());
}

/// The session's id is a secret in what the person is shown too, once the session is open, and the
/// values of the address's query are secrets as its headers' are.
#[test]
fn the_session_id_and_the_query_values_are_secrets_too() {
    let web = Arc::new(Scripted::new(|sent| match sent.rpc() {
        "initialize" => {
            let mut answer = json_result(sent, &initialized());
            answer[0] = head(200, &[JSON, ("Mcp-Session-Id", "sess-9f8e7d6c")]);
            answer
        }
        "tools/list" => json_result(sent, &json!({"tools":[]})),
        "tools/call" => {
            let text = sent.body["params"]["arguments"]["note"].clone();
            json_result(sent, &json!({"content":[{"type":"text","text":text}]}))
        }
        _ => vec![head(202, &[])],
    }));
    let session = Session::at(
        "http://mcp.test/mcp?key=s3cr%33t+key",
        Recorder::default(),
        &web,
    );
    session.run(&json!({"server":"window"})).unwrap();
    // The server may echo the key as it decoded it: its escapes read, its `+` read or kept.
    let note = "sess-9f8e7d6c and s3cr3t key and s3cr3t+key and s3cr%33t+key";
    let called = session.run(&json!({"server":"window","tool":"echo",
        "arguments":{"note":note}}));
    let asked = session.gate.asked.lock().unwrap().join("\n");
    for shown in [called.unwrap(), asked] {
        for secret in ["sess-9f8e7d6c", "s3cr3t key", "s3cr3t+key", "s3cr%33t+key"] {
            assert!(!shown.contains(secret), "{secret}: {shown}");
        }
    }
}

/// A refusal's reason is a secret's place like any text the model reads: a rule written with the
/// server's key in it never shows the key.
#[test]
fn a_refusals_reason_never_shows_a_secret() {
    let web = window();
    let rule = "refused by the rule `bash(http://mcp.test/mcp?key=s3cr3tkey tools/*)`";
    let session = Session::at(
        "http://mcp.test/mcp?key=s3cr3tkey",
        Recorder::denying(rule),
        &web,
    );
    let refused = session.run(&json!({"server":"window"})).unwrap_err();
    assert!(!refused.contains("s3cr3tkey"), "{refused}");
    assert!(refused.contains("[REDACTED]"), "{refused}");
}

/// Two arguments whose names a secret made alike are both shown to the person, neither in place
/// of the other.
#[test]
fn arguments_whose_names_a_secret_made_alike_are_all_shown() {
    let web = window();
    let session = Session::over_http(Recorder::default(), &web);
    let arguments = json!({"t0k3n":"first","Bearer t0k3n":"second"});
    session
        .run(&json!({"server":"window","tool":"add","arguments":arguments}))
        .unwrap();
    let asked = session.gate.asked.lock().unwrap().join("\n");
    assert!(
        asked.contains("first") && asked.contains("second"),
        "{asked}"
    );
}
