use contracts::catalog::Effort;

use super::super::catalog;
use super::*;

#[test]
fn the_settings_name_hosts_with_a_key_or_none() {
    let settings = r#"{"provider": "openai", "local": [
        {"name": "box", "url": "http://box.lan:8080", "key": "k"},
        {"name": "mlx", "url": "http://127.0.0.1:9000/v1"},
        "not a host"]}"#;
    let hosts = named(&serde_json::from_str(settings).unwrap());
    assert_eq!(hosts[0].name, "box");
    assert_eq!(hosts[0].base, "http://box.lan:8080/v1");
    assert_eq!(hosts[0].key, "k");
    assert_eq!((hosts[1].name.as_str(), hosts[1].key.as_str()), ("mlx", ""));
    assert_eq!(hosts.len(), 2, "one with no name is none");
    assert!(hosts.iter().all(|host| host.kind == Kind::Local));
    assert_eq!(named(&Settings::new()), []);
}

#[test]
fn the_settings_name_hosts_anywhere_with_what_they_say_of_their_models() {
    let settings = r#"{"local": [{"name": "mlx", "url": "http://127.0.0.1:9000"}],
        "hosts": [{"name": "work", "url": "https://llm.example/v1", "key": "sk",
                   "models": ["big", 7], "context": 200000, "output": 16000,
                   "reasoning": true}]}"#;
    let hosts = named(&serde_json::from_str(settings).unwrap());
    assert_eq!(hosts[0].kind, Kind::Local);
    let work = &hosts[1];
    assert_eq!((work.name.as_str(), work.kind), ("work", Kind::Any));
    assert_eq!(work.models, ["big"]);
    assert_eq!(
        (work.context, work.output, work.efforts.len()),
        (200_000, 16_000, Effort::ALL.len())
    );
}

#[test]
fn a_host_at_a_providers_address_keeps_what_the_settings_say_of_a_model_the_catalog_lacks() {
    // OpenRouter's address under another name, on a machine whose catalog is still the built-in
    // one: a model released since is known only by what the settings say of it.
    let host = Host {
        id: "hlb".into(),
        name: "hlb".into(),
        kind: Kind::Any,
        base: "https://openrouter.ai/api/v1".into(),
        key: "sk".into(),
        models: vec!["lab/released-today".into()],
        context: 1_048_576,
        output: 393_216,
        efforts: Effort::ALL.to_vec(),
    };
    assert!(stands_for(&host).is_some());
    let model = entry(&host, "lab/released-today");
    assert_eq!(model.efforts, Effort::ALL);
    assert_eq!((model.context, model.output), (1_048_576, 393_216));
    // Without the word of the settings, the catalog's (none known) stands.
    let unsaid = Host {
        context: 0,
        output: 0,
        efforts: vec![],
        ..host
    };
    assert!(entry(&unsaid, "lab/released-today").efforts.is_empty());
}

#[test]
fn what_a_host_says_of_a_model_it_lists_lies_over_the_catalogs_word() {
    let known = catalog().known("anthropic/claude-haiku-5.5").unwrap();
    assert!(!known.efforts.is_empty() && known.output > 0);
    let host = Host {
        kind: Kind::Any,
        base: "https://llm.example/v1".into(),
        // The host's own word of this model comes before the settings' for all of its models.
        context: 7_000,
        ..Host::default()
    };
    let mut listed = local::entry(&host, "anthropic/claude-haiku-5.5", 100_000);
    listed.output = 0;
    let model = cataloged(&host, listed.clone());
    assert_eq!((model.context, model.output), (100_000, known.output));
    assert_eq!(
        (&model.name, &model.efforts, model.marks),
        (&known.name, &known.efforts, known.marks)
    );
    let every = Host {
        efforts: Effort::ALL.to_vec(),
        ..host.clone()
    };
    let model = cataloged(&every, listed.clone());
    assert_eq!(model.efforts, Effort::ALL);
    // A server on this machine runs its own build: the catalog says nothing of it.
    let here = Host {
        kind: Kind::Local,
        ..host
    };
    assert_eq!(cataloged(&here, listed.clone()), listed);
}
