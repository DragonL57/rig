//! Guards before a command reaches the gate or the shell (B14): a script-like inline command is
//! sent back to be written as a file, and a destructive delete is refused once until the exact
//! same command is repeated in the same directory.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

mod parse;
use parse::{command_words, unquote};

/// Commands of this size or shape are scripts, not command lines.
const MAX_BYTES: usize = 8 * 1024;
const MAX_LINES: usize = 12;
const MAX_SEGMENTS: usize = 8;
const MAX_OPERATORS: usize = 5;
const MAX_HEREDOC_LINES: usize = 4;
/// One-line control flow this short (a bounded poll, a short loop over pictures) is still a
/// command; longer or multi-line control flow is a script.
const MAX_INLINE_BYTES: usize = 400;
const MAX_INLINE_SEGMENTS: usize = 6;

/// First-use confirmation state, shared across turns of one lane and isolated between agents (B14).
#[derive(Clone, Default)]
pub struct Confirmations(Arc<Mutex<HashSet<(PathBuf, String)>>>);

impl Confirmations {
    /// Whether `command` in `dir` may run, or the note to send back the first time `danger` is
    /// seen. A different command or directory starts a new check.
    pub(super) fn check(&self, dir: &Path, command: &str, danger: &str) -> Result<(), String> {
        let key = (dir.to_path_buf(), command.trim().to_string());
        let mut seen = crate::lock(&self.0);
        if !seen.insert(key) {
            return Ok(());
        }
        Err(format!(
            "Refused (dangerous command: {danger}). Are you sure this command is necessary for \
             the task? Back up the files it would remove first, or if the person clearly asked \
             for this deletion, run the exact same `bash` command again to confirm it. A \
             different command is a new check."
        ))
    }
}

/// Why `command` is a script rather than a command line, if it is.
pub(super) fn complex(command: &str) -> Option<String> {
    if command.len() > MAX_BYTES {
        return Some(format!("{} bytes", command.len()));
    }
    let parsed = parse::parse(command);
    if parsed.lines > MAX_LINES {
        return Some(format!("{} lines of commands", parsed.lines));
    }
    if let Some(lines) = meaningful_lines(&parsed.heredocs) {
        return Some(format!("a heredoc of {lines} lines"));
    }
    if parsed.segments.len() > MAX_SEGMENTS {
        return Some(format!("{} chained commands", parsed.segments.len()));
    }
    if parsed.operators > MAX_OPERATORS {
        return Some(format!("{} shell operators", parsed.operators));
    }
    let multiline = parsed.lines > 1;
    for raw in &parsed.segments {
        let words = command_words(raw);
        let Some(first) = words.first().map(String::as_str) else {
            continue;
        };
        if control(first)
            && (multiline
                || parsed.segments.len() > MAX_INLINE_SEGMENTS
                || command.len() > MAX_INLINE_BYTES)
        {
            return Some(format!("{first} control flow"));
        }
        if interpreter(first)
            && let Some(script) = script_arg(raw)
            && (script.contains('\n')
                || unquoted_shell(&script)
                || control(leading_word(&unquote(&script))))
        {
            return Some("an embedded interpreter script".into());
        }
    }
    for (opener, body) in &parsed.heredocs {
        if interpreter_heredoc(opener) && complex(body).is_some() {
            return Some("an interpreter heredoc script".into());
        }
    }
    None
}

/// Why `command` removes files destructively, if it does.
pub(super) fn dangerous(command: &str) -> Option<String> {
    let parsed = parse::parse(command);
    for raw in &parsed.segments {
        let words = command_words(raw);
        if words.first().is_some_and(|w| w == "find") && find_deletes(raw) {
            return Some("`find -delete`".into());
        }
        if let Some(reason) = dangerous_words(&words) {
            return Some(reason);
        }
        // A short `-c`/`-e` script or a heredoc fed to an interpreter can hide a deletion.
        if words.first().is_some_and(|w| interpreter(w))
            && let Some(script) = script_arg(raw)
            && let Some(reason) = dangerous(&unquote(&script))
        {
            return Some(reason);
        }
    }
    for (opener, body) in &parsed.heredocs {
        if interpreter_heredoc(opener)
            && let Some(reason) = dangerous(body)
        {
            return Some(reason);
        }
    }
    None
}

/// The reason one command's words delete files, if they do.
fn dangerous_words(words: &[String]) -> Option<String> {
    if words.iter().any(|w| w.contains("shutil.rmtree")) {
        return Some("`shutil.rmtree`".into());
    }
    // Assignments and wrappers are stripped before the command is judged, so a segment of only
    // those has no command word left.
    let [first, args @ ..] = words else {
        return None;
    };
    match first.as_str() {
        "rm" => {
            let flags = flag_args(args);
            let recursive =
                has_long(flags, "--recursive") || has_short(flags, 'r') || has_short(flags, 'R');
            let force = has_long(flags, "--force") || has_short(flags, 'f');
            match (recursive, force) {
                (true, true) => Some("`rm -rf`".into()),
                (true, false) => Some("`rm -r`".into()),
                (false, true) => Some("`rm -f`".into()),
                (false, false) => None,
            }
        }
        "git" => match git_subcommand(args) {
            ("clean", rest) => {
                let flags = flag_args(rest);
                let dry_run = has_short(flags, 'n') || has_long(flags, "--dry-run");
                (!dry_run && (has_long(flags, "--force") || has_short(flags, 'f')))
                    .then(|| "`git clean -f`".into())
            }
            ("reset", rest) => {
                has_long(flag_args(rest), "--hard").then(|| "`git reset --hard`".into())
            }
            _ => None,
        },
        _ => None,
    }
}

/// Whether `find`'s raw arguments contain `-delete` as a predicate, not as an option's value.
fn find_deletes(raw: &[String]) -> bool {
    const TAKES_VALUE: &[&str] = &[
        "-name",
        "-iname",
        "-path",
        "-ipath",
        "-regex",
        "-type",
        "-size",
        "-mtime",
        "-atime",
        "-ctime",
        "-perm",
        "-user",
        "-group",
        "-maxdepth",
        "-mindepth",
        "-newer",
        "-printf",
        "-exec",
        "-ok",
    ];
    let mut at = 2;
    while at < raw.len() {
        let word = raw[at].as_str();
        if word == "-delete" {
            return true;
        }
        at += if TAKES_VALUE.contains(&word) { 2 } else { 1 };
    }
    false
}

/// Flags before `--` or the first word that is not a flag.
fn flag_args(args: &[String]) -> &[String] {
    &args[..args
        .iter()
        .position(|w| w == "--" || !w.starts_with('-') || w.len() == 1)
        .unwrap_or(args.len())]
}

fn has_long(args: &[String], long: &str) -> bool {
    args.iter().any(|w| w == long)
}

fn has_short(args: &[String], short: char) -> bool {
    args.iter().any(|w| {
        w.strip_prefix('-')
            .is_some_and(|flags| !flags.starts_with('-') && flags.contains(short))
    })
}

/// A `git` subcommand, past global options such as `-C sub`.
fn git_subcommand(args: &[String]) -> (&str, &[String]) {
    let mut at = 0;
    while at < args.len() {
        match args[at].as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" => at += 2,
            a if a.starts_with("--git-dir=") || a.starts_with("--work-tree=") => at += 1,
            "--bare" | "--no-pager" => at += 1,
            _ => break,
        }
    }
    (
        args.get(at).map_or("", String::as_str),
        args.get(at + 1..).unwrap_or_default(),
    )
}

/// The raw script argument of `sh -c '...'`, `python3 -c "..."`, `node -e '...'` and their like.
fn script_arg(words: &[String]) -> Option<String> {
    let rest = words.get(1..).unwrap_or_default();
    let unquoted: Vec<String> = rest.iter().map(|w| unquote(w)).collect();
    let flags = flag_args(&unquoted);
    let at = flags.iter().position(|f| {
        matches!(f.as_str(), "-c" | "-e")
            || (f.starts_with('-') && !f.starts_with("--") && f.contains('c'))
    })? + 1;
    rest.get(at).cloned()
}

/// Whether the words of a heredoc's opener line feed its body to an interpreter.
fn interpreter_heredoc(opener: &str) -> bool {
    parse::parse(opener)
        .segments
        .iter()
        .flat_map(|seg| command_words(seg))
        .any(|word| interpreter(&word))
}

fn control(word: &str) -> bool {
    matches!(
        word,
        "for" | "while" | "until" | "if" | "case" | "select" | "function" | "eval"
    )
}

fn interpreter(word: &str) -> bool {
    matches!(
        word,
        "sh" | "bash" | "dash" | "zsh" | "ksh" | "python" | "python3" | "node" | "perl" | "ruby"
    )
}

/// The first meaningful word of a script's text.
fn leading_word(script: &str) -> &str {
    script
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
}

/// Whether `text` has shell syntax outside quotes: a script passed to an interpreter's `-c`/`-e`.
fn unquoted_shell(text: &str) -> bool {
    let mut quote = None::<char>;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('"') | None, '\\') => {
                chars.next();
            }
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (None, ';' | '|' | '&' | '<' | '>' | '$' | '`' | '(' | ')') => return true,
            (None, _) => {}
        }
    }
    false
}

fn meaningful_lines(heredocs: &[(String, String)]) -> Option<usize> {
    let total = heredocs
        .iter()
        .map(|(_, body)| parse::parse(body).lines)
        .sum::<usize>();
    (total > MAX_HEREDOC_LINES).then_some(total)
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
