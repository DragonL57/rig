//! A history store: each session one JSON Lines file in a folder the app chooses, `<id>.jsonl`,
//! appended to by its one writer as it goes (`journal`, ARCHITECTURE.md K8).

// S5: this crate calls no operating system, so the compiler holds it to no `unsafe`.
#![forbid(unsafe_code)]

pub mod held;
mod journal;
pub mod memory;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use contracts::history::{History, HistoryError, Record, Session};

/// Unix seconds now.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The last part of the ids this process gives: drawn at random once, then counted up, so no two
/// sessions it starts in one second share an id (agents spawned together), and another process's,
/// drawn apart, seldom meet them.
fn serial() -> u16 {
    static NEXT: OnceLock<AtomicU16> = OnceLock::new();
    let next = NEXT.get_or_init(|| {
        let mut random = [0u8; 2];
        let _ = getrandom::fill(&mut random);
        AtomicU16::new(u16::from_be_bytes(random))
    });
    next.fetch_add(1, Ordering::Relaxed)
}

/// Whether `text` is written as the ids given here are: the second it began, then its serial
/// (`1700000000-ab12`).
pub fn is_id(text: &str) -> bool {
    text.split_once('-').is_some_and(|(created, serial)| {
        let number = created.len() >= 10 && created.bytes().all(|b| b.is_ascii_digit());
        number && serial.len() == 4 && serial.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// What a session is called by, without the rest of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// Its title; empty until one is made.
    pub title: String,
    /// Its first task; empty where the title was read before it.
    pub goal: String,
}

/// Sessions as files in `dir`.
pub struct Sessions {
    pub dir: PathBuf,
}

impl History for Sessions {
    fn start(&self) -> Session {
        let created = now();
        Session {
            id: format!("{created}-{:04x}", serial()),
            created,
            updated: created,
            ..Session::default()
        }
    }

    fn load(&self, id: &str) -> Result<Session, HistoryError> {
        let text = text(&self.file(id)).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                HistoryError::NotFound(id.to_string())
            } else {
                HistoryError::Unreadable {
                    id: id.to_string(),
                    why: error.to_string(),
                }
            }
        })?;
        journal::read(id, &text)
    }

    fn newest(&self, limit: usize, wanted: &dyn Fn(&Session) -> bool) -> Vec<Session> {
        self.whole(self.begun().filter(wanted), limit)
    }

    fn count(&self, wanted: &dyn Fn(&Session) -> bool) -> usize {
        let tasked = |session: &Session| {
            File::open(self.file(&session.id))
                .is_ok_and(|file| journal::tasked(BufReader::new(file)))
        };
        self.begun().filter(wanted).filter(tasked).count()
    }

    fn hold(&self, session: &Session) -> Result<Box<dyn Record>, HistoryError> {
        std::fs::create_dir_all(&self.dir)
            .map_err(|error| HistoryError::Write(error.to_string()))?;
        let journal = journal::Journal::hold(self.file(&session.id), session)?;
        Ok(Box::new(journal))
    }
}

impl Sessions {
    /// Every session as its header says it began, the last written first: each file's first line,
    /// read as the iteration reaches it. A session is written to as each of its tasks ends, so its
    /// file's time is when it was updated, or a little later (its title, a cut line mended).
    pub fn begun(&self) -> impl Iterator<Item = Session> + use<> {
        let entries = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut files: Vec<(SystemTime, PathBuf)> = entries
            .map(|entry| (entry.path(), entry))
            .filter(|(path, _)| path.extension().is_some_and(|e| e == "jsonl"))
            .filter_map(|(path, entry)| Some((entry.metadata().ok()?.modified().ok()?, path)))
            .collect();
        files.sort_unstable_by(|a, b| b.cmp(a));
        files.into_iter().filter_map(|(_, path)| {
            let id = path.file_stem()?.to_str()?;
            let mut header = String::new();
            (BufReader::new(File::open(&path).ok()?).read_line(&mut header)).ok()?;
            journal::begun(id, &header).ok()
        })
    }

    /// The first `limit` of `begun` with a task, each read whole: newest first by when their last
    /// task ended. One with no task (a crash left it so) has nothing to go on with.
    pub fn whole(&self, begun: impl Iterator<Item = Session>, limit: usize) -> Vec<Session> {
        let mut sessions: Vec<Session> = begun
            .filter_map(|session| self.load(&session.id).ok())
            .filter(|session| !session.turns.is_empty())
            .take(limit)
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated));
        sessions
    }

    /// What session `id` is called by, for a list of many: its tasks are not decoded, as
    /// [`History::load`] does.
    pub fn named(&self, id: &str) -> std::io::Result<Named> {
        journal::named(&mut BufReader::new(File::open(self.file(id))?))
    }

    /// Where session `id` is kept.
    fn file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.jsonl"))
    }
}

/// The file at `path` as text. A line cut short inside a letter ends in a byte that is none: it is
/// read as `\u{fffd}`, so only that line is lost ([`journal::read`]), not the session with it.
fn text(path: &Path) -> std::io::Result<String> {
    let read = String::from_utf8(std::fs::read(path)?);
    Ok(read.unwrap_or_else(|cut| String::from_utf8_lossy(cut.as_bytes()).into_owned()))
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
