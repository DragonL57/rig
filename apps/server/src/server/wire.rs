//! What crosses to the interface, made from what the server knows: each domain value as its
//! wire form (`protocol`), in one place, so the interface never sees a contract, a tool or the
//! session store.

use contracts::pace::Pace;
use contracts::tool::{Media, Seen, ToolError, ToolOutput};

/// How a call ended, as the interface shows it: a refusal of the person's is not a failure.
pub(crate) fn outcome(outcome: &Result<ToolOutput, ToolError>) -> protocol::Outcome {
    match outcome {
        Ok(output) => protocol::Outcome::Done {
            report: output.report.clone(),
            shown: output.shown.clone(),
            pictures: pictures(&output.seen),
        },
        // One the run ends on failed as any other, which the task's end says more of.
        Err(error) => protocol::Outcome::Failed {
            declined: matches!(error, ToolError::Failed(why) if why.contains(crate::gate::DECLINED)),
            why: error.to_string(),
            pictures: match error {
                ToolError::Pictured(_, seen) => pictures(seen),
                ToolError::Failed(_) | ToolError::Fatal(_) => vec![],
            },
        },
    }
}

/// How far a reply is: its prompt read until its first token is written.
pub(crate) fn pace(pace: Pace) -> protocol::Pace {
    match pace.writing.tokens {
        0 => protocol::Pace::Reading {
            prompt: pace.prompt,
            read: pace.cached + pace.reading.tokens,
            speed: pace.reading.per_second(),
        },
        _ => protocol::Pace::Writing {
            speed: pace.writing.per_second(),
        },
    }
}

/// The pictures among what a call gave the model to see.
fn pictures(seen: &[Seen]) -> Vec<protocol::Picture> {
    let picture = |it: &Seen| match &it.media {
        Media::Picture(image) => Some(protocol::Picture {
            media_type: image.media_type.clone(),
            data: image.data.clone(),
        }),
        Media::Pdf(_) => None,
    };
    seen.iter().filter_map(picture).collect()
}

/// A task of a session, as the transcript shows it again.
pub(crate) fn turn(turn: &contracts::history::Turn) -> protocol::Turn {
    protocol::Turn {
        goal: shown(&turn.goal),
        answer: turn.answer.clone(),
        status: turn.status.clone(),
    }
}

pub(crate) fn question(question: &contracts::person::Question) -> protocol::Question {
    protocol::Question {
        id: question.id.clone(),
        header: question.header.clone(),
        text: question.text.clone(),
        choices: (question.choices.iter())
            .map(|choice| protocol::Choice {
                label: choice.label.clone(),
                description: choice.description.clone(),
                preview: choice.preview.clone(),
            })
            .collect(),
        multiple: question.multiple,
    }
}

pub(crate) fn answer(answer: protocol::Answer) -> contracts::person::Answer {
    contracts::person::Answer {
        choices: answer.choices,
        note: answer.note,
    }
}

/// A task as the transcript shows it: what came back from the background reads as where it came
/// from (`arrivals::shown`), and `/init` as itself.
pub(crate) fn shown(goal: &str) -> String {
    // `/init` is sent as its instruction, and reads as what the person typed.
    if goal == crate::commands::extras::INIT {
        return "/init".into();
    }
    crate::arrivals::shown(goal).unwrap_or_else(|| goal.to_string())
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
