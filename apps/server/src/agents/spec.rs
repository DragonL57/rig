//! What the model reads of `agents`: its description, its schema, and what it is told once its
//! work has begun.

use contracts::tool::Input;
use serde_json::Value;

pub(crate) const NAME: &str = "agents";

/// Said once in each goal's work, after its first calls (K9). A model that reads it only with the
/// tools writes the pieces one after another all the same: it split 3 runs of 12 so. Asked here how
/// many they are, it split at 24 of 24 such moments, and at none of 36 with one piece or steps in
/// order (DeepSeek V4.1 Flash, 2026-12-25).
pub(super) const ASIDE: &str = include_str!("told/aside.md").trim_ascii_end();

/// What the model reads of `split`, where the person has not turned it off.
const SPLIT: &str = include_str!("told/split.md").trim_ascii_end();

/// What it reads of the agents it starts and goes on with.
const START: &str = include_str!("told/start.md").trim_ascii_end();

/// The sentence in `START` that offers `split`; dropped when the person turned splitting off.
const SPLIT_ONLY: &str = "`split` is offered only after the gate has settled patch and bash, so \
its parts ask you nothing; until then, put independent calls in one reply without splitting.";

const SPLIT_ACTION: &str = "- `split` with `task` (what every part is to do), `parts` (each a \
`name`, its `files`, its `check`, and a `task` of its own only where it needs one) and `then`: \
do them all at the same time.";

const ACTIONS: &str = include_str!("told/actions.md").trim_ascii_end();

/// What the model reads of the tool; `splits`: it may split the work of its own accord.
pub(super) fn description(splits: Splits) -> String {
    match splits {
        Splits::Yes => format!("{SPLIT}\n{START}\nActions:\n{SPLIT_ACTION}\n{ACTIONS}"),
        Splits::No => format!(
            "{}\nActions:\n{ACTIONS}",
            START
                .replace("(`spawn` or `split`)", "(`spawn`)")
                .replace(SPLIT_ONLY, "")
        ),
    }
}

/// Whether the model may split its work of its own accord: it is quicker, and costs more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Splits {
    Yes,
    No,
}

impl Splits {
    /// As `setting` has it, the value of `split` in the person's settings: `false` alone says no.
    pub(crate) fn chosen(setting: Option<&Value>) -> Self {
        match setting {
            Some(Value::Bool(false)) => Self::No,
            Some(_) | None => Self::Yes,
        }
    }
}

/// What it takes: with a split, more than without one.
pub(super) fn arguments(splits: Splits) -> Input {
    let of_split = include_str!("told/arguments-split.json");
    let more = (splits == Splits::Yes).then_some(of_split);
    Input::stated(include_str!("told/arguments.json"), more)
}
