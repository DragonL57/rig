//! A lane's models, its stop and its output, made before [`assemble`] builds the rest.

use std::sync::Arc;

use contracts::chat::Chat;

use super::{Rig, Seat, Shared, assemble};
use crate::interrupt::{self, Interrupt};
use crate::live::LiveChat;
use crate::meta::title::Namer;
use crate::output::Output;

/// The models a lane works with: the one it thinks with, and what its titles are asked of.
#[derive(Clone, Copy)]
pub(crate) struct Models<'a> {
    pub chat: &'a dyn Chat,
    /// Where `/login` puts the models it chose; `None` when they cannot change.
    pub live: Option<&'a LiveChat>,
    /// What the session's titles are asked of; `None` (every test lane but one that gives a
    /// fake): none is asked.
    pub namer: Option<&'a Namer>,
}

/// One lane over `shared`: its models, its stop (found by its session id), its events tagged
/// with that id (the desk told the interface of it); `work` runs with it.
pub(crate) fn lane(shared: &Shared, seat: Seat, work: impl FnOnce(&mut Rig) -> i32) -> i32 {
    // The environment its keys are read from: the process's, unless a test gives one.
    let vars = shared.workspace.env();
    let live = LiveChat::of(&shared.choice, vars);
    // The same model, made for each title from the choice then.
    let namer = crate::meta::title::namer(vars);
    let models = Models {
        chat: &live,
        live: Some(&live),
        namer: Some(&namer),
    };
    lane_with(shared, seat, models, work)
}

/// [`lane`] around `models`.
pub(crate) fn lane_with(
    shared: &Shared,
    mut seat: Seat,
    models: Models,
    work: impl FnOnce(&mut Rig) -> i32,
) -> i32 {
    let interrupt = Arc::new(Interrupt::new());
    let lane = Arc::clone(&interrupt);
    let _known = interrupt::register(&seat.session.id, move || lane.stop());
    seat.ui = seat.ui.map(|ui| ui.for_lane(&seat.session.id));
    let drawn = shared.drawing.map(|drawing| drawing());
    let output = Output::new(
        shared.options.json,
        shared.options.verbose,
        drawn,
        crate::providers::catalog(),
    )
    .in_ui(seat.ui.clone())
    .with_atif(shared.options.atif.clone());
    output.set_context_window(shared.choice.selection.model().context);
    output.spent_before(&seat.session);
    assemble(shared, seat, models, &output, &interrupt, work)
}
