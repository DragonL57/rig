//! ACP's types (CLI-027), made by flowapi from the specification's own schemas of each version rig
//! speaks (`schema/<version>/`, copied unchanged with their hashes): what rig sends an editor is
//! built from them. A new version of the specification is a new file and a build, never types kept
//! by hand.
//!
//! A schema's root is the union of every message as a JSON-RPC envelope, which flowapi would type
//! alone, and its `$defs` hold the messages themselves. So the root's own keys are set aside, in
//! memory and nowhere else, and flowapi types every definition.

use std::path::PathBuf;
use std::{env, fmt, fs};

use flowapi::Documents;

/// The schemas, each written as the module's file: v1, and v2 as its unstable schema has it, which
/// holds the stable one and the drafts rig serves (`providers/*`).
const SCHEMAS: &[(&str, &str)] = &[
    ("schema/v1/schema.json", "acp_v1.rs"),
    ("schema/v2/schema.unstable.json", "acp_v2.rs"),
];

/// The root's keys that make the envelope; `$defs` and `$schema` stay.
const ENVELOPE: &[&str] = &[
    "anyOf",
    "allOf",
    "properties",
    "required",
    "type",
    "title",
    "x-methods",
];

/// Why the build stops, printed as it is.
struct Failed(String);

impl fmt::Debug for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn main() -> Result<(), Failed> {
    let out = env::var_os("OUT_DIR").ok_or_else(|| Failed("cargo sets no OUT_DIR".into()))?;
    for (path, name) in SCHEMAS {
        println!("cargo:rerun-if-changed={path}");
        let failed = |why: &dyn fmt::Display| Failed(format!("{path}: {why}"));
        let text = fs::read_to_string(path).map_err(|e| failed(&e))?;
        let mut schema: serde_json::Value = serde_json::from_str(&text).map_err(|e| failed(&e))?;
        let root = (schema.as_object_mut()).ok_or_else(|| failed(&"the root is not an object"))?;
        for key in ENVELOPE {
            root.remove(*key);
        }
        let text = schema.to_string();
        let mut docs = Documents::new();
        docs.add(format!("file:///{path}"), &text)
            .map_err(|d| failed(&d))?;
        let (output, found) = flowapi::generate(&docs, &flowapi_rust::Rust::new(*name));
        // Nothing is known to be said: anything stops the build, so a new schema is read first.
        let said: Vec<_> = found.all().iter().map(ToString::to_string).collect();
        if !said.is_empty() {
            return Err(failed(&said.join("\n")));
        }
        let output = output.ok_or_else(|| failed(&"flowapi made no types"))?;
        for file in output.files {
            let at = PathBuf::from(&out).join(&file.path);
            fs::write(&at, file.text).map_err(|e| failed(&e))?;
        }
    }
    Ok(())
}
