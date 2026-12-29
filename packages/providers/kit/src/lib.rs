//! What the model providers share, so a new provider is mostly its wire format: an HTTP client on
//! the OS's own TLS ([`http`]) with an exchange read part by part ([`exchange`]) and how long an
//! answer is waited for ([`waiting`]), the pieces of an OAuth sign-in ([`oauth`], [`loopback`] and
//! its pages), private credential files ([`store`]), a reply asked for and judged ([`asking`]),
//! server-sent events ([`sse`]), a streamed reply's text as it arrives ([`reading`]), a call's
//! arguments put right ([`arguments`]) or cut off by the output limit ([`cut`]), how its level is
//! sent ([`switch`]), the size of a picture a model surely sees ([`sight`]), its window ([`window`]), when a request is asked again ([`retry`]), a host's failure ([`failure`])
//! and the prompt cache's key ([`cache`]). It implements no port and knows no provider.

// S5: this crate calls no operating system, so the compiler holds it to no `unsafe`.
#![forbid(unsafe_code)]

pub mod arguments;
pub mod asking;
pub mod cache;
pub mod cut;
pub mod exchange;
pub mod failure;
mod headers;
pub mod http;
#[cfg(any(windows, test))]
mod looking;
pub mod loopback;
pub mod oauth;
mod page;
pub mod reading;
pub mod retry;
pub mod sight;
pub mod sse;
pub mod store;
pub mod switch;
#[cfg(test)]
mod testing;
pub mod waiting;
pub mod window;

/// The app calling a provider: how it is named in requests and on the sign-in page, and the
/// folder its credentials are saved in.
#[derive(Debug, Clone, Copy)]
pub struct App {
    /// "llx": attribution and the sign-in page.
    pub name: &'static str,
    /// "llx": the user agent and the config folder.
    pub slug: &'static str,
    pub version: &'static str,
    /// The app's home page: OpenRouter's attribution names it beside `name`.
    pub site: &'static str,
}
