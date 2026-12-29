//! What the model knows of web_search (L5, C7).

use contracts::tool::{Input, ToolSpec};

use super::NAME;

pub(super) fn of() -> ToolSpec {
    ToolSpec {
        name: NAME.to_owned(),
        description: include_str!("told.md").to_owned(),
        input: Input::stated(include_str!("arguments.json"), None),
    }
}
