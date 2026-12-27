//! The agent's tool protocol: a tool says what it is for and what arguments it takes, and turns a
//! call into text for the model. A tool knows nothing of the agent or the model that calls it.

use serde_json::{Map, Value, json};

/// How a tool is offered to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    /// What it does and how to use it well: all the model knows of the tool's world.
    pub description: String,
    /// What a call to it carries.
    pub input: Input,
}

/// What a tool takes. A call's `ToolCall::arguments` has the shape its input says: an object for
/// `Json`, a string (the text, as the model wrote it) for `Text`.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// Arguments, as a JSON Schema object: every tool but a text one.
    Json(Value),
    /// Free text (a patch), with nothing to escape, in the Lark grammar given. A provider that
    /// takes such tools offers it so, holding the model to the grammar; any other offers a
    /// function with one string argument, `input`.
    Text(String),
}

/// The one argument of a text tool offered as a function: the name models learnt a patch's under.
/// Offered as `source`, 13 patches of 390 still came as `input`, refused and written again.
const TEXT_ARGUMENT: &str = "input";

impl Input {
    /// Arguments as a file beside a tool's code has them, a JSON Schema object, with the properties
    /// of `more`, another's, over its own.
    pub fn stated(schema: &str, more: Option<&str>) -> Self {
        let mut schema: Value = serde_json::from_str(schema).unwrap_or_default();
        let more: Option<Map<_, _>> = more.and_then(|more| serde_json::from_str(more).ok());
        if let Some(properties) = schema["properties"].as_object_mut() {
            properties.extend(more.unwrap_or_default());
        }
        Self::Json(schema)
    }

    /// The JSON Schema of the function that stands for this input.
    pub fn schema(&self) -> Value {
        match self {
            Self::Json(schema) => schema.clone(),
            Self::Text(_) => json!({
                "type": "object",
                "properties": {TEXT_ARGUMENT: {"type": "string", "description": "The text, as it is."}},
                "required": [TEXT_ARGUMENT],
                "additionalProperties": false,
            }),
        }
    }

    /// The arguments of a function call as a call to the tool: a text tool's text taken out of
    /// its argument, whatever else the model wrote beside it (a `description`, as another tool
    /// takes one: the text is whole, and refusing it costs the model writing it again), or out of
    /// the one string it wrote under another name. What is not that shape stays as it is, for the
    /// tool to refuse.
    #[must_use]
    pub fn from_function(&self, arguments: Value) -> Value {
        let text = match (self, &arguments) {
            (Self::Text(_), Value::Object(map)) => map.get(TEXT_ARGUMENT).or_else(|| {
                let mut values = map.values();
                values.next().filter(|_| values.next().is_none())
            }),
            _ => None,
        };
        match text {
            Some(text @ Value::String(_)) => text.clone(),
            _ => arguments,
        }
    }

    /// A call's arguments as the function that stands for the tool takes them. What is no object
    /// (a call that was refused, or cut off) goes as an empty one: a host reads every call of the
    /// conversation again, and refuses it whole for one that is none.
    pub fn to_function(&self, arguments: &Value) -> Value {
        match (self, arguments) {
            (Self::Text(_), Value::String(text)) => json!({TEXT_ARGUMENT: text}),
            (_, Value::Object(_)) => arguments.clone(),
            _ => json!({}),
        }
    }

    /// Whether `arguments` have the shape this input takes.
    pub fn accepts(&self, arguments: &Value) -> bool {
        match self {
            Self::Json(_) => arguments.is_object(),
            Self::Text(_) => arguments.is_string(),
        }
    }
}

/// The arguments of an earlier call of `name`'s as a function's, for a request that offers `tools`:
/// as the tool takes them ([`Input::to_function`]), and for one not offered now, as they are when
/// they are an object, else an empty one.
#[must_use]
pub fn sent_back(tools: &[ToolSpec], name: &str, arguments: &Value) -> Value {
    match tools.iter().find(|spec| spec.name == name) {
        Some(spec) => spec.input.to_function(arguments),
        None if arguments.is_object() => arguments.clone(),
        None => json!({}),
    }
}

/// What a call did: what the model reads and sees, and what only the person does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolOutput {
    /// What happened: kept for the rest of the conversation.
    pub report: String,
    /// What only the person reads (an edit's diff): never sent to the model, and not kept.
    pub shown: String,
    /// What the report speaks of that a model sees and does not read, in the report's order (B13).
    pub seen: Vec<Seen>,
}

impl ToolOutput {
    /// `report` for the model, and `shown` for the person in its place.
    pub fn showing(report: String, shown: impl Into<String>) -> Self {
        let shown = shown.into();
        Self {
            report,
            shown,
            ..Self::default()
        }
    }
}

/// A report alone: most calls show the person nothing more.
impl From<String> for ToolOutput {
    fn from(report: String) -> Self {
        Self {
            report,
            ..Self::default()
        }
    }
}

/// What of a call the output limit cut off is whole (B7), made a call of its own: run as any call
/// is, the hooks and the gate shown these arguments, and its result told where the cut fell.
#[derive(Debug, Clone, PartialEq)]
pub struct Salvaged {
    pub arguments: Value,
    /// Where the cut fell and what was left: said after the result. Empty for a call the cut
    /// fell after the end of.
    pub cut: String,
}

/// Something of a call's that the model sees: what the words beside it call it, and itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub name: String,
    pub media: Media,
}

/// What a model takes beside text.
#[derive(Debug, Clone, PartialEq)]
pub enum Media {
    Picture(Image),
    /// A PDF, in base64.
    Pdf(String),
}

impl Media {
    /// Its file's bytes, in base64.
    #[must_use]
    pub fn data(&self) -> &str {
        match self {
            Self::Picture(image) => &image.data,
            Self::Pdf(data) => data,
        }
    }
}

/// An encoded picture, as a model reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// `image/jpeg`, `image/png`.
    pub media_type: String,
    /// The encoded bytes, in base64.
    pub data: String,
    /// In pixels.
    pub width: u32,
    pub height: u32,
}

/// Why a call did nothing useful.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolError {
    /// The call failed, but another call can do better (wrong arguments, a refused patch): the
    /// model reads why.
    Failed(String),
    /// As [`ToolError::Failed`], and the model sees why too: a screen as it was then (B13).
    Pictured(String, Vec<Seen>),
    /// Nothing will work now (what the tool depends on is unreachable): the run ends.
    Fatal(String),
}

impl ToolError {
    /// It, with `change` made to what the model reads of why.
    #[must_use]
    pub fn told(self, change: impl FnOnce(&str) -> String) -> Self {
        match self {
            Self::Failed(why) => Self::Failed(change(&why)),
            Self::Pictured(why, seen) => Self::Pictured(change(&why), seen),
            Self::Fatal(why) => Self::Fatal(why),
        }
    }
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(message) | Self::Pictured(message, _) | Self::Fatal(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for ToolError {}

pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    /// The same in few words, for a model that reads slowly and minds little at a time.
    fn brief(&self) -> ToolSpec {
        self.spec()
    }
    /// Do what `arguments` ask and say what happened.
    fn call(&self, arguments: &Value) -> Result<ToolOutput, ToolError>;
    /// Whether its calls may run at the same time as other such calls of one turn: they change
    /// nothing another call of the turn reads (reading, searching, commands). A call that is not
    /// runs alone, in its turn's order.
    fn parallel(&self) -> bool {
        false
    }
    /// A call the output limit cut off: the call of what of it is whole, run as any call is
    /// (`Ok`), or why none of it is, told the model with nothing run (`Err`). `None` for a tool
    /// that cannot tell: its cut calls are never run, as a cut command may be missing its end
    /// (B7).
    fn salvage(&self, _cut: &Value) -> Option<Result<Salvaged, ToolError>> {
        None
    }
}

#[cfg(test)]
#[path = "tool_tests.rs"]
mod tests;
