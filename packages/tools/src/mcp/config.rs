//! Validate client-supplied server descriptions, stdio and Streamable HTTP, without printing their
//! contents.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

#[derive(PartialEq, Eq)]
pub struct Server {
    pub(super) name: String,
    pub(super) transport: Transport,
    /// A plugin's server: where it runs, and its folders (G4); none for an editor's, which its
    /// client replaces with each session's setup while a plugin's stays.
    pub(super) plugin: Option<Plugged>,
}

/// How a server is reached.
#[derive(PartialEq, Eq)]
pub(super) enum Transport {
    /// A program rig starts, spoken to on its standard input and output.
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<Variable>,
    },
    /// An endpoint rig sends each message to over HTTP (MCP's Streamable HTTP), with the headers
    /// the editor gave (its credentials among them).
    Http {
        address: String,
        headers: Vec<Variable>,
    },
}

/// What a plugin's server has that an editor's does not (§7.2.1, §9.1): its working directory,
/// `PLUGIN_ROOT` and `PLUGIN_DATA` set over its environment, and its data folder, which it may
/// write. It starts at its first use, not with the session.
#[derive(PartialEq, Eq)]
pub(super) struct Plugged {
    pub(super) cwd: PathBuf,
    pub(super) root: PathBuf,
    pub(super) data: PathBuf,
}

impl Server {
    /// The stdio server `name` of the plugin at `root` whose data folder is `data`: `command`
    /// (one token, resolved) run with `args` in `cwd`, `env` over its environment.
    #[must_use]
    pub fn plugin(
        name: &str,
        command: &Path,
        args: Vec<String>,
        env: Vec<(String, String)>,
        [cwd, root, data]: [&Path; 3],
    ) -> Self {
        let env = (env.into_iter())
            .map(|(name, value)| Variable { name, value })
            .collect();
        Self {
            name: name.into(),
            transport: Transport::Stdio {
                command: command.display().to_string(),
                args,
                env,
            },
            plugin: Some(Plugged {
                cwd: cwd.into(),
                root: root.into(),
                data: data.into(),
            }),
        }
    }

    /// The Streamable HTTP server `name` of a plugin (Agent Plugins §7.2.1): its `address` and
    /// fixed `headers` as the plugin wrote them, the plugin's package having checked them. A
    /// header rig sets itself takes precedence over one of the same name, which is left out.
    /// `Err` when rig cannot reach the address as it is written. It is the plugin's at `root`,
    /// whose data folder is `data`, so a client's setup never replaces it.
    pub fn remote(
        name: &str,
        address: &str,
        headers: Vec<(String, String)>,
        [root, data]: [&Path; 2],
    ) -> Result<Self, &'static str> {
        if !reachable(address) {
            return Err("an address rig cannot reach as it is written");
        }
        let headers = (headers.into_iter()).map(|(name, value)| Variable { name, value });
        let headers = sent(headers).ok_or("headers rig cannot send")?;
        Ok(Self {
            name: name.into(),
            transport: Transport::Http {
                address: address.into(),
                headers,
            },
            plugin: Some(Plugged {
                cwd: root.into(),
                root: root.into(),
                data: data.into(),
            }),
        })
    }

    /// The values the server was given that the model must never read back: its environment's,
    /// or its headers' (of one that is a scheme and a credential, `Authorization`'s, the
    /// credential alone too) and its address's query's, any of which may be a key.
    pub(super) fn secrets(&self) -> Vec<String> {
        match &self.transport {
            Transport::Stdio { env, .. } => env.iter().map(|var| var.value.clone()).collect(),
            Transport::Http { address, headers } => {
                let given = headers.iter().flat_map(|header| {
                    let value = header.value.as_str();
                    let credential = value
                        .split_once(' ')
                        .map(|(_, credential)| credential.trim());
                    std::iter::once(value).chain(credential).map(str::to_owned)
                });
                // A value as written, and as a server that decoded it would echo it.
                let query = address.split_once('?').map_or("", |(_, query)| query);
                let values = (query.split('&').filter_map(|pair| pair.split_once('=')))
                    .flat_map(|(_, value)| std::iter::once(value.to_owned()).chain(decoded(value)));
                given.chain(values).collect()
            }
        }
    }
}

#[derive(Deserialize, PartialEq, Eq)]
pub(super) struct Variable {
    pub(super) name: String,
    pub(super) value: String,
}

/// A stdio server as ACP describes it.
#[derive(Deserialize)]
struct Stdio {
    name: String,
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: Vec<Variable>,
}

/// An HTTP server as ACP describes it: its headers a list, which null stands for empty.
#[derive(Deserialize)]
struct Http {
    name: String,
    url: String,
    headers: Option<Vec<Variable>>,
}

/// Headers rig sets itself on every message (MCP's transport, HTTP's framing): a server's
/// configuration never replaces them.
const OWN: &str = "accept content-type content-length transfer-encoding connection host \
    mcp-protocol-version mcp-session-id last-event-id";

/// V1 describes stdio with no type; v2 requires one. Both take stdio and HTTP; neither the old
/// HTTP+SSE transport.
pub fn parse(servers: Vec<Value>, explicit: bool) -> Result<Vec<Server>, &'static str> {
    if servers.len() > 16 {
        return Err("at most 16 MCP servers can be configured");
    }
    let mut names = BTreeSet::new();
    let mut parsed = Vec::with_capacity(servers.len());
    let mut total = 0;
    for value in servers {
        total += value.to_string().len();
        if total > 256 * 1024 {
            return Err("MCP configuration is too large");
        }
        let server = match value.get("type") {
            None if !explicit => stdio(value)?,
            Some(Value::String(kind)) if kind == "stdio" => stdio(value)?,
            Some(Value::String(kind)) if kind == "http" => http(value, explicit)?,
            None | Some(_) => return Err("only stdio and HTTP MCP servers are supported"),
        };
        if server.name.trim().is_empty()
            || server.name.len() > 128
            || server.name.chars().any(char::is_control)
            || !names.insert(server.name.clone())
        {
            return Err("MCP server names must be nonempty and unique");
        }
        parsed.push(server);
    }
    Ok(parsed)
}

fn stdio(value: Value) -> Result<Server, &'static str> {
    let Stdio {
        name,
        command,
        args,
        env,
    } = serde_json::from_value(value).map_err(|_private| "invalid MCP server")?;
    if command.trim().is_empty()
        || command.contains('\0')
        || command.starts_with('-')
        || args.iter().any(|arg| arg.contains('\0'))
    {
        return Err("invalid MCP command or arguments");
    }
    let mut variables = BTreeSet::new();
    if env.len() > 32
        || env.iter().any(|var| {
            var.name.is_empty()
                || var.name.contains(['=', '\0'])
                || var.value.contains('\0')
                || !variables.insert(&var.name)
        })
    {
        return Err("MCP environment variable names must be valid and unique");
    }
    let transport = Transport::Stdio { command, args, env };
    Ok(Server {
        name,
        transport,
        plugin: None,
    })
}

/// `text` as a server may read a query's value, each way that differs from it: its `%XX`
/// escapes read, and its `+`s read as spaces too, as a form is.
fn decoded(text: &str) -> impl Iterator<Item = String> + '_ {
    let read = |form| read(text, form).filter(|read| read != text);
    let (plain, form) = (read(false), read(true));
    let form = form.filter(|form| Some(form) != plain.as_ref());
    plain.into_iter().chain(form)
}

/// `text` with its `%XX` escapes read, and its `+`s as spaces when it is `form` encoded.
fn read(text: &str, form: bool) -> Option<String> {
    let (mut read, mut rest) = (Vec::with_capacity(text.len()), text.as_bytes());
    while let Some((&byte, after)) = rest.split_first() {
        let escaped = (byte == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .filter(|hex| hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(escaped) => {
                read.push(escaped);
                rest = after.get(2..).unwrap_or_default();
            }
            None => {
                read.push(if form && byte == b'+' { b' ' } else { byte });
                rest = after;
            }
        }
    }
    String::from_utf8(read).ok()
}

/// `address` as the person is shown it: its query, which may carry a key, folded to `?…`. A rule is
/// matched against the whole address.
pub fn shown(address: &str) -> String {
    match address.split_once('?') {
        Some((before, _)) => format!("{before}?…"),
        None => address.to_owned(),
    }
}

/// Whether `url` is an address every client reads as rig shows it: `http` or `https`, a host (a
/// name of letters, digits, `-`, `.`, `_` and `~`, or an IPv6 address in brackets) with a port of 1
/// to 65535 if any, so no credentials before it; no fragment, which is never sent; at most 2,048
/// characters, all visible ASCII.
fn reachable(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?']).next().unwrap_or_default();
    let literal = authority
        .strip_prefix('[')
        .and_then(|v6| v6.split_once(']'));
    let (host, port) = match literal {
        Some((ip, after)) => (ip.parse::<std::net::Ipv6Addr>().is_ok(), after),
        None => {
            let at = authority.find(':').unwrap_or(authority.len());
            let (name, after) = authority.split_at(at);
            let named = (name.chars()).all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c));
            (!name.is_empty() && named, after)
        }
    };
    let port = port.is_empty()
        || (port.strip_prefix(':'))
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u16>().ok())
            .is_some_and(|port| port > 0);
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        && host
        && port
        && !url.contains('#')
        && url.len() <= 2048
        && url.bytes().all(|byte| byte.is_ascii_graphic())
}

/// An HTTP server as the editor described it: v1 requires its list of headers (null for none),
/// v2 (`explicit`) only its name and address. A header the MCP transport defines is the
/// transport's, so the editor's of that name is left out and rig's goes (v2's rule; v1 says
/// nothing of one, and is read alike).
fn http(value: Value, explicit: bool) -> Result<Server, &'static str> {
    // serde would take a missing list for null, which v1 does not allow.
    if !explicit && value.get("headers").is_none() {
        return Err("invalid MCP server");
    }
    let Http { name, url, headers } =
        serde_json::from_value(value).map_err(|_private| "invalid MCP server")?;
    if !reachable(&url) {
        return Err("invalid MCP server address");
    }
    let headers =
        sent(headers.unwrap_or_default()).ok_or("MCP headers must be valid and unique")?;
    let transport = Transport::Http {
        address: url,
        headers,
    };
    Ok(Server {
        name,
        transport,
        plugin: None,
    })
}

/// `headers` as rig sends them, those the transport defines left out, as rig's own go: at most 32,
/// each a token named once (whatever its case) with a value of at most 8 KiB and no control
/// character but a tab. `None` when one that would be sent is not so.
fn sent(headers: impl IntoIterator<Item = Variable>) -> Option<Vec<Variable>> {
    let headers: Vec<Variable> = (headers.into_iter())
        .filter(|header| {
            !OWN.split(' ')
                .any(|own| header.name.eq_ignore_ascii_case(own))
        })
        .collect();
    let mut seen = BTreeSet::new();
    let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
    let fit = headers.len() <= 32
        && headers.iter().all(|header| {
            !header.name.is_empty()
                && header.name.chars().all(token)
                && header.value.len() <= 8 * 1024
                && !(header.value.chars()).any(|c| c.is_control() && c != '\t')
                && seen.insert(header.name.to_ascii_lowercase())
        });
    fit.then_some(headers)
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
