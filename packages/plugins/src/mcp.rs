//! MCP servers (§7.2): `mcp.json` at the root alone, of the plugin's version, closed at its top
//! level; each server checked alone, an invalid one or one of a transport rig does not speak
//! skipped while the rest load. rig speaks stdio and Streamable HTTP (§7.2.1, both as the
//! specification asks a client to), not the legacy HTTP+SSE. A stdio server: the command one
//! token, its arguments, environment and working directory with the two placeholders expanded,
//! the working directory inside the plugin (or its data folder, for one rooted there). A remote
//! one: an absolute address with no user information or fragment, HTTPS unless it is this
//! machine's loopback, and valid header fields named once each, nothing in them expanded.

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::check::{Check, MCP, SERVER, held};
use crate::expand::expand;
use crate::manifest::listed;
use crate::place::{self, Program};

/// An MCP server of a plugin, ready to reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// Its key in `mcpServers`: the name the model reaches it by.
    pub key: String,
    pub transport: Transport,
}

/// How a plugin's server is reached (§7.2.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// A program rig starts, spoken to on its standard input and output.
    Stdio {
        program: Program,
        args: Vec<String>,
        /// What its `env` sets over the environment it is given, in order.
        env: Vec<(String, String)>,
        /// Where it runs, filesystem-resolved.
        cwd: PathBuf,
    },
    /// An endpoint each message is sent to over MCP's Streamable HTTP: its address and fixed
    /// headers as the plugin wrote them.
    Http {
        url: String,
        headers: Vec<(String, String)>,
    },
}

/// The servers of the plugin at `root`, whose data folder is `data`; what is skipped said.
pub(crate) fn read(
    root: &Path,
    data: &Path,
    check: &dyn Check,
    say: &mut dyn FnMut(String),
) -> Vec<Server> {
    let servers = match listed(root, "mcp", "mcpServers", &MCP, check) {
        Ok(Some(servers)) => servers,
        Ok(None) => return vec![],
        Err(why) => {
            say(format!("{why}: its MCP servers are not loaded"));
            return vec![];
        }
    };
    let mut out = vec![];
    for (key, entry) in servers {
        match server(root, data, check, &key, &entry) {
            Ok(Some(server)) => out.push(server),
            Ok(None) => say(format!(
                "mcp.json: the server {key} is skipped: rig does not speak the legacy HTTP+SSE transport"
            )),
            Err(why) => say(format!("mcp.json: the server {key} is skipped: {why}")),
        }
    }
    out
}

/// The server `key` configures as `entry`: `None` for a valid one of a transport rig does not
/// speak (the legacy HTTP+SSE).
fn server(
    root: &Path,
    data: &Path,
    check: &dyn Check,
    key: &str,
    entry: &Value,
) -> Result<Option<Server>, String> {
    held(check, &SERVER, entry)?;
    let transport = match entry["type"].as_str() {
        Some("stdio") => stdio(root, data, entry)?,
        Some("streamable-http") => remote(entry)?,
        Some(_) | None => return Ok(None),
    };
    Ok(Some(Server {
        key: key.to_string(),
        transport,
    }))
}

/// A stdio server's program, arguments, environment and working directory, expanded (§9.2).
fn stdio(root: &Path, data: &Path, entry: &Value) -> Result<Transport, String> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let program = place::program(root, entry["command"].as_str().unwrap_or_default())?;
    let args = (entry["args"].as_array().into_iter().flatten())
        .map(|arg| expand(&text(arg), root, data))
        .collect();
    let env = (entry["env"].as_object().into_iter().flatten())
        .map(|(name, value)| (name.clone(), expand(&text(value), root, data)))
        .collect();
    let cwd = match entry["cwd"].as_str() {
        None => root.to_path_buf(),
        Some(cwd) => working(root, data, cwd)?,
    };
    Ok(Transport::Stdio {
        program,
        args,
        env,
        cwd,
    })
}

/// A Streamable HTTP server's address and headers, as written (§7.2.1). What is wrong is said
/// without the values, which may be a key however the specification forbids one there.
fn remote(entry: &Value) -> Result<Transport, String> {
    let url = entry["url"].as_str().unwrap_or_default();
    address(url)?;
    let mut seen = BTreeSet::new();
    let mut headers = vec![];
    for (name, value) in entry["headers"].as_object().into_iter().flatten() {
        let value = value.as_str().unwrap_or_default();
        if name.is_empty() || !name.chars().all(token) {
            return Err(format!(
                "its header name {name:?} is not an HTTP field name"
            ));
        }
        if !field_value(value) {
            return Err(format!(
                "its header {name} has a value that is not an HTTP field value"
            ));
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(format!("it names the header {name} more than once"));
        }
        headers.push((name.clone(), value.to_string()));
    }
    Ok(Transport::Http {
        url: url.to_string(),
        headers,
    })
}

/// Whether `url` is one a plugin may name: absolute HTTP or HTTPS, with no user information or
/// fragment, and HTTPS unless its host is exactly `localhost` or a loopback IP literal.
fn address(url: &str) -> Result<(), String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or("its url is not an absolute one")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return Err("its url is neither HTTP nor HTTPS".into()),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if url.contains('#') {
        return Err("its url has a fragment".into());
    }
    if authority.contains('@') {
        return Err("its url carries user information".into());
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(literal) => literal.split_once(']').unwrap_or((literal, "")),
        None => authority.split_at(authority.find(':').unwrap_or(authority.len())),
    };
    if host.is_empty() {
        return Err("its url names no host".into());
    }
    // What rig sends as written: visible ASCII, a host of a name's characters or an IPv6
    // literal, a port of 1 to 65535 (an address in another form is not taken).
    let named = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c));
    let port = port.is_empty()
        || (port.strip_prefix(':'))
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u16>().ok())
            .is_some_and(|port| port > 0);
    let literal = authority.starts_with('[') && host.parse::<Ipv6Addr>().is_ok();
    let sendable = url.len() <= 2048 && url.bytes().all(|b| b.is_ascii_graphic());
    if !(sendable && port && (named || literal)) {
        return Err("its url is not one rig can send as it is written".into());
    }
    if !secure && !loopback(host) {
        return Err("its url is plain HTTP to a host other than this machine's loopback".into());
    }
    Ok(())
}

/// Whether `host` is exactly `localhost`, or an IP literal in a loopback range.
fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
        || host.parse::<Ipv6Addr>().is_ok_and(|ip| {
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        })
}

/// A character of an HTTP token, as a field name is (RFC 9110 §5.6.2).
fn token(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)
}

/// Whether `value` is an HTTP field value (RFC 9110 §5.5): visible characters, with spaces and
/// tabs only between them. rig sends header values as ASCII, so it takes no other text.
fn field_value(value: &str) -> bool {
    let visible = |c: char| c.is_ascii_graphic();
    value.chars().all(|c| visible(c) || c == ' ' || c == '\t')
        && !value.starts_with([' ', '\t'])
        && !value.ends_with([' ', '\t'])
}

/// The folder `cwd` names, expanded then resolved: inside the root, or the data folder for one
/// rooted there (§7.2.1).
fn working(root: &Path, data: &Path, cwd: &str) -> Result<PathBuf, String> {
    let (within, path) = if let Some(rel) = cwd.strip_prefix("./") {
        // Placeholders are expanded before the path is resolved (§7.2.1), here too.
        (root, root.join(expand(rel, root, data)))
    } else if cwd == "${PLUGIN_DATA}" || cwd.starts_with("${PLUGIN_DATA}/") {
        (data, PathBuf::from(expand(cwd, root, data)))
    } else if cwd == "${PLUGIN_ROOT}" || cwd.starts_with("${PLUGIN_ROOT}/") {
        (root, PathBuf::from(expand(cwd, root, data)))
    } else {
        return Err(format!("its cwd {cwd} is not one of the forms it may take"));
    };
    place::inside(within, &path).ok_or_else(|| format!("its cwd {cwd} resolves outside its folder"))
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
