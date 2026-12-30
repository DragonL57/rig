use super::*;

fn effect<'a>(subject: Subject<'a>, summary: &'a str, needs: Needs) -> Effect<'a> {
    Effect {
        tool: "bash",
        subject,
        summary,
        needs,
    }
}

fn words(subject: Subject<'_>, summary: &str) -> String {
    Grant::of(&effect(subject, summary, Needs::Open)).words()
}

#[test]
fn the_choice_says_what_it_covers() {
    let command = |line| words(Subject::Command(line), line);
    assert_eq!(command("npm install left-pad"), "npm install *");
    assert_eq!(command("cargo test parser 2>&1"), "cargo test *");
    for exact in [
        "cargo run -- x",
        "git push origin main",
        "cargo test\nrm -rf x",
        "timeout 5 cargo test",
        "/tmp/cargo test",
        // An option may name a program to run, and a glob or a quote may hide one.
        "cargo test -q",
        "go vet -vettool=./x",
        "npm install \"--script-shell=./x\"",
        "npm install *",
        "pip install x <list",
        "npm install x >log",
    ] {
        assert_eq!(command(exact), "this command", "{exact}");
    }
    assert_eq!(words(Subject::Path(".git/config"), "x"), "this file");
    let keyed = "https://docs.test/mcp?key=sk-1 tools/call search";
    assert_eq!(
        words(Subject::Address(keyed), "x"),
        "https://docs.test/mcp?…"
    );
}

#[test]
fn what_was_asked_inside_the_sandbox_does_not_open_it() {
    let inside = Grant::of(&effect(Subject::Command("make"), "make", Needs::Sandbox));
    let beyond = Grant::of(&effect(Subject::Command("make"), "make", Needs::Open));
    assert_ne!(inside, beyond);
    let network = Grant::of(&effect(
        Subject::Command("make"),
        "make",
        Needs::ReadOnlyNetwork,
    ));
    assert_ne!(inside, network);
}
