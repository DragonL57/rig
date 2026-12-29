use contracts::history::{HistoryError, Session, Spent, Step, Turn};

use super::*;

/// A directory of its own for one test, by process and name, removed when the test ends
/// however it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rig-sessions-{}-{name}-{}",
            std::process::id(),
            now()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }

    /// A store of its sessions, as the app makes one wherever it needs one.
    fn sessions(&self) -> Sessions {
        Sessions {
            dir: self.0.clone(),
        }
    }

    /// The file of session `id`, as it is on disk.
    fn file(&self, id: &str) -> String {
        std::fs::read_to_string(self.0.join(format!("{id}.jsonl"))).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn turn(goal: &str, at: u64) -> Turn {
    Turn {
        goal: goal.into(),
        answer: "Done.".into(),
        status: "done".into(),
        at,
        steps: vec![],
    }
}

/// Every session with a task.
fn all(sessions: &Sessions) -> Vec<Session> {
    sessions.newest(usize::MAX, &|_| true)
}

/// A session with `id` and one task, written and let go.
fn saved(sessions: &Sessions, id: &str, at: u64) -> Session {
    let mut session = sessions.start();
    session.id = id.into();
    let record = sessions.hold(&session).unwrap();
    record.turn(&turn("a task", at)).unwrap();
    session
}

#[test]
fn a_held_session_is_written_as_it_goes_and_read_back_whole() {
    let scratch = Scratch::new("as-it-goes");
    let sessions = scratch.sessions();
    let mut session = sessions.start();
    session.workspace = "/repo".into();
    session.parent = Some("1-parent".into());
    session.name = "scout".into();
    let record = sessions.hold(&session).unwrap();
    record.turn(&turn("find the parser", 10)).unwrap();
    record.title("The parser").unwrap();
    record.turn(&turn("fix it", 20)).unwrap();
    let back = sessions.load(&session.id).unwrap();
    assert_eq!(
        (
            back.workspace.as_str(),
            back.parent.as_deref(),
            back.name.as_str()
        ),
        ("/repo", Some("1-parent"), "scout")
    );
    assert_eq!(back.title, "The parser");
    let goals: Vec<&str> = back.turns.iter().map(|t| t.goal.as_str()).collect();
    assert_eq!(goals, ["find the parser", "fix it"]);
    assert_eq!(back.updated, 20, "updated when its last task ended");
    // Each change one line, appended: the header first.
    let file = scratch.file(&session.id);
    let kinds: Vec<String> = (file.lines())
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["type"].to_string())
        .collect();
    assert_eq!(
        kinds,
        [r#""session""#, r#""turn""#, r#""title""#, r#""turn""#]
    );
}

#[test]
fn what_names_a_session_is_read_no_further_than_its_title() {
    let scratch = Scratch::new("named");
    let sessions = scratch.sessions();
    let session = sessions.start();
    let record = sessions.hold(&session).unwrap();
    record.turn(&turn("find the parser", 10)).unwrap();
    record.turn(&turn("fix it", 20)).unwrap();
    let named = |title: &str| Named {
        title: title.into(),
        goal: "find the parser".into(),
    };
    assert_eq!(sessions.named(&session.id).unwrap(), named(""));
    record.title("The parser").unwrap();
    let titled = scratch.file(&session.id).len();
    record.turn(&turn("test it", 30)).unwrap();
    assert_eq!(sessions.named(&session.id).unwrap(), named("The parser"));
    let mut file = std::io::Cursor::new(scratch.file(&session.id));
    journal::named(&mut file).unwrap();
    assert_eq!(file.position(), titled as u64);
}

#[test]
fn a_held_session_has_no_second_writer_until_the_first_lets_go() {
    let scratch = Scratch::new("one-writer");
    let sessions = scratch.sessions();
    let session = sessions.start();
    let first = sessions.hold(&session).unwrap();
    first.turn(&turn("one", 1)).unwrap();
    // Another store, as another process makes one, is refused as this one is.
    let elsewhere = scratch.sessions();
    for store in [&sessions, &elsewhere] {
        assert_eq!(
            store.hold(&session).err(),
            Some(HistoryError::Held(session.id.clone()))
        );
    }
    drop(first);
    let again = elsewhere.hold(&session).unwrap();
    again.turn(&turn("two", 2)).unwrap();
    let back = sessions.load(&session.id).unwrap();
    assert_eq!(back.turns.len(), 2);
    assert_eq!(
        scratch
            .file(&session.id)
            .matches(r#""type":"session""#)
            .count(),
        1,
        "a session held again keeps its header"
    );
}

#[test]
fn a_session_let_go_without_a_task_leaves_no_file() {
    let scratch = Scratch::new("no-task");
    let sessions = scratch.sessions();
    let empty = sessions.start();
    let record = sessions.hold(&empty).unwrap();
    record.title("Never ran").unwrap();
    drop(record);
    assert!(!scratch.0.join(format!("{}.jsonl", empty.id)).exists());
    // A session with tasks before is kept, whether or not it ran one more.
    let kept = saved(&sessions, "1-kept", 1);
    drop(sessions.hold(&kept).unwrap());
    assert_eq!(sessions.load("1-kept").unwrap().turns.len(), 1);
}

#[test]
fn a_line_a_crash_cut_short_is_left_out_and_the_next_one_follows_it() {
    let scratch = Scratch::new("cut");
    let sessions = scratch.sessions();
    let session = saved(&sessions, "1-cut", 1);
    let path = scratch.0.join("1-cut.jsonl");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut file, br#"{"type":"turn","goal":"cut sh"#).unwrap();
    // The crashed process has it open no more.
    drop(file);
    assert_eq!(sessions.load("1-cut").unwrap().turns.len(), 1);
    let record = sessions.hold(&session).unwrap();
    record.turn(&turn("after the crash", 2)).unwrap();
    let goals: Vec<String> = (sessions.load("1-cut").unwrap().turns)
        .into_iter()
        .map(|t| t.goal)
        .collect();
    assert_eq!(goals, ["a task", "after the crash"]);
}

#[test]
fn a_line_cut_inside_a_letter_costs_that_line_and_not_the_session() {
    let scratch = Scratch::new("cut-letter");
    let sessions = scratch.sessions();
    let session = saved(&sessions, "1-cut", 1);
    let whole = r#"{"type":"turn","goal":"mend the café"#.as_bytes();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(scratch.0.join("1-cut.jsonl"))
        .unwrap();
    // The last letter takes two bytes, and the crash came after its first.
    std::io::Write::write_all(&mut file, &whole[..whole.len() - 1]).unwrap();
    drop(file);
    assert_eq!(sessions.load("1-cut").unwrap().turns.len(), 1);
    assert_eq!(all(&sessions).len(), 1, "it is still listed");
    // Gone on with, the cut line stands in the middle of the file.
    let record = sessions.hold(&session).unwrap();
    record.turn(&turn("after the crash", 2)).unwrap();
    let listed = all(&sessions);
    let goals: Vec<&str> = listed[0].turns.iter().map(|t| t.goal.as_str()).collect();
    assert_eq!(goals, ["a task", "after the crash"]);
}

#[test]
fn sessions_started_in_the_same_second_never_share_an_id() {
    // Agents spawned in one turn start together, and their ids key their files, their stops
    // and their answers.
    let scratch = Scratch::new("ids");
    let ids: std::collections::HashSet<String> =
        (0..2_000).map(|_| scratch.sessions().start().id).collect();
    assert_eq!(ids.len(), 2_000);
}

#[test]
fn an_id_is_told_from_a_word() {
    let scratch = Scratch::new("ids");
    let id = scratch.sessions().start().id;
    assert!(is_id(&id), "{id}");
    for word in [
        "the",
        "",
        "-",
        "1700000000",
        "1700000000-",
        "1700000000-ab1",
        "1700000000-ab12x",
        "2026-12-24",
        "well-known",
    ] {
        assert!(!is_id(word), "{word}");
    }
}

#[test]
fn a_list_of_hundreds_has_every_session_with_a_task_newest_first() {
    let scratch = Scratch::new("hundreds");
    let sessions = scratch.sessions();
    for n in 0..300 {
        saved(&sessions, &format!("{n}-s"), n);
    }
    std::fs::write(scratch.0.join("1-odd.jsonl"), "not json\n").unwrap();
    // One a crash left with no task: nothing to go on with.
    let header = r#"{"type":"session","id":"2-bare","created":5,"workspace":"/repo"}"#;
    std::fs::write(scratch.0.join("2-bare.jsonl"), format!("{header}\n")).unwrap();
    let listed: Vec<u64> = all(&sessions).iter().map(|s| s.updated).collect();
    assert_eq!(listed, (0..300).rev().collect::<Vec<_>>());
    assert_eq!(
        sessions.load("missing").unwrap_err(),
        HistoryError::NotFound("missing".into())
    );
}

#[test]
fn the_newest_wanted_are_found_by_their_first_lines_and_no_older_one_is_opened() {
    let scratch = Scratch::new("newest");
    let sessions = scratch.sessions();
    std::fs::create_dir_all(&scratch.0).unwrap();
    // By its own name, place and time, with a task or only begun.
    let write = |id: &str, workspace: &str, at: u64, tasks: &str| {
        let header =
            format!(r#"{{"type":"session","id":"{id}","created":1,"workspace":"{workspace}"}}"#);
        let path = scratch.0.join(format!("{id}.jsonl"));
        std::fs::write(&path, format!("{header}\n{tasks}")).unwrap();
        let file = File::options().append(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(at))
            .unwrap();
    };
    let task = |at: u64| {
        format!(r#"{{"type":"turn","goal":"g","answer":"a","status":"done","at":{at}}}"#) + "\n"
    };
    for n in 0..200 {
        write(&format!("else-{n}"), "/else", 1_000 + n, &task(1_000 + n));
    }
    write("oldest", "/here", 1, &task(1));
    write("older", "/here", 2, &task(2));
    // Its title was made after the task of the next one ended.
    write("titled", "/here", 5, &task(3));
    write("newest", "/here", 4, &task(4));
    write("bare", "/here", 6, "");
    let asked = std::sync::Mutex::new(vec![]);
    let found = sessions.newest(3, &|begun| {
        assert!(begun.turns.is_empty(), "no task of it was read");
        asked.lock().unwrap().push(begun.id.clone());
        begun.workspace == "/here"
    });
    let ids: Vec<&str> = found.iter().map(|session| session.id.as_str()).collect();
    // One with no task takes no place.
    assert_eq!(ids, ["newest", "titled", "older"]);
    assert!(found.iter().all(|session| session.turns.len() == 1));
    let asked = asked.into_inner().unwrap();
    assert_eq!(asked.len(), 200 + 4, "none after the last one found");
    assert!(!asked.contains(&"oldest".to_string()));
}

#[test]
fn a_file_that_does_not_start_as_a_session_is_called_so_when_loaded() {
    let scratch = Scratch::new("not-a-session");
    let sessions = scratch.sessions();
    std::fs::create_dir_all(&scratch.0).unwrap();
    std::fs::write(scratch.0.join("1-odd.jsonl"), "not json\n").unwrap();
    let error = sessions.load("1-odd").unwrap_err().to_string();
    assert!(
        error.starts_with("session 1-odd is not a session: "),
        "{error}"
    );
}

#[test]
fn what_a_task_spent_is_kept_and_a_step_that_spent_nothing_says_nothing() {
    let scratch = Scratch::new("spent");
    let sessions = scratch.sessions();
    let session = sessions.start();
    let model = Step {
        what: "model".into(),
        spent: Spent {
            input_tokens: 12_000,
            cached_tokens: 9_000,
            output_tokens: 300,
            cost: 0.0125,
            ..Default::default()
        },
        ..Default::default()
    };
    let call = Step {
        what: "bash".into(),
        ..Default::default()
    };
    let record = sessions.hold(&session).unwrap();
    record
        .turn(&Turn {
            steps: vec![model.clone(), call],
            ..turn("fix it", 1)
        })
        .unwrap();
    assert_eq!(scratch.file(&session.id).matches(r#""spent""#).count(), 1);
    let back = sessions.load(&session.id).unwrap();
    assert_eq!(
        back.turns[0].steps,
        [
            model,
            Step {
                what: "bash".into(),
                ..Default::default()
            }
        ]
    );
}
