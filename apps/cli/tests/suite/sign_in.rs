//! Signing out, and a run that cannot think as asked (not signed in, or at a level its model
//! lacks): it stops before any model.

use crate::common::home::{FAKE_KEY, Home, text};

#[test]
fn logout_forgets_every_saved_sign_in_without_showing_it() {
    let home = Home::new();
    let config = home.path().join("config/rig");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("credentials"), FAKE_KEY).unwrap();
    std::fs::write(config.join("openai.json"), "{\"access_token\": \"secret\"}").unwrap();
    let out = home.run(&["logout"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(shown.contains("OpenRouter: signed out"), "{shown}");
    assert!(shown.contains("OpenAI: signed out"), "{shown}");
    assert!(!shown.contains(FAKE_KEY) && !shown.contains("secret"));
    assert!(!config.join("credentials").exists() && !config.join("openai.json").exists());
    let again = text(&home.run(&["logout"]).stdout);
    assert!(again.contains("No saved sign-in."), "{again}");
}

#[test]
fn a_provider_not_signed_in_and_a_level_the_model_lacks_stop_before_any_model() {
    let home = Home::new();
    // (arguments, whether the OpenRouter key is set, what stderr says)
    let cases: &[(&[&str], bool, &str)] = &[
        (&["exec", "fix the tests"], false, "not signed in"),
        (
            &["exec", "--provider", "openai", "x"],
            true,
            "not signed in",
        ),
        (
            &[
                "exec",
                "-m",
                "openai/gpt-6.3-astra",
                "--reasoning",
                "ultra",
                "x",
            ],
            true,
            "--reasoning ultra: openai/gpt-6.3-astra takes low, medium, high, xhigh, max",
        ),
    ];
    for (args, key, said) in cases {
        let out = match key {
            true => home.run_with_key(args),
            false => home.run(args),
        };
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(said), "{args:?}: {stderr}");
    }
}

#[test]
fn signed_out_says_how_to_sign_in_to_the_provider_in_use() {
    let home = Home::new();
    let cases: &[(&str, &str, &str)] = &[
        (
            "anthropic",
            "not signed in to Anthropic",
            "ANTHROPIC_API_KEY",
        ),
        ("openai", "not signed in to OpenAI", "OPENAI_API_KEY"),
    ];
    for (provider, said, variable) in cases {
        let out = home.run_with_key(&["exec", "--provider", provider, "x"]);
        assert_eq!(out.status.code(), Some(3), "{provider}");
        let stderr = text(&out.stderr);
        assert!(
            stderr.contains(said) && stderr.contains(variable) && stderr.contains("/login"),
            "{provider}: {stderr}"
        );
        assert!(
            !stderr.contains("OPENROUTER_API_KEY"),
            "{provider}: {stderr}"
        );
    }
}

#[test]
fn logout_names_a_host_whose_key_stays_in_the_settings() {
    // The bug: it said that nothing was saved, and the next run still called the host with its key.
    let home = Home::new();
    let settings = serde_json::json!({
        "hosts": [{"name": "work", "url": "https://llm.example/v1", "key": "sk-of-the-host"}],
        "local": [{"name": "box", "url": "http://localhost:8080"}],
    });
    home.with_settings(&settings);
    let out = home.run(&["logout"]);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!stdout.contains("No saved sign-in."), "{stdout}");
    assert!(
        stderr.contains("work's key is still in") && stderr.contains("rig/settings.json"),
        "{stderr}"
    );
    assert!(!stderr.contains("box") && !stderr.contains("sk-of-the-host"));
    // The person's file is left as it is.
    let kept = std::fs::read_to_string(home.path().join("config/rig/settings.json")).unwrap();
    assert_eq!(kept, settings.to_string());
}

#[test]
fn logout_removes_the_keys_rig_saved_for_hosts_and_names_the_ones_written_by_hand() {
    let home = Home::new();
    let settings = serde_json::json!({"hosts": [
        {"name": "mine", "url": "https://mine.example/v1", "key": "sk-by-hand"},
        {"name": "work", "url": "https://llm.example/v1", "saved_key": true},
    ]});
    home.with_settings(&settings);
    let config = home.path().join("config/rig");
    let (saved, own) = (config.join("host-key-work"), config.join("key-notes"));
    std::fs::write(&saved, "sk-of-login\n").unwrap();
    // A file the person put there is no key rig saved.
    std::fs::write(&own, "mine").unwrap();
    let out = home.run(&["logout"]);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!saved.exists(), "{stderr}");
    assert!(own.exists(), "{stdout}");
    assert_eq!(stdout, "work: signed out\n");
    let kept = std::fs::read_to_string(config.join("settings.json")).unwrap();
    assert_eq!(kept, settings.to_string());
    assert!(stderr.contains("mine's key is still in"), "{stderr}");
    assert!(!stderr.contains("work's key"), "{stderr}");
    assert!(!stdout.contains("sk-") && !stderr.contains("sk-"));
}
