#[cfg(unix)]
use contracts::gate::Verdict;

use super::*;
use crate::shell::Confirmations;
use crate::testing::{Recorder, Scratch};
use crate::workspace::Workspace;

/// What `command` came to in a directory of its own, with `input`, and what `gate` was asked.
fn ran(command: &str, input: Option<&str>, gate: &Recorder) -> (Result<Ran, Undone>, Vec<String>) {
    let dir = Scratch::new();
    let tool = BashTool {
        workspace: &Workspace::new(dir.path()).unwrap(),
        gate,
        hidden: &Vec::new,
        stop: &|| false,
        sight: &crate::testing::sharp,
        background: None,
        confirmations: Confirmations::default(),
    };
    let ran = tool.ran(command, input, false);
    let asked = gate.asked.lock().unwrap().clone();
    (ran, asked)
}

#[test]
fn a_programs_command_reads_what_it_is_handed_and_its_streams_come_back_whole() {
    let long = "x".repeat(300_000);
    let command = "cat; echo oops >&2; exit 3";
    let (ran, asked) = ran(command, Some(&long), &Recorder::default());
    let ran = ran.unwrap();
    assert_eq!((ran.code, ran.err.as_str()), (3, "oops\n"));
    assert!(
        ran.out == long,
        "neither cut nor shortened: {}",
        ran.out.len()
    );
    // The person is shown all that runs, what the command reads too.
    let whole = format!("bash: {command} <<'INPUT' \u{23ce} {long} \u{23ce} INPUT");
    assert!(asked == [whole], "{} asked", asked.len());
}

#[test]
fn a_command_that_reads_none_of_its_input_does_not_wait_for_it() {
    let input = "x".repeat(300_000);
    let (done, _) = ran("echo done", Some(&input), &Recorder::default());
    assert_eq!(done.unwrap().out, "done\n");
}

#[test]
fn a_command_the_gate_refuses_does_not_run() {
    let (refused, _) = ran("rm -rf x", None, &Recorder::denying("refused by the gate"));
    let why = "not allowed: refused by the gate".into();
    assert_eq!(refused, Err(Undone::Refused(why)));
}

#[test]
fn a_command_that_asks_for_network_is_shown_as_open() {
    let dir = Scratch::new();
    let gate = Recorder::default();
    let tool = BashTool {
        workspace: &Workspace::new(dir.path()).unwrap(),
        gate: &gate,
        hidden: &Vec::new,
        stop: &|| false,
        sight: &crate::testing::sharp,
        background: None,
        confirmations: Confirmations::default(),
    };
    assert_eq!(tool.ran("echo hi", None, true).unwrap().out, "hi\n");
    assert_eq!(
        *crate::lock(&gate.asked),
        ["bash: echo hi  (with network) [open]"]
    );
}

#[cfg(unix)]
#[test]
fn a_command_killed_may_have_done_its_work() {
    let (killed, _) = ran("kill -9 $$", None, &Recorder::answering(Verdict::Allow));
    let why = "the command was killed by signal 9".into();
    assert_eq!(killed, Err(Undone::Unknown(why)));
}

#[test]
fn what_is_no_text_is_never_handed_over_as_one() {
    let (picture, _) = ran("printf '\\377\\330'", None, &Recorder::default());
    let Err(Undone::Failed(why)) = picture else {
        panic!("{picture:?}");
    };
    assert!(
        why.contains("exited 0") && why.contains("not UTF-8"),
        "{why}"
    );
}

#[test]
fn what_a_command_reads_is_a_here_document_no_line_of_it_ends() {
    assert_eq!(whole("ls", None), "ls");
    assert_eq!(whole("sh\n", Some("rm x")), "sh <<'INPUT'\nrm x\nINPUT");
    let tricky = whole("cat", Some("a\nINPUT\nrm x"));
    assert_eq!(tricky, "cat <<'INPUT_'\na\nINPUT\nrm x\nINPUT_");
}

#[test]
fn a_picture_a_program_reads_comes_as_its_base64_as_a_servers_does() {
    let file = crate::testing::picture(image::ImageFormat::Png, 30, 20);
    // Printed byte by byte, as nothing is there to read a file from.
    let bytes = file.iter().fold(String::new(), |mut all, byte| {
        let _ = write!(all, "\\{byte:03o}");
        all
    });
    let (picture, _) = ran(&format!("printf '{bytes}'"), None, &Recorder::default());
    assert_eq!(picture.unwrap().out, STANDARD.encode(file));
}
