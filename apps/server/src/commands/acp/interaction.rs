//! rig's question port, translated to ACP requests. Unrecognized answers are empty.

use protocol::{Answer, Asked, Question, Reply};
use serde_json::{Value, json};

use super::rpc;

pub(super) struct Pending {
    pub(super) session: String,
    choices: usize,
    multiple: bool,
}

impl Pending {
    pub(super) fn request(
        session: String,
        id: u64,
        asked: Asked,
        call: Option<&str>,
    ) -> Option<(Self, Value)> {
        let (choices, multiple, method, mut params) = match asked {
            Asked::Question { question, .. } => (
                question.choices.len(),
                question.multiple,
                "elicitation/create",
                form(&session, question),
            ),
            Asked::Choose { .. }
            | Asked::ChooseAdjustable { .. }
            | Asked::Scale { .. }
            | Asked::Line { .. } => {
                return None;
            }
        };
        if let Some(call) = call {
            params["toolCallId"] = json!(call);
        }
        let request = rpc::request(&json!(wire_id(id)), method, &params);
        Some((
            Self {
                session,
                choices,
                multiple,
            },
            request,
        ))
    }

    pub(super) fn answer(&self, result: &Value) -> Reply {
        Reply::Question(answer_form(result, self.choices, self.multiple))
    }
}

pub(super) fn wire_id(id: u64) -> String {
    format!("rig-question-{id}")
}

pub(super) fn ui_id(id: &Value) -> Option<u64> {
    let id = id.as_str()?;
    let parsed = id.strip_prefix("rig-question-")?.parse().ok()?;
    (wire_id(parsed) == id).then_some(parsed)
}

fn form(session: &str, question: Question) -> Value {
    let Question {
        id: _,
        header,
        text,
        choices,
        multiple,
    } = question;
    let mut properties = json!({"note":{"type":"string","title":"Your own words"}});
    if !choices.is_empty() {
        let entries: Vec<_> = choices.into_iter().enumerate().map(|(at, choice)| {
            let description = [choice.description, choice.preview].join("\n\n");
            json!({"const":at.to_string(),"title":choice.label,"description":description.trim()})
        }).collect();
        properties["choice"] = if multiple {
            json!({"type":"array","title":"Choices","items":{"anyOf":entries}})
        } else {
            json!({"type":"string","title":"Choice","oneOf":entries})
        };
    }
    let mut schema = json!({"type":"object","properties":properties});
    if !header.is_empty() {
        schema["title"] = json!(header);
    }
    json!({"sessionId":session,"mode":"form","message":text,"requestedSchema":schema})
}

fn answer_form(result: &Value, choices: usize, multiple: bool) -> Option<Answer> {
    if result["action"] != "accept" {
        return None;
    }
    let content = result.get("content")?.as_object()?;
    let choice = |index: &Value| {
        let index = index.as_str()?.parse::<usize>().ok()?;
        (index < choices).then_some(index)
    };
    let choices = match content.get("choice") {
        None => vec![],
        Some(indices) if multiple => indices
            .as_array()?
            .iter()
            .map(choice)
            .collect::<Option<Vec<_>>>()?,
        Some(index) => vec![choice(index)?],
    };
    let note = match content.get("note") {
        Some(note) => Some(note.as_str()?.to_string()),
        None => None,
    };
    Some(Answer { choices, note })
}
