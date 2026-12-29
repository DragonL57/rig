//! A remote that is a folder of this machine: git starts there what that folder's own config and
//! hooks name (`pre-receive` for a `push`, an archiver for `archive --remote`), and gives that git
//! nothing of rig's config. A folder of the workspace, with no `.git` in it, may be laid out so.

/// The options of `push` and `remote add` that take the next word as their value.
const PUSH: Valued = Valued {
    long: &["push-option", "repo", "recurse-submodules"],
    short: &['o'],
};
const ADD: Valued = Valued {
    long: &["track", "master"],
    short: &['t', 'm'],
};

struct Valued {
    long: &'static [&'static str],
    short: &'static [char],
}

impl Valued {
    /// Whether `word`, an option, has its value in the next one: `--repo`, any start of it, or `-uo`.
    fn takes_next(&self, word: &str) -> bool {
        match word.strip_prefix("--") {
            Some(long) => self.long.iter().any(|option| option.starts_with(long)),
            None => word.find(self.short) == Some(word.len().saturating_sub(1)),
        }
    }

    /// The words of `args` that are neither an option nor an option's value.
    fn operands<'a>(&self, args: &'a [String]) -> Vec<&'a str> {
        let mut operands = vec![];
        let mut args = args.iter().map(String::as_str);
        while let Some(word) = args.next() {
            if word == "--" {
                operands.extend(args);
                break;
            } else if !word.starts_with('-') {
                operands.push(word);
            } else if self.takes_next(word) {
                args.next();
            }
        }
        operands
    }
}

/// Whether `command`, git's from its subcommand on, works with a remote that is a folder here, or
/// makes one of it. A plain name (`git push fork`) is taken for the remote it nearly always is: a
/// folder called so, where no remote is, cannot be told from the line.
pub(super) fn folder(command: &[String]) -> bool {
    let (sub, args) = match command {
        [sub, args @ ..] => (sub.as_str(), args),
        [] => return false,
    };
    match sub {
        // Which of its remotes is a folder, only the config says.
        "archive" => args.iter().any(|word| word.starts_with("--remote")),
        "push" => {
            let to = PUSH.operands(args).into_iter().next();
            to.into_iter()
                .chain(repo(args))
                .any(|to| here(to) && (to.contains(['/', '\\', ':']) || matches!(to, "." | "..")))
        }
        "remote" => match ADD.operands(args).as_slice() {
            ["add" | "set-url", _, addresses @ ..] => addresses.iter().any(|to| here(to)),
            _ => false,
        },
        _ => false,
    }
}

/// The remote `push --repo` names, each time it does.
fn repo(args: &[String]) -> impl Iterator<Item = &str> {
    let next = args.iter().skip(1).map(String::as_str).chain([""]);
    args.iter().zip(next).filter_map(|(word, next)| {
        let long = word.strip_prefix("--").filter(|long| !long.is_empty())?;
        let (name, value) = long.split_once('=').unwrap_or((long, next));
        "repo".starts_with(name).then_some(value)
    })
}

/// Whether git reads `address` as a path here: `file://`, or no `host:` before its first slash (a
/// single letter there is a drive on Windows).
fn here(address: &str) -> bool {
    let start = address.split(['/', '\\']).next().unwrap_or_default();
    match start.split_once(':') {
        None => true,
        Some((host, _)) => host.len() == 1 || host.eq_ignore_ascii_case("file"),
    }
}
