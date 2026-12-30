use super::*;
use crate::mode::Reach;
use contracts::gate::Subject;

/// The modes of settings that hold `text`.
fn of(text: &str) -> Result<Modes, String> {
    let settings = serde_json::from_str(text).map_err(|why| why.to_string())?;
    Modes::with_settings(&settings, "/c/settings.json")
}

#[test]
fn the_persons_modes_follow_the_built_in_ones_and_may_replace_one() {
    let text = r#"{"modes": {"review": {"allow": ["bash(cargo test *)"], "description": "Review."},
        "plan": {"allow": ["bash(cargo test *)"]}, "look": {"reach": "read-only"}}}"#;
    let modes = of(text).unwrap();
    assert_eq!(modes.names(), "default, plan, bypass, look, review");
    let plan = modes.named("plan").unwrap();
    assert_eq!(
        plan.rules()
            .judge("bash", Subject::Command("cargo test -q")),
        crate::rules::Ruling::Allowed
    );
    assert_eq!(modes.named("review").unwrap().hint(), "Review.");
    // A mode is read-only when it says so: one that replaces `plan` and does not, is not.
    assert_eq!(modes.named("look").unwrap().reach(), Reach::ReadOnly);
    assert_eq!(plan.reach(), Reach::Anything);
    assert_eq!(modes.named("review").unwrap().reach(), Reach::Anything);
    assert_eq!(
        Modes::built_in().named("plan").unwrap().reach(),
        Reach::ReadOnly
    );
}

#[test]
fn a_persons_mode_says_what_its_commands_reach() {
    let text = r#"{"modes": {"work": {"reach": "workspace"}, "all": {"reach": "anything"},
        "look": {"reach": "read-only"}}}"#;
    let modes = of(text).unwrap();
    assert_eq!(modes.named("work").unwrap().reach(), Reach::Workspace);
    assert_eq!(modes.named("all").unwrap().reach(), Reach::Anything);
    assert_eq!(modes.named("look").unwrap().reach(), Reach::ReadOnly);
    assert_eq!(built("default").reach(), Reach::Workspace);
    let text = r#"{"modes": {"odd": {"reach": "everywhere"}}}"#;
    let why = of(text).unwrap_err();
    assert!(why.contains("`odd`") && why.contains("workspace"), "{why}");
}

#[test]
fn the_older_read_only_key_is_refused_naming_reach() {
    // Read as no reach at all, `read_only: true` would let the mode reach anything.
    for value in ["true", "false"] {
        let text = format!(r#"{{"modes": {{"odd": {{"read_only": {value}}}}}}}"#);
        let why = of(&text).unwrap_err();
        assert!(
            why.contains("`odd`") && why.contains("\"read-only\""),
            "{why}"
        );
    }
}

#[test]
fn settings_with_no_modes_add_none_and_a_list_of_them_is_refused() {
    for text in ["{}", r#"{"provider":"openai"}"#] {
        assert_eq!(of(text).unwrap().names(), "default, plan, bypass");
    }
    let why = of(r#"{"modes": [{"name": "review", "deny": ["bash"]}]}"#).unwrap_err();
    assert!(
        why.contains("/c/settings.json") && why.contains("`modes`"),
        "{why}"
    );
}

#[test]
fn a_mode_that_cannot_be_read_names_the_file_and_the_mode() {
    for text in [
        r#"{"modes": {"broken": {"allow": ["bash(echo *"]}}}"#,
        r#"{"modes": {"broken": {"allow": "bash"}}}"#,
        r#"{"modes": {"broken": {"deny": [1]}}}"#,
    ] {
        let error = of(text).unwrap_err();
        assert!(
            error.contains("/c/settings.json") && error.contains("`broken`"),
            "{error}"
        );
    }
}

#[test]
fn yes_chooses_bypass_nothing_the_default_and_an_unknown_name_lists_them() {
    let modes = Modes::built_in();
    assert_eq!(modes.choose(None, true).unwrap().name(), "bypass");
    assert_eq!(modes.choose(None, false).unwrap().name(), "default");
    let Err(Failure::Usage(why)) = modes.choose(Some("autonomous"), false) else {
        panic!("an unknown mode is a usage error");
    };
    assert!(why.contains("default, plan, bypass"), "{why}");
}

#[test]
fn the_starting_mode_comes_from_settings_and_flags_win() {
    assert_eq!(
        of(r#"{"mode": "bypass"}"#)
            .unwrap()
            .choose(None, false)
            .unwrap()
            .name(),
        "bypass"
    );
    let modes = of(r#"{"mode": "plan", "modes": {"review": {}}}"#).unwrap();
    assert_eq!(modes.choose(None, false).unwrap().name(), "plan");
    assert_eq!(
        modes.choose(Some("review"), false).unwrap().name(),
        "review"
    );
    assert_eq!(modes.choose(None, true).unwrap().name(), "bypass");
    let modes = of(r#"{"mode": "review", "modes": {"review": {}}}"#).unwrap();
    assert_eq!(modes.choose(None, false).unwrap().name(), "review");
}

#[test]
fn a_starting_mode_that_cannot_be_read_names_the_file_and_the_modes() {
    for text in [
        r#"{"mode": 3}"#,
        r#"{"mode": "nosuch"}"#,
        r#"{"mode": "nosuch", "modes": {"review": {}}}"#,
    ] {
        let error = of(text).unwrap_err();
        assert!(
            error.contains("/c/settings.json") && error.contains("`mode`"),
            "{error}"
        );
        if text.contains("nosuch") {
            assert!(error.contains("default, plan, bypass"), "{error}");
        }
    }
}

#[test]
fn shift_tab_goes_round_every_mode() {
    let modes = of(r#"{"modes":{"review":{}}}"#).unwrap();
    let mut now = modes.named("default").unwrap();
    let mut seen = vec![];
    for _ in 0..5 {
        now = modes.after(&now);
        seen.push(now.name().to_string());
    }
    assert_eq!(seen, ["plan", "bypass", "review", "default", "plan"]);
}
