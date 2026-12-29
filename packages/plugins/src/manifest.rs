//! `plugin.json` (§5): read before anything of the plugin, JSON holding one object of the
//! version rig implements; its unknown top-level fields reported and dropped, the rest held to the
//! schema, whose every other violation rejects the plugin. Nothing is ever fetched.

use std::path::Path;

use serde_json::{Map, Value};

use crate::check::{Check, Definition, MANIFEST, held};
use crate::place::{self, Kind};

/// The Agent Plugins version rig implements.
pub(crate) const VERSION: &str = "1.1.0";
/// Where every schema of every version is identified.
const SCHEMAS: &str = "https://agent-plugins.org/schemas/";

/// The fields `plugin.json` defines (§5.4); any other is unknown.
const FIELDS: &str = "$schema name version displayName description author homepage \
    repository license privacyPolicyUrl termsOfServiceUrl keywords extensions";

/// The version an identifier of `kind`'s schema names, when it is one.
pub(crate) fn version_of<'a>(schema: &'a str, kind: &str) -> Option<&'a str> {
    let rest = schema.strip_prefix(SCHEMAS)?;
    let (version, file) = rest.split_once('/')?;
    (file == format!("{kind}.schema.json") && !version.is_empty()).then_some(version)
}

/// Whether `schema` is `kind`'s for another version than [`VERSION`]: why its file is not read.
fn other_version(schema: &Value, kind: &str) -> Option<String> {
    let version = version_of(schema.as_str()?, kind)?;
    (version != VERSION)
        .then(|| format!("{kind}.json targets Agent Plugins {version}; rig supports {VERSION}"))
}

/// The fields of the document `file` at the plugin's root, which must be one JSON object; `None`
/// when there is none.
fn object(root: &Path, file: &str) -> Result<Option<Map<String, Value>>, String> {
    let Some(path) = place::fixed(root, file, Kind::File)? else {
        return Ok(None);
    };
    let text = std::fs::read(&path).map_err(|error| format!("{file} cannot be read: {error}"))?;
    match serde_json::from_slice(&text).map_err(|error| format!("{file} is not JSON: {error}"))? {
        Value::Object(fields) => Ok(Some(fields)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => {
            Err(format!("{file} does not hold a JSON object"))
        }
    }
}

/// What the plugin's `kind`.json (`mcp`, `hooks`) lists under `field`, the rest of the document
/// held to `definition`; `None` when it has no such file.
pub(crate) fn listed(
    root: &Path,
    kind: &str,
    field: &str,
    definition: &Definition,
    check: &dyn Check,
) -> Result<Option<Map<String, Value>>, String> {
    let file = format!("{kind}.json");
    let Some(mut fields) = object(root, &file)? else {
        return Ok(None);
    };
    if let Some(why) = (fields.get("$schema")).and_then(|schema| other_version(schema, kind)) {
        return Err(why);
    }
    let entries = match fields.get_mut(field) {
        Some(Value::Object(entries)) => std::mem::take(entries),
        Some(_) | None => Map::new(),
    };
    held(check, definition, &Value::Object(fields))
        .map_err(|why| format!("{file} is not valid: {why}"))?;
    Ok(Some(entries))
}

/// The name of the plugin at `root`, its unknown fields said in `notes`; or why it is rejected.
pub(crate) fn read(
    root: &Path,
    check: &dyn Check,
    notes: &mut Vec<String>,
) -> Result<String, String> {
    let mut fields = object(root, "plugin.json")?.ok_or("it has no plugin.json")?;
    fields.retain(|key, _| {
        let known = FIELDS.split(' ').any(|field| field == key);
        if !known {
            notes.push(format!("plugin.json: the unknown field {key} is ignored"));
        }
        known
    });
    let Some(schema) = fields.get("$schema") else {
        return Err("plugin.json has no $schema".into());
    };
    if let Some(why) = other_version(schema, "plugin") {
        return Err(why);
    }
    let value = Value::Object(fields);
    held(check, &MANIFEST, &value).map_err(|why| format!("plugin.json is not valid: {why}"))?;
    value["name"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "plugin.json has no name".into())
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
