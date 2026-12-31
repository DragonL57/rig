//! What the model knows of the Exa tools (L5, C7).

use contracts::tool::{Input, ToolSpec};

pub(super) fn of(name: &str, told: &str, arguments: &str) -> ToolSpec {
    ToolSpec {
        name: name.to_owned(),
        description: told.to_owned(),
        input: Input::stated(arguments, None),
    }
}
