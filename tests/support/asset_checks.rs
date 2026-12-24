use std::path::Path;

/// Tokens that belong to the pi-hosted agent-state setup and must not appear in
/// rig's own harness assets.
pub const ASSET_FORBIDDEN: &[&str] = &[
    "{{AGENT_STATE}}",
    "AGENT_STATE_DIR",
    "riglog.py",
    "observe.py",
    "state.py",
    "workspace.py",
    "pi/AGENTS.md",
    "pi/agents/",
    "pi/skills/",
    "pi/prompts/",
    "pi/HARNESS.md",
    ".rig/playbooks",
    "tools/riglog",
    "tools/observe",
    "tools/workspace",
    "tools/state",
    "Agent tool",
    "subagent_type",
    "Agent(",
    "mcp__",
    "~/.pi/",
    "pi -p",
    "pi --mode",
    "pi-session",
    "exclude_extensions",
    "thinking:",
    "npm run check",
    "todo list",
    "todo status",
    "/compact",
    "system prompt at startup",
];

pub(crate) fn assert_allowed_tokens(path: &Path, text: &str, allowed_tokens: &[&str]) {
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            panic!("{}: unterminated template token", path.display());
        };
        let name = after[..close].trim();
        let token = format!("{{{{{name}}}}}");
        assert!(
            allowed_tokens.contains(&token.as_str()),
            "{}: unexpected template token {token} (allowed: {})",
            path.display(),
            allowed_tokens.join(", ")
        );
        rest = &after[close + 2..];
    }
}


/// Check a markdown harness asset: front matter with `version: 1`, no pi-only
/// tokens, and only the allowed `{{...}}` template tokens.
pub fn assert_asset_markdown(path: &Path, allowed_tokens: &[&str]) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let normalized = text.replace("\r\n", "\n");
    assert!(normalized.starts_with("---\n"), "{}: front matter must open on line 1", path.display());
    let close = normalized[4..]
        .find("\n---\n")
        .map(|i| i + 4)
        .or_else(|| normalized.strip_suffix("\n---").map(|_| normalized.len() - 4))
        .unwrap_or_else(|| panic!("{}: front matter must close with --- on its own line", path.display()));
    let header = &normalized[4..close];
    assert!(
        header.lines().any(|line| line.trim() == "version: 1"),
        "{}: front matter must carry version: 1",
        path.display()
    );
    for token in ASSET_FORBIDDEN {
        assert!(!text.contains(token), "{}: contains pi-only token {token:?}", path.display());
    }
    assert_allowed_tokens(path, &text, allowed_tokens);
    text
}


