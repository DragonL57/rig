use serde_json::json;

use super::*;

/// A settings file of its own for a test, holding `text`.
fn file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rig-settings-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_change_keeps_the_rest() {
    let path = file(
        "kept",
        r#"{"modes":{"review":{"allow":["bash"]}},"model":"old"}"#,
    );
    save_to(&path, |settings| {
        settings.insert("model".into(), json!("gpt-6-sol"));
    })
    .unwrap();
    let kept = read_from(&path).unwrap();
    assert_eq!(kept["modes"]["review"]["allow"][0], "bash");
    assert_eq!(kept["model"], "gpt-6-sol");
}

#[test]
fn no_file_and_an_empty_one_hold_nothing() {
    let path = file("empty", " \n");
    assert_eq!(read_from(&path), Ok(Settings::new()));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(read_from(&path), Ok(Settings::new()));
    // The first thing kept there makes it.
    save_to(&path, |settings| {
        settings.insert("provider".into(), json!("openai"));
    })
    .unwrap();
    assert_eq!(read_from(&path).unwrap()["provider"], "openai");
}

#[test]
fn what_is_no_json_object_is_an_error_and_never_written_over() {
    for text in ["{\"local\": [],\n}", "[]", "\"openai\"", "not json"] {
        let path = file("broken", text);
        let why = read_from(&path).unwrap_err();
        assert!(why.contains("settings.json is not a JSON object"), "{why}");
        assert!(why.contains(" at line "), "{why}");
        let saved = save_to(&path, |settings| {
            settings.insert("model".into(), json!("new"));
        });
        assert_eq!(saved.unwrap_err().to_string(), why);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}
