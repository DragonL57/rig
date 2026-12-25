use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use crate::error::{RigError, Result};
use crate::roles::{self, RunArgs};

pub fn run_repl(args: RunArgs) -> Result<i32> {
    let terminal = std::io::stdin().is_terminal();
    let mut session = roles::Session::open(args)?;
    let result = repl_loop(&mut session, terminal);
    session.close();
    result
}

fn repl_loop(session: &mut roles::Session, terminal: bool) -> Result<i32> {
    println!("rig interactive session (one line is one task); /help for commands, /exit to quit");
    flush_stdout()?;
    let mut failed = false;
    let mut read_error = None;
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut bytes = Vec::new();
    loop {
        if terminal {
            print!("rig> ");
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
            if !handle_slash_command(trimmed, session) {
                break;
            }
        } else if !run_turn(session, trimmed, terminal)? {
            failed = true;
        }
        flush_stdout()?;
    }
    if let Some(error) = read_error {
        return Err(error);
    }
    Ok(if failed { 1 } else { 0 })
}

fn handle_slash_command(line: &str, session: &mut roles::Session) -> bool {
    match line {
        "/help" => {
            println!("/help - list commands");
            println!("/clear - reset the session");
            println!("/exit - quit");
            println!("/quit - quit");
            true
        }
        "/clear" => {
            session.reset();
            println!("session cleared");
            true
        }
        "/exit" | "/quit" => false,
        other => {
            println!("unknown command {other}; /help lists commands");
            true
        }
    }
}

fn run_turn(session: &mut roles::Session, task: &str, terminal: bool) -> Result<bool> {
    if terminal {
        println!("working...");
        flush_stdout()?;
    }
    match session.run_turn(task) {
        Ok(outcome) => {
            print_outcome(
                &outcome.exit_status,
                &outcome.submission,
                outcome.steps,
                outcome.cost_usd,
                outcome.prompt_tokens,
                outcome.cached_tokens,
                Some(session.trajectory_path()),
            );
            Ok(outcome.exit_status == "Submitted")
        }
        Err(error) => {
            eprintln!("rig: {error}");
            Ok(false)
        }
    }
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
    println!("exit: {exit_status}");
    let submission = submission.trim();
    if !submission.is_empty() {
        println!("submission: {submission}");
    }
    println!("steps: {steps}");
    println!("cost_usd: {cost_usd:.6}");
    print_cache_hit(prompt_tokens, cached_tokens);
    if let Some(path) = trajectory {
        println!("trajectory: {}", path.display());
    }
}

pub fn print_cache_hit(prompt_tokens: u64, cached_tokens: u64) {
    if prompt_tokens == 0 {
        return;
    }
    let percent = cached_tokens as f64 / prompt_tokens as f64 * 100.0;
    println!("cache_hit: {percent:.1}% ({cached_tokens}/{prompt_tokens} prompt tokens)");
}

fn flush_stdout() -> Result<()> {
    std::io::stdout()
        .flush()
        .map_err(|error| RigError::io("cannot write stdout", error))
}
