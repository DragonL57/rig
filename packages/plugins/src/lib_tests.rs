use std::path::{Path, PathBuf};

use serde_json::Value;

use super::*;

/// A check that finds nothing wrong: the schemas are the app's to apply.
pub(crate) struct Lenient;

impl Check for Lenient {
    fn mismatches(&self, _: &Definition, _: &Value) -> Vec<String> {
        vec![]
    }
}

/// A fresh folder of its own, filesystem-resolved.
pub(crate) fn folder(name: &str) -> PathBuf {
    static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let made = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("rig-plugins-{}-{made}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dunce::canonicalize(dir).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const MANIFEST_TEXT: &str =
    r#"{"$schema":"https://agent-plugins.org/schemas/1.1.0/plugin.schema.json","name":"probe"}"#;

#[test]
fn a_plugin_loads_its_skills_and_its_data_folder_is_made() {
    let root = folder("plugin");
    let data = folder("data");
    write(&root, "plugin.json", MANIFEST_TEXT);
    write(
        &root,
        "skills/sum/SKILL.md",
        "---\nname: sum\ndescription: Sums.\n---\nBody.\n",
    );
    let (plugins, problems) = load(std::slice::from_ref(&root), &data, &Lenient);
    assert_eq!(problems, []);
    let plugin = &plugins[0];
    assert_eq!(plugin.name, "probe");
    assert_eq!(plugin.root, root);
    assert!(plugin.data.is_dir());
    assert_eq!(plugin.skills[0].path, root.join("skills/sum/SKILL.md"));
}

#[test]
fn a_folder_that_is_not_there_is_reported_and_the_rest_load() {
    let root = folder("plugin");
    write(&root, "plugin.json", MANIFEST_TEXT);
    let missing = root.join("missing");
    let (plugins, problems) = load(&[missing.clone(), root], &folder("data"), &Lenient);
    assert_eq!(plugins.len(), 1);
    assert_eq!(problems[0].path, missing);
}

#[test]
fn the_same_folder_given_twice_loads_once() {
    let root = folder("plugin");
    write(&root, "plugin.json", MANIFEST_TEXT);
    let (plugins, _) = load(&[root.clone(), root], &folder("data"), &Lenient);
    assert_eq!(plugins.len(), 1);
}

#[test]
fn each_installed_instance_has_a_data_folder_of_its_own() {
    let (one, two) = (Path::new("/a/tools"), Path::new("/b/tools"));
    assert_eq!(instance("tools", one), instance("tools", one));
    assert_ne!(instance("tools", one), instance("tools", two));
    assert!(instance("tools", one).starts_with("tools-"));
}
