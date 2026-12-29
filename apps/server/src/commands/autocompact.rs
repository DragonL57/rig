//! `/autocompact`: the size a conversation is compacted at and how, chosen on one screen or typed
//! after the command, and saved for every session and model (`crate::autocompact`).

use agent::history::{Choice, Size, limits};
use contracts::catalog::ModelEntry;

use crate::autocompact::{Said, WAYS, label, name, said, stops, window};
use crate::compose::Rig;
use crate::picker::{Item, Picker};
use crate::server::Ui;

/// `/autocompact`, with what was `typed` after it.
pub(super) fn run(rig: &Rig, ui: &Ui, typed: &str) {
    let note = match typed.is_empty() {
        true => pick(rig, &mut ui.clone()),
        false => set(rig, typed),
    };
    rig.output.note(&note);
}

/// What was typed, put in and saved; what to say.
pub(crate) fn set(rig: &Rig, typed: &str) -> String {
    match typed.parse() {
        Ok(said) => keep(rig, said),
        Err(why) => format!("Nothing changed: {why}.\n"),
    }
}

/// What holds now, for the model the session thinks with.
pub(crate) fn current(rig: &Rig) -> String {
    format!("Auto-compact for {}\n", named(rig))
}

fn named(rig: &Rig) -> String {
    format!("{}: {}", rig.choice.selection.model().name, holds(rig))
}

/// The size and the way that hold: `auto (150k of 1m tokens), trim`.
pub(crate) fn holds(rig: &Rig) -> String {
    let now = rig.shared.compacting.now();
    let window = window(now, rig.choice.selection.model());
    format!("{window}, {}", name(now.way))
}

/// The size and the way chosen on the screen; what to say.
fn pick(rig: &Rig, terminal: &mut dyn Picker) -> String {
    let model = rig.choice.selection.model();
    let now = rig.shared.compacting.now();
    let own = limits(now, model.context, model.price).limit;
    let stops = stops(own, now.size);
    let notes = [
        format!("Current setting for {}", named(rig)),
        String::new(),
        "When a conversation nears this size, rig makes room in it and goes on. Your words and the \
         latest steps stay. What goes is kept in a file for a day, where the model can look it up."
            .into(),
        String::new(),
        "auto is where a long session pays best with this model; max is all it takes.".into(),
    ];
    let items: Vec<Item> = stops
        .iter()
        .map(|size| Item::new(label(*size), detail(*size, model), *size == now.size))
        .collect();
    let ways: Vec<Item> = (WAYS.iter())
        .map(|(way, name, does)| Item::new(*name, *does, *way == now.way))
        .collect();
    let picked = terminal.pick_along("Auto-compact", &notes, &items, &ways);
    let chosen = picked.and_then(|(stop, way)| {
        Some(Choice {
            size: *stops.get(stop)?,
            way: WAYS.get(way)?.0,
        })
    });
    match chosen {
        Some(choice) => keep(rig, Said::of(choice)),
        None => "Nothing changed.\n".into(),
    }
}

fn keep(rig: &Rig, said: Said) -> String {
    match rig.shared.compacting.choose(said) {
        Ok((_, path)) => format!(
            "Auto-compact for {}, from the next request on (saved in {}).\n",
            named(rig),
            super::sessions::home_relative(&path)
        ),
        Err(error) => format!("Nothing changed: the settings were not saved: {error}\n"),
    }
}

/// What `size` comes to for `model`; the best is another for each way, which may change under the
/// scale: `Window: auto (trim 150k, summary 250k of 1m tokens)`.
fn detail(size: Size, model: &ModelEntry) -> String {
    let [one, other] = WAYS.map(|(way, ..)| window(Choice { size, way }, model));
    if one == other {
        return format!("Window: {one}");
    }
    let each = WAYS.map(|(way, name, _)| {
        let comes = limits(Choice { size, way }, model.context, model.price);
        format!("{name} {}", said(comes.ceiling))
    });
    let (each, own) = (each.join(", "), said(model.context));
    format!("Window: {} ({each} of {own} tokens)", label(size))
}
