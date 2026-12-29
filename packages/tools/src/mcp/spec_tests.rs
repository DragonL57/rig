use std::fmt::Write;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::types::{
    CallToolResult, ClientNotification, ClientRequest, InitializeResult, JSONRPCErrorResponse,
    JSONRPCMessage, JSONRPCResultResponse, ListToolsResult,
};
use super::*;

/// What a line of the wire holds.
fn line(frame: Option<Vec<u8>>) -> Value {
    serde_json::from_slice(&frame.unwrap()).unwrap()
}

/// `value` read as the specification types it, if it is one.
fn typed<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

#[test]
fn the_schema_is_the_one_its_source_names() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("mcp/2025-11-25");
    let schema = std::fs::read(dir.join("schema.json")).unwrap();
    let hash = Sha256::digest(&schema)
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        });
    let source = std::fs::read_to_string(dir.join("SOURCE.md")).unwrap();
    assert!(
        source.contains(&format!("SHA-256: `{hash}`")),
        "schema.json was changed in place, or SOURCE.md names another: {hash}"
    );
}

#[test]
fn every_message_rig_sends_is_one_the_specification_types() {
    let mut arguments = Map::new();
    arguments.insert("path".into(), json!("a.txt"));
    let asks = [
        Ask::Initialize,
        Ask::ListTools { cursor: None },
        Ask::ListTools {
            cursor: Some("c2".into()),
        },
        Ask::CallTool {
            name: "read".into(),
            arguments,
        },
        Ask::ReadResource {
            uri: "shop://receipts/7".into(),
        },
        Ask::Ping,
    ];
    for (id, ask) in (1..).zip(asks) {
        let sent = line(request(ask, id).ok());
        let read: ClientRequest = typed(&sent).unwrap_or_else(|| panic!("not a request: {sent}"));
        assert_eq!(
            serde_json::to_value(read).unwrap(),
            sent,
            "read back as sent"
        );
        assert!(typed::<JSONRPCMessage>(&sent).is_some(), "{sent}");
    }
    for sent in [
        line(initialized().ok()),
        line(cancelled(2, "MCP request cancelled").ok()),
    ] {
        let read: ClientNotification = typed(&sent).unwrap_or_else(|| panic!("{sent}"));
        assert_eq!(
            serde_json::to_value(read).unwrap(),
            sent,
            "read back as sent"
        );
    }
    let pong = line(reply(&json!("ping"), &json!("p1")));
    assert!(typed::<JSONRPCResultResponse>(&pong).is_some(), "{pong}");
    let refused = line(reply(&json!("sampling/createMessage"), &json!(7)));
    let error: JSONRPCErrorResponse = typed(&refused).unwrap();
    assert_eq!(error.error.code.as_i64(), Some(-32601));
    let widest = line(reply(&json!("ping"), &json!(u64::MAX)));
    assert_eq!(
        widest["id"],
        json!(u64::MAX),
        "every id JSON-RPC allows is answered"
    );
    for id in [json!(null), json!(1.5), json!([1]), json!({})] {
        assert_eq!(
            reply(&json!("ping"), &id),
            None,
            "an id JSON-RPC does not allow: {id}"
        );
    }
}

#[test]
fn rig_reads_a_response_as_json_rpc_has_it() {
    let mut result = json!({"jsonrpc":"2.0","id":1,"result":{"tools":[]}});
    assert!(typed::<JSONRPCResultResponse>(&result).is_some());
    assert_eq!(answer(&mut result), Ok(json!({"tools":[]})));
    let mut error = json!({"jsonrpc":"2.0","id":1,"error":{"code":-32602,"message":"bad"}});
    assert!(typed::<JSONRPCErrorResponse>(&error).is_some());
    let rejected = Failure::Rejected(json!({"code":-32602,"message":"bad"}));
    assert_eq!(answer(&mut error), Err(rejected));
    // The schema leaves a response open to more properties; JSON-RPC 2.0 forbids both members.
    let mut both = json!({"jsonrpc":"2.0","id":1,"result":{},"error":{"code":1,"message":"no"}});
    assert!(typed::<JSONRPCMessage>(&both).is_some());
    assert!(matches!(answer(&mut both), Err(Failure::Broken(_))));
    let mut neither = json!({"jsonrpc":"2.0","id":1});
    assert!(typed::<JSONRPCMessage>(&neither).is_none());
    assert!(matches!(answer(&mut neither), Err(Failure::Broken(_))));
}

#[test]
fn rig_reads_a_handshake_as_the_specification_types_it() {
    let server = json!({"name":"s","version":"1"});
    let full = json!({
        "protocolVersion":"2025-11-25","instructions":"Use me.","_meta":{},
        "capabilities":{"tools":{"listChanged":true},"resources":{},"logging":{}},
        "serverInfo":{"name":"s","version":"1","title":"S","websiteUrl":"https://s.example",
            "icons":[{"src":"https://s.example/i.png"}]}
    });
    let oldest =
        json!({"protocolVersion":"2024-11-05","capabilities":{"prompts":{}},"serverInfo":server});
    let extra = json!({
        "protocolVersion":"2025-06-18","vendor":{"x":1},
        "capabilities":{"tools":{},"experimental":{"y":{}}},"serverInfo":server
    });
    let none =
        json!({"protocolVersion":"2025-03-26","capabilities":{"tools":null},"serverInfo":server});
    for (init, tools) in [(full, true), (oldest, false), (extra, true), (none, false)] {
        let spec: InitializeResult = typed(&init).unwrap_or_else(|| panic!("{init}"));
        assert_eq!(spec.capabilities.tools.is_some(), tools, "{init}");
        assert_eq!(handshake(&init), Some(tools), "{init}");
    }
    // The specification's, but a revision rig does not speak: refused, never misread.
    let newer = json!({"protocolVersion":"2026-07-28","capabilities":{},"serverInfo":server});
    assert!(typed::<InitializeResult>(&newer).is_some());
    assert_eq!(handshake(&newer), None);
    // Not the specification's in what rig uses: refused too.
    for broken in [
        json!({"protocolVersion":"2025-11-25","capabilities":{}}),
        json!({"protocolVersion":"2025-11-25","capabilities":"x","serverInfo":server}),
        json!({"protocolVersion":5,"capabilities":{},"serverInfo":server}),
        json!([]),
    ] {
        assert!(typed::<InitializeResult>(&broken).is_none(), "{broken}");
        assert_eq!(handshake(&broken), None, "{broken}");
    }
    // Not the specification's in a part rig does not use (a server named without its version):
    // taken, as rig reads no more than it uses.
    let unversioned = json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"s"}});
    assert!(typed::<InitializeResult>(&unversioned).is_none());
    assert_eq!(handshake(&unversioned), Some(true));
}

#[test]
fn rig_reads_a_tool_list_page_as_the_specification_types_it() {
    let tool = json!({"name":"read","inputSchema":{"type":"object"}});
    let rich = json!({
        "name":"write","title":"Write","description":"Writes a file.","_meta":{},
        "inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]},
        "outputSchema":{"type":"object"},"annotations":{"readOnlyHint":false,"destructiveHint":true},
        "icons":[{"src":"https://s.example/w.png","mimeType":"image/png"}],
        "execution":{"taskSupport":"optional"}
    });
    for listed in [
        json!({"tools":[tool],"nextCursor":"c2"}),
        json!({"tools":[]}),
        json!({"tools":[tool, rich],"_meta":{},"vendor":true}),
    ] {
        let spec: ListToolsResult = typed(&listed).unwrap_or_else(|| panic!("{listed}"));
        let (tools, next) = page(&mut listed.clone()).unwrap();
        assert_eq!(next, spec.next_cursor, "{listed}");
        assert_eq!(tools.len(), spec.tools.len(), "{listed}");
        assert_eq!(
            Some(&tools),
            listed["tools"].as_array(),
            "passed on as written"
        );
    }
    for broken in [json!({"tools":"x"}), json!({}), json!([]), json!(null)] {
        assert!(typed::<ListToolsResult>(&broken).is_none(), "{broken}");
        assert_eq!(page(&mut broken.clone()), None, "{broken}");
    }
    // A field rig uses, of a type the specification does not allow: the page is refused. A null
    // reads as no cursor, as it does to the types.
    let mut odd = json!({"tools":[],"nextCursor":5});
    assert!(typed::<ListToolsResult>(&odd).is_none());
    assert_eq!(page(&mut odd), None);
    let mut null = json!({"tools":[],"nextCursor":null});
    let spec: ListToolsResult = typed(&null).unwrap();
    assert_eq!(page(&mut null), Some((vec![], spec.next_cursor)));
}

#[test]
fn rig_reads_a_tool_result_as_the_specification_types_it() {
    let text = json!({"type":"text","text":"done"});
    for result in [
        json!({"content":[text]}),
        json!({"content":[text],"isError":true}),
        json!({"content":[],"structuredContent":{"lines":3},"isError":false}),
        json!({"content":[
            {"type":"image","data":"AAAA","mimeType":"image/png"},
            {"type":"audio","data":"AAAA","mimeType":"audio/wav"},
            {"type":"resource_link","uri":"file:///a.txt","name":"a.txt"},
            {"type":"resource","resource":{"uri":"file:///b.txt","text":"b"}}
        ],"_meta":{}}),
    ] {
        let spec: CallToolResult = typed(&result).unwrap_or_else(|| panic!("{result}"));
        assert_eq!(
            is_error(&result),
            Some(spec.is_error == Some(true)),
            "{result}"
        );
    }
    let null = json!({"content":[],"isError":null});
    assert!(typed::<CallToolResult>(&null).is_some());
    assert_eq!(is_error(&null), Some(false));
    // A field rig uses, of a type the specification does not allow: the result is refused.
    let odd = json!({"content":[],"isError":"true"});
    assert!(typed::<CallToolResult>(&odd).is_none());
    assert_eq!(is_error(&odd), None);
    // Not the specification's in a part rig does not read: passed to the model as written.
    let unlisted = json!({"content":"x","isError":true});
    assert!(typed::<CallToolResult>(&unlisted).is_none());
    assert_eq!(is_error(&unlisted), Some(true));
}
