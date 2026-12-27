//! How fast a reply goes: its prompt read, then its words written. Tokens and the time they took,
//! never a speed alone, so speeds are summed as they should be: all the tokens over all the time.

use serde::{Deserialize, Serialize};

/// The least a speed is told from: before that much it is noise.
const TOLD: Rate = Rate {
    tokens: 3,
    millis: 500,
};

/// Tokens, and the time they took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rate {
    pub tokens: u64,
    pub millis: u64,
}

impl Rate {
    pub fn add(&mut self, more: Self) {
        self.tokens += more.tokens;
        self.millis += more.millis;
    }

    /// Tokens a second, once there is enough of them to say it.
    #[must_use]
    pub fn per_second(self) -> Option<f64> {
        let enough = self.tokens >= TOLD.tokens && self.millis >= TOLD.millis;
        enough.then_some(self.tokens as f64 * 1000.0 / self.millis as f64)
    }

    /// Whether nothing of it is known: what a session's file leaves out.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// How far a reply is, and how fast it goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pace {
    /// The prompt's tokens, those the host's cache held among them; 0 where the host does not say.
    pub prompt: u64,
    pub cached: u64,
    /// What of the prompt was read so far, beside what the cache held.
    pub reading: Rate,
    /// What of the reply was written so far.
    pub writing: Rate,
    /// How long after it was asked for its first word, thought or call came; 0 until the reply is
    /// whole.
    pub first_ms: u64,
}

#[cfg(test)]
#[path = "pace_tests.rs"]
mod tests;
