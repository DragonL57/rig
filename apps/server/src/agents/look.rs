//! Which parts of a split to begin (K9). Their checks are all asked at the same time, before any
//! work. A model that has not seen what fails names a part for every module: where some checks fail
//! and others pass, what passes is most likely right as it is. A check cannot tell work it does not
//! see, though, so a copy of the conversation is asked, in one question beside the parts at work,
//! which of these ask for more. They are begun as any part is, and the rest not.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use contracts::chat::{Calling, Chat as _, Ending, Request, Spend, Unread};
use tools::shell::exit_code;

use super::MAX_WORKING;
use super::asked::Part;
use super::child::Stoppable;
use super::kit::{Kit, Tools};
use super::part::PATIENCE_MS;
use super::tool::AgentsTool;
use crate::sync::lock;

/// Who asks, in the record of what was spent.
const ASKS: &str = "split";
/// How long its answer may take: all parts are begun when none has come by then.
const ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// The question which of the parts whose checks pass ask for more, its answer to come.
pub(super) struct Asking {
    comes: Receiver<Answer>,
    /// What they are called.
    pub(super) of: Vec<String>,
    /// Set as it is let go: the request ends with the wait for it.
    over: Arc<AtomicBool>,
}

impl Asking {
    pub(super) fn answer(&self) -> Result<Answer, TryRecvError> {
        self.comes.try_recv()
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
    }
}

/// Those parts, once it is known.
pub(super) struct Answer {
    pub(super) more: Vec<Part>,
    /// What those with nothing to do are called.
    pub(super) right: Vec<String>,
}

impl AgentsTool<'_, '_> {
    /// The parts to begin now, each with what its check said; and the question about those whose
    /// checks pass, where others fail.
    pub(super) fn look(&self, mut parts: Vec<Part>) -> (Vec<Part>, Option<Asking>) {
        let checks = parts.iter().filter(|part| part.check.is_some()).count();
        if checks > 0 {
            let first = format!("Running {} first", crate::output::count(checks, "check"));
            self.kit.output.substep(first);
        }
        let tools = Tools::new(self.kit, self.kit.gate, self.kit.stopped);
        for some in parts.chunks_mut(MAX_WORKING) {
            thread::scope(|scope| {
                for part in some {
                    let Some(check) = part.check.clone() else {
                        continue;
                    };
                    let (tools, first) = (&tools, &mut part.first);
                    let ask = move || *first = Some(tools.own(self.hooks, &check, PATIENCE_MS));
                    // One no thread is left for is asked by its part, as it begins.
                    let named = thread::Builder::new().name("rig-check".into());
                    let _ = named.spawn_scoped(scope, ask);
                }
            });
        }
        let said = |part: &Part| part.first.as_deref().and_then(exit_code);
        let fails = |part: &Part| said(part).is_some_and(|code| code != 0);
        if !parts.iter().any(fails) {
            return (parts, None);
        }
        let (right, mut parts): (Vec<_>, Vec<_>) =
            (parts.into_iter()).partition(|part| said(part) == Some(0));
        if right.is_empty() {
            return (parts, None);
        }
        let of = right.iter().map(Part::called).collect();
        let (answer, comes) = sync_channel(1);
        let (kit, registry, asked) = (self.kit, self.registry, right.clone());
        let over = Arc::new(AtomicBool::new(false));
        let let_go = Arc::clone(&over);
        let named = thread::Builder::new().name("rig-question".into());
        let asking = named.spawn_scoped(self.scope, move || {
            let stop = || (kit.stopped)() || let_go.load(Ordering::SeqCst);
            let said = more(kit, &asked, &stop, |spent| {
                registry.lock().spent.absorb(spent)
            });
            // Nobody waits for it once the split is over.
            let _ = answer.send(sorted(asked, said.as_deref()));
        });
        if asking.is_err() {
            parts.extend(right);
            return (parts, None);
        }
        (parts, Some(Asking { comes, of, over }))
    }
}

/// What a copy of the conversation says of `right`, whose checks pass; none when it says nothing
/// whole, or not in time.
fn more(
    kit: &Kit,
    right: &[Part],
    stop: &(dyn Fn() -> bool + Sync),
    spent: impl FnOnce(&Spend),
) -> Option<String> {
    let beside = kit.forks.question(question(right))?;
    let specs = lock(&kit.main).clone();
    let chat = Stoppable {
        inner: kit.chat,
        stop,
    };
    let completion = chat.complete(Request {
        conversation: &beside.conversation,
        tools: &specs,
        // Said in words: a changed choice would drop the messages from some caches (C4).
        calling: Calling::Any,
        deadline: Some(Instant::now() + ANSWERS_WITHIN),
        task: beside.task,
        words: &Unread,
    });
    let completion = completion.ok()?;
    let mut spend = Spend::default();
    spend.add(&completion.usage);
    spent(&spend);
    kit.output.turn_by(ASKS, &completion.usage);
    let whole = completion.ending == Ending::Whole && completion.calls.is_empty();
    completion.text.filter(|_| whole)
}

/// The question, each task told once with the parts that have it.
fn question(right: &[Part]) -> String {
    let mut asked: Vec<(&str, Vec<String>)> = vec![];
    for part in right {
        let files: Vec<&str> = part
            .files
            .iter()
            .chain(&part.common)
            .map(String::as_str)
            .collect();
        let name = format!("`{}` ({})", part.called(), files.join(", "));
        match asked.iter_mut().find(|(task, _)| *task == part.task) {
            Some((_, names)) => names.push(name),
            None => asked.push((&part.task, vec![name])),
        }
    }
    let asked = asked
        .iter()
        .map(|(task, names)| format!("- {}: {task}", names.join(", ")));
    let asked: Vec<String> = asked.collect();
    format!(
        "You are `{ASKS}`, a copy of this conversation asked one thing: do no work, and call no tool. \
         The pieces of this work are done now, each by a copy of its own. The checks of these pass \
         already, before any change:\n{}\nWhich of them ask for something that a passing check does \
         not show: a new function, a page, a change that no test sees yet? A fault nobody has seen is \
         not such a thing. Answer with their names alone, or with `none`.",
        asked.join("\n")
    )
}

/// `right` by what was `said` of it: `none`, or names and nothing else. With any other answer all of
/// it asks for more: no work is lost to a word misread.
fn sorted(right: Vec<Part>, said: Option<&str>) -> Answer {
    let ends = |c: char| c.is_whitespace() || ",;`'\"()[]*".contains(c);
    let words: Vec<&str> = (said.unwrap_or_default().split(ends))
        .map(|word| word.trim_matches(['.', ':', '!', '-']))
        .filter(|word| !word.is_empty() && !word.eq_ignore_ascii_case("and"))
        .collect();
    let known = |word: &&str| right.iter().any(|part| named(part, word));
    let (more, right): (Vec<_>, Vec<_>) = match words.as_slice() {
        [none] if none.eq_ignore_ascii_case("none") => (vec![], right),
        [_, ..] if words.iter().all(known) => {
            (right.into_iter()).partition(|part| words.iter().any(|word| named(part, word)))
        }
        _ => (right, vec![]),
    };
    Answer {
        more,
        right: right.iter().map(Part::called).collect(),
    }
}

/// Whether `word` names `part`: by what it is called, or by a file of its.
fn named(part: &Part, word: &str) -> bool {
    let plain = |name: &str| name.to_lowercase().replace('_', "-");
    let file = |file: &String| {
        let path = Path::new(file);
        let names = [path.file_name(), path.file_stem()].into_iter().flatten();
        file == word || names.into_iter().any(|name| name == word)
    };
    plain(&part.called()) == plain(word) || part.files.iter().chain(&part.common).any(file)
}

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;
