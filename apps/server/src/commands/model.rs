//! `/model` and the reasoning level: one list, each provider's models a group of their own (a
//! tab in the interface; the servers on the person's machine that answer after the catalog's,
//! the two then named `Cloud` and `Local`), with Left/Right choosing the level inline. Shift+Up
//! and Shift+Down also step the level. A switch to another model starts at that
//! model's own level, and only its levels are offered. The choice is put in at once
//! (the chat model, and its key's variables kept from commands) and saved as the default for later
//! sessions. `/login` ends with the same model step.

use std::path::PathBuf;

use agent::agent::Rules;
use contracts::catalog::{ModelEntry, Selection};

use crate::choice::{self, Choice};
use crate::compose::Rig;
use crate::picker::{Item, Terminal};
use crate::providers::Provider;
use crate::server::Ui;
use protocol::{Adjustment, Group};

/// `/model`: a signed-in provider's model and its level in one list; `None` on cancellation
/// or when nobody is signed in.
fn pick_model(
    current: &Choice,
    terminal: &mut dyn Terminal,
    signed_in: &dyn Fn(&Provider) -> Option<String>,
    local: &[Provider],
    note: Option<&str>,
) -> Option<Choice> {
    let mut providers: Vec<Provider> = Provider::all()
        .into_iter()
        .filter(|p| *p == current.provider || signed_in(p).is_some())
        .collect();
    // The hosts the catalog does not know that answer, after its own.
    let local = local.iter().filter(|p| !providers.contains(p)).cloned();
    let local: Vec<Provider> = local.collect();
    providers.extend(local);
    pick_among(current, terminal, &providers, note, "Model")
}

/// A model of `providers` and its inline level under `title`; `None` when the person cancels.
/// Providers of several kinds (the catalog's, the settings' hosts, the servers on this machine)
/// are in sections, each named; `note` is said under `Local` when no such server answers.
pub(super) fn pick_among(
    current: &Choice,
    terminal: &mut dyn Terminal,
    providers: &[Provider],
    note: Option<&str>,
    title: &str,
) -> Option<Choice> {
    let mut offered: Vec<(Provider, ModelEntry)> = vec![];
    // Each provider's models together, under its name: the interface shows them as its tab.
    let mut groups: Vec<Group> = vec![];
    let sections: Vec<&str> = providers.iter().map(Provider::section).collect();
    let several = note.is_some() || sections.iter().any(|section| *section != sections[0]);
    for (provider, section) in providers.iter().zip(&sections) {
        let section = if several { section } else { "" };
        let mut models = provider.models();
        if *provider == current.provider && !models.iter().any(|m| m.id == current.model()) {
            models.insert(0, current.selection.model().clone());
        }
        let rows = models.len();
        groups.push(Group {
            name: provider.name(),
            rows,
            section: section.into(),
        });
        offered.extend(models.into_iter().map(|model| (provider.clone(), model)));
    }
    if let Some(note) = note {
        groups.push(Group {
            name: note.into(),
            rows: 0,
            section: "Local".into(),
        });
    }
    let now = |(provider, model): &(Provider, ModelEntry)| {
        *provider == current.provider && model.id == current.model()
    };
    // The current model, else the first provider's default.
    let default = providers.first().map(Provider::default_model);
    let marked = offered.iter().position(now).or_else(|| {
        offered
            .iter()
            .position(|(_, m)| Some(&m.id) == default.as_ref())
    });
    let items: Vec<Item> = offered
        .iter()
        .enumerate()
        .map(|(at, (_, model))| Item::new(&model.name, &model.id, Some(at) == marked))
        .collect();
    let adjustments: Vec<Adjustment> = offered
        .iter()
        .map(|entry| {
            let model = &entry.1;
            // The same model keeps its level; another starts at its own.
            let level = match now(entry) {
                true => current.selection.effort(),
                false => Selection::new(model.clone()).effort(),
            };
            let levels = model.offered();
            Adjustment {
                values: levels.iter().map(|e| e.name().to_string()).collect(),
                at: levels.iter().position(|e| *e == level).unwrap_or(0),
            }
        })
        .collect();
    let (at, level) = terminal.pick_adjustable(title, &items, &adjustments, &groups)?;
    let (provider, model) = offered.swap_remove(at);
    let effort = *model.offered().get(level)?;
    let selection = Selection::new(model).with_effort(effort)?;
    Some(Choice {
        provider,
        selection,
    })
}

/// `/model`: the pick, then the choice put in and saved.
pub(super) fn run_model(rig: &mut Rig, ui: &Ui) {
    let terminal = &mut ui.clone();
    // Signed in by the session's environment, as `adopt` reads it.
    let vars = rig.shared.workspace.env();
    let local = Provider::local(vars);
    let note = Provider::none_local(vars, &local);
    let picked = pick_model(
        &rig.choice,
        terminal,
        &|p| p.signed_in_by(vars),
        &local,
        note,
    );
    match picked {
        Some(choice) => rig.output.note(&adopted(rig, choice)),
        None => rig.output.note("Nothing changed.\n"),
    }
}

/// Shift+Up or Shift+Down: the model's next level up or down, put in and saved.
pub(super) fn step_reasoning(rig: &mut Rig, up: bool) -> String {
    let selection = match stepped(&rig.choice.selection, up) {
        Ok(selection) => selection,
        Err(why) => return why,
    };
    let choice = Choice {
        selection,
        ..rig.choice.clone()
    };
    // A step is pressed again and again: a short note, the file's path is /status's to say.
    match adopt(rig, choice) {
        Ok(saved) => {
            let saved = saved.map_or_else(|e| format!("not saved: {e}"), |_| "saved".into());
            format!(
                "Reasoning: {} ({saved}).\n",
                rig.choice.selection.effort().name()
            )
        }
        Err(why) => why,
    }
}

/// `selection` a level up or down; what to say when there is none.
fn stepped(selection: &Selection, up: bool) -> Result<Selection, String> {
    let model = &selection.model().id;
    if selection.model().efforts.is_empty() {
        return Err(format!("{model} takes no reasoning levels.\n"));
    }
    let offered = selection.model().offered();
    let now = offered.iter().position(|e| *e == selection.effort());
    let next = match (now, up) {
        (Some(at), true) => offered.get(at + 1),
        (Some(at), false) => at.checked_sub(1).and_then(|at| offered.get(at)),
        (None, _) => offered.first(),
    };
    next.and_then(|e| selection.with_effort(*e)).ok_or_else(|| {
        let end = if up { "the most" } else { "the least" };
        format!("{model} takes no more: this is {end} it reasons.\n")
    })
}

/// Think with `choice` from the next task on, and save it as the default: where it was saved,
/// or why not; `Err` with what to say when its provider is not signed in.
fn adopt(rig: &mut Rig, choice: Choice) -> Result<std::io::Result<PathBuf>, String> {
    let vars = rig.shared.workspace.env();
    let Some(chat) = choice.provider.chat_in(&choice.selection, vars) else {
        let name = choice.provider.name();
        return Err(format!("Not signed in to {name}: nothing changed.\n"));
    };
    rig.hide_for(&choice.provider);
    if let Some(live) = rig.live {
        live.set(chat);
    }
    let saved = choice::save(&choice);
    rig.choice = choice;
    if let Some(ui) = rig.output.ui() {
        ui.send(super::repl::header(rig));
    }
    Ok(saved)
}

/// [`adopt`], said in full.
pub(super) fn adopted(rig: &mut Rig, choice: Choice) -> String {
    let saved = match adopt(rig, choice) {
        Ok(Ok(path)) => {
            let path = super::sessions::home_relative(&path);
            format!("saved as the default in {path}")
        }
        Ok(Err(error)) => format!("not saved: {error}"),
        Err(why) => return why,
    };
    format!("Now {} ({saved}).\n{}", rig.choice.label(), kept(rig))
}

/// What to say of a conversation that goes on with a model it would not be asked so (K10).
fn kept(rig: &Rig) -> &'static str {
    match (rig.conversation.is_some(), rig.agent.rules, rig.rules()) {
        (true, Rules::Full, Rules::Lean) => {
            "This conversation keeps its full rules and tools; a new one with this model is lean.\n"
        }
        (true, Rules::Lean, Rules::Full) => {
            "This conversation stays lean; a new one with this model gets the full rules and tools.\n"
        }
        (true, Rules::Full, Rules::Full) | (true, Rules::Lean, Rules::Lean) | (false, ..) => "",
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
