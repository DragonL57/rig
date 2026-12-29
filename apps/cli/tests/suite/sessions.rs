//! `sessions` and `resume`: what was saved is listed, and a resumed task is told what the session
//! asked before and is recorded into it.

use crate::common::home::{Home, output, text};
use crate::common::model::{Model, said};

#[test]
fn sessions_and_resume_with_none_saved() {
    let home = Home::new();
    let list = home.run(&["sessions"]);
    assert_eq!(list.status.code(), Some(0));
    assert_eq!(text(&list.stdout), "No saved sessions.\n");
    let resume = home.run_with_key(&["resume", "--last"]);
    assert_eq!(resume.status.code(), Some(3));
    assert!(text(&resume.stderr).contains("rig sessions"));
}

#[test]
fn a_saved_session_is_listed_and_resumed() {
    let home = Home::new();
    home.save_session("1700000000-ab12", "", 1700000000);
    let list = home.run(&["sessions"]);
    assert_eq!(list.status.code(), Some(0));
    let rows = text(&list.stdout);
    assert!(rows.starts_with("1700000000-ab12  "), "{rows}");
    assert!(rows.contains("fix the parser"), "{rows}");
    let model = Model::start(vec![]);
    // The prompt's words need no quotes, as with `exec`.
    let args = ["exec", "resume", "1700000000-ab12", "go", "on", "now"];
    let resume = output(&mut home.with_model(&model, &args));
    assert_eq!(resume.status.code(), Some(0), "{}", text(&resume.stderr));
    let asked = said(&model, 0);
    assert!(
        asked.contains("fix the parser") && asked.contains("go on now"),
        "{asked}"
    );
    let turns = home.session("1700000000-ab12")["turns"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(turns, 2, "the task is recorded into the same session");
}

#[test]
fn last_goes_on_with_the_newest_session_here_over_a_newer_one_elsewhere() {
    let home = Home::new();
    let here = home.path().canonicalize().unwrap();
    home.save_session("1700000000-here", &here.display().to_string(), 1700000000);
    home.save_session("1800000000-else", "/elsewhere/repo", 1800000000);
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["exec", "resume", "--last", "go", "on"]);
    let resume = output(command.current_dir(&here));
    let stderr = text(&resume.stderr);
    assert_eq!(resume.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains("ran in"), "{stderr}");
    assert_eq!(
        home.session("1700000000-here")["turns"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        home.session("1800000000-else")["turns"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn last_never_goes_on_with_an_agents_session() {
    // An agent's session goes on only through its parent, though it ran later: here, or
    // elsewhere when nothing ran here (`None`: the two ran here).
    for ran_in in [None, Some("/elsewhere/repo")] {
        let home = Home::new();
        let here = home.path().canonicalize().unwrap();
        let dir = ran_in.map_or_else(|| here.display().to_string(), str::to_string);
        home.save_session("1700000000-main", &dir, 1700000000);
        let agent = serde_json::json!({"id": "1800000000-agent", "created": 1800000000,
            "workspace": dir, "parent": "1700000000-main", "name": "scout"});
        let turns = serde_json::json!([{"goal": "look around", "answer": "Seen.",
            "status": "done", "at": 1800000000}]);
        home.write_session(&agent, &turns);
        let model = Model::start(vec![]);
        let mut command = home.with_model(&model, &["exec", "resume", "--last", "go", "on"]);
        let resume = output(command.current_dir(&here));
        assert_eq!(resume.status.code(), Some(0), "{}", text(&resume.stderr));
        let turns = |id: &str| home.session(id)["turns"].as_array().unwrap().len();
        assert_eq!(
            (turns("1700000000-main"), turns("1800000000-agent")),
            (2, 1),
            "ran in {ran_in:?}"
        );
    }
}

#[test]
fn resuming_a_session_from_elsewhere_says_where_it_ran() {
    let home = Home::new();
    home.save_session("1700000000-cd34", "/elsewhere/repo", 1700000000);
    let resume = home.run_with_key(&["resume", "--last"]);
    // No prompt, and stdin (closed) gives none: it stops before any model.
    assert_eq!(resume.status.code(), Some(3));
    let said = text(&resume.stderr);
    assert!(
        said.contains("session 1700000000-cd34 ran in /elsewhere/repo"),
        "{said}"
    );
}

#[test]
fn a_session_another_rig_has_open_is_not_opened_and_is_left_as_it_was() {
    let home = Home::new();
    let here = home.path().canonicalize().unwrap().display().to_string();
    home.save_session("1700000000-ab12", &here, 1700000000);
    let file = home.path().join("sessions/1700000000-ab12.jsonl");
    let before = std::fs::read_to_string(&file).unwrap();
    // Another process's writer: the lock it holds, as the store takes it.
    let other = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    other.lock().unwrap();
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["exec", "resume", "1700000000-ab12", "go on"]);
    let resume = output(command.current_dir(home.path()));
    assert_eq!(resume.status.code(), Some(3), "{}", text(&resume.stderr));
    let said = text(&resume.stderr);
    assert!(
        said.contains("session 1700000000-ab12 is open in another rig: quit it there first"),
        "{said}"
    );
    assert!(model.requests().is_empty(), "no model asked");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    // Once the other lets go, it goes on here.
    drop(other);
    let model = Model::start(vec![]);
    let mut command = home.with_model(&model, &["exec", "resume", "1700000000-ab12", "go on"]);
    let resume = output(command.current_dir(home.path()));
    assert_eq!(resume.status.code(), Some(0), "{}", text(&resume.stderr));
    assert_eq!(
        home.session("1700000000-ab12")["turns"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn a_list_that_leaves_older_sessions_out_says_how_many_and_where() {
    let home = Home::new();
    for n in 0..30 {
        home.save_session(&format!("17000000{n:02}-ab12"), "", 1_700_000_000 + n);
    }
    let list = home.run(&["sessions"]);
    assert_eq!(text(&list.stderr), "", "nothing is left out");
    home.save_session("1600000000-ab12", "", 1_600_000_000);
    let list = home.run(&["sessions"]);
    // Rows alone on stdout, for a script.
    assert_eq!(text(&list.stdout).lines().count(), 30);
    let stderr = text(&list.stderr);
    assert!(stderr.starts_with("… 1 older session in "), "{stderr}");
}
