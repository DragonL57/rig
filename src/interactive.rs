use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use crate::error::{RigError, Result};
use crate::roles::{self, RunArgs};
use crate::transcript::{paint, rule_text, terminal_width, PROMPT, SECTION};

pub fn run_repl(args: RunArgs) -> Result<i32> {
    let terminal = std::io::stdin().is_terminal();
    let color = std::io::stdout().is_terminal();
    let mut session = roles::Session::open(args)?;
    let result = repl_loop(&mut session, terminal, color);
    session.close();
    result
}

fn repl_loop(session: &mut roles::Session, terminal: bool, color: bool) -> Result<i32> {
    println!(
        "{} (one line is one task); /help for commands, /exit to quit",
        paint(color, SECTION, "rig interactive session")
    );
    flush_stdout()?;
    let mut failed = false;
    let mut read_error = None;
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut bytes = Vec::new();
    loop {
        if terminal {
            print!("rig{} ", paint(color, PROMPT, ">"));
            flush_stdout()?;
        }
        bytes.clear();
        match input.read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => {
                failed = true;
                read_error = Some(RigError::io("cannot read stdin", error));
                break;
            }
        }
        let lossy = String::from_utf8_lossy(&bytes);
        let trimmed = lossy.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Err(error) = std::str::from_utf8(&bytes) {
            let offset = error.valid_up_to();
            let byte = bytes[offset];
            eprintln!(
                "rig: input contained invalid UTF-8 at byte {offset} (0x{byte:02x}); invalid bytes replaced"
            );
        }
        if trimmed.starts_with('/') {
            if !handle_slash_command(trimmed, session, color) {
                break;
            }
        } else if !run_turn(session, trimmed, terminal, color)? {
            failed = true;
        }
        flush_stdout()?;
    }
    if let Some(error) = read_error {
        return Err(error);
    }
    Ok(if failed { 1 } else { 0 })
}

fn handle_slash_command(line: &str, session: &mut roles::Session, color: bool) -> bool {
    match line {
        "/help" => {
            println!("{} - list commands", paint(color, SECTION, "/help"));
            println!("{} - reset the session", paint(color, SECTION, "/clear"));
            println!("{} - quit", paint(color, SECTION, "/exit"));
            println!("{} - quit", paint(color, SECTION, "/quit"));
            true
        }
        "/clear" => {
            session.reset();
            println!("{}", paint(color, SECTION, "session cleared"));
            true
        }
        "/exit" | "/quit" => false,
        other => {
            println!("unknown command {other}; /help lists commands");
            true
        }
    }
}

fn run_turn(session: &mut roles::Session, task: &str, terminal: bool, color: bool) -> Result<bool> {
    if terminal {
        println!("{}", paint(color, PROMPT, "working..."));
        flush_stdout()?;
    }
    match session.run_turn(task) {
        Ok(outcome) => {
            let display = OutcomeDisplay::new(
                &outcome.exit_status,
                &outcome.submission,
                outcome.steps,
                outcome.cost_usd,
                outcome.prompt_tokens,
                outcome.cached_tokens,
                Some(session.trajectory_path()),
            );
            print_session_outcome(display, color);
            Ok(outcome.exit_status == "Submitted")
        }
        Err(error) => {
            eprintln!("rig: {error}");
            Ok(false)
        }
    }
}

#[derive(Clone, Copy)]
struct OutcomeDisplay<'a> {
    exit_status: &'a str,
    submission: &'a str,
    steps: u32,
    cost_usd: f64,
    prompt_tokens: u64,
    cached_tokens: u64,
    trajectory: Option<&'a Path>,
}

impl<'a> OutcomeDisplay<'a> {
    fn new(
        exit_status: &'a str,
        submission: &'a str,
        steps: u32,
        cost_usd: f64,
        prompt_tokens: u64,
        cached_tokens: u64,
        trajectory: Option<&'a Path>,
    ) -> Self {
        Self {
            exit_status,
            submission,
            steps,
            cost_usd,
            prompt_tokens,
            cached_tokens,
            trajectory,
        }
    }
}

fn cache_hit_value(prompt_tokens: u64, cached_tokens: u64) -> Option<String> {
    if prompt_tokens == 0 {
        return None;
    }
    let percent = cached_tokens as f64 / prompt_tokens as f64 * 100.0;
    Some(format!("{percent:.1}% ({cached_tokens}/{prompt_tokens} prompt tokens)"))
}

fn push_field(out: &mut String, label: &str, value: &str, color: bool) {
    out.push_str(&paint(color, SECTION, label));
    out.push_str(": ");
    out.push_str(value);
    out.push('\n');
}

fn outcome_text_with_width(display: OutcomeDisplay, color: bool, session: bool, width: usize) -> String {
    let mut out = String::new();
    if session {
        out.push('\n');
        out.push_str(&rule_text(width, color));
        out.push('\n');
        out.push_str(&paint(color, SECTION, "Run info"));
        out.push_str(":\n");
    }
    push_field(&mut out, "exit", display.exit_status, color);
    let submission = display.submission.trim();
    if !submission.is_empty() {
        if session {
            let mut lines = submission.lines();
            if let Some(first) = lines.next() {
                push_field(&mut out, "submission", first, color);
            }
            for line in lines {
                out.push_str("  ");
                out.push_str(line);
                out.push('\n');
            }
        } else {
            push_field(&mut out, "submission", submission, color);
        }
    }
    push_field(&mut out, "steps", &display.steps.to_string(), color);
    push_field(&mut out, "cost_usd", &format!("{:.6}", display.cost_usd), color);
    if let Some(value) = cache_hit_value(display.prompt_tokens, display.cached_tokens) {
        push_field(&mut out, "cache_hit", &value, color);
    }
    if let Some(path) = display.trajectory {
        push_field(&mut out, "trajectory", &path.display().to_string(), color);
    }
    out
}

fn outcome_text(display: OutcomeDisplay, color: bool, session: bool) -> String {
    let width = if session { terminal_width() } else { 0 };
    outcome_text_with_width(display, color, session, width)
}

pub fn print_outcome(
    exit_status: &str,
    submission: &str,
    steps: u32,
    cost_usd: f64,
    prompt_tokens: u64,
    cached_tokens: u64,
    trajectory: Option<&Path>,
) {
    let display = OutcomeDisplay::new(
        exit_status,
        submission,
        steps,
        cost_usd,
        prompt_tokens,
        cached_tokens,
        trajectory,
    );
    print!("{}", outcome_text(display, false, false));
}

fn print_session_outcome(display: OutcomeDisplay, color: bool) {
    print!("{}", outcome_text(display, color, true));
}

pub fn print_cache_hit(prompt_tokens: u64, cached_tokens: u64) {
    if let Some(value) = cache_hit_value(prompt_tokens, cached_tokens) {
        println!("cache_hit: {value}");
    }
}

fn flush_stdout() -> Result<()> {
    std::io::stdout()
        .flush()
        .map_err(|error| RigError::io("cannot write stdout", error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(submission: &str) -> OutcomeDisplay<'_> {
        OutcomeDisplay {
            exit_status: "Submitted",
            submission,
            steps: 2,
            cost_usd: 0.25,
            prompt_tokens: 100,
            cached_tokens: 80,
            trajectory: Some(Path::new("/tmp/t.json")),
        }
    }

    #[test]
    fn one_shot_outcome_preserves_current_bytes() {
        let text = outcome_text_with_width(display(" done \n"), false, false, 80);
        let expected = concat!(
            "exit: Submitted\n",
            "submission: done\n",
            "steps: 2\n",
            "cost_usd: 0.250000\n",
            "cache_hit: 80.0% (80/100 prompt tokens)\n",
            "trajectory: /tmp/t.json\n"
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn one_shot_multiline_submission_preserves_legacy_bytes() {
        let text = outcome_text_with_width(display("first\nsecond"), false, false, 80);
        let expected = concat!(
            "exit: Submitted\n",
            "submission: first\n",
            "second\n",
            "steps: 2\n",
            "cost_usd: 0.250000\n",
            "cache_hit: 80.0% (80/100 prompt tokens)\n",
            "trajectory: /tmp/t.json\n"
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn empty_submission_is_omitted_in_both_modes() {
        for session in [false, true] {
            let text = outcome_text_with_width(display(" \n"), false, session, 10);
            assert!(!text.contains("submission:"), "session={session}: {text:?}");
        }
    }

    #[test]
    fn session_outcome_separates_run_info_and_indents_submission() {
        let text = outcome_text_with_width(display("first\nsecond"), false, true, 80);
        let expected = format!(
            "\n{}\nRun info:\nexit: Submitted\nsubmission: first\n  second\nsteps: 2\ncost_usd: 0.250000\ncache_hit: 80.0% (80/100 prompt tokens)\ntrajectory: /tmp/t.json\n",
            "-".repeat(80)
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn session_outcome_colors_only_the_rule_and_labels() {
        let text = outcome_text_with_width(display("first\nsecond"), true, true, 80);
        let expected = format!(
            "\n\x1b[92m{}\x1b[0m\n\x1b[1;32mRun info\x1b[0m:\n\x1b[1;32mexit\x1b[0m: Submitted\n\x1b[1;32msubmission\x1b[0m: first\n  second\n\x1b[1;32msteps\x1b[0m: 2\n\x1b[1;32mcost_usd\x1b[0m: 0.250000\n\x1b[1;32mcache_hit\x1b[0m: 80.0% (80/100 prompt tokens)\n\x1b[1;32mtrajectory\x1b[0m: /tmp/t.json\n",
            "\u{2500}".repeat(80)
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn zero_prompt_tokens_still_omit_cache_hit() {
        let mut info = display("done");
        info.prompt_tokens = 0;
        info.cached_tokens = 0;
        let text = outcome_text_with_width(info, false, false, 80);
        assert!(!text.contains("cache_hit:"), "zero prompt tokens omit cache hit: {text:?}");
    }
}
