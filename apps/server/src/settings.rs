//! The person's settings, `~/.config/rig/settings.json`: what they write there by hand (modes,
//! hosts, plugins) beside what rig keeps there for them (the model chosen, a host added). Read
//! whole wherever something of it is wanted, as it may change while rig runs. A file that is there
//! and is no JSON object is an error, never taken as empty: what it denies would silently not
//! hold, and a choice saved over it would lose the rest.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::app::APP;

/// What the file holds, by its fields' names.
pub(crate) type Settings = Map<String, Value>;

/// Where it is; `None` with no home directory.
pub(crate) fn path() -> Option<PathBuf> {
    // A unit test reads and writes no settings of the machine it runs on.
    match cfg!(test) {
        true => None,
        false => provider_kit::store::path(APP, "settings.json"),
    }
}

/// What it holds: nothing with no file, or an empty one. `Err` names the file and why it cannot be
/// read.
pub(crate) fn read() -> Result<Settings, String> {
    path().map_or_else(|| Ok(Settings::new()), |path| read_from(&path))
}

/// [`read`] for what can only go without: a run does not start with a file that cannot be read
/// (`Modes::load`), so one met here was broken since, and the log says so.
pub(crate) fn now() -> Settings {
    read().unwrap_or_else(|why| {
        log::warn!("settings: {why}");
        Settings::new()
    })
}

/// `change` made to it, the rest kept; where it is.
pub(crate) fn save(change: impl FnOnce(&mut Settings)) -> io::Result<PathBuf> {
    let path = path().ok_or_else(|| io::Error::other("no home directory"))?;
    save_to(&path, change)?;
    Ok(path)
}

fn read_from(path: &Path) -> Result<Settings, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    if text.trim().is_empty() {
        return Ok(Settings::new());
    }
    serde_json::from_str(&text)
        .map_err(|error| format!("{} is not a JSON object: {error}", path.display()))
}

fn save_to(path: &Path, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
    let mut settings = read_from(path).map_err(io::Error::other)?;
    change(&mut settings);
    provider_kit::store::save(path, &format!("{:#}\n", Value::Object(settings)))
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
