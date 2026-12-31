//! `rig spec`: initialize or check the project's spec from the fixed templates (C5, K10, B1).

use std::fmt::Write as _;
use std::path::Path;

use crate::cli::{SpecArgs, SpecCommand};
use crate::error::{self, Failure};
use crate::exit;
use crate::spec::{self, Problem};

/// Run the spec command from the current directory, returning its exit code.
pub(crate) fn run(args: &SpecArgs) -> Result<i32, Failure> {
    let root = match &args.cd {
        Some(dir) => dir.clone(),
        None => std::env::current_dir()
            .map_err(|error| Failure::Environment(format!("no current directory: {error}")))?,
    };
    run_at(args, &root)
}

/// The same, at `root`, so a test gives its own project (C2).
pub(crate) fn run_at(args: &SpecArgs, root: &Path) -> Result<i32, Failure> {
    match &args.command {
        SpecCommand::Init { title } => match spec::init(root, title) {
            Ok(files) => {
                let mut out = String::new();
                for file in files {
                    let _ = writeln!(out, "{}", file.display());
                }
                error::print(&out)?;
                Ok(exit::OK)
            }
            Err(why) => Err(Failure::Usage(why)),
        },
        SpecCommand::Validate => {
            let problems = spec::validate(root);
            if problems.is_empty() {
                error::print("spec ok\n")?;
                Ok(exit::OK)
            } else {
                let mut out = String::new();
                describe(&problems, &mut out);
                error::print(&out)?;
                Ok(exit::FAILED)
            }
        }
        SpecCommand::New { kind, title } => match spec::new_file(root, kind.as_str(), title) {
            Ok(path) => {
                error::print(&format!("{}\n", path.display()))?;
                Ok(exit::OK)
            }
            Err(why) => Err(Failure::Usage(why)),
        },
    }
}

/// One line per problem, naming its file.
fn describe(problems: &[Problem], out: &mut String) {
    for problem in problems {
        let _ = writeln!(out, "{}: {}", problem.path, problem.why);
    }
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
