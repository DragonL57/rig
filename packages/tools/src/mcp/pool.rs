//! A session's MCP servers and the connections to them: each made at its server's first use, in the
//! scope the gate gave that use, and shared by all the uses there are at once; with what is known of
//! each, from the sessions before this one too.

mod entry;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub(super) use self::entry::{Entry, Lent};
use super::config::Server;
use super::known::alias;
use super::types::cut;

/// The most characters the tools of all the servers take where the model is told of them.
pub(super) const ROOM: usize = 12_000;

#[derive(Default)]
pub struct Pool {
    entries: Mutex<Vec<Arc<Entry>>>,
    /// Where what is known of servers is kept between sessions; `None` for nowhere.
    kept: Option<PathBuf>,
    /// What the model is told of the servers, once it was: the tools are the start of every prompt,
    /// and a word learnt since would cost the whole of its cache (C4).
    told: Mutex<Option<String>>,
}

impl Pool {
    /// The plugins' servers (G4): kept through every [`Pool::replace`], each started at its first
    /// use. What is learnt of any server is kept in the folder `kept`.
    #[must_use]
    pub fn new(servers: Vec<Server>, kept: Option<PathBuf>) -> Self {
        Self {
            entries: Mutex::new(entries(servers, &[], kept.as_deref())),
            kept,
            told: Mutex::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        crate::lock(&self.entries).is_empty()
    }

    /// A different configuration replaces the old servers, the plugins' kept. Never persist a
    /// client environment.
    pub fn replace(&self, servers: Vec<Server>, busy: bool) -> Result<(), &'static str> {
        let before = self.entries();
        let editors = |entry: &&Arc<Entry>| entry.server.plugin.is_none();
        let same = before.iter().filter(editors).map(|entry| &entry.server);
        if same.eq(&servers) {
            return Ok(());
        }
        if busy {
            return Err("cannot reconfigure MCP during a prompt");
        }
        let (kept, ended): (Vec<_>, Vec<_>) =
            (before.into_iter()).partition(|entry| entry.server.plugin.is_some());
        // What is known of the new ones is read from their files, with no lock held (R6).
        let mut all = entries(servers, &kept, self.kept.as_deref());
        all.extend(kept);
        *crate::lock(&self.entries) = all;
        *crate::lock(&self.told) = None;
        end(ended);
        Ok(())
    }

    /// Whether a lock of it, or of a server of its, is held now.
    #[cfg(test)]
    pub(super) fn locked(&self) -> bool {
        self.entries
            .try_lock()
            .map_or(true, |entries| entries.iter().any(|entry| entry.locked()))
    }

    /// The servers now, in their order.
    pub(super) fn entries(&self) -> Vec<Arc<Entry>> {
        crate::lock(&self.entries).clone()
    }

    /// The server a program calls `alias`.
    pub(super) fn called(&self, alias: &str) -> Option<Arc<Entry>> {
        (self.entries().into_iter()).find(|entry| entry.alias == alias)
    }

    /// The servers' tools as the functions a program calls, what is known of them as this
    /// configuration was first told, the servers told in turn sharing the room there is.
    pub(super) fn told(&self) -> String {
        let mut told = crate::lock(&self.told);
        told.get_or_insert_with(|| {
            let entries = self.entries();
            let mut text = String::new();
            for (at, entry) in entries.iter().enumerate() {
                let room = ROOM.saturating_sub(text.len()) / (entries.len() - at);
                // One name alone may be longer than all the room there is.
                let mut told = entry.told(room);
                cut(&mut told, room + ROOM / 4);
                text.push_str(told.trim_end());
                text.push('\n');
            }
            text
        })
        .clone()
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // No other reference is left: the entries are taken without a lock held while they end.
        let entries = self
            .entries
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        end(std::mem::take(entries));
    }
}

/// The entries' servers ended side by side, each by its [`Peer`]'s bounded shutdown, so a session
/// with several waits for the slowest alone.
fn end(entries: Vec<Arc<Entry>>) {
    std::thread::scope(|scope| {
        for entry in entries {
            let Some(peer) = entry.ending() else {
                continue;
            };
            let ending = std::thread::Builder::new().name("rig-mcp-end".into());
            // A thread refused, the closure is dropped and the peer in it ends here, in turn.
            let _ = ending.spawn_scoped(scope, move || drop(peer));
        }
    });
}

/// An entry for each of `servers`, called by a name none of them nor of `beside` has; what is known
/// of each read from the folder `kept`.
fn entries(servers: Vec<Server>, beside: &[Arc<Entry>], kept: Option<&Path>) -> Vec<Arc<Entry>> {
    let mut taken: Vec<String> = beside.iter().map(|entry| entry.alias.clone()).collect();
    let mut entry = |server: Server| {
        let mut alias = alias(&server.name);
        while RESERVED.split(' ').any(|name| name == alias) || taken.contains(&alias) {
            alias.push('_');
        }
        taken.push(alias.clone());
        Arc::new(Entry::new(server, alias, kept))
    };
    servers.into_iter().map(&mut entry).collect()
}

/// The names a program has another use for, which no server takes: the language's words, what is
/// global in it, and what a program is given.
pub(super) const RESERVED: &str = include_str!("pool/reserved.txt").trim_ascii_end();

#[cfg(test)]
#[path = "pool_tests.rs"]
mod tests;
