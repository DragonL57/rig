//! The hosts looked for: the well-known local servers at the address each listens on by default,
//! then those the person's settings name, local or not.

use contracts::catalog::Effort;

use crate::Host;

/// Whether the well-known hosts are looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    Looked,
    /// Only the settings' own: a test's, or a machine where the person turned them off.
    Skipped,
}

/// Every host that may run models: one's at port 7117, Ollama's (at `ollama_host`, as `OLLAMA_HOST`
/// names it, else its default), LM Studio's and llama.cpp's server's, then `named`, the settings'.
/// One of the same id as another replaces it, its models at the other's levels where it says none.
#[must_use]
pub fn hosts(ollama_host: Option<&str>, known: Known, named: Vec<Host>) -> Vec<Host> {
    let well_known = [
        Host {
            // Its model thinks or does not: there is no level between.
            efforts: vec![Effort::Off, Effort::High],
            ..plain("local", "Local server", "http://127.0.0.1:7117/v1")
        },
        plain("ollama", "Ollama", &ollama(ollama_host)),
        plain("lmstudio", "LM Studio", "http://127.0.0.1:1234/v1"),
        plain("llama.cpp", "llama.cpp", "http://127.0.0.1:8080/v1"),
    ];
    let mut hosts = match known {
        Known::Skipped => vec![],
        Known::Looked => well_known.to_vec(),
    };
    for mut named in named {
        hosts.retain(|host| host.id != named.id);
        let same = well_known.iter().find(|host| host.id == named.id);
        if let Some(same) = same.filter(|_| named.efforts.is_empty()) {
            named.efforts.clone_from(&same.efforts);
        }
        hosts.push(named);
    }
    hosts
}

impl Host {
    /// The host the person calls `name` at `url` (`http://box:8080/v1`, or the server's address
    /// alone: `/v1` is added), with nothing more said of it; `None` when either is empty.
    #[must_use]
    pub fn named(name: &str, url: &str) -> Option<Self> {
        let name = name.trim();
        let whole = !name.is_empty() && !url.trim().is_empty();
        whole.then(|| plain(&name.to_ascii_lowercase(), name, &base(url)))
    }
}

fn plain(id: &str, name: &str, base: &str) -> Host {
    Host {
        id: id.into(),
        name: name.into(),
        base: base.into(),
        ..Host::default()
    }
}

/// Where chat completions are at `url`: as written when it names a path, else its `/v1`.
pub(crate) fn base(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    match rest.contains('/') {
        true => url.to_string(),
        false => format!("{url}/v1"),
    }
}

/// Ollama's address from `OLLAMA_HOST` as Ollama reads it: a scheme, a host and a port, each
/// optional; an address it listens on for every interface is reached on this machine.
fn ollama(host: Option<&str>) -> String {
    let host = host.map_or("", str::trim).trim_end_matches('/');
    let (scheme, rest) = host.split_once("://").unwrap_or(("http", host));
    let (name, port) = match rest.rsplit_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() => (name, port),
        Some(_) | None => (rest, "11434"),
    };
    let name = match name {
        "" | "0.0.0.0" | "[::]" => "127.0.0.1",
        name => name,
    };
    format!("{scheme}://{name}:{port}/v1")
}

#[cfg(test)]
#[path = "hosts_tests.rs"]
mod tests;
