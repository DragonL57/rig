//! MCP's types (CLI-020), made by flowapi from the specification's own `schema.json` of each
//! revision rig speaks (`mcp/<revision>/`, copied unchanged with its hash): what rig sends is
//! typed by them, and the tests read a server's answers against them. A new revision is a new
//! file and a build, never types kept by hand.

use std::path::PathBuf;
use std::{env, fmt, fs};

use flowapi::{Documents, Severity};

/// The revisions, each `mcp/<revision>/schema.json`, written as `mcp_<revision>.rs`.
const REVISIONS: &[&str] = &["2025-11-25"];

/// What the schema is known to make flowapi say, by code and the text that names the case: two
/// definitions whose names meet once made Rust identifiers, `Result` renamed beside the JSON-RPC
/// result. Anything else stops the build, so a new revision is read before it is used.
const KNOWN: &[(&str, &str)] = &[("names.collision", "`Result` names another type too")];

/// Why the build stops, printed as it is.
struct Failed(String);

impl fmt::Debug for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn main() -> Result<(), Failed> {
    let out = env::var_os("OUT_DIR").ok_or_else(|| Failed("cargo sets no OUT_DIR".into()))?;
    for revision in REVISIONS {
        let path = format!("mcp/{revision}/schema.json");
        println!("cargo:rerun-if-changed={path}");
        let failed = |why: &dyn fmt::Display| Failed(format!("{path}: {why}"));
        let text = fs::read_to_string(&path).map_err(|e| failed(&e))?;
        let mut docs = Documents::new();
        docs.add(format!("file:///{path}"), &text)
            .map_err(|d| failed(&d))?;
        let name = format!("mcp_{}.rs", revision.replace('-', "_"));
        let (output, found) = flowapi::generate(&docs, &flowapi_rust::Rust::new(&name));
        let unknown: Vec<_> = (found.all().iter())
            .filter(|d| {
                let known =
                    |(code, case): &(&str, &str)| d.code == *code && d.message.contains(case);
                d.severity == Severity::Error || !KNOWN.iter().any(known)
            })
            .map(ToString::to_string)
            .collect();
        if !unknown.is_empty() {
            return Err(failed(&unknown.join("\n")));
        }
        let output = output.ok_or_else(|| failed(&"flowapi made no types"))?;
        for file in output.files {
            let at = PathBuf::from(&out).join(&file.path);
            fs::write(&at, file.text).map_err(|e| failed(&e))?;
        }
    }
    Ok(())
}
