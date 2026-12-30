//! A measure of progress that should go down: the number of failures or open items a check
//! reports, and the two kinds of stagnation it detects (replan, then ask a person).

/// Three checks with the same number means the current approach is not moving.
const SAME: usize = 3;
/// How many stagnation episodes before the task hands the problem to a person.
const ROUNDS: usize = 2;

/// What a sequence of checks came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stagnation {
    None,
    /// Go back to planning, keeping what was learned. Carries the stuck number.
    Replan(u64),
    /// Two rounds stalled: ask the person and wait. Carries the stuck number.
    AwaitPerson(u64),
}

/// The last measured number, how many checks in a row held it, and how many rounds stalled.
#[derive(Default)]
pub(super) struct Progress {
    last: Option<u64>,
    same: usize,
    rounds: usize,
}

impl Progress {
    /// Take one check's report and say whether progress stalled. A report with no number breaks
    /// the streak: its own check says nothing about the count.
    pub(super) fn observe(&mut self, report: &str) -> Stagnation {
        let Some(now) = number(report) else {
            self.same = 0;
            return Stagnation::None;
        };
        self.same = match self.last {
            Some(before) if before == now => self.same + 1,
            _ => 1,
        };
        self.last = Some(now);
        if self.same != SAME {
            return Stagnation::None;
        }
        // One episode per streak; the next three checks begin a new streak.
        self.same = 0;
        self.rounds += 1;
        match self.rounds >= ROUNDS {
            true => Stagnation::AwaitPerson(now),
            false => Stagnation::Replan(now),
        }
    }
}

/// The progress number in a check's report: `<n> failing`, `<n> failed`, `<n> failures`,
/// `<n> remaining`, `<n> open`, `<n> missing`, or `progress=<n>` / `progress: <n>`. The same
/// measure is whatever the job's check prints; no task-specific wording is built in (C7).
pub(super) fn number(report: &str) -> Option<u64> {
    // Punctuation around a word (`12 failing,`, `5 tests failed.`) is not part of the measure.
    let words: Vec<&str> = report
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '=' && c != ':')
        .filter(|word| !word.is_empty())
        .collect();
    for (at, word) in words.iter().enumerate() {
        if let Some(value) = word
            .strip_prefix("progress=")
            .or_else(|| word.strip_prefix("progress:"))
            && let Ok(n) = value.parse::<u64>()
        {
            return Some(n);
        }
        if (*word == "progress" || *word == "progress:")
            && let Some(n) = words
                .get(at + 1)
                .and_then(|value| value.parse::<u64>().ok())
        {
            return Some(n);
        }
        if let Ok(n) = word.parse::<u64>() {
            let next = words
                .get(at + 1)
                .copied()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let after = words
                .get(at + 2)
                .copied()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let measured = is_measure(&next)
                || (matches!(
                    next.as_str(),
                    "test" | "tests" | "check" | "checks" | "item" | "items"
                ) && is_measure(&after));
            if measured {
                return Some(n);
            }
        }
    }
    None
}

fn is_measure(word: &str) -> bool {
    matches!(
        word,
        "failing" | "failed" | "failure" | "failures" | "remaining" | "open" | "missing"
    )
}
