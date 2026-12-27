use contracts::catalog::{Effort, Selection};

use super::*;
use crate::testing::Scripted;

fn openrouter() -> Choice {
    Choice::new(Provider::openrouter(), "anthropic/claude-haiku-5.5")
}

#[test]
fn model_offers_signed_in_models_and_confirms_without_a_second_menu() {
    let current = openrouter();
    let openai_only =
        |provider: &Provider| (*provider == Provider::openai()).then(|| "a".to_string());
    let mut terminal = Scripted::new(&[None]);
    assert_eq!(
        pick_model(&current, &mut terminal, &openai_only, &[], None),
        None
    );
    let offered = terminal.offered("Model");
    let marked = offered.iter().filter(|(_, m)| *m).count();
    assert_eq!(marked, 1, "the current model is marked: {offered:?}");
    let openai_models = Provider::openai().models().len();
    let openrouter_models = Provider::openrouter().models().len();
    assert_eq!(
        offered.len(),
        openai_models + openrouter_models,
        "the current provider's models, and those of every provider signed in to"
    );
    // One confirmation chooses a model at its default level, without another menu.
    let mut terminal = Scripted::new(&[Some(0)]);
    let chosen = pick_model(&current, &mut terminal, &openai_only, &[], None).unwrap();
    assert_eq!(chosen.provider, Provider::openai());
    assert_eq!(chosen.model(), Provider::openai().models()[0].id);
    assert_eq!(chosen.selection.effort(), chosen.selection.model().default);
    assert_eq!(terminal.titles(), ["Model"]);
    let nobody = |_: &Provider| None;
    let mut terminal = Scripted::new(&[None]);
    pick_model(&current, &mut terminal, &nobody, &[], None);
    assert_eq!(terminal.offered("Model").len(), openrouter_models);
}

#[test]
fn each_providers_models_are_a_group_named_for_it() {
    let current = openrouter();
    let openai_too =
        |provider: &Provider| (*provider == Provider::openai()).then(|| "a".to_string());
    let mut terminal = Scripted::new(&[None]);
    pick_model(&current, &mut terminal, &openai_too, &[], None);
    let groups = vec![
        ("OpenAI".to_string(), Provider::openai().models().len()),
        (
            "OpenRouter".to_string(),
            Provider::openrouter().models().len(),
        ),
    ];
    assert_eq!(terminal.grouped, [groups]);
    // The group names the provider: a row's note is the model's id, which search finds.
    let (_, items) = &terminal.shown[0];
    assert_eq!(items[0].detail, Provider::openai().models()[0].id);
}

fn level(efforts: Vec<Effort>, at: Effort) -> Selection {
    let model = ModelEntry {
        id: "lab/model".into(),
        name: "Model".into(),
        default: at,
        efforts,
        context: 1000,
        output: 0,
        marks: false,
        sight: None,
        price: contracts::catalog::Price::Even,
    };
    Selection::new(model).with_effort(at).unwrap()
}

#[test]
fn a_step_goes_a_level_up_or_down_and_says_when_there_is_none() {
    let levels = vec![Effort::Low, Effort::Medium, Effort::High];
    let up = stepped(&level(levels.clone(), Effort::Medium), true).unwrap();
    assert_eq!(up.effort(), Effort::High);
    let down = stepped(&level(levels.clone(), Effort::Medium), false).unwrap();
    assert_eq!(down.effort(), Effort::Low);
    assert_eq!(
        stepped(&level(levels, Effort::High), true),
        Err("lab/model takes no more: this is the most it reasons.\n".into())
    );
}

#[test]
fn a_model_with_no_levels_says_so_when_stepped() {
    for up in [true, false] {
        assert_eq!(
            stepped(&level(vec![], Effort::Off), up),
            Err("lab/model takes no reasoning levels.\n".into())
        );
    }
}

#[test]
fn a_row_holds_the_models_own_levels_and_another_model_starts_at_its_own() {
    // The level of the model there is now is no other model's.
    let current = openrouter();
    let highest = *current.selection.model().offered().last().unwrap();
    let current = current.at(highest).unwrap();
    let openai_too =
        |provider: &Provider| (*provider == Provider::openai()).then(|| "a".to_string());
    let models = Provider::openai().models();
    let sol = models.iter().position(|m| m.id == "gpt-6-sol").unwrap();
    let names: Vec<&str> = models[sol].offered().iter().map(|e| e.name()).collect();
    let own = models[sol].offered().iter();
    let own = own.clone().position(|e| *e == models[sol].default).unwrap();
    let mut terminal = Scripted::new(&[Some(sol)]);
    let chosen = pick_model(&current, &mut terminal, &openai_too, &[], None).unwrap();
    let row = &terminal.adjusted[0][sol];
    assert_eq!(
        (row.values.clone(), row.at),
        (names.iter().map(ToString::to_string).collect(), own)
    );
    assert_eq!(chosen.selection.effort(), models[sol].default);
    // Any other of them is the person's to choose, the first and the last too.
    for (at, name) in [(0, names[0]), (names.len() - 1, names[names.len() - 1])] {
        let mut terminal = Scripted::new(&[Some(sol)]);
        terminal.level = Some(at);
        let chosen = pick_model(&current, &mut terminal, &openai_too, &[], None).unwrap();
        assert_eq!(chosen.selection.effort().name(), name);
    }
}

#[test]
fn with_no_server_on_this_machine_the_list_says_which_are_looked_for() {
    let current = openrouter();
    let nobody = |_: &Provider| None;
    let mut terminal = Scripted::new(&[None]);
    let note = "none running (Ollama, LM Studio, llama-server)";
    pick_model(&current, &mut terminal, &nobody, &[], Some(note));
    let groups = &terminal.grouped[0];
    assert_eq!(groups.len(), 2, "{groups:?}");
    assert_eq!(groups[1], (note.to_string(), 0));
}
