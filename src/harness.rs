use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::error::{RigError, Result};
use crate::render;

pub const VERSION: &str = "1";

pub fn default_home() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("harness")
}

/// `RIG_HOME` overrides the harness home compiled from the repository root.
pub fn resolve_home(override_path: Option<&str>) -> Result<PathBuf> {
    let home = match override_path {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path),
        _ => default_home(),
    };
    if !home.is_dir() {
        return Err(RigError::Config(format!(
            "harness home {} is not a directory; set RIG_HOME or keep harness/ in the repository",
            home.display()
        )));
    }
    Ok(home)
}

pub fn resolve_home_from_env() -> Result<PathBuf> {
    let value = std::env::var("RIG_HOME").ok();
    resolve_home(value.as_deref())
}

/// Split a file that starts with a `---` header from its body.
pub fn parse_front_matter(text: &str) -> Result<(BTreeMap<String, String>, String)> {
    let normalized = text.replace("\r\n", "\n");
    let rest = normalized
        .strip_prefix("---\n")
        .ok_or_else(|| RigError::Config("missing front matter: line 1 must be ---".into()))?;
    let (header, body) = match rest.find("\n---\n") {
        Some(end) => (&rest[..end], &rest[end + 5..]),
        None => match rest.strip_suffix("\n---") {
            Some(header) => (header, ""),
            None => return Err(RigError::Config("unterminated front matter: close it with --- on its own line".into())),
        },
    };
    let mut fields = BTreeMap::new();
    for line in header.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(RigError::Config(format!("front matter line {line:?} is not `key: value`")));
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            return Err(RigError::Config(format!("front matter line {line:?} needs a key and a value")));
        }
        if fields.contains_key(key) {
            return Err(RigError::Config(format!("front matter key {key:?} appears twice")));
        }
        let unquoted = if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            &value[1..value.len() - 1]
        } else {
            value
        };
        fields.insert(key.to_string(), unquoted.to_string());
    }
    Ok((fields, body.to_string()))
}

pub fn require_version(fields: &BTreeMap<String, String>, path: &Path) -> Result<()> {
    match fields.get("version").map(String::as_str) {
        Some(VERSION) => Ok(()),
        Some(other) => Err(RigError::Config(format!(
            "{}: unsupported version {other}; this build reads version {VERSION}",
            path.display()
        ))),
        None => Err(RigError::Config(format!(
            "{}: front matter is missing version: {VERSION}",
            path.display()
        ))),
    }
}

pub fn read_asset(path: &Path) -> Result<(BTreeMap<String, String>, String)> {
    let text = std::fs::read_to_string(path).map_err(|e| RigError::io(format!("cannot read {}", path.display()), e))?;
    parse_front_matter(&text).map_err(|e| match e {
        RigError::Config(message) => RigError::Config(format!("{}: {message}", path.display())),
        other => other,
    })
}

pub fn contract(home: &Path) -> Result<String> {
    let path = home.join("contract.md");
    let (fields, body) = read_asset(&path)?;
    require_version(&fields, &path)?;
    let mut vars = BTreeMap::new();
    vars.insert("RIG_HOME".to_string(), home.display().to_string());
    render::render(&body, &vars).map_err(|e| RigError::Config(format!("{}: {e}", path.display())))
}

pub fn task_template(home: &Path) -> Result<String> {
    let path = home.join("templates").join("task.md");
    let (fields, body) = read_asset(&path)?;
    require_version(&fields, &path)?;
    Ok(body)
}

pub fn validate_role_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name.chars().next().map(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).unwrap_or(false)
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(RigError::Role(format!(
            "role name {name:?} must match ^[a-z0-9][a-z0-9-]*$ and be at most 64 characters"
        )))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AllowedSubagents {
    None,
    All,
    List(BTreeSet<String>),
}

fn parse_allowed_subagents(value: &str, path: &Path) -> Result<AllowedSubagents> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(RigError::Role(format!("{}: allowed_subagents must not be empty", path.display())));
    }
    match trimmed {
        "none" => return Ok(AllowedSubagents::None),
        "all" | "*" => return Ok(AllowedSubagents::All),
        _ => {}
    }
    let mut names = BTreeSet::new();
    for raw in trimmed.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            return Err(RigError::Role(format!(
                "{}: allowed_subagents {value:?} has an empty role name",
                path.display()
            )));
        }
        if matches!(token, "none" | "all" | "*") {
            return Err(RigError::Role(format!(
                "{}: allowed_subagents {value:?} mixes {token:?} with role names; use none, all, *, or a comma-separated list of role names",
                path.display()
            )));
        }
        validate_role_name(token).map_err(|error| match error {
            RigError::Role(message) => RigError::Role(format!("{}: allowed_subagents: {message}", path.display())),
            other => other,
        })?;
        names.insert(token.to_string());
    }
    Ok(AllowedSubagents::List(names))
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoleSpec {
    pub name: String,
    pub description: String,
    pub model: Option<String>,
    pub max_turns: u32,
    pub max_turns_explicit: bool,
    pub allowed_subagents: AllowedSubagents,
    pub body: String,
}

pub fn load_role(home: &Path, name: &str) -> Result<RoleSpec> {
    validate_role_name(name)?;
    let path = home.join("agents").join(format!("{name}.md"));
    let (fields, body) = read_asset(&path)?;
    require_version(&fields, &path)?;
    let description = fields
        .get("description")
        .filter(|v| !v.trim().is_empty())
        .cloned()
        .ok_or_else(|| RigError::Role(format!("{}: description is required", path.display())))?;
    let model = fields.get("model").filter(|v| !v.trim().is_empty()).cloned();
    let max_turns = match fields.get("max_turns") {
        Some(raw) => raw
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| RigError::Role(format!("{}: max_turns must be a positive integer", path.display())))?,
        None => 20,
    };
    let max_turns_explicit = fields.contains_key("max_turns");
    let allowed_subagents = match fields.get("allowed_subagents") {
        Some(raw) => parse_allowed_subagents(raw, &path)?,
        None => AllowedSubagents::None,
    };
    let mut vars = BTreeMap::new();
    vars.insert("RIG_HOME".to_string(), home.display().to_string());
    let rendered = render::render(&body, &vars).map_err(|e| RigError::Role(format!("{}: {e}", path.display())))?;
    Ok(RoleSpec {
        name: name.to_string(),
        description,
        model,
        max_turns,
        max_turns_explicit,
        allowed_subagents,
        body: rendered,
    })
}
