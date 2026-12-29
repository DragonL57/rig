//! A host added from the session (`/login`'s "Another host"): checked that it answers, then
//! written into `settings.json` beside the hosts the person named there by hand, under `local`
//! when its address is this machine's and under `hosts` when it is any other. Its key is kept in
//! a file of rig's own (`saved_key` says so), never among what the person wrote, so `rig logout`
//! can remove it and leave theirs.

use std::path::PathBuf;

use local::{Host, Kind, Unsaid};
use provider_kit::store;
use serde_json::{Value, json};

use crate::app::APP;

use super::{Provider, catalog, hosts};

/// How the file of a host's key begins. Not as a provider's (`key-<id>`): were the catalog to list
/// a provider of the host's name one day, the host's key would be sent to it.
const KEY_FILE: &str = "host-key-";

/// Where the key `/login` saved for the host `id` is.
pub(super) fn key_file(id: &str) -> Option<PathBuf> {
    store::path(APP, &format!("{KEY_FILE}{id}"))
}

/// Why a host was not added, in words for the person.
pub(crate) enum NotAdded {
    /// Its key alone is wrong or missing: another may be typed.
    Key(&'static str),
    Other(String),
}

impl From<String> for NotAdded {
    fn from(why: String) -> Self {
        Self::Other(why)
    }
}

/// Whether `address` is on the person's own machine.
fn here(address: &str) -> bool {
    let host = address.split_once("://").map_or(address, |(_, rest)| rest);
    ["localhost", "127.", "[::1]", "0.0.0.0"]
        .iter()
        .any(|own| host.starts_with(own))
}

impl Provider {
    /// The id a host called `name` would have; `Err` says why it cannot be called so.
    pub(crate) fn host_id(name: &str) -> Result<String, String> {
        let id = name.trim().to_ascii_lowercase();
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if id.is_empty() || !id.chars().all(plain) {
            return Err(format!("{name:?} is not a name (letters, digits, - _ .)"));
        }
        if catalog().callable(&id) {
            return Err(format!("{name} is a provider's own name"));
        }
        Ok(id)
    }

    /// The host at `address` called `name`, with `key` when it asks for one, as a provider:
    /// saved in the settings once it said what it runs.
    pub(crate) fn add_host(name: &str, address: &str, key: &str) -> Result<Self, NotAdded> {
        let (name, address) = (name.trim(), address.trim());
        let id = Self::host_id(name)?;
        let kind = if here(address) {
            Kind::Local
        } else {
            Kind::Any
        };
        // A bare address: a server on this machine speaks plain HTTP, any other TLS.
        let url = match (address.contains("://"), kind) {
            (true, _) => address.to_string(),
            (false, Kind::Local) => format!("http://{address}"),
            (false, Kind::Any) => format!("https://{address}"),
        };
        let host = Host {
            kind,
            key: key.to_string(),
            ..Host::named(name, &url).ok_or_else(|| format!("{address:?} is not an address"))?
        };
        if let Err(why) = hosts::running(&host) {
            let asked = format!("{}/models", host.base);
            return Err(match why {
                Unsaid::Key if key.is_empty() => NotAdded::Key("the host asks for a key"),
                Unsaid::Key => NotAdded::Key("the host answered 401: check the key"),
                Unsaid::Silent => format!("{} does not answer (asked {asked})", host.base).into(),
                Unsaid::Status(status) => format!("{asked} answered {status}").into(),
                Unsaid::NoList => format!("{asked} answered with no list of models").into(),
            });
        }
        let mut entry = json!({"name": name, "url": url});
        let file = key_file(&id).ok_or_else(|| "no home directory".to_string())?;
        if key.is_empty() {
            // One of its name added before may have left a key.
            store::remove(&file).map_err(|error| error.to_string())?;
        } else {
            entry["saved_key"] = json!(true);
            store::save(&file, key).map_err(|error| error.to_string())?;
        }
        let section = match kind {
            Kind::Local => "local",
            Kind::Any => "hosts",
        };
        let other = |host: &Value| {
            let called = host["name"].as_str();
            called.is_none_or(|called| !called.eq_ignore_ascii_case(name))
        };
        let saved = crate::settings::save(|settings| {
            // One of its name, under either kind, is replaced.
            for section in ["local", "hosts"] {
                if let Some(named) = settings.get_mut(section).and_then(Value::as_array_mut) {
                    named.retain(other);
                }
            }
            match settings.get_mut(section).and_then(Value::as_array_mut) {
                Some(named) => named.push(entry),
                None => drop(settings.insert(section.into(), json!([entry]))),
            }
        });
        saved.map(|_| Self(id)).map_err(|error| {
            // The host of its name saved before, if any, is another: this key is not for it.
            let _ = store::remove(&file);
            error.to_string().into()
        })
    }
}

/// Remove every key `/login` saved for a host, one the settings no longer name too; whose they
/// were.
pub(crate) fn forget_added() -> std::io::Result<Vec<String>> {
    let Some(dir) = store::dir(APP) else {
        return Ok(vec![]);
    };
    let files = match std::fs::read_dir(&dir) {
        Ok(files) => files,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(error),
    };
    let mut removed = vec![];
    for file in files {
        let file = file?;
        let name = file.file_name();
        let Some(id) = name.to_str().and_then(|name| name.strip_prefix(KEY_FILE)) else {
            continue;
        };
        if store::remove(&file.path())? {
            removed.push(id.to_string());
        }
    }
    removed.sort_unstable();
    Ok(removed)
}
