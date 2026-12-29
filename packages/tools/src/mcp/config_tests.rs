use serde_json::{Value, json};

use super::*;

/// How many servers were accepted: `Server` has no `Debug`, so its values are never printed.
fn one(server: Value, explicit: bool) -> Result<usize, &'static str> {
    many(vec![server], explicit)
}

fn many(servers: Vec<Value>, explicit: bool) -> Result<usize, &'static str> {
    parse(servers, explicit).map(|servers| servers.len())
}

fn stdio(name: &str) -> Value {
    json!({"type":"stdio","name":name,"command":"/bin/sh","args":["server.sh"],
        "env":[{"name":"TOKEN","value":"x"}]})
}

#[test]
fn v1_may_leave_the_transport_out_and_v2_must_say_stdio() {
    let untyped = json!({"name":"a","command":"/bin/sh"});
    assert_eq!(one(untyped.clone(), false).unwrap(), 1);
    assert_eq!(
        one(untyped, true),
        Err("only stdio and HTTP MCP servers are supported")
    );
    assert_eq!(one(stdio("a"), true).unwrap(), 1);
    assert_eq!(one(stdio("a"), false).unwrap(), 1);
}

fn http(address: &str, headers: &Value) -> Value {
    json!({"type":"http","name":"window","url":address,"headers":headers})
}

#[test]
fn http_servers_are_taken_on_both_versions_with_their_headers() {
    for explicit in [false, true] {
        let bearer = json!([{"name":"Authorization","value":"Bearer t0k3n"}]);
        assert_eq!(
            one(http("http://127.0.0.1:4100/mcp", &bearer), explicit),
            Ok(1)
        );
        for address in [
            "HTTPS://example.invalid/mcp",
            "http://[::1]:4100/mcp",
            "https://mcp.example.invalid:8443/v1/mcp?key=v&x=1",
        ] {
            assert_eq!(one(http(address, &json!([])), explicit), Ok(1), "{address}");
        }
        // v1 requires the list of headers, v2 only the name and the address; null is none.
        let bare = json!({"type":"http","name":"w","url":"https://example.invalid/mcp"});
        let taken = if explicit {
            Ok(1)
        } else {
            Err("invalid MCP server")
        };
        assert_eq!(one(bare, explicit), taken);
        assert_eq!(
            one(http("https://example.invalid/", &Value::Null), explicit),
            Ok(1)
        );
    }
}

#[test]
fn other_transports_are_refused_on_both_versions() {
    for explicit in [false, true] {
        for kind in ["sse", "stdio2", "HTTP"] {
            let server =
                json!({"type":kind,"name":"a","url":"https://example.invalid","headers":[]});
            assert_eq!(
                one(server, explicit),
                Err("only stdio and HTTP MCP servers are supported")
            );
        }
    }
}

#[test]
fn an_http_servers_address_is_an_http_one() {
    for address in [
        "",
        "ftp://example.invalid/mcp",
        "file:///etc/passwd",
        "http://",
        "https:///mcp",
        "example.invalid/mcp",
        "http://example.invalid/m cp",
        "http://example.invalid/\u{7f}",
        // Credentials in the address would show wherever the address does; a fragment is never
        // sent.
        "http://user:pass@example.invalid/mcp",
        "https://t0k3n@example.invalid/mcp",
        "https://example.invalid/mcp#part",
        // An authority a client would read otherwise than the one shown.
        "https://:443/mcp",
        "http://example.invalid:/mcp",
        "http://example.invalid:99999/mcp",
        "http://example.invalid:0/mcp",
        "http://[::1/mcp",
        "http://[not-an-address]/mcp",
        "http://exa%6dple.invalid/mcp",
        &format!("https://example.invalid/{}", "a".repeat(2048)),
    ] {
        assert_eq!(
            one(http(address, &json!([])), true),
            Err("invalid MCP server address"),
            "{address:?}"
        );
    }
}

#[test]
fn headers_are_valid_and_unique_and_the_transports_own_are_its() {
    let refused = Err("MCP headers must be valid and unique");
    let header = |name: &str, value: &str| json!([{"name":name,"value":value}]);
    for headers in [
        header("", "x"),
        header("Bad Name", "x"),
        header("Bad:Name", "x"),
        header("X-Key", "a\r\nInjected: yes"),
        header("X-Key", "nul\u{0}"),
        json!([{"name":"X-Key","value":"a"},{"name":"x-key","value":"b"}]),
    ] {
        assert_eq!(
            one(http("https://example.invalid/", &headers), true),
            refused,
            "{headers}"
        );
    }
    for own in [
        "Accept",
        "content-type",
        "MCP-Protocol-Version",
        "mcp-session-id",
        "Last-Event-ID",
        "Host",
        "Content-Length",
        "Transfer-Encoding",
        "Connection",
    ] {
        // Headers the MCP transport defines are owned by it (v2): rig's values go, the
        // editor's of the same name are left out, and the server is taken.
        let servers = parse(
            vec![http("https://example.invalid/", &header(own, "x"))],
            true,
        );
        let Ok(servers) = servers else {
            panic!("{own} refused the server")
        };
        let Transport::Http { headers, .. } = &servers[0].transport else {
            panic!("an HTTP server")
        };
        assert!(headers.is_empty(), "{own} kept");
    }
    // Two of the transport's own, of different cases, are its alike: the server is taken.
    let twice = json!([{"name":"Accept","value":"a"},{"name":"accept","value":"b"}]);
    assert_eq!(one(http("https://example.invalid/", &twice), true), Ok(1));
    let many: Vec<Value> = (0..33)
        .map(|n| json!({"name":format!("X-{n}"),"value":"v"}))
        .collect();
    assert_eq!(
        one(http("https://example.invalid/", &json!(many)), true),
        refused
    );
}

#[test]
fn names_must_be_present_short_printable_and_unique() {
    for name in ["", "   ", "a\nb", &"n".repeat(129)] {
        let refused = one(stdio(name), true);
        assert_eq!(
            refused,
            Err("MCP server names must be nonempty and unique"),
            "{name:?}"
        );
    }
    assert_eq!(
        many(vec![stdio("a"), stdio("a")], true),
        Err("MCP server names must be nonempty and unique")
    );
    assert_eq!(many(vec![stdio("a"), stdio("b")], true).unwrap(), 2);
}

#[test]
fn a_command_that_could_be_read_as_an_option_or_carries_nul_is_refused() {
    for (command, args) in [
        ("", json!([])),
        ("  ", json!([])),
        ("-c", json!([])),
        ("/bin/s\u{0}h", json!([])),
        ("/bin/sh", json!(["ok", "bad\u{0}"])),
    ] {
        let server = json!({"type":"stdio","name":"a","command":command,"args":args});
        assert_eq!(
            one(server, true),
            Err("invalid MCP command or arguments"),
            "{command:?}"
        );
    }
}

#[test]
fn environment_names_must_be_valid_and_unique_and_values_free_of_nul() {
    for env in [
        json!([{"name":"","value":"x"}]),
        json!([{"name":"A=B","value":"x"}]),
        json!([{"name":"A\u{0}","value":"x"}]),
        json!([{"name":"A","value":"x\u{0}"}]),
        json!([{"name":"A","value":"x"},{"name":"A","value":"y"}]),
    ] {
        let server = json!({"type":"stdio","name":"a","command":"/bin/sh","env":env});
        let refused = one(server, true);
        assert_eq!(
            refused,
            Err("MCP environment variable names must be valid and unique")
        );
    }
    let many: Vec<Value> = (0..33)
        .map(|n| json!({"name":format!("V{n}"),"value":"x"}))
        .collect();
    let server = json!({"type":"stdio","name":"a","command":"/bin/sh","env":many});
    assert!(one(server, true).is_err());
}

#[test]
fn the_configuration_is_bounded_in_count_and_size() {
    let seventeen: Vec<Value> = (0..17).map(|n| stdio(&format!("s{n}"))).collect();
    assert_eq!(
        many(seventeen, true),
        Err("at most 16 MCP servers can be configured")
    );
    let long = "x".repeat(200 * 1024);
    let big = |name: &str| json!({"type":"stdio","name":name,"command":"/bin/sh","args":[long]});
    assert_eq!(
        many(vec![big("a"), big("b")], true),
        Err("MCP configuration is too large")
    );
}

#[test]
fn malformed_entries_are_refused_without_echoing_them() {
    for server in [
        json!("not an object"),
        json!({"type":"stdio","name":"a"}),
        json!({"type":"stdio","name":"a","command":"/bin/sh","args":"one string"}),
        json!({"type":"stdio","name":"a","command":"/bin/sh","env":[{"name":"A"}]}),
        json!({"type":"stdio","name":"a","command":"/bin/sh","env":{"A":"secret-value"}}),
    ] {
        let refused = one(server, true).unwrap_err();
        assert!(!refused.contains("secret"), "{refused}");
    }
}
