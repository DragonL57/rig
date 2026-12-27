//! What a session spent, read from its steps: by task, by agent, by model; the prompt cache's
//! misses and their likely cause; the dearest requests. `llx spend` prints it, `/usage` ends with
//! it, and the run notes a miss as it happens ([`Streams`], fed by `Output`).
//!
//! A session's steps hold its agents' model turns too, each named by its agent (`Step::agent`):
//! an agent's own session records no steps, so nothing is counted twice. A session saved before
//! steps named their agent has its agents' turns under `main`.

mod miss;

use std::fmt::Write as _;

use contracts::history::{Session, Spent, Step};
use contracts::pace::Rate;

pub(crate) use miss::{Cause, Miss, Streams};

/// Rows of the misses and of the dearest requests.
const LISTED: usize = 10;

/// The stream a step belongs to: an agent's name, `main` for the session's own model, or the step
/// itself for another model's (`decision`, in sessions of llx up to 0.16.0).
fn stream(step: &Step) -> &str {
    match (step.what.as_str(), step.agent.as_str()) {
        ("model" | "elided", "") => "main",
        ("model" | "elided", agent) => agent,
        (what, _) => what,
    }
}

/// Requests, tokens and money, summed.
#[derive(Default)]
struct Sum {
    requests: u64,
    input: u64,
    cached: u64,
    written: u64,
    output: u64,
    cost: f64,
    reading: Rate,
    writing: Rate,
}

impl Sum {
    fn add(&mut self, spent: &Spent) {
        self.requests += 1;
        self.input += spent.input_tokens;
        self.cached += spent.cached_tokens;
        self.written += spent.written_tokens;
        self.output += spent.output_tokens;
        self.cost += spent.cost;
        self.reading.add(spent.reading);
        self.writing.add(spent.writing);
    }

    fn row(&self, out: &mut String, label: &str) {
        columns(
            out,
            label,
            [
                self.requests.to_string(),
                short(self.input),
                percent(self.cached, self.input),
                short(self.written),
                short(self.output),
                dollars(self.cost),
            ],
        )
    }
}

/// A row of a table, 79 columns: wider than a terminal of 80, it wraps there and the columns go.
fn columns(out: &mut String, label: &str, [a, b, c, d, e, f]: [String; 6]) {
    let _ = writeln!(
        out,
        "  {label:<26} {a:>8} {b:>7} {c:>7} {d:>8} {e:>7} {f:>8}"
    );
}

/// A table of sums under `title`, its header first, a row each.
fn table<'a>(out: &mut String, title: &str, rows: impl Iterator<Item = (String, &'a Sum)>) {
    let _ = writeln!(out, "\n{title}");
    let header = ["requests", "in", "cached", "written", "out", "cost"];
    columns(out, "", header.map(String::from));
    for (label, sum) in rows {
        sum.row(out, &label);
    }
}

/// A miss where it happened.
struct Found {
    task: usize,
    stream: String,
    miss: Miss,
}

/// A session's spend, every step read once.
#[derive(Default)]
struct Read {
    all: Sum,
    tasks: Vec<(usize, String, Sum)>,
    streams: Vec<(String, Sum)>,
    models: Vec<(String, Sum)>,
    misses: Vec<Found>,
    dearest: Vec<(usize, String, Spent)>,
}

/// Sums by name, as a table's rows.
fn named(sums: &[(String, Sum)]) -> impl Iterator<Item = (String, &Sum)> {
    sums.iter().map(|(name, sum)| (clip(name, 26), sum))
}

/// The value `key` names in `list`, in the order keys came: a new key's value starts at its
/// default.
fn entry<'a, T: Default>(list: &'a mut Vec<(String, T)>, key: &str) -> &'a mut T {
    let at = match list.iter().position(|(name, _)| name == key) {
        Some(at) => at,
        None => {
            list.push((key.to_string(), T::default()));
            list.len() - 1
        }
    };
    &mut list[at].1
}

fn read(session: &Session) -> Read {
    let mut read = Read::default();
    let mut streams = Streams::default();
    for (n, turn) in session.turns.iter().enumerate() {
        let task = n + 1;
        // Unix milliseconds the task began at: it ended at `at`, its last step's end after it
        // began.
        let took = turn.steps.iter().map(|step| step.at_ms + step.ms).max();
        let began = (turn.at * 1_000).saturating_sub(took.unwrap_or(0));
        let mut sum = Sum::default();
        for step in &turn.steps {
            if step.what == "elided" {
                streams.elided(stream(step));
                continue;
            }
            if step.spent.is_empty() {
                continue;
            }
            let name = stream(step);
            sum.add(&step.spent);
            read.all.add(&step.spent);
            entry(&mut read.streams, name).add(&step.spent);
            let model = match step.model.as_str() {
                "" => "(not recorded)",
                model => model,
            };
            entry(&mut read.models, model).add(&step.spent);
            if step.what == "model"
                && let Some(miss) = streams.request(
                    name,
                    &step.model,
                    (began + step.at_ms, step.ms),
                    &step.spent,
                )
            {
                read.misses.push(Found {
                    task,
                    stream: name.to_string(),
                    miss,
                });
            }
            read.dearest.push((task, name.to_string(), step.spent));
        }
        if sum.requests > 0 {
            read.tasks
                .push((task, crate::printable::one_line(&turn.goal), sum));
        }
    }
    read.dearest.sort_by(|a, b| b.2.cost.total_cmp(&a.2.cost));
    read.dearest.truncate(LISTED);
    read
}

/// The whole report, as `llx spend` prints it.
pub(crate) fn report(session: &Session) -> String {
    let title = match session.title.as_str() {
        "" => String::new(),
        title => format!(" · {}", crate::printable::printable(title)),
    };
    format!("{}{title}\n{}", session.id, detail(session))
}

/// The report under its heading, which `/usage` has one of its own for.
pub(crate) fn detail(session: &Session) -> String {
    let read = read(session);
    let mut out = String::new();
    if read.all.requests == 0 {
        out.push_str("Nothing spent yet.\n");
        return out;
    }
    let _ = writeln!(
        out,
        "total      {} · {} · {} in · {} cached · {} written · {} out",
        crate::output::count(
            usize::try_from(read.all.requests).unwrap_or(usize::MAX),
            "request"
        ),
        dollars(read.all.cost),
        short(read.all.input),
        percent(read.all.cached, read.all.input),
        short(read.all.written),
        short(read.all.output),
    );
    let tasks =
        (read.tasks.iter()).map(|(task, goal, sum)| (format!("{task:>3} {}", clip(goal, 22)), sum));
    table(&mut out, "by task", tasks);
    table(&mut out, "by agent", named(&read.streams));
    table(&mut out, "by model", named(&read.models));
    speeds(&mut out, &read.models);
    misses(&mut out, &read);
    out.push_str("\ndearest requests\n");
    for (task, name, spent) in &read.dearest {
        let _ = writeln!(
            out,
            "  task {task:<3} {:<16} {:>8} in · {:>4} cached · {:>6} out · {}",
            clip(name, 16),
            short(spent.input_tokens),
            percent(spent.cached_tokens, spent.input_tokens),
            short(spent.output_tokens),
            dollars(spent.cost),
        );
    }
    out
}

/// How fast each model read its prompts and wrote, where it is known of any.
fn speeds(out: &mut String, models: &[(String, Sum)]) {
    let mut title = "\nspeed\n";
    for (model, sum) in named(models) {
        let known = [("read", sum.reading), ("wrote", sum.writing)].map(|(did, rate)| {
            (rate.per_second()).map(|speed| format!("{did} {speed:.1} tokens/s"))
        });
        let known: Vec<String> = known.into_iter().flatten().collect();
        if !known.is_empty() {
            let _ = writeln!(out, "{title}  {model:<26} {}", known.join(" · "));
            title = "";
        }
    }
}

/// The misses: how many, what they cost, by cause, the dearest of them.
fn misses(out: &mut String, read: &Read) {
    if read.misses.is_empty() {
        out.push_str("\ncache misses: none\n");
        return;
    }
    let cost: f64 = read.misses.iter().map(|found| found.miss.cost).sum();
    let tokens: u64 = read.misses.iter().map(|found| found.miss.tokens).sum();
    let _ = writeln!(
        out,
        "\ncache misses: {} · {} sent uncached · {} of {}",
        read.misses.len(),
        short(tokens),
        dollars(cost),
        dollars(read.all.cost),
    );
    for cause in Cause::ALL {
        let of: Vec<&Found> = read
            .misses
            .iter()
            .filter(|found| found.miss.cause == cause)
            .collect();
        if of.is_empty() {
            continue;
        }
        let cost: f64 = of.iter().map(|found| found.miss.cost).sum();
        let _ = writeln!(
            out,
            "  {:>3} × {:>8}  {}",
            of.len(),
            dollars(cost),
            cause.words()
        );
    }
    let mut dearest: Vec<&Found> = read.misses.iter().collect();
    dearest.sort_by(|a, b| b.miss.cost.total_cmp(&a.miss.cost));
    for found in dearest.into_iter().take(LISTED) {
        let _ = writeln!(
            out,
            "  task {:<3} {:<16} {:>8} uncached · {:>8} · {}",
            found.task,
            clip(&found.stream, 16),
            short(found.miss.tokens),
            dollars(found.miss.cost),
            found.miss.cause.words(),
        );
    }
}

/// A miss as the run notes it.
pub(crate) fn noted(agent: &str, miss: &Miss) -> String {
    let whose = match agent {
        "" => String::new(),
        agent => format!(" ({agent})"),
    };
    format!(
        "✻ The prompt cache missed{whose}: {} tokens sent uncached, {}, {}\n",
        short(miss.tokens),
        dollars(miss.cost),
        miss.cause.words()
    )
}

/// `245k`, `1.2M`.
pub(crate) fn short(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        // From 999,950 the tenth rounds up to `1000.0k`: a million, said as one.
        1_000..999_950 => format!("{:.1}k", n as f64 / 1e3).replace(".0k", "k"),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn percent(part: u64, of: u64) -> String {
    match of {
        0 => "-".into(),
        of => format!("{}%", (part.saturating_mul(100) / of).min(100)),
    }
}

fn dollars(cost: f64) -> String {
    match cost {
        // Under a cent the third digit says nothing: a cheap request would read `$0.000`.
        c if c < 0.01 => format!("${c:.4}"),
        c if c < 1.0 => format!("${c:.3}"),
        c => format!("${c:.2}"),
    }
}

fn clip(text: &str, chars: usize) -> String {
    match text.chars().count() > chars {
        true => format!("{}…", text.chars().take(chars - 1).collect::<String>()),
        false => text.to_string(),
    }
}

#[cfg(test)]
#[path = "spend_tests.rs"]
mod tests;
