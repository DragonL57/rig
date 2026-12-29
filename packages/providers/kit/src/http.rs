//! HTTP as the providers use it: a POST of a body with headers, answered with a status and the
//! whole body. Behind [`Http`], so a provider's requests are tested with a fake and no network;
//! a GET ([`Web::get`]) for the catalog, read the same way.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::App;
use crate::headers::with;
use crate::waiting::Wait;

/// What a server answered: its status, its headers (names in lower case) and its body.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Reply {
    /// The value of the header `name`, in any case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        (self.headers.iter())
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// How a provider's requests go out: [`Web`], or a test's fake.
pub trait Http: Send + Sync {
    /// POST `body` to `address` with `headers`; `Err` when no whole answer came. Not waited for
    /// past what `wait` allows.
    fn post(
        &self,
        address: &str,
        headers: &[(&str, &str)],
        body: &str,
        wait: Wait<'_>,
    ) -> Result<Reply, HttpError>;

    /// The same POST, each piece of the answer's body handed to `arrived` as it comes (a reply
    /// streamed as the model writes it), the whole answer returned at its end as `post` returns
    /// it. One that reads its answer whole hands it on in one piece.
    fn post_reading(
        &self,
        address: &str,
        headers: &[(&str, &str)],
        body: &str,
        wait: Wait<'_>,
        arrived: &mut dyn FnMut(&[u8]),
    ) -> Result<Reply, HttpError> {
        let reply = self.post(address, headers, body, wait)?;
        arrived(reply.body.as_bytes());
        Ok(reply)
    }
}

/// Why no answer came, as a caller acts on it: whether the request may be sent again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// It did not get through (offline, no such host, refused): sending it again is safe.
    Unsent(String),
    /// It went out and no whole answer came back (the time ran out, the connection broke, the
    /// answer was cut short or too long): the server may have acted on it, and billed it.
    Unanswered(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsent(why) | Self::Unanswered(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for HttpError {}

/// Why a request is not sent once its deadline has passed.
pub(crate) const OUT_OF_TIME: &str = "the time limit ran out before the request";

/// The longest body read: a long streamed reply is a few megabytes at most.
const BODY_LIMIT: u64 = 64 << 20;

/// A streamed reply whole, from its request to its last word: a long one at a deep level, written
/// at a few tens of tokens a second, takes many minutes, and is read for as long as it keeps
/// arriving. What gives one up sooner is its silence.
const REPLY: Duration = Duration::from_secs(1800);
/// How long a stream may stay silent before it is given up, where its host shows it is there while
/// the model thinks (a comment, a ping): a live one is not quiet this long, a connection a sleep
/// or a network change left dead is.
pub const SILENCE: Duration = Duration::from_secs(300);

/// An agent on the OS's own TLS and trust store (Security.framework on macOS, OpenSSL on Linux): no
/// bundled TLS stack or root certificates in the binary, and corporate roots work. Statuses are
/// answers, not errors. An agent keeps its connection alive from one request to the next.
fn agent(app: App, timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(timeout))
        .user_agent(format!("{}/{}", app.slug, app.version))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    #[cfg(windows)]
    return ureq::Agent::with_parts(
        config,
        crate::looking::connector(),
        ureq::unversioned::resolver::DefaultResolver::default(),
    );
    #[cfg(not(windows))]
    ureq::Agent::new_with_config(config)
}

/// [`Http`] over the network. Each request in flight has an agent of its own, so one nobody wants
/// any more is ended alone, by shutting its agent down; the agents are kept, and their connections
/// with them, from one request to the next.
pub struct Web {
    app: App,
    /// The agents no request is on, the one used last at the end.
    free: Mutex<Vec<ureq::Agent>>,
    pub(crate) timeout: Duration,
    /// The longest silence a streamed answer may keep before it is given up; `None`: no limit.
    idle: Option<Duration>,
}

impl Web {
    /// Each request given `timeout` whole, from its connection to the end of its answer.
    pub fn new(app: App, timeout: Duration) -> Self {
        Self {
            app,
            free: Mutex::default(),
            timeout,
            idle: None,
        }
    }

    /// A client of streamed replies, giving one up that sends nothing for `idle` ([`SILENCE`], or
    /// a host's own; `None`: only at the whole reply's limit).
    pub fn streaming(app: App, idle: Option<Duration>) -> Self {
        Self {
            idle,
            ..Self::new(app, REPLY)
        }
    }

    /// `ask` on an agent of its own, ended once `wait` says nobody wants the answer.
    pub(crate) fn on_agent<T>(&self, wait: Wait<'_>, ask: impl FnOnce(&ureq::Agent) -> T) -> T {
        let free = || self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = free().pop();
        let agent = kept.unwrap_or_else(|| agent(self.app, self.timeout));
        let (answer, ended) = wait.watched(&agent, || ask(&agent));
        if !ended {
            free().push(agent);
        }
        answer
    }

    /// GET `address` with `headers`, given the client's whole timeout; `Err` as for a POST. Its
    /// answer is sent whole (the catalog): no silence limit.
    pub fn get(&self, address: &str, headers: &[(&str, &str)]) -> Result<Reply, HttpError> {
        self.on_agent(Wait::until(None), |agent| {
            let request = with(agent.get(address), address, headers);
            read(
                request.call().map_err(|error| sent_or_not(&error))?,
                &mut |_| {},
            )
        })
    }
}

impl Http for Web {
    fn post(
        &self,
        address: &str,
        headers: &[(&str, &str)],
        body: &str,
        wait: Wait<'_>,
    ) -> Result<Reply, HttpError> {
        self.post_reading(address, headers, body, wait, &mut |_| {})
    }

    fn post_reading(
        &self,
        address: &str,
        headers: &[(&str, &str)],
        body: &str,
        wait: Wait<'_>,
        arrived: &mut dyn FnMut(&[u8]),
    ) -> Result<Reply, HttpError> {
        // The time left, capped by the client's own limit, is this request's: ureq takes a
        // per-request `config().timeout_global(..)`, so the agent and its connections are kept.
        let timeout = match wait.until {
            None => self.timeout,
            Some(at) => {
                let left = at.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(HttpError::Unsent(OUT_OF_TIME.into()));
                }
                left.min(self.timeout)
            }
        };
        self.on_agent(wait, |agent| {
            let request = with(agent.post(address), address, headers);
            let request = (request.config())
                .timeout_global(Some(timeout))
                .timeout_per_read(self.idle)
                .build();
            let response = request.send(body).map_err(|error| sent_or_not(&error))?;
            read(response, arrived)
        })
    }
}

/// A response read to its end, each piece handed to `arrived` as it is read: its status, its
/// headers (names in lower case), its body up to [`BODY_LIMIT`].
fn read(
    mut response: ureq::http::Response<ureq::Body>,
    arrived: &mut dyn FnMut(&[u8]),
) -> Result<Reply, HttpError> {
    let status = response.status().as_u16();
    let headers = (response.headers().iter())
        .filter_map(|(name, value)| {
            let value = value.to_str().ok()?;
            Some((name.as_str().to_ascii_lowercase(), value.to_string()))
        })
        .collect();
    let mut body = vec![];
    pieces(&mut response, &mut |piece| {
        arrived(piece);
        body.extend_from_slice(piece);
        true
    })?;
    let body = String::from_utf8(body).map_err(|error| unread(&error))?;
    Ok(Reply {
        status,
        headers,
        body,
    })
}

/// A response's body read to its end, up to [`BODY_LIMIT`], or until `each` wants no more: a read
/// returns what has come, so each piece is handed on as the host writes it.
pub(crate) fn pieces(
    response: &mut ureq::http::Response<ureq::Body>,
    each: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), HttpError> {
    let mut reader = (response.body_mut().with_config().limit(BODY_LIMIT)).reader();
    let mut piece = [0_u8; 16 << 10];
    loop {
        let read = match std::io::Read::read(&mut reader, &mut piece) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(unread(&error)),
        };
        if !each(piece.get(..read).unwrap_or_default()) {
            return Ok(());
        }
    }
}

fn unread(error: &dyn std::fmt::Display) -> HttpError {
    HttpError::Unanswered(format!("the answer was not read: {error}"))
}

/// Whether a failed send left the request unsent: it failed before a byte went out (no such host,
/// refused, a failed handshake, a connect that timed out), else it may have been acted on.
pub(crate) fn sent_or_not(error: &ureq::Error) -> HttpError {
    use std::io::ErrorKind::{
        AddrNotAvailable, ConnectionRefused, HostUnreachable, NetworkUnreachable,
    };
    use ureq::{Error, Timeout};
    // Any other failure came after the request was written.
    let before = matches!(
        error,
        Error::HostNotFound
            | Error::ConnectionFailed
            | Error::BadUri(_)
            | Error::Http(_)
            | Error::Tls(_)
            | Error::NativeTls(_)
            | Error::Timeout(Timeout::Connect | Timeout::Resolve)
    ) || matches!(error, Error::Io(io) if matches!(
        io.kind(),
        ConnectionRefused | AddrNotAvailable | HostUnreachable | NetworkUnreachable
    ));
    if before {
        HttpError::Unsent(error.to_string())
    } else {
        HttpError::Unanswered(error.to_string())
    }
}

/// A request's `headers` with `over` laid on them: each of `over` replaces one of the same name
/// (in any case), and the rest are added. What a client set for a provider (its key among them)
/// goes as it was given.
pub fn over<'a>(
    headers: &[(&'a str, &'a str)],
    over: &'a [(String, String)],
) -> Vec<(&'a str, &'a str)> {
    let replaced = |name: &str| over.iter().any(|(own, _)| own.eq_ignore_ascii_case(name));
    let kept = headers.iter().filter(|(name, _)| !replaced(name)).copied();
    kept.chain(
        over.iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    )
    .collect()
}

/// `pairs` as an `application/x-www-form-urlencoded` body.
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `text` percent-encoded for a query or a form: only unreserved characters stay as they are.
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `text` with its percent escapes (and `+` as a space) decoded.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        // Two hex digits, checked as such: `from_str_radix` would also take a sign (`%+1`).
        let escaped = (bytes.get(at + 1..at + 3))
            .filter(|hex| hex.iter().all(u8::is_ascii_hexdigit))
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match (bytes[at], escaped) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
                continue;
            }
            (b'+', _) => out.push(b' '),
            (byte, _) => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The value of `key` in the query of `target` (a path or a whole address), decoded.
pub fn query_value(target: &str, key: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;
    let query = query.split('#').next().unwrap_or(query);
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (name == key).then(|| decode(value))
    })
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
