use super::*;

fn skill(name: &str, description: &str) -> ::plugins::Skill {
    ::plugins::Skill {
        name: name.into(),
        description: description.into(),
        path: PathBuf::from(format!("/p/skills/{name}/SKILL.md")),
    }
}

fn plugin(skills: Vec<::plugins::Skill>) -> Plugin {
    Plugin {
        name: "p".into(),
        root: "/p".into(),
        data: "/d".into(),
        skills,
        servers: vec![],
        handlers: vec![],
    }
}

#[test]
fn skills_are_listed_one_a_line_with_where_to_read_them() {
    let plugins = Plugins::of(vec![plugin(vec![skill("sum", "Sums\n  things.")])], vec![]);
    let listed = plugins.skills();
    assert!(listed.starts_with("<skills>\n"), "{listed}");
    assert!(
        listed.contains("\n- sum: Sums things. (/p/skills/sum/SKILL.md)\n</skills>"),
        "{listed}"
    );
    assert_eq!(Plugins::of(vec![plugin(vec![])], vec![]).skills(), "");
}

#[test]
fn problems_are_told_once() {
    let plugins = Plugins::of(vec![], vec!["rig: plugin /x: not loaded\n".into()]);
    assert_eq!(
        plugins.untold().as_deref(),
        Some("rig: plugin /x: not loaded\n")
    );
    assert_eq!(plugins.untold(), None);
}

#[test]
fn a_prompt_with_no_hooks_is_taken_as_it_is() {
    let taken =
        Plugins::of(vec![plugin(vec![])], vec![]).taken("s", "/w", "go", Opening::New, &|| false);
    assert!(matches!(taken, Taken::Prompt(prompt) if prompt == "go"));
}

#[test]
fn contexts_are_tagged_as_data() {
    assert_eq!(tagged(&[]), "");
    assert_eq!(
        tagged(&["a".into(), "b".into()]),
        "<hook_context>\na\n</hook_context>\n<hook_context>\nb\n</hook_context>"
    );
}

#[test]
fn the_settings_name_folders_the_home_expanded() {
    let settings = serde_json::from_str(r#"{"plugins": ["/abs/one", "~/two", 3, "three"]}"#);
    let found = from_settings(&settings.unwrap(), Path::new("/config/rig"));
    assert_eq!(found[0], PathBuf::from("/abs/one"));
    assert!(
        found[1].ends_with("two") && found[1].is_absolute(),
        "{found:?}"
    );
    assert_eq!(found[2], PathBuf::from("/config/rig/three"));
    assert_eq!(found.len(), 3);
}

#[test]
fn a_skill_is_a_command_whose_task_is_to_read_and_follow_it() {
    let long = "word ".repeat(40);
    let plugins = Plugins::of(
        vec![plugin(vec![skill("sum", "Sums."), skill("long", &long)])],
        vec![],
    );
    let commands = plugins.commands();
    assert_eq!(commands[0], ("sum".into(), "Sums.".into()));
    assert_eq!(commands[1].1.chars().count(), MOST_SAID + 1, "{commands:?}");
    assert_eq!(
        plugins.skill_task("/sum the March report").as_deref(),
        Some(
            "Use the skill sum: read /p/skills/sum/SKILL.md with bash and follow it.\n\nthe March report"
        )
    );
    assert_eq!(
        plugins.skill_task(" /sum ").as_deref(),
        Some("Use the skill sum: read /p/skills/sum/SKILL.md with bash and follow it.")
    );
    assert_eq!(plugins.skill_task("/summary"), None);
    assert_eq!(plugins.skill_task("sum it"), None);
}
