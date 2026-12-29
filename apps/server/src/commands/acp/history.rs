//! ACP's replay journal: retained, wire-shaped entities beside rig's usual task summary.
//! Both the ACP journal and the native task store have one writer (K8).

use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use session::Sessions;

use super::rpc::{Error, Result};
use super::transport::Pipe;
use super::wire::Version;
use crate::clock::stamp;
use crate::commands::sessions::called;

const EXTENSION: &str = "acp";

pub(super) struct Journal {
    file: File,
    sequence: usize,
    keyed: BTreeSet<String>,
}

impl Journal {
    pub(super) fn new(dir: &Path, id: &str, cwd: &Path) -> Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).append(true).create_new(true);
        // On Windows the person's home folder is theirs already, and what is in it with it.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = held(&mut options, dir, id, Error::internal)?;
        append(&mut file, &json!({"cwd":cwd})).map_err(Error::internal)?;
        Ok(Self {
            file,
            sequence: 0,
            keyed: BTreeSet::new(),
        })
    }

    pub(super) fn open(dir: &Path, id: &str) -> Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).append(true);
        let mut file = held(&mut options, dir, id, |why| opening(id, &why))?;
        let length = file.metadata().map_err(Error::internal)?.len();
        if length > 0 && session::held::last(&file).map_err(Error::internal)? != b'\n' {
            file.write_all(b"\n").map_err(Error::internal)?;
        }
        let mut journal = Self {
            file,
            sequence: 0,
            keyed: BTreeSet::new(),
        };
        let mut unfinished = BTreeSet::new();
        for entry in entries(&journal.file).map_err(Error::internal)? {
            let Some(entry) = entry.map_err(Error::internal)? else {
                continue;
            };
            journal.sequence += 1;
            index_key(&mut journal.keyed, &entry);
            if entry["sessionUpdate"] == "tool_call_update"
                && let Some(id) = entry["toolCallId"].as_str()
            {
                if entry["status"] == "in_progress" {
                    unfinished.insert(id.to_string());
                } else {
                    unfinished.remove(id);
                }
            }
        }
        // A crash or disconnect can leave a tool in progress in retained history. This
        // connection owns a fresh lane; there is no longer any work behind those IDs.
        for id in unfinished {
            journal.insert(&json!({"sessionUpdate":"tool_call_update",
                "toolCallId":id,"status":"failed"}))?;
        }
        Ok(journal)
    }

    pub(super) fn insert(&mut self, update: &Value) -> Result<()> {
        append(&mut self.file, update).map_err(Error::internal)?;
        index_key(&mut self.keyed, update);
        self.sequence += 1;
        Ok(())
    }

    pub(super) fn contains_user(&self, id: &str) -> bool {
        self.keyed.contains(id)
    }

    pub(super) fn id(&self, kind: &str) -> String {
        format!("{kind}-{}", self.sequence)
    }

    pub(super) fn info(&self, title: Option<&str>) -> Value {
        let updated = self.file.metadata().and_then(|meta| meta.modified()).ok();
        json!({"sessionUpdate":"session_info_update","title":title,
            "updatedAt":updated.map(stamp)})
    }

    pub(super) fn replay(
        &self,
        pipe: &mut Pipe,
        version: Version,
        id: &str,
    ) -> std::result::Result<(), crate::error::Failure> {
        use crate::error::Failure;
        let unreadable =
            |why: io::Error| Failure::Environment(format!("could not replay ACP history: {why}"));
        for update in entries(&self.file).map_err(unreadable)? {
            if let Some(update) = update.map_err(unreadable)? {
                version.update(pipe, id, &update)?;
            }
        }
        version.update(pipe, id, &json!({"sessionUpdate":"replay_complete"}))
    }
}

pub(super) fn cwd(dir: &Path, id: &str) -> Result<PathBuf> {
    // A client-supplied session ID never becomes a path component without this check.
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(Error::missing(id));
    }
    let file = File::open(path(dir, id)).map_err(|why| opening(id, &why))?;
    header(&mut BufReader::new(file)).map_err(Error::internal)
}

/// The sessions of `store` a client has prompted, newest first, those in `filter` alone when it
/// is given. One never prompted (a client that only asked for the models opens it) is left out,
/// and still opens by its id.
pub(super) fn list(store: &Sessions, filter: Option<&Path>) -> Result {
    let dir = &store.dir;
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(json!({"sessions":[]})),
        Err(error) => return Err(Error::internal(error)),
    };
    let mut sessions: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let id = path.file_stem()?.to_str()?;
            if path.extension()? != EXTENSION {
                return None;
            }
            let mut journal = BufReader::new(File::open(&path).ok()?);
            let cwd = header(&mut journal).ok()?;
            if filter.is_some_and(|filter| filter != cwd) {
                return None;
            }
            if journal.fill_buf().ok()?.is_empty() {
                return None;
            }
            let file = entry.metadata().ok()?;
            let updated = file.modified().ok()?;
            let mut session = json!({"sessionId":id,"cwd":cwd,"updatedAt":stamp(updated)});
            let named = store
                .named(id)
                .map(|named| called(&named.title, &named.goal));
            if let Some(title) = named.ok().filter(|title| !title.is_empty()) {
                session["title"] = json!(title);
            }
            Some((std::cmp::Reverse(updated), session))
        })
        .collect();
    sessions.sort_by_key(|(updated, _)| *updated);
    let sessions: Vec<_> = sessions.into_iter().map(|(_, session)| session).collect();
    Ok(json!({"sessions":sessions}))
}

/// Session `id`'s file, opened as `options` say, for this connection alone (K8); `why` words a
/// failure to open it.
fn held(
    options: &mut OpenOptions,
    dir: &Path,
    id: &str,
    why: impl FnOnce(io::Error) -> Error,
) -> Result<File> {
    session::held::open(options, &path(dir, id))
        .map_err(why)?
        .ok_or_else(|| Error::internal("cannot hold ACP session: another process has it"))
}

fn path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.{EXTENSION}"))
}

fn opening(id: &str, why: &io::Error) -> Error {
    if why.kind() == io::ErrorKind::NotFound {
        Error::missing(id)
    } else {
        Error::internal(why)
    }
}

fn header(reader: &mut impl BufRead) -> io::Result<PathBuf> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let value: Value = serde_json::from_str(&line)?;
    value["cwd"]
        .as_str()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("ACP history has no working directory"))
}

fn index_key(index: &mut BTreeSet<String>, entry: &Value) {
    if entry["sessionUpdate"] == "user_message"
        && let Some(id) = entry["messageId"]
            .as_str()
            .filter(|id| id.starts_with("key-"))
    {
        index.insert(id.to_string());
    }
}

fn entries(mut file: &File) -> io::Result<impl Iterator<Item = io::Result<Option<Value>>>> {
    file.rewind()?;
    let mut reader = BufReader::new(file);
    header(&mut reader)?;
    // By bytes: a line cut short inside a letter is no text, and is left out as any cut line is.
    Ok(reader.split(b'\n').map(|line| {
        match serde_json::from_slice(&line?) {
            Ok(value) => Ok(Some(value)),
            // A crash may have cut a line short before it was acknowledged.
            Err(why) => {
                log::warn!("incomplete ACP history entry: {why}");
                Ok(None)
            }
        }
    }))
}

fn append(file: &mut File, entry: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(entry)?;
    bytes.push(b'\n');
    file.write_all(&bytes)
}
