use contracts::catalog::Effort;

use super::*;
use crate::Kind;

fn bases(hosts: &[Host]) -> Vec<(&str, &str)> {
    (hosts.iter())
        .map(|host| (host.id.as_str(), host.base.as_str()))
        .collect()
}

#[test]
fn the_well_known_hosts_are_looked_for_where_each_listens_by_default() {
    let found = hosts(None, Known::Looked, vec![]);
    assert_eq!(
        bases(&found),
        [
            ("local", "http://127.0.0.1:7117/v1"),
            ("ollama", "http://127.0.0.1:11434/v1"),
            ("lmstudio", "http://127.0.0.1:1234/v1"),
            ("llama.cpp", "http://127.0.0.1:8080/v1"),
        ]
    );
}

#[test]
fn ollama_is_looked_for_where_its_own_variable_says() {
    let at = |host| {
        bases(&hosts(Some(host), Known::Looked, vec![]))[1]
            .1
            .to_string()
    };
    assert_eq!(at("192.168.1.5"), "http://192.168.1.5:11434/v1");
    assert_eq!(at("0.0.0.0:11500"), "http://127.0.0.1:11500/v1");
    assert_eq!(at("https://box.lan:443/"), "https://box.lan:443/v1");
    assert_eq!(at(" "), "http://127.0.0.1:11434/v1");
}

#[test]
fn the_settings_hosts_are_added_and_one_replaces_a_known_host_of_its_name() {
    let named = vec![
        Host {
            key: "k".into(),
            ..Host::named(" Studio ", "http://studio.lan:8080").unwrap()
        },
        Host::named("ollama", "http://gpu.lan:11434/v1/").unwrap(),
    ];
    assert_eq!(Host::named(" ", "http://h:1"), None);
    assert_eq!(Host::named("box", " "), None);
    let found = hosts(None, Known::Looked, named.clone());
    assert_eq!(
        bases(&found),
        [
            ("local", "http://127.0.0.1:7117/v1"),
            ("lmstudio", "http://127.0.0.1:1234/v1"),
            ("llama.cpp", "http://127.0.0.1:8080/v1"),
            ("studio", "http://studio.lan:8080/v1"),
            ("ollama", "http://gpu.lan:11434/v1"),
        ]
    );
    assert_eq!(found[3].name, "Studio");
    assert_eq!(found[3].key, "k");
    let only = hosts(None, Known::Skipped, named);
    assert_eq!(bases(&only).len(), 2, "the settings' own alone: {only:?}");
}

#[test]
fn a_custom_address_with_a_path_is_kept_as_written() {
    assert_eq!(base("http://h:1/api/v1/"), "http://h:1/api/v1");
    assert_eq!(base("h:1"), "h:1/v1");
}

#[test]
fn a_host_anywhere_keeps_its_kind_and_what_the_settings_say_of_its_models() {
    let work = Host {
        kind: Kind::Any,
        key: "sk".into(),
        models: vec!["big".into()],
        context: 200_000,
        output: 16_000,
        efforts: Effort::ALL.to_vec(),
        ..Host::named("Work", "https://llm.work.example/api/v1").unwrap()
    };
    let found = hosts(None, Known::Skipped, vec![work.clone()]);
    assert_eq!(bases(&found), [("work", "https://llm.work.example/api/v1")]);
    assert_eq!(found, [work]);
    // The well-known ones are servers on this machine.
    let known = hosts(None, Known::Looked, vec![]);
    assert!(known.iter().all(|host| host.kind == Kind::Local));
}

#[test]
fn a_known_host_named_at_another_address_keeps_the_levels_its_models_take() {
    let levels = |named: Vec<Host>| hosts(None, Known::Looked, named).pop().unwrap().efforts;
    let moved = Host::named("local", "http://127.0.0.1:7200").unwrap();
    assert_eq!(levels(vec![moved.clone()]), [Effort::Off, Effort::High]);
    // What the settings say of them comes first.
    let said = Host {
        efforts: Effort::ALL.to_vec(),
        ..moved
    };
    assert_eq!(levels(vec![said]), Effort::ALL);
}
