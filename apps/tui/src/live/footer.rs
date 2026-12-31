//! The footer row of the live area: the live context fill, and the spend.

use std::time::Instant;

use ratatui::text::{Line, Span};

use crate::app::App;
use crate::cells::count;
use crate::spend::{across, spent};
use crate::style;
use crate::time::in_quit_window;
use crate::wrap::{cut, width};
use protocol::JobKind;

/// The footer row: the live context fill, and the spend at the right edge.
pub(super) fn render(app: &App, now: Instant, width: usize) -> Line<'static> {
    let spent = app.lane().total.as_ref().map(spent).unwrap_or_default();
    let left = footer(app, now, &spent, width);
    Line::from(Span::styled(
        across(&cut(&left, width), &spent, width),
        style::dim(),
    ))
}

fn footer(app: &App, now: Instant, spent: &str, available: usize) -> String {
    let window = |at: Instant| in_quit_window(at, now);
    if app.quitting.is_some_and(window) {
        let back = if app.discarded {
            "↑ brings it back · "
        } else {
            ""
        };
        // In place of the live line while it lasts: a short window to read it in.
        return format!("{back}ctrl-c again to quit");
    }
    // A second Ctrl-C while the task stops ends rig at once, or asks while another session works.
    if app.busy().is_some() && app.lane().stopping {
        return match app.others_work() {
            true => "stopping · ctrl-c again to quit".into(),
            false => "stopping · ctrl-c again to quit now".into(),
        };
    }
    if app.escaped.is_some_and(window) && app.composer.is_empty() && app.busy().is_none() {
        return "esc again to rewind".into();
    }
    let mut parts: Vec<String> = running(app).into_iter().collect();
    if app.busy().is_some() && !app.composer.is_empty() {
        parts.push("enter tells the task now · tab keeps it for after".into());
    }
    if let Some(fill) = context_fill(app) {
        parts.push(fill);
    }
    // The context fill gives way before the spend does, a part at a time.
    while parts.len() > 1 && width(&parts.join(" · ")) + 2 + width(spent) > available {
        parts.pop();
    }
    parts.join(" · ")
}

/// How full the model's window is, from the last request's tokens, as `14%/983k`.
fn context_fill(app: &App) -> Option<String> {
    let total = app.lane().total.as_ref()?;
    (total.context_window > 0).then(|| {
        let window = u128::from(total.context_window);
        let percent = ((u128::from(total.context_used) * 100 + window / 2) / window).min(100);
        format!("{percent}%/{}", compact_window(total.context_window))
    })
}

/// The window in whole units, rounded to the nearest `k` or `M`; under 1000, exact tokens:
/// `999`, `262k`, `983k`, `1M`.
fn compact_window(window: u64) -> String {
    match window {
        // From 999,500 the rounded `k` would pass a million: say `1M`, not `1000k`.
        0..999_500 => match window / 1000 {
            0 => window.to_string(),
            _ => format!("{}k", window.saturating_add(500) / 1000),
        },
        _ => format!("{}M", window.saturating_add(500_000) / 1_000_000),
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
        (of(JobKind::Shell), "shell"),
        (of(JobKind::Monitor), "monitor"),
    ];
    let said: Vec<String> = (counted.iter())
        .filter(|(n, _)| *n > 0)
        .map(|(n, noun)| count(*n, noun))
        .collect();
    (!said.is_empty()).then(|| said.join(", "))
}
