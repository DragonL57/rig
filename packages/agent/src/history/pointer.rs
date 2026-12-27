//! What is left in place of an output or an argument put away: how long it was, and how to have it
//! again.

use super::worth;

/// What every pointer says, so an elision is told apart.
pub(crate) const MARKER: &str = "elided to save context";

/// The pointer left in place of an output of `chars` characters, which `read` reads again.
pub(crate) fn pointer(chars: usize, read: Option<&str>) -> String {
    match read {
        Some(read) => format!(
            "[output {MARKER}: {chars} characters. {read} reads it as it was; for what is there \
             now, call the tool again]"
        ),
        None => format!(
            "[output {MARKER}: {chars} characters. Call the tool again if you still need it; if the \
             file changed since, read it again rather than relying on what was here]"
        ),
    }
}

/// The pointer left in place of an argument of `chars` characters.
pub(crate) fn argument(chars: usize, read: Option<&str>) -> String {
    let read = read.map_or_else(String::new, |read| format!("; {read}"));
    format!("[{MARKER}: {chars} characters{read}]")
}

/// Whether `text` is a pointer, not what it points at: it has gone already.
pub(crate) fn is_pointer(text: &str) -> bool {
    let after = text.strip_prefix('[').unwrap_or_default();
    let after = after.strip_prefix("output ").unwrap_or(after);
    after.starts_with(MARKER) && !worth(text)
}
