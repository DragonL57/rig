//! How much a model is told (K10): in full, or the lean way, for one that reads a few hundred
//! tokens a second and minds little at a time: the short rules, and the tools for files and
//! commands in few words. Decided here alone, as a conversation begins; whoever acts on it reads
//! the agent's [`Rules`] and asks nothing of the model.

use agent::agent::Rules;
use clap::ValueEnum;
use contracts::tool::{Salvaged, Tool, ToolError, ToolOutput, ToolSpec};
use serde_json::Value;

/// When a model is asked the lean way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum When {
    /// Where it runs on this machine.
    Auto,
    Always,
    Never,
}

impl When {
    /// As `lean` has it in the settings; `Auto` with nothing there, or a word that is none.
    fn set() -> Self {
        let settings = crate::settings::now();
        let Some(setting) = settings.get("lean") else {
            return Self::Auto;
        };
        let named = setting.as_str().and_then(|n| Self::from_str(n, true).ok());
        named.unwrap_or_else(|| {
            log::warn!("settings: `lean` is {setting}, not auto, always or never: taken as auto");
            Self::Auto
        })
    }
}

/// How a conversation that begins is asked: as the command line's `flag` says, else the settings;
/// `here`: whether its model runs on this machine.
pub(crate) fn rules(flag: Option<When>, here: impl FnOnce() -> bool) -> Rules {
    let lean = match flag.unwrap_or_else(When::set) {
        When::Auto => here(),
        When::Always => true,
        When::Never => false,
    };
    if lean { Rules::Lean } else { Rules::Full }
}

/// A tool told in few words: what it does is the same.
pub(crate) struct Brief<'a>(pub &'a dyn Tool);

impl Tool for Brief<'_> {
    fn spec(&self) -> ToolSpec {
        self.0.brief()
    }

    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError> {
        self.0.call(arguments)
    }

    fn parallel(&self) -> bool {
        self.0.parallel()
    }

    fn salvage(&self, cut: &Value) -> Option<Result<Salvaged, ToolError>> {
        self.0.salvage(cut)
    }
}
