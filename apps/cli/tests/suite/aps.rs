//! Agent Plugins conformance: rig as a client of the Agent Plugins Specification 1.1.0
//! (`agentplugins/agent-plugins-spec`, commit 01193ad), black-box through the binary
//! (ARCHITECTURE.md G1-G7). Each case is named after the section it checks and quotes the text
//! it holds rig to; the cases of one feature share a file. Plugins are written by the cases into
//! the lab's folder and given with `--plugin-dir` or the person's settings; hook handlers and MCP
//! servers are scripts that record what they were given (`kit`).
//!
//! `scripts/aps-score.sh` runs these cases alone and prints the score.

pub(super) mod kit;
mod lane;

mod discovery;
mod hook_runs;
mod hooks_config;
mod lanes;
mod manifest;
mod mcp;
mod perf;
mod post_tool;
mod pre_tool;
mod program;
mod prompt_submit;
mod session_start;
mod skills;
mod stop;
