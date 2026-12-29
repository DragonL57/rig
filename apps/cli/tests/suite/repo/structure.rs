//! What a crate looks like inside, held as its place among the crates is: no new cycle between
//! the modules of any crate, no type that grows without end, no new exception to a lint. What
//! the code does not meet yet is counted in `structure/baseline.toml`, which only shrinks.
//!
//! The files under `structure/` are the lab's, the same in each of its Rust repositories: a
//! change goes to the workspace's template first.

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use super::{crates as folders, root, shown};
use crate::common::home::output;
use baseline::{Baseline, Rules};
use rules::Crates;

#[path = "structure/baseline.rs"]
mod baseline;
#[path = "structure/exceptions.rs"]
mod exceptions;
#[path = "structure/names.rs"]
mod names;
#[path = "structure/reader.rs"]
mod reader;
#[path = "structure/rules.rs"]
mod rules;
#[path = "structure/source.rs"]
mod source;

const CYCLES: &str = "cycles";
const METHODS: &str = "methods";
const EXCEPTIONS: &str = "exceptions";

/// `file` as the commit before has it.
fn committed(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_str()?;
    let show = format!("HEAD:./{name}");
    let mut git = Command::new("git");
    git.arg("-C").arg(file.parent()?).args(["show", &show]);
    let out = output(&mut git);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn baseline() -> Baseline {
    Baseline {
        file: root().join("apps/cli/tests/suite/repo/structure/baseline.toml"),
        committed,
        record: "cargo test -p rig-cli --test all repo::structure::record -- --ignored",
    }
}

/// Every crate's sources, read once.
fn crates() -> &'static Crates {
    static READ: OnceLock<Crates> = OnceLock::new();
    READ.get_or_init(|| {
        (folders().iter())
            .filter(|dir| dir.join("src").is_dir())
            .map(|dir| (shown(dir), source::read(&dir.join("src"))))
            .collect()
    })
}

#[test]
fn no_new_cycle_between_the_modules_of_a_crate() {
    baseline().hold(CYCLES, &rules::cycles(crates().iter()));
}

#[test]
fn no_type_has_too_many_methods() {
    baseline().hold(METHODS, &rules::methods(crates()));
}

#[test]
fn no_new_exception_to_a_lint() {
    baseline().hold(EXCEPTIONS, &rules::set_aside(crates()));
}

#[test]
fn the_baseline_only_shrinks() {
    baseline().only_shrinks();
}

/// Not a check: writes the baseline from the code, once violations went away.
#[test]
#[ignore = "writes structure/baseline.toml"]
fn record() {
    baseline().write(&Rules::from([
        (CYCLES.to_owned(), rules::cycles(crates().iter())),
        (METHODS.to_owned(), rules::methods(crates())),
        (EXCEPTIONS.to_owned(), rules::set_aside(crates())),
    ]));
}
