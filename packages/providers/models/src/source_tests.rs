use std::time::{Duration, SystemTime};

use super::*;

/// An answer of `status`, with the ETag `tag` when there is one, and `body`.
fn answer(status: u16, tag: Option<&str>, body: &str) -> Reply {
    let headers = tag.map(|tag| ("etag".to_string(), tag.to_string()));
    Reply {
        status,
        headers: headers.into_iter().collect(),
        body: body.into(),
    }
}

/// A config directory with a cached catalog of `text` last fetched two days ago, and its ETag.
fn kept(name: &str, text: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rig-source-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (cache, etag) = (dir.join(KEPT.0), dir.join(KEPT.1));
    store::save(&cache, text).unwrap();
    store::save(&etag, "\"v1\"").unwrap();
    age(&cache, Duration::from_secs(48 * 3600));
    (cache, etag)
}

fn age(path: &Path, by: Duration) {
    let file = std::fs::File::options().append(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - by).unwrap();
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).unwrap().modified().unwrap()
}

#[test]
fn a_catalog_fetched_within_the_hour_is_not_asked_for_again() {
    let (cache, etag) = kept("fresh", "{\n}");
    age(&cache, Duration::from_secs(60));
    let asked = settle(&cache, &etag, |_| panic!("asked")).unwrap();
    assert!(!asked);
}

#[test]
fn a_catalog_fetched_hours_ago_is_asked_for_again() {
    // A model released this morning must not wait for tomorrow: an unchanged catalog costs a 304.
    let (cache, etag) = kept("hours", "{\n}");
    age(&cache, Duration::from_secs(2 * 3600));
    let mut asked = false;
    let settled = settle(&cache, &etag, |_| {
        asked = true;
        Ok(answer(304, None, ""))
    });
    assert_eq!(settled, Ok(false));
    assert!(asked, "a two-hour-old catalog is asked for");
}

#[test]
fn an_unchanged_catalog_is_kept_another_hour() {
    let (cache, etag) = kept("unchanged", "{\n}");
    let mut sent = None;
    let settled = settle(&cache, &etag, |tag| {
        sent = tag.map(str::to_string);
        Ok(answer(304, None, ""))
    });
    assert_eq!(settled, Ok(false));
    assert_eq!(sent.as_deref(), Some("\"v1\""));
    assert_eq!(store::read(&cache).as_deref(), Some("{\n}"));
    let age = SystemTime::now().duration_since(modified(&cache)).unwrap();
    assert!(age < Duration::from_secs(60), "fresh for another hour");
}

#[test]
fn a_cache_cut_short_is_asked_for_whole() {
    // Its ETag stands for a whole catalog: sent, it would be answered 304 and the cut copy kept.
    let (cache, etag) = kept("cut", "{\"openai\": {\"name\": ");
    let mut sent = Some("unset".to_string());
    let settled = settle(&cache, &etag, |tag| {
        sent = tag.map(str::to_string);
        Ok(answer(200, Some("\"v2\""), "{}"))
    });
    assert_eq!(settled, Ok(true));
    assert_eq!(sent, None, "no If-None-Match");
    let whole = Catalog::open(&cache);
    assert!(
        whole.is_some_and(|c| c.ids().is_empty()),
        "the whole answer"
    );
    assert_eq!(store::read(&etag).as_deref(), Some("\"v2\""));
}

#[test]
fn a_catalog_an_earlier_rig_kept_is_asked_for_whole() {
    // One document on one line is read whole at every start: unchanged at models.dev, it would
    // be answered 304 and never kept as lines.
    let (cache, etag) = kept("earlier", "{\"acme\":{\"name\":\"Acme\",\"models\":{}}}");
    let mut sent = Some("unset".to_string());
    let settled = settle(&cache, &etag, |tag| {
        sent = tag.map(str::to_string);
        Ok(answer(200, Some("\"v2\""), "{}"))
    });
    assert_eq!(settled, Ok(true));
    assert_eq!(sent, None, "no If-None-Match");
}

#[test]
fn a_provider_that_does_not_read_is_left_out_of_what_is_kept_alone() {
    // A refresh reads the document a provider at a time: one models.dev wrote wrong costs itself,
    // not the models of all the others.
    let (cache, etag) = kept("odd", "{\n}");
    let model = |name: &str| {
        format!(
            r#"{{"name":"{name}","modalities":{{"output":["text"]}},"capabilities":{{"tools":{{"supported":true}}}},
            "api":{{"chat-completions":{{"base_url":"https://api.acme.dev/v1"}}}}}}"#
        )
    };
    let document = format!(
        r#"{{"odd":{{"name":7}},"acme":{{"name":"Acme","models":{{"m":{}}}}}}}"#,
        model("M")
    );
    let settled = settle(&cache, &etag, |_| {
        Ok(answer(200, Some("\"v2\""), &document))
    });
    assert_eq!(settled, Ok(true));
    let catalog = Catalog::open(&cache).unwrap();
    assert_eq!(catalog.ids(), ["acme"]);
}

#[test]
fn a_catalog_in_use_is_read_from_the_file_it_opened_after_a_refresh_replaced_it() {
    // A session asks for a provider at any time, and another process's refresh does not wait.
    let document = |name: &str| {
        let provider = |id: &str| format!(r#""{id}":{{"name":"{name} {id}","models":{{}}}}"#);
        format!("{{\n{},\n{}\n}}\n", provider("a"), provider("b"))
    };
    let (cache, _) = kept("replaced", &document("Old, and longer,"));
    let catalog = Catalog::open(&cache).unwrap();
    assert_eq!(catalog.provider("a").unwrap().name(), "Old, and longer, a");
    store::save(&cache, &document("New")).unwrap();
    assert_eq!(catalog.provider("b").unwrap().name(), "Old, and longer, b");
    let read = Catalog::open(&cache).unwrap();
    assert_eq!(read.provider("b").unwrap().name(), "New b");
}

#[test]
fn an_answer_that_is_no_whole_document_changes_nothing() {
    let (cache, etag) = kept("html", "{\n}");
    for body in [
        "<html>busy</html>",
        "{\"acme\":{\"name\":\"Acme\"",
        "[1,2]",
        "",
    ] {
        let settled = settle(&cache, &etag, |_| Ok(answer(200, Some("\"v2\""), body)));
        assert!(settled.is_err(), "{body:?}");
    }
    assert_eq!(store::read(&cache).as_deref(), Some("{\n}"));
    assert_eq!(store::read(&etag).as_deref(), Some("\"v1\""));
}

#[test]
fn a_failed_refresh_changes_nothing() {
    let (cache, etag) = kept("failed", "{\n}");
    let before = modified(&cache);
    let settled = settle(&cache, &etag, |_| Ok(answer(500, None, "")));
    assert_eq!(settled, Err("models.dev answered 500".into()));
    assert_eq!(modified(&cache), before);
}

#[test]
fn the_copy_an_older_rig_kept_goes_once_there_is_a_new_one() {
    // It does not say what a model takes: read, it would have rig blind to pictures.
    let (cache, etag) = kept("older", "{\n}");
    let older = [
        cache.with_file_name("models.json"),
        cache.with_file_name("models.etag"),
    ];
    older
        .iter()
        .for_each(|file| store::save(file, "{}").unwrap());
    let unchanged = settle(&cache, &etag, |_| Ok(answer(304, None, "")));
    assert_eq!(unchanged, Ok(false));
    assert!(older.iter().all(|file| file.exists()));
    age(&cache, Duration::from_secs(2 * 3600));
    let settled = settle(&cache, &etag, |_| Ok(answer(200, Some("\"v2\""), "{}")));
    assert_eq!(settled, Ok(true));
    assert!(!older.iter().any(|file| file.exists()));
    assert_eq!(store::read(&etag).as_deref(), Some("\"v2\""));
}
