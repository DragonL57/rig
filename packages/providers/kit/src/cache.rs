//! The prompt cache's name, for a host that keeps or routes its cache by one (OpenAI's
//! `prompt_cache_key`, OpenRouter's `session_id`): a hash of the rules, which every session opens
//! with, so each goes to where what they share is cached (C4).

use std::hash::{DefaultHasher, Hash, Hasher};

/// `rig-` and a hash of `parts` in order: the same parts give the same key in every process.
pub fn key<S: AsRef<str>>(parts: impl IntoIterator<Item = S>) -> String {
    let mut hasher = DefaultHasher::new();
    for part in parts {
        part.as_ref().hash(&mut hasher);
    }
    format!("rig-{:016x}", hasher.finish())
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
