//! How large the parts of a conversation are, in tokens as they are estimated, and what is worth
//! putting away.

use contracts::chat::Message;
use contracts::tool::{Image, Media, ToolSpec};
use serde_json::Value;

/// Bytes below which nothing is worth eliding.
const MIN_BYTES: usize = 400;
/// The pixels of a picture to a token, as the hosts count one, and what a document counts for: no one
/// says before it is read, and one counted for too much would have the rest elided.
const PIXELS: u64 = 750;
const PDF: u64 = 3_000;

/// Whether a text is worth eliding. A pointer is far shorter than this, so it never is: an
/// output that only quotes the marker is elided as any other.
pub(crate) fn worth(text: &str) -> bool {
    text.len() >= MIN_BYTES
}

/// Whether a call's arguments hold a text worth eliding: a value of its object, or the text
/// itself for a text tool.
pub(super) fn large(arguments: &Value) -> bool {
    arguments.as_object().map_or_else(
        || arguments.as_str().is_some_and(worth),
        |map| map.values().any(|v| v.as_str().is_some_and(worth)),
    )
}

/// A size held to a limit, in whole tokens: rounded up, so that part of a token counts as one
/// and what is compared with the limit is never smaller than what is sent.
pub(crate) fn held(tokens: f64) -> u64 {
    whole(tokens.ceil())
}

/// An estimate in whole tokens.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "`as` saturates and drops the fraction: whole tokens are meant, and none below zero"
)]
pub(crate) fn whole(tokens: f64) -> u64 {
    tokens as u64
}

/// A message's tokens, estimated: four bytes of its text to a token, what its turn carried back
/// with it (a model's reasoning, sent with every request of the task, and counted by the model).
/// Only the model's own is ever there (`Conversation::for_model`): another's is never sent.
pub(crate) fn tokens(message: &Message) -> u64 {
    let bytes = match message {
        Message::System(text) | Message::User(text) => text.len(),
        Message::Assistant {
            text,
            calls,
            carried,
        } => {
            let arguments: usize = calls.iter().map(|c| c.arguments.to_string().len()).sum();
            let kept: usize = carried.iter().map(|kept| kept.to_string().len()).sum();
            text.as_deref().map_or(0, str::len) + arguments + kept
        }
        Message::ToolResult { content, seen, .. } => {
            let seen = seen.iter().map(|it| match &it.media {
                Media::Picture(image) => pixels(image),
                Media::Pdf(_) => PDF,
            });
            return content.len() as u64 / 4 + 1 + seen.sum::<u64>();
        }
        Message::Image { image, .. } => return pixels(image),
    };
    bytes as u64 / 4 + 1
}

/// What a picture counts for, in tokens.
fn pixels(image: &Image) -> u64 {
    u64::from(image.width) * u64::from(image.height) / PIXELS
}

/// The tool specs' tokens, estimated as a message's are.
pub(crate) fn specs(specs: &[ToolSpec]) -> u64 {
    let size = |spec: &ToolSpec| {
        spec.name.len() + spec.description.len() + spec.input.schema().to_string().len()
    };
    specs.iter().map(|spec| size(spec) as u64 / 4).sum()
}
