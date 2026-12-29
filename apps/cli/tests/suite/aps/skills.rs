//! §7.1 skills, and the Agent Skills specification (agentskills.io/specification) that decides
//! which skills are valid. Host choice (G3): a skill adds no tool; the context of the first
//! request lists each valid skill's name, description and the absolute path of its `SKILL.md`;
//! an invalid one is not listed and is reported on stderr and in the log, by its path.

use serde_json::Value;

use super::kit::{Lab, Plugin, Says, answering, ok, stderr};
use crate::common::model::said;

/// Each skill's `SKILL.md` text under `skills/<dir>`, written into one plugin; which of them the
/// first request lists (by the absolute path of their `SKILL.md`), and the run's stderr. A valid
/// skill beside them must be listed.
fn listing(lab: &Lab, plugin: &Plugin, texts: &[(&str, String)]) -> (Vec<bool>, String) {
    plugin.skill("control-skill", "CONTROL-SKILL-MARK");
    for (dir, text) in texts {
        plugin.skill_text(dir, text);
    }
    let model = answering("Done.");
    let out = lab.exec(&model, &[plugin], &[], "go");
    ok(&out);
    let first = said(&model, 0);
    assert!(first.contains("CONTROL-SKILL-MARK"), "{first}");
    let listed = (texts.iter())
        .map(|(dir, _)| first.contains(&plugin.skill_md(dir)))
        .collect();
    (listed, stderr(&out))
}

/// A `SKILL.md` with the frontmatter lines `front`.
fn skill(front: &str) -> String {
    format!("---\n{front}\n---\n\n# Instructions\n\nDo the thing.\n")
}

/// Which of the `(dir, frontmatter)` skills are listed. Lines that hold `MARK` keep their own
/// fields (the mark numbered); the others are given a description.
fn listed(fronts: &[(&str, &str)]) -> Vec<bool> {
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let texts: Vec<(&str, String)> = (fronts.iter().enumerate())
        .map(|(at, (dir, front))| {
            let front = if front.contains("MARK") {
                front.replace("MARK", &format!("MARK-{at}-"))
            } else {
                format!("{front}\ndescription: Does a thing. MARK-{at}-")
            };
            (*dir, skill(&front))
        })
        .collect();
    listing(&lab, &plugin, &texts).0
}

#[test]
fn core_7_1_each_skill_is_listed_with_its_name_description_and_path() {
    // §7.1: "Each immediate child directory containing a path named exactly `SKILL.md` that
    // resolves to a regular file is treated as one skill." G3: the context lists its name, its
    // description and where its `SKILL.md` is.
    let lab = Lab::new();
    let plugin = lab.plugin("reports-plugin");
    plugin.skill("summarize", "Summarizes reports. SUMMARIZE-MARK");
    plugin.skill("deploy", "Deploys the service. DEPLOY-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    for (name, mark) in [("summarize", "SUMMARIZE-MARK"), ("deploy", "DEPLOY-MARK")] {
        assert!(first.contains(name), "{first}");
        assert!(first.contains(mark), "{first}");
        assert!(first.contains(&plugin.skill_md(name)), "{first}");
    }
}

#[test]
fn core_7_1_a_skill_adds_no_tool() {
    // G3: "a skill adds no tool". The tools offered are those of a run without plugins.
    let lab = Lab::new();
    let names = |request: &Value| -> Vec<String> {
        (request["tools"].as_array().unwrap().iter())
            .map(|tool| tool["function"]["name"].as_str().unwrap().to_string())
            .collect()
    };
    let bare = answering("Done.");
    ok(&lab.exec(&bare, &[], &[], "go"));
    let plugin = lab.plugin("probe");
    plugin.skill("summarize", "SUMMARIZE-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    assert!(said(&model, 0).contains("SUMMARIZE-MARK"));
    assert_eq!(names(&model.requests()[0]), names(&bare.requests()[0]));
}

#[test]
fn core_7_1_skills_are_not_searched_for_deeper() {
    // §7.1: "Clients MUST NOT recursively search deeper descendants for additional skills."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write(
        "skills/group/nested/SKILL.md",
        &skill("name: nested\ndescription: NESTED-SKILL-MARK"),
    );
    plugin.write(
        "skills/top/references/deep/SKILL.md",
        &skill("name: deep\ndescription: DEEP-SKILL-MARK"),
    );
    plugin.skill("top", "TOP-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("TOP-SKILL-MARK"), "{first}");
    assert!(!first.contains("NESTED-SKILL-MARK"), "{first}");
    assert!(!first.contains("DEEP-SKILL-MARK"), "{first}");
}

#[test]
fn core_7_1_the_file_is_named_exactly_skill_md() {
    // §7.1: "containing a path named exactly `SKILL.md`".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.write(
        "skills/lower/skill.md",
        &skill("name: lower\ndescription: LOWER-SKILL-MARK"),
    );
    plugin.write(
        "skills/text/SKILL.txt",
        &skill("name: text\ndescription: TEXT-SKILL-MARK"),
    );
    plugin.write(
        "skills/readme/README.md",
        &skill("name: readme\ndescription: README-SKILL-MARK"),
    );
    plugin.skill("upper", "UPPER-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("UPPER-SKILL-MARK"), "{first}");
    for mark in ["LOWER-SKILL-MARK", "TEXT-SKILL-MARK", "README-SKILL-MARK"] {
        assert!(!first.contains(mark), "{mark}: {first}");
    }
}

#[test]
fn core_7_1_skill_md_must_be_a_regular_file() {
    // §7.1: "a path named exactly `SKILL.md` that resolves to a regular file".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.dir("skills/folder/SKILL.md");
    plugin.write(
        "skills/SKILL.md",
        &skill("name: skills\ndescription: LOOSE-SKILL-MARK"),
    );
    plugin.skill("real", "REAL-SKILL-MARK");
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("REAL-SKILL-MARK"), "{first}");
    assert!(!first.contains("LOOSE-SKILL-MARK"), "{first}");
    assert!(!first.contains(&plugin.skill_md("folder")), "{first}");
}

#[test]
fn core_4_1_a_skill_md_resolving_outside_the_root_is_skipped() {
    // §4.1: "If a discovered `SKILL.md` does not resolve within the plugin root, the client MUST
    // skip that skill under §7.1."; symlinks MAY resolve within the root.
    let lab = Lab::new();
    let outside = lab.root.join("outside.md");
    std::fs::write(
        &outside,
        skill("name: escaped\ndescription: ESCAPED-SKILL-MARK"),
    )
    .unwrap();
    let plugin = lab.plugin("probe");
    plugin.link("skills/escaped/SKILL.md", &outside);
    plugin.write(
        "docs/inner.md",
        &skill("name: inner\ndescription: INNER-SKILL-MARK"),
    );
    plugin.link("skills/inner/SKILL.md", &plugin.root.join("docs/inner.md"));
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("INNER-SKILL-MARK"), "{first}");
    assert!(!first.contains("ESCAPED-SKILL-MARK"), "{first}");
}

#[test]
fn agent_skills_the_name_matches_its_directory() {
    // Agent Skills, `name`: "Must match the parent directory name"; §7.1: "If a discovered skill
    // does not conform to the Agent Skills specification, the client MUST skip that skill".
    assert_eq!(
        listed(&[
            ("summarize", "name: summarize"),
            ("deploy", "name: release")
        ]),
        [true, false]
    );
}

#[test]
fn agent_skills_the_name_is_lowercase_letters_digits_and_hyphens() {
    // Agent Skills, `name`: "May only contain unicode lowercase alphanumeric characters (`a-z`,
    // `0-9`) and hyphens (`-`)"; invalid: "`PDF-Processing` # uppercase not allowed".
    let fronts = [
        ("PDF-Processing", "name: PDF-Processing"),
        ("pdf_processing", "name: pdf_processing"),
        ("pdf.processing", "name: pdf.processing"),
        ("pdf2-v3", "name: pdf2-v3"),
    ];
    assert_eq!(listed(&fronts), [false, false, false, true]);
}

#[test]
fn agent_skills_the_name_has_no_edge_or_double_hyphens() {
    // Agent Skills, `name`: "Must not start or end with a hyphen", "Must not contain consecutive
    // hyphens (`--`)".
    let fronts = [
        ("-pdf", "name: -pdf"),
        ("pdf-", "name: pdf-"),
        ("pdf--processing", "name: pdf--processing"),
    ];
    assert_eq!(listed(&fronts), [false, false, false]);
}

#[test]
fn agent_skills_the_name_is_1_to_64_characters() {
    // Agent Skills, `name`: "Must be 1-64 characters".
    let long = "a".repeat(64);
    let longer = "b".repeat(65);
    let (front_long, front_longer) = (format!("name: {long}"), format!("name: {longer}"));
    let fronts = [
        (long.as_str(), front_long.as_str()),
        (longer.as_str(), front_longer.as_str()),
    ];
    assert_eq!(listed(&fronts), [true, false]);
}

#[test]
fn agent_skills_name_and_description_are_required() {
    // Agent Skills, frontmatter: `name` and `description` are "Required".
    let fronts = [
        ("no-name", "description: Has no name. MARK"),
        ("no-description", "name: no-description\nlicense: MIT MARK"),
        ("empty-name", "name: ''\ndescription: Empty name. MARK"),
    ];
    assert_eq!(listed(&fronts), [false, false, false]);
}

#[test]
fn agent_skills_the_description_is_1_to_1024_characters() {
    // Agent Skills, `description`: "Must be 1-1024 characters".
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let fit = format!("MARK-0-{}", "x".repeat(1024 - 7));
    let over = format!("MARK-1-{}", "y".repeat(1025 - 7));
    let texts = [
        ("fits", skill(&format!("name: fits\ndescription: {fit}"))),
        ("over", skill(&format!("name: over\ndescription: {over}"))),
        ("empty", skill("name: empty\ndescription: ''")),
    ];
    let (listed, _) = listing(&lab, &plugin, &texts);
    assert_eq!(listed, [true, false, false]);
}

#[test]
fn agent_skills_a_skill_md_opens_with_yaml_frontmatter() {
    // Agent Skills: "The `SKILL.md` file must contain YAML frontmatter followed by Markdown
    // content."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let texts = [
        (
            "bare",
            "# bare\n\nname: bare\ndescription: MARK-0- no frontmatter\n".to_string(),
        ),
        (
            "unclosed",
            "---\nname: unclosed\ndescription: MARK-1- never closed\n".to_string(),
        ),
        (
            "broken",
            "---\nname: broken\ndescription: [MARK-2- unbalanced\n---\nBody.\n".to_string(),
        ),
    ];
    let (listed, _) = listing(&lab, &plugin, &texts);
    assert_eq!(listed, [false, false, false]);
}

#[test]
fn agent_skills_compatibility_is_1_to_500_characters() {
    // Agent Skills, `compatibility`: "Must be 1-500 characters if provided".
    let fit = "c".repeat(500);
    let over = "d".repeat(501);
    let (front_fit, front_over) = (
        format!("name: fits\ncompatibility: {fit}"),
        format!("name: over\ncompatibility: {over}"),
    );
    let fronts = [
        ("fits", front_fit.as_str()),
        ("over", front_over.as_str()),
        ("empty", "name: empty\ncompatibility: ''"),
    ];
    assert_eq!(listed(&fronts), [true, false, false]);
}

#[test]
fn agent_skills_optional_fields_are_accepted() {
    // Agent Skills, the optional `license`, `compatibility`, `metadata` (a map from string keys to
    // string values) and `allowed-tools` fields.
    let front = "name: pdf-processing\n\
                 description: Extract PDF text, fill forms, merge files. MARK\n\
                 license: Apache-2.0\n\
                 compatibility: Requires git, docker, jq, and access to the internet\n\
                 metadata:\n  author: example-org\n  version: \"1.0\"\n\
                 allowed-tools: Bash(git:*) Bash(jq:*) Read";
    assert_eq!(listed(&[("pdf-processing", front)]), [true]);
}

#[test]
fn core_7_1_an_invalid_skill_is_reported_by_its_path_on_stderr_and_in_the_log() {
    // §7.1: "The client SHOULD report the invalid skill." Host choice: rig reports it on stderr in
    // `exec` and in the log, naming the skill's path.
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    let texts = [("misnamed", skill("name: other-name\ndescription: MARK-0-"))];
    let (listed, stderr) = listing(&lab, &plugin, &texts);
    assert_eq!(listed, [false]);
    let path = plugin.root.join("skills/misnamed");
    let path = path.to_str().unwrap();
    assert!(stderr.contains(path), "{stderr}");
    let log = lab.log();
    assert!(log.contains(path), "{log}");
}

#[test]
fn core_7_1_an_invalid_skill_leaves_the_other_components_loading() {
    // §7.1: "the client MUST skip that skill and continue loading other skills and component
    // types."
    let lab = Lab::new();
    let plugin = lab.plugin("probe");
    plugin.skill_text(
        "Broken",
        &skill("name: Broken\ndescription: BROKEN-SKILL-MARK"),
    );
    plugin.skill("fine", "FINE-SKILL-MARK");
    let hook = lab.handler("context");
    let says = Says::always(r#"{"additional_context":"HOOKS-STILL-LOAD"}"#);
    plugin.on(&[("SessionStart", &hook, &says)]);
    let model = answering("Done.");
    ok(&lab.exec(&model, &[&plugin], &[], "go"));
    let first = said(&model, 0);
    assert!(first.contains("FINE-SKILL-MARK"), "{first}");
    assert!(first.contains("HOOKS-STILL-LOAD"), "{first}");
    assert!(!first.contains("BROKEN-SKILL-MARK"), "{first}");
}

#[test]
fn core_4_1_a_skill_folder_that_resolves_outside_the_root_is_not_read() {
    // §4.1: "When a client discovers, reads, or executes a file or directory supplied by the
    // plugin package, the filesystem-resolved path MUST remain within the filesystem-resolved
    // plugin root ... clients MUST reject package paths that resolve outside it." A folder under
    // `skills/` that links outside is rejected as it is found, before anything in it is read, and
    // reported (§4.1, "SHOULD report"), whatever it holds.
    let lab = Lab::new();
    let elsewhere = lab.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("notes.md"), "not a skill").unwrap();
    let plugin = lab.plugin("probe");
    plugin.skill("kept", "KEPT-SKILL-MARK");
    plugin.link("skills/away", &elsewhere);
    let model = answering("Done.");
    let out = lab.exec(&model, &[&plugin], &[], "go");
    ok(&out);
    assert!(said(&model, 0).contains("KEPT-SKILL-MARK"));
    let told = stderr(&out);
    assert!(told.contains("away") && told.contains("outside"), "{told}");
}
