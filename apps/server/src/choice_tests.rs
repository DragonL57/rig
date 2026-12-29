use super::*;

/// [`super::resolve`] with no key in any variable: the same on every machine.
fn resolve(options: &ModelOptions, saved: Option<Choice>) -> Result<Choice, Failure> {
    super::resolve(options, saved, Some(&[]))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a test helper takes its arguments as the tests write them, by value"
)]
fn options(provider: Provider, model: Option<&str>, reasoning: Option<&str>) -> ModelOptions {
    ModelOptions {
        provider: Some(provider.id().to_string()),
        model: model.map(str::to_string),
        reasoning: reasoning.map(str::to_string),
    }
}

/// The choice kept in settings that hold `text`.
fn kept(text: &str) -> Option<Choice> {
    Choice::kept(&serde_json::from_str(text).unwrap())
}

#[test]
fn a_saved_choice_reads_back_and_a_level_its_model_lost_falls_to_the_default() {
    let choice = Choice::new(Provider::openai(), "gpt-6-sol")
        .at(Effort::Max)
        .unwrap();
    assert_eq!(Choice::kept(&choice.fields()), Some(choice));
    let stale = r#"{"provider": "openai", "model": "gpt-5.5", "reasoning": "max"}"#;
    assert_eq!(
        kept(stale).unwrap().selection.effort(),
        Effort::Medium,
        "gpt-5.5 tops out at xhigh"
    );
    assert_eq!(kept(r#"{"provider": "elsewhere", "model": "m"}"#), None);
}

#[test]
fn with_nothing_given_the_saved_choice_of_that_provider_is_used() {
    let saved = Choice::new(Provider::openai(), "gpt-6-sol")
        .at(Effort::High)
        .unwrap();
    let resolved = resolve(
        &options(Provider::openai(), None, None),
        Some(saved.clone()),
    );
    assert_eq!(resolved, Ok(saved.clone()));
    let other = resolve(&options(Provider::openrouter(), None, None), Some(saved)).unwrap();
    assert_eq!(other.model(), "anthropic/claude-haiku-5.5");
}

#[test]
fn another_model_starts_at_its_own_default() {
    let saved = Choice::new(Provider::openai(), "gpt-6-sol")
        .at(Effort::Max)
        .unwrap();
    let resolved = resolve(
        &options(Provider::openai(), Some("gpt-5.5"), None),
        Some(saved),
    )
    .unwrap();
    assert_eq!(
        (resolved.model(), resolved.selection.effort()),
        ("gpt-5.5", Effort::Medium)
    );
}

#[test]
fn a_level_the_model_does_not_take_is_a_usage_error() {
    let given = options(Provider::openai(), Some("gpt-5.5"), Some("xhigh"));
    assert_eq!(
        resolve(&given, None).unwrap().selection.effort(),
        Effort::XHigh
    );
    let refused = resolve(
        &options(Provider::openai(), Some("gpt-5.5"), Some("max")),
        None,
    );
    assert_eq!(
        refused,
        Err(Failure::Usage(
            "--reasoning max: gpt-5.5 takes off, low, medium, high, xhigh".into()
        ))
    );
    let unknown = resolve(
        &options(Provider::openrouter(), Some("v/m"), Some("low")),
        None,
    );
    assert!(matches!(unknown, Err(Failure::Usage(m)) if m.ends_with("takes off")));
}

#[test]
fn a_level_neither_given_nor_saved_is_the_models_own_and_one_saved_by_name_stays() {
    let new = Choice::new(Provider::openai(), "gpt-6-sol");
    let own = new.selection.model().default;
    assert_eq!(new.selection.effort(), own);
    assert!(new.label().ends_with(own.name()), "{}", new.label());
    assert_eq!(Choice::kept(&new.fields()), Some(new.clone()));
    // What rig saved for a level nobody had chosen, and settings that name none.
    for reasoning in [r#", "reasoning": "auto""#, ""] {
        let saved = format!(r#"{{"provider": "openai", "model": "gpt-6-sol"{reasoning}}}"#);
        assert_eq!(kept(&saved), Some(new.clone()), "{saved}");
    }
    let named = r#"{"provider": "openai", "model": "gpt-6-sol", "reasoning": "high"}"#;
    assert_eq!(kept(named).unwrap().selection.effort(), Effort::High);
}

#[test]
fn a_level_on_the_command_line_stands_over_the_saved_one_and_auto_is_none() {
    let saved = Choice::new(Provider::openai(), "gpt-5.5")
        .at(Effort::High)
        .unwrap();
    let given = |level| {
        let options = options(Provider::openai(), None, Some(level));
        resolve(&options, Some(saved.clone()))
    };
    assert_eq!(given("low").unwrap().selection.effort(), Effort::Low);
    assert_eq!(
        given("auto"),
        Err(Failure::Usage(
            "--reasoning auto: gpt-5.5 takes off, low, medium, high, xhigh".into()
        ))
    );
}
