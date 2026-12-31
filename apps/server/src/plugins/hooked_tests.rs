use serde_json::json;

use super::*;

fn call(name: &str, arguments: Value) -> ToolCall {
    ToolCall {
        id: "c1".into(),
        name: name.into(),
        arguments,
    }
}

#[test]
fn a_command_and_a_call_a_program_makes_have_their_profiles_and_the_program_none() {
    let root = Path::new("/w");
    let shell = profile(&call("bash", json!({"command": "ls -a"})), root).unwrap();
    assert_eq!(shell, Profile::shell("ls -a"));
    let made = json!({"server": "weather", "tool": "lookup", "arguments": {"q": 1}});
    let made = profile(&call("mcp", made), root).unwrap();
    assert_eq!(made, Profile::mcp("lookup", &json!({"q": 1})));
    let program = json!("await weather.lookup({q: 1})");
    assert_eq!(profile(&call("mcp", program), root), None);
    assert_eq!(
        profile(&call("agents", json!({"action": "list"})), root),
        None
    );
}

#[cfg(unix)]
#[test]
fn a_patch_lists_each_operation_with_absolute_paths() {
    let patch = "*** Begin Patch\n*** Add File: new.ts\n+new\n*** Update File: old.ts\n\
                 *** Move to: dir/../renamed.ts\n@@\n-old\n+changed\n*** Update File: moved.ts\n\
                 *** Move to: there.ts\n*** Delete File: unused.ts\n*** End Patch";
    let operations = operations(patch, Path::new("/w"));
    assert_eq!(
        operations,
        [
            json!({"kind": "write", "path": "/w/new.ts"}),
            json!({"kind": "edit", "path": "/w/old.ts"}),
            json!({"kind": "move", "from": "/w/old.ts", "to": "/w/renamed.ts"}),
            json!({"kind": "move", "from": "/w/moved.ts", "to": "/w/there.ts"}),
            json!({"kind": "delete", "path": "/w/unused.ts"}),
        ]
    );
}

#[test]
fn a_command_result_is_its_output_and_exit_code() {
    let report = "Exit code: 3\nWall time: 0.1 seconds\nOutput:\nout\nerr";
    let outcome: Outcome = Ok(report.to_string().into());
    assert_eq!(
        projected(&Profile::shell("x"), &outcome),
        Some(json!({"output": "out\nerr", "exit_code": 3}))
    );
    let killed: Outcome = Ok("Killed by signal: 9\nOutput:\n".to_string().into());
    assert_eq!(projected(&Profile::shell("x"), &killed), None);
    let failed: Outcome = Err(ToolError::Failed("no such file".into()));
    assert_eq!(
        projected(&Profile::files(&[]), &failed),
        Some(json!({"error": "no such file"}))
    );
}
