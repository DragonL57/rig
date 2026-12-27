//! A conversation summed up (C10): its own model writes, in one request that begins as its last one
//! did so the cache holds it (C4), what all but the latest steps came to, and that stands in their
//! place. It is a note from the model to itself: of the ways to word it tried on real repairs, the
//! one that lets most of them be finished.

use super::{Frame, Teller, Told};
use crate::conversation::Conversation;

/// The question, `{words}` in it the most the answer may take.
const QUESTION: &str = include_str!("summary.md");
/// The words of a summary, at most and at the least that says anything; between them, one for each
/// `TOKENS` of the ceiling: on a small window the summary must not take the room it is to free.
const MOST_WORDS: u64 = 900;
const FEWEST_WORDS: u64 = 150;
const TOKENS: u64 = 40;
/// Characters under which an answer sums up nothing: a refusal, an `ok`, the answer to what waited.
const SHORTEST: usize = 200;
/// The tokens a word of it may take, as they are estimated: one asked for so many words may write
/// more of them, and past this its middle is cut.
const WORD: u64 = 4;

/// Said after the question where the first answer was none: a model may answer what waited above it
/// instead, or call a tool.
const AGAIN: &str = "\n\nYou have replied to this once already, and not with the note. Write the note \
                     itself now, as text.";

/// The words a summary may take, of a conversation kept under `ceiling`.
pub(super) fn words(ceiling: u64) -> u64 {
    (ceiling / TOKENS).clamp(FEWEST_WORDS, MOST_WORDS)
}

/// Sum up what comes before the frame's tail, in at most `words` words of `model`'s: how many calls
/// went with it. None where there is nothing to sum up, or no note came.
pub(super) fn run(
    conversation: &mut Conversation,
    frame: &Frame,
    model: &dyn Teller,
    words: u64,
) -> usize {
    if !conversation.placed().worked_before(frame.tail) {
        return 0;
    }
    let question = QUESTION.trim_end().replace("{words}", &words.to_string());
    for question in [question.clone(), format!("{question}{AGAIN}")] {
        match conversation.aside(question, |asked| model.tell(asked)) {
            Told::Words(note) if note.trim().len() >= SHORTEST => {
                let note = (note.as_str(), words * WORD);
                return conversation.sum_up(frame.tail, note, &frame.kept, frame.desk);
            }
            Told::Words(_) | Told::Nothing => {}
            Told::Unreached => return 0,
        }
    }
    0
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
