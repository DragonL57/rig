//! An HTTP exchange read as it arrives, for a caller that acts on each part of an answer (an MCP
//! server's endpoint, through the app's port): any method, never redirected (a redirect is an
//! answer to judge, not a place to go), its time the deadline's. The status and headers are
//! handed on first, then each piece of the body as it is read, until the reader stops.

use std::time::{Duration, Instant};

use ureq::RequestBuilder;

use crate::headers::with;
use crate::http::{HttpError, OUT_OF_TIME, Web, pieces, sent_or_not};
use crate::waiting::Wait;

/// What a request asks of its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Get,
    Post,
    Delete,
}

/// A part of an answer, in the order it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece<'a> {
    /// The request's body went out whole, before any answer.
    Sent,
    /// The status and the headers (names in lower case).
    Head {
        status: u16,
        headers: &'a [(String, String)],
    },
    /// What the body holds next.
    Bytes(&'a [u8]),
}

impl Web {
    /// `verb` to `address` with `headers` (and `body`, for a POST), given up at `deadline`; each
    /// part of the answer handed to `each` as it is read, while `each` returns true. `Ok` once the
    /// answer ended or `each` stopped reading it.
    pub fn exchange(
        &self,
        verb: Verb,
        address: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        deadline: Instant,
        each: &mut dyn FnMut(Piece<'_>) -> bool,
    ) -> Result<(), HttpError> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(HttpError::Unsent(OUT_OF_TIME.into()));
        }
        let timeout = left.min(self.timeout);
        self.on_agent(Wait::until(None), |agent| {
            let sent = match verb {
                Verb::Post => {
                    // Its length said, the body is framed as it is, read from what tells when it
                    // went.
                    let length = body.len().to_string();
                    let request = once(agent.post(address), address, headers, timeout);
                    let mut telling = Telling {
                        body,
                        each: &mut *each,
                    };
                    if body.is_empty() {
                        (telling.each)(Piece::Sent);
                    }
                    (request.header("Content-Length", &length))
                        .send(ureq::SendBody::from_reader(&mut telling))
                }
                Verb::Get => once(agent.get(address), address, headers, timeout).call(),
                Verb::Delete => once(agent.delete(address), address, headers, timeout).call(),
            };
            let mut response = sent.map_err(|error| sent_or_not(&error))?;
            let headers: Vec<_> = (response.headers().iter())
                // A value that is not visible ASCII is handed on as it reads, for the reader to
                // judge: dropped, a header the reader must check could slip past it.
                .map(|(name, value)| {
                    let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
                    (name.as_str().to_ascii_lowercase(), value)
                })
                .collect();
            let status = response.status().as_u16();
            if !each(Piece::Head {
                status,
                headers: &headers,
            }) {
                return Ok(());
            }
            pieces(&mut response, &mut |bytes| each(Piece::Bytes(bytes)))
        })
    }
}

/// `request` with `headers`, given up after `timeout` and never redirected.
fn once<B>(
    request: RequestBuilder<B>,
    address: &str,
    headers: &[(&str, &str)],
    timeout: Duration,
) -> RequestBuilder<B> {
    (with(request, address, headers).config())
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .build()
}

/// A request's body handed to the client a piece at a time, which tells the reader once the last
/// piece is handed: the client writes each at once, so the request is then out whole, or will be
/// in a moment, before any answer.
struct Telling<'b, 'e> {
    /// What is still to go.
    body: &'b [u8],
    each: &'e mut dyn FnMut(Piece<'_>) -> bool,
}

impl std::io::Read for Telling<'_, '_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let size = self.body.read(into)?;
        if size > 0 && self.body.is_empty() {
            (self.each)(Piece::Sent);
        }
        Ok(size)
    }
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
mod tests;
