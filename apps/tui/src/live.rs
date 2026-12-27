//! The live area under the history: the call running, with the latest steps under it;
//! how long the task has worked and how to stop it; what is queued; then the question open, or
//! the composer with the commands `/` offers and the mode.
//!
//! ```text
//! ⠹ Running cargo test --workspace
//!
//! ⠹ Working (12s · 5.9 tokens/s · esc stop)
//!   └ OpenRouter answered 503: busy · asked again in 6s
//!   ↳ then update the changelog
//!
//! ──────────────────────────────────────
//! ❯ Type a task, / for commands
//! ──────────────────────────────────────
//!   plan mode · shift+tab to cycle
//! ```

use std::time::Instant;

use ratatui::text::{Line, Span};

use super::app::App;
use super::cells::{clock, paced};
use super::keys::{MODE, Offer, mode_typed};
use super::list::dimmed;
use super::motion::Motion;
use super::screen::Cursor;
use super::style;
use super::tool_cell::{self, Fold, State};
use super::tree;
use super::wrap::cut;
use crate::printable::{printable, typed};

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// One spinner frame, as the interface redraws it (`drawing.rs`).
const FRAME_MS: u128 = super::drawing::FRAME.as_millis();
const PLACEHOLDER: &str = "Type a task, / for commands";

/// What the task does while its conversation, come to its size, is summed up (`Writing::SummingUp`).
const SUMMING_UP: &str = "Summing up the conversation so far";

/// The live rows at `now`, and where the cursor goes among them.
pub(crate) fn render(app: &App, now: Instant) -> (Vec<Line<'static>>, Option<Cursor>) {
    let width = app.width.max(10);
    let spinner = |since: Instant| {
        let frame = now.duration_since(since).as_millis() / FRAME_MS;
        Span::styled(
            SPINNER[frame as usize % SPINNER.len()].to_string(),
            style::code(),
        )
    };
    // The answer being written, over what runs and the composer.
    let mut out = app.writing_rows(now);
    out.extend(running_rows(app, width, &spinner));
    if let Some(started) = app.shown().busy.filter(|_| app.questions.is_empty()) {
        let took = clock(now.duration_since(started).as_secs());
        let state = if app.lane().stopping {
            "stopping"
        } else if app.shown().parent.is_some() {
            "ctrl-c stop"
        } else {
            "esc stop"
        };
        // The light is on what moves now: still while words or a thought are drawn above.
        let quiet = out.iter().any(|row| !row.spans.is_empty());
        let motion = if quiet { Motion::Off } else { app.motion };
        let mut line = Line::from(vec![spinner(started), Span::raw(" ")]);
        let (mut doing, read, wrote) = match app.shown().summing_up {
            true => (SUMMING_UP, String::new(), String::new()),
            false => paced(app.shown().pace),
        };
        let mut rest = format!("{read} ({took}{wrote} · {state})");
        // The time and what stops it come first where there is no room for all of it.
        if doing.len() + 2 + super::wrap::width(&rest) > width {
            (doing, rest) = ("Working", format!(" ({took} · {state})"));
        }
        line.spans
            .extend(motion.shimmer(doing, style::bold(), started, now));
        line.spans.push(Span::styled(rest, style::dim()));
        out.push(line);
        out.extend(asked_again(app, width, now));
    }
    out.extend(waiting_rows(app, width));
    if !out.is_empty() && out.last() != Some(&Line::default()) {
        out.push(Line::default());
    }
    if let Some(asked) = app.questions.front() {
        let (rows, cursor) = asked.select.within(width, app.question_room());
        let top = out.len();
        out.extend(rows);
        let more = app.questions.len() - 1;
        if more > 0 {
            let s = if more == 1 { "" } else { "s" };
            let waiting = format!("{more} more question{s} waiting");
            out.push(Line::from(Span::styled(waiting, style::dim())));
        }
        let cursor = cursor.map(|(row, column)| Cursor {
            row: top + row,
            column,
        });
        return (out, cursor);
    }
    if app.listing.is_some() {
        out.extend(app.sessions_render(now, &spinner));
        return (out, None);
    }
    if app.watching.is_some() {
        out.extend(super::watch::render(app, width));
        return (out, None);
    }
    let prompt = Span::styled(style::POINTER, style::bold());
    let shown = app.shown();
    let viewing = shown.parent.as_ref().map(|_| {
        let lane = app.home_title();
        format!(
            "Viewing agent {} · a task you type goes to {lane}",
            printable(&shown.name)
        )
    });
    let placeholder = viewing.as_deref().unwrap_or(PLACEHOLDER);
    let (rows, (row, column)) = app.composer.render(&prompt, placeholder, width);
    // A dim rule above and below: the composer stands apart from the work over it.
    let rule = Line::from(Span::styled("─".repeat(width), style::dim()));
    out.push(rule.clone());
    let cursor = Cursor {
        row: out.len() + row,
        column,
    };
    out.extend(rows);
    out.push(rule);
    let offers = app.offers();
    if let Some(context) = command_context(&app.composer.text(), &app.lane().mode) {
        out.push(dimmed(&context, width));
    }
    out.extend(offer_rows(app, &offers, width));
    let footer = footer(app, now);
    let spent = app.lane().total.as_ref().map(super::spend::spent);
    let footer = super::spend::across(&cut(&footer, width), &spent.unwrap_or_default(), width);
    out.push(Line::from(Span::styled(footer, style::dim())));
    if offers.is_empty() {
        let tree = tree::render(app, now, &spinner);
        if !tree.is_empty() {
            out.push(Line::default());
            out.extend(tree);
        }
    }
    // While the keys work the answer's controls, the prompt shows no cursor: it takes none.
    (out, (!app.in_worked()).then_some(cursor))
}

/// The calls running in the view shown, a spinner each, the steps under the last.
fn running_rows(
    app: &App,
    width: usize,
    spinner: &dyn Fn(Instant) -> Span<'static>,
) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = vec![];
    let shown = app.shown();
    // While a question is open it says what the call would do; the calls show again after.
    let running = if app.questions.is_empty() {
        &shown.running[..]
    } else {
        &[]
    };
    for (at, call) in running.iter().enumerate() {
        let mut rows = tool_cell::lines(
            &call.name,
            &call.label,
            &State::Running,
            width,
            Fold::Folded,
        );
        if let Some(first) = rows.first_mut() {
            first.spans[0] = spinner(call.since);
            first.spans.insert(1, Span::raw(" "));
        }
        out.extend(rows);
        // What the lane's agents did is said under its last call, when that is about agents
        // (`Waiting for agent scout`): under a command, it would read as the command's doing.
        let theirs = at + 1 == running.len() && call.name == "agents";
        let steps = match (&shown.lane, theirs) {
            (Some(lane), true) => &lane.steps[..],
            _ => &[],
        };
        for step in steps {
            let step = cut(&printable(step), width.saturating_sub(4));
            out.push(Line::from(Span::styled(
                format!("  └ {step}"),
                style::dim(),
            )));
        }
    }
    if !running.is_empty() {
        out.push(Line::default());
    }
    out
}

/// Why the model is not at work: its host could not be asked, and when it is asked again.
fn asked_again(app: &App, width: usize, now: Instant) -> Option<Line<'static>> {
    let (why, until) = app
        .shown()
        .waits
        .as_ref()
        .filter(|(_, until)| *until > now)?;
    let left = until.duration_since(now).as_secs() + 1;
    // The end is kept, however long the reason.
    let when = format!(" · asked again in {left}s");
    let room = width.saturating_sub(4 + crate::wrap::width(&when));
    let why = cut(&printable(&why.replace('\n', " ")), room);
    Some(Line::from(Span::styled(
        format!("  └ {why}{when}"),
        style::dim(),
    )))
}

/// What waits, a row each.
fn waiting_rows(app: &App, width: usize) -> Vec<Line<'static>> {
    // Sent to the task, waiting for its next step; then what waits for the task to end, as the
    // transcript will show it (the background's by where it came from, `≋ ticker · …`).
    let lane = app.lane();
    let waiting = lane
        .steered
        .iter()
        .map(|text| format!("↳ {}", waiting(text)))
        .chain(
            lane.queued
                .iter()
                .map(|text| format!("{} {}", style::RETURN, waiting(text))),
        )
        .chain(lane.background.iter().cloned());
    (waiting.map(|entry| dimmed(&typed(&entry.replace('\n', " ")), width))).collect()
}

/// What `/` or `@` offers, the one marked in bold.
fn offer_rows(app: &App, offers: &[Offer], width: usize) -> Vec<Line<'static>> {
    let mut out = vec![];
    for (at, offer) in offers.iter().enumerate() {
        let marked = at == app.offered.min(offers.len() - 1);
        let name_style = if marked { style::bold() } else { style::dim() };
        // Cut, not wrapped: the names stay in a column.
        let row = |label: String, what: &str| {
            let label = cut(&label, width);
            let room = width.saturating_sub(crate::wrap::width(&label));
            Line::from(vec![
                Span::styled(label, name_style),
                Span::from(if room > 0 { " " } else { "" }),
                Span::styled(cut(&printable(what), room.saturating_sub(1)), style::dim()),
            ])
        };
        let line = match offer {
            Offer::Command(name, what) => row(format!("  /{name:<10}"), what),
            Offer::Mode(name, what) => row(format!("  {name:<12}"), what),
            Offer::File(path) => Line::from(Span::styled(
                format!("  {}", cut(&printable(path), width.saturating_sub(2))),
                name_style,
            )),
        };
        out.push(line);
    }
    out
}

/// The line under a mode command being typed: the mode now, and what its keys do.
fn command_context(text: &str, current: &str) -> Option<String> {
    let alone = text
        .strip_prefix('/')
        .is_some_and(|name| MODE.contains(&name));
    let keys = match mode_typed(text) {
        Some(_) => "↑↓ choose · tab complete · enter apply",
        None if alone => "enter to list",
        None => return None,
    };
    Some(format!("mode  ›  current: {current} · {keys}"))
}

/// An entry that waits: a key's by what it does, not the sequence it sent.
fn waiting(text: &str) -> String {
    use protocol::{LESS_REASONING, MORE_REASONING, SHIFT_TAB};
    match text {
        SHIFT_TAB => "shift+tab · next mode".into(),
        MORE_REASONING => "more reasoning".into(),
        LESS_REASONING => "less reasoning".into(),
        text => text.to_string(),
    }
}

fn footer(app: &App, now: Instant) -> String {
    let window = |at: Instant| super::time::in_quit_window(at, now);
    if app.quitting.is_some_and(window) {
        let back = if app.discarded {
            "↑ brings it back · "
        } else {
            ""
        };
        // In place of the mode's line while it lasts: a short window to read it in.
        return format!("{back}ctrl-c again to quit");
    }
    // A second Ctrl-C while the task stops ends llx at once, or asks while another session works.
    if app.busy().is_some() && app.lane().stopping {
        return match app.others_work() {
            true => "stopping · ctrl-c again to quit".into(),
            false => "stopping · ctrl-c again to quit now".into(),
        };
    }
    if app.escaped.is_some_and(window) && app.composer.is_empty() && app.busy().is_none() {
        return "esc again to rewind".into();
    }
    let mode = format!("{} mode · shift+tab to cycle", app.lane().mode);
    let mode = match running(app) {
        Some(running) => format!("{mode} · {running}"),
        None => mode,
    };
    if app.busy().is_some() && !app.composer.is_empty() {
        return format!("{mode} · enter tells the task now · tab keeps it for after");
    }
    // How full the context is, once it matters: below half left.
    let context = app
        .lane()
        .context
        .filter(|&left| left < 50)
        .map(|left| format!("{left}% context left"));
    match context {
        Some(context) => format!("{mode} · {context}"),
        None => mode,
    }
}

/// What the lane shown runs in the background, counted: `2 shells, 1 monitor`.
fn running(app: &App) -> Option<String> {
    let lane = app.lane_id();
    // A command that ended is listed for a look: nothing of it runs.
    let ours =
        || (app.views.jobs.iter()).filter(move |(of, job)| of == lane && job.ended.is_none());
    let of = |kind| ours().filter(|(_, job)| job.kind == kind).count() as u64;
    let counted = [
        (of(protocol::JobKind::Shell), "shell"),
        (of(protocol::JobKind::Monitor), "monitor"),
    ];
    let said: Vec<String> = (counted.iter())
        .filter(|(n, _)| *n > 0)
        .map(|(n, noun)| super::cells::count(*n, noun))
        .collect();
    (!said.is_empty()).then(|| said.join(", "))
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
