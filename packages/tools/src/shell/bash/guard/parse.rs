//! Reading a shell command for the guards: comments, quotes and heredoc bodies are data, not
//! commands, so a guard judges only what the shell will run.

/// What one scan of a command found.
pub(super) struct Parsed {
    /// Words of each command segment, with their quotes kept so embedded scripts can be told apart
    /// from quoted arguments.
    pub(super) segments: Vec<Vec<String>>,
    /// Unquoted chain operators (`;`, `&&`, `||`, `|`, `&`) outside comments and heredocs.
    pub(super) operators: usize,
    /// Meaningful lines of shell commands outside quotes, comments and heredocs.
    pub(super) lines: usize,
    /// Each heredoc's opener line and its body, in order.
    pub(super) heredocs: Vec<(String, String)>,
}

/// Scan `command` after taking heredoc bodies out of the way.
pub(super) fn parse(command: &str) -> Parsed {
    let (text, heredocs) = strip_heredocs(command);
    let (segments, operators) = segments(&text);
    let lines = command_lines(&text);
    Parsed {
        segments,
        operators,
        lines,
        heredocs,
    }
}

/// Split on unquoted separators and collect each segment's words. A comment runs to the end of
/// its line; `\"` inside double quotes is an escape, not the end of the quote.
fn segments(text: &str) -> (Vec<Vec<String>>, usize) {
    let mut segments = vec![];
    let mut words = vec![];
    let mut word = String::new();
    let mut started = false;
    let mut quote = None::<char>;
    let mut operators = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => {
                word.push(ch);
                quote = None;
            }
            (Some('"'), '\\') => {
                word.push(ch);
                if let Some(next) = chars.next() {
                    word.push(next);
                }
            }
            (Some(_), _) => word.push(ch),
            (None, '\\') => {
                word.push(ch);
                started = true;
                if let Some(next) = chars.next() {
                    word.push(next);
                }
            }
            (None, '\'' | '"') => {
                word.push(ch);
                started = true;
                quote = Some(ch);
            }
            (None, '#') if !started => {
                end_word(&mut word, &mut words, &mut started);
                for next in chars.by_ref() {
                    if next == '\n' {
                        break;
                    }
                }
                end_segment(&mut words, &mut segments);
            }
            (None, ';' | '\n' | '&' | '|') => {
                end_word(&mut word, &mut words, &mut started);
                end_segment(&mut words, &mut segments);
                if ch != '\n' {
                    operators += 1;
                    if chars.peek() == Some(&ch) {
                        chars.next();
                    }
                }
            }
            (None, c) if c.is_whitespace() => end_word(&mut word, &mut words, &mut started),
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    end_word(&mut word, &mut words, &mut started);
    end_segment(&mut words, &mut segments);
    (segments, operators)
}

/// Meaningful lines of shell code: blanks, comments and lines wholly inside quotes are not
/// commands.
fn command_lines(text: &str) -> usize {
    let mut count = 0usize;
    let mut quote = None::<char>;
    let mut code = false;
    let mut comment = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('"'), '\\') => {
                chars.next();
            }
            (Some(_), _) => {}
            (None, '\\') => {
                code = true;
                chars.next();
            }
            (None, '\'' | '"') => {
                quote = Some(ch);
                code = true;
            }
            (None, '#') if !code => comment = true,
            (None, '\n') => {
                if code && !comment {
                    count += 1;
                }
                code = false;
                comment = false;
            }
            (None, c) if c.is_whitespace() => {}
            (None, _) if !comment => code = true,
            (None, _) => {}
        }
    }
    if code && !comment {
        count += 1;
    }
    count
}

/// Blank out heredoc bodies so they are never parsed as shell commands, and return each opener
/// with its body. Only a real opener is recognized: a delimiter followed by the end of the line,
/// a pipe or a semicolon, so arithmetic such as `$((1<<2))` is left alone.
fn strip_heredocs(command: &str) -> (String, Vec<(String, String)>) {
    let mut kept = String::new();
    let mut heredocs = vec![];
    let mut lines = command.lines();
    while let Some(line) = lines.next() {
        kept.push_str(line);
        kept.push('\n');
        let Some(delimiter) = opener(line) else {
            continue;
        };
        let mut body = String::new();
        for after in lines.by_ref() {
            if after.trim() == delimiter {
                break;
            }
            body.push_str(after);
            body.push('\n');
            kept.push('\n');
        }
        heredocs.push((line.to_owned(), body));
    }
    (kept, heredocs)
}

/// The delimiter a heredoc opener line names, if it is one.
fn opener(line: &str) -> Option<String> {
    let mut quote = None::<char>;
    let chars: Vec<char> = line.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let ch = chars[at];
        match quote {
            Some('\'') if ch == '\'' => quote = None,
            Some('"') if ch == '"' => quote = None,
            Some('"') if ch == '\\' => at += 1,
            Some(_) => {}
            None => match ch {
                '\'' | '"' => quote = Some(ch),
                '\\' => at += 1,
                '<' if chars.get(at + 1) == Some(&'<') && chars.get(at + 2) != Some(&'<') => {
                    return heredoc_delimiter(&chars[at + 2..]);
                }
                _ => {}
            },
        }
        at += 1;
    }
    None
}

/// Parse `<<[-]? [quote]?DELIM` provided only whitespace, `|` or `;` follows the delimiter.
fn heredoc_delimiter(rest: &[char]) -> Option<String> {
    let mut at = 0;
    if rest.first() == Some(&'-') {
        at += 1;
    }
    while rest.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    let quote = match rest.get(at) {
        Some(c @ ('\'' | '"' | '\\')) => Some(*c),
        _ => None,
    };
    if quote.is_some() {
        at += 1;
    }
    let start = at;
    while rest
        .get(at)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
    {
        at += 1;
    }
    if at == start {
        return None;
    }
    let delimiter: String = rest[start..at].iter().collect();
    if let Some(quote @ ('\'' | '"')) = quote {
        if rest.get(at) != Some(&quote) {
            // The opening quote (or backslash) must close the delimiter.
            return None;
        }
        at += 1;
    }
    if !matches!(rest.get(at), None | Some(' ' | '\t' | '|' | ';')) {
        return None;
    }
    while rest.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    matches!(rest.get(at), None | Some('|' | ';')).then_some(delimiter)
}

fn end_word(word: &mut String, words: &mut Vec<String>, started: &mut bool) {
    if *started {
        words.push(std::mem::take(word));
        *started = false;
    }
}

fn end_segment(words: &mut Vec<String>, segments: &mut Vec<Vec<String>>) {
    if !words.is_empty() {
        segments.push(std::mem::take(words));
    }
}

/// Command name and arguments, past assignments, wrappers, path prefixes and `git` global flags.
pub(super) fn command_words(words: &[String]) -> Vec<String> {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if word.contains('=') && !word.starts_with('-')
            || matches!(
                unquote(word).as_str(),
                "do" | "then"
                    | "else"
                    | "elif"
                    | "!"
                    | "sudo"
                    | "env"
                    | "command"
                    | "exec"
                    | "time"
                    | "nohup"
                    | "nice"
                    | "doas"
                    | "builtin"
            )
        {
            at += 1;
        } else {
            break;
        }
    }
    let clean: Vec<String> = words[at..].iter().map(|w| unquote(w)).collect();
    let Some(first) = clean.first() else {
        return clean;
    };
    let mut out = vec![first.rsplit('/').next().unwrap_or(first).to_owned()];
    out.extend(clean[1..].iter().cloned());
    out
}

/// A word without its shell quotes or escape.
pub(super) fn unquote(word: &str) -> String {
    word.chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect()
}
