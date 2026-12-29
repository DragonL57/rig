//! rig's approval and question ports, translated to ACP requests. Unrecognized answers deny.

use protocol::{Answer, Approval, Asked, Question, Reply};
use serde_json::{Value, json};

use super::rpc;
use super::wire::Version;
use crate::printable::printable;

const ALLOW: &str = "allow-once";
const ALWAYS: &str = "allow-always";
const REJECT: &str = "reject-once";

pub(super) struct Pending {
    pub(super) session: String,
    pub(super) proxy: Option<String>,
    kind: Kind,
}

enum Kind {
    Permission,
    Form { choices: usize, multiple: bool },
}

impl Pending {
    pub(super) fn request(
        session: String,
        id: u64,
        asked: Asked,
        call: Option<&str>,
        version: Version,
    ) -> Option<(Self, Value)> {
        let mut proxy = None;
        let (kind, method, mut params) = match asked {
            Asked::Approve {
                tool,
                summary,
                again,
            } => {
                // What the person approves is what runs: nothing in it may redraw it.
                let summary = printable(&summary);
                let always = format!("Allow, and don't ask again for {}", printable(&again));
                let options = json!([
                    {"optionId":ALLOW,"name":"Allow once","kind":"allow_once"},
                    {"optionId":ALWAYS,"name":always,"kind":"allow_always"},
                    {"optionId":REJECT,"name":"Reject","kind":"reject_once"}
                ]);
                let params = match version {
                    Version::V1 => {
                        // V1 requires a tool call even for a gate with no matching lane event.
                        proxy = call.is_none().then(|| format!("permission-{id}"));
                        json!({"sessionId":session,"options":options,"toolCall":{
                            "toolCallId":call.or(proxy.as_deref()),"title":summary,"status":"pending"}})
                    }
                    Version::V2 => json!({"sessionId":session,"options":options,
                        "title":format!("Allow {tool}?"),"description":summary}),
                };
                (Kind::Permission, "session/request_permission", params)
            }
            Asked::Question { question, .. } => {
                let kind = Kind::Form {
                    choices: question.choices.len(),
                    multiple: question.multiple,
                };
                (kind, "elicitation/create", form(&session, question))
            }
            Asked::Choose { .. }
            | Asked::ChooseAdjustable { .. }
            | Asked::Scale { .. }
            | Asked::Line { .. } => {
                return None;
            }
        };
        if let Some(call) = call {
            match (&kind, version) {
                (Kind::Permission, Version::V2) => {
                    params["subject"] = json!({"type":"tool_call","toolCall":{"toolCallId":call}});
                }
                (Kind::Permission, Version::V1) => {}
                (Kind::Form { .. }, _) => params["toolCallId"] = json!(call),
            }
        }
        let request = rpc::request(&json!(wire_id(id)), method, &params);
        Some((
            Self {
                session,
                proxy,
                kind,
            },
            request,
        ))
    }

    pub(super) fn answer(&self, result: &Value) -> Reply {
        match self.kind {
            Kind::Permission => {
                let outcome = &result["outcome"];
                let selected = outcome["optionId"].as_str();
                Reply::Approval(
                    match selected.filter(|_| outcome["outcome"] == "selected") {
                        Some(ALLOW) => Approval::Yes,
                        Some(ALWAYS) => Approval::Always,
                        Some(_) | None => Approval::No(None),
                    },
                )
            }
            Kind::Form { choices, multiple } => {
                Reply::Question(answer_form(result, choices, multiple))
            }
        }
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
