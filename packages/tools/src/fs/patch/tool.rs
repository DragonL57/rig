//! `apply_patch`: the files changed by a patch, `*** Begin Patch` … `*** End Patch`. It is
//! offered to the model as free text, held to the patch's grammar where the provider takes one,
//! so a patch comes with nothing escaped. A patch says the lines it changes with the lines around
//! them, and fails loudly when the model's picture of the file is stale, so the model reads again
//! instead of changing the wrong place.

use contracts::gate::Gate;
use contracts::tool::{Input, Salvaged, Tool, ToolError, ToolOutput, ToolSpec};
use serde_json::Value;

use super::NAME;
use crate::workspace::Workspace;

const DESCRIPTION: &str = include_str!("told.md").trim_ascii_end();

/// The patch's grammar, as the model's provider holds it to.
const GRAMMAR: &str = include_str!("patch.lark");

pub struct PatchTool<'a> {
    pub workspace: &'a Workspace,
    pub gate: &'a dyn Gate,
}

impl Tool for PatchTool<'_> {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: NAME.into(),
            description: DESCRIPTION.into(),
            input: Input::Text(GRAMMAR.into()),
        }
    }

    fn brief(&self) -> ToolSpec {
        ToolSpec {
            description: include_str!("brief.md").trim_ascii_end().into(),
            ..self.spec()
        }
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        // The agent refuses other arguments first (their shape is the spec's); a caller that
        // does not still writes nothing.
        let Some(patch) = arguments.as_str() else {
            return Err(ToolError::Failed(
                "apply_patch takes a patch as text, not JSON".into(),
            ));
        };
        super::run(self.workspace, self.gate, patch)
    }

    fn salvage(&self, cut: &Value) -> Option<Result<Salvaged, ToolError>> {
        Some(super::cut::salvage(cut.as_str()?))
    }
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tests;
