//! The names met in what went out of a conversation: paths, symbols, hashes, addresses, numbers.
//! They are what a model lacks most once its outputs are gone, and a summary, its own too, drops
//! most of them; a few thousand tokens of names hold as many of those it goes on to use as ten times
//! as much of old commands and small outputs does (92 long conversations, 2026-12-27).

use std::collections::{HashMap, HashSet};

/// The characters a name has: under five it says nothing by itself, past 160 it is a blob.
const SHORTEST: usize = 5;
const LONGEST: usize = 160;
/// The most names kept: past it the half worth least goes.
const MOST: usize = 8_000;
/// What a name's last use counts for beside how often it was used, in tenths: one met long ago is
/// worth a quarter of one met just now.
const EVER: usize = 3;

/// The names of one text that each count in full: of a text with more of them (a log, a listing), each
/// counts for less, so that no one text fills the list.
const FEW: usize = 40;
/// What a name counts for in one text, of so many points that a share of them is still a number.
const POINTS: usize = 1_000;

/// Each name with how much it was used, in points, and the place of the message it was last met in.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names(HashMap<String, (usize, usize)>);

impl Names {
    /// The names of `text`, said at `place`, each counted `times`.
    pub(crate) fn meet(&mut self, text: &str, place: usize, times: usize) {
        let found: Vec<&str> = names(text).collect();
        let each = times * POINTS * FEW / found.len().max(FEW);
        for name in found {
            // Looked up as it is first: most were met before.
            let met = match self.0.get_mut(name) {
                Some(met) => met,
                None => self.0.entry(name.to_string()).or_default(),
            };
            met.0 += each;
            met.1 = met.1.max(place);
        }
        if self.0.len() > MOST {
            let mut kept = self.ranked(place);
            kept.truncate(MOST / 2);
            let kept: HashSet<String> = kept.into_iter().map(str::to_string).collect();
            self.0.retain(|name, _| kept.contains(name));
        }
    }

    /// The names worth most `now` that are not `held`, in at most `most` tokens.
    pub(crate) fn told(&self, held: &HashSet<&str>, now: usize, most: u64) -> String {
        let mut told = String::new();
        let room = usize::try_from(most * 4).unwrap_or(usize::MAX);
        for name in self.ranked(now) {
            if held.contains(name) {
                continue;
            }
            if told.len() + name.len() + 2 > room {
                break;
            }
            // A path is often met whole and in part: the longer says both.
            if told.contains(name) {
                continue;
            }
            if !told.is_empty() {
                told.push_str(", ");
            }
            told.push_str(name);
        }
        told
    }

    /// The names, the one worth most first: used often, and lately.
    fn ranked(&self, now: usize) -> Vec<&str> {
        let worth = |(times, last): (usize, usize)| times * (EVER * now.max(1) + 10 * last);
        let mut ranked: Vec<(&str, usize)> = (self.0.iter())
            .map(|(name, met)| (name.as_str(), worth(*met)))
            .collect();
        // By name where two are worth as much: the same conversation says the same.
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        ranked.into_iter().map(|(name, _)| name).collect()
    }
}

/// The names in `text`, in its order.
pub(crate) fn names(text: &str) -> impl Iterator<Item = &str> {
    // Each word with what parts it from the next: a bracket after it makes it a call.
    text.split_inclusive(parts).filter_map(|word| {
        let bare = word.trim_end_matches(parts);
        let called = word.len() > bare.len() && word.ends_with('(');
        let name = trimmed(bare);
        is_name(name, called).then_some(name)
    })
}

/// Whether `c` parts one word from the next.
fn parts(c: char) -> bool {
    c.is_whitespace() || "\"'`()[]{}<>,;|\\".contains(c)
}

/// `word` without what closes a sentence or marks a word, and a file without the number of a line in
/// it; the slash a path opens with stays.
fn trimmed(word: &str) -> &str {
    let word = word.trim_end_matches(|c: char| ".:!?*=-+/&#$".contains(c));
    let mut word = word.trim_start_matches(|c: char| "*:=+&#!?$".contains(c));
    while let Some((file, line)) = word.rsplit_once(':')
        && file.contains(['/', '.'])
        && line.bytes().all(|b| b.is_ascii_digit())
        && !file.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        word = file;
    }
    word
}

/// Whether `word` names something of this work: a path, an address, a file, a symbol, a hash, a
/// setting, a long number. A plain word does not, and neither does what every program holds: a
/// method (`called`, or after a dot), an assignment, an option, a file's mode, a date.
fn is_name(word: &str, called: bool) -> bool {
    if !(SHORTEST..=LONGEST).contains(&word.len()) {
        return false;
    }
    let has = |of: fn(&u8) -> bool| word.bytes().any(|b| of(&b));
    let digit = has(u8::is_ascii_digit);
    if !word.chars().any(char::is_alphabetic) {
        // A number, or an address: no date, no time of day.
        let dots = word.bytes().filter(|b| *b == b'.').count();
        return word.bytes().all(|b| b.is_ascii_digit()) || dots == 3 && !word.contains('-');
    }
    if word.starts_with('-') {
        return false;
    }
    if let Some((set, _)) = word.split_once('=').filter(|_| !word.contains("://")) {
        // What an environment sets, not what a line of code does.
        return !set.bytes().any(|b| b.is_ascii_lowercase() || b == b'.');
    }
    if word.contains('/') || word.contains('@') {
        return true;
    }
    if word.contains('.') {
        return !called && !word.starts_with('.');
    }
    let humped = (word.as_bytes().windows(2))
        .any(|pair| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase());
    word.contains('_') || digit || humped
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
