//! An ACP session owns one rig lane, its retained transcript and the prompts waiting for idle.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use contracts::history::{History, HistoryError, Session};
use serde_json::{Value, json};

use super::Common;
use super::config::Settings;
use super::history::Journal;
use super::location::Place;
use super::prompt::{self, Held};
use super::rpc::{self, Error};
use super::transport::{Mail, Pipe};
use super::turn::{Stop, Turn};
use super::wire::Version;
use super::worker::Worker;
use crate::compose::{Seat, Shared};
use crate::error::Failure;
use crate::server::Ui;

const HELD_PROMPTS: usize = 32;
const HELD_BYTES: usize = 16 * 1024 * 1024;

pub(super) struct Lane {
    pub(super) cwd: PathBuf,
    pub(super) journal: Journal,
    pub(super) active: Option<Active>,
    pub(super) close_ids: Vec<Value>,
    pub(super) calls: BTreeMap<String, Call>,
    pub(super) title: Option<String>,
    pub(super) mcp: Arc<tools::mcp::Pool>,
    pub(super) settings: Settings,
    worker: Worker,
    held: VecDeque<Held>,
}

pub(super) struct Call {
    pub(super) id: String,
    pub(super) name: String,
}

pub(super) struct Active {
    cancelled: Arc<AtomicBool>,
    pub(super) turn: Turn,
    pub(super) error: Option<String>,
    pub(super) waiting: bool,
}

impl Active {
    pub(super) fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

impl Lane {
    pub(super) fn call_for(&self, name: &str) -> Option<&str> {
        let mut matching = self.calls.values().filter(|call| call.name == name);
        let call = matching.next()?;
        matching.next().is_none().then_some(call.id.as_str())
    }

    pub(super) fn open(
        common: &Common,
        place: Place,
        resumed: Option<&str>,
        ui: Ui,
        mail: Mail,
        form: bool,
    ) -> rpc::Result<(String, Self)> {
        let Common {
            options,
            modes,
            compacting,
        } = common;
        let Place { workspace, servers } = place;
        let cwd = workspace.root().to_path_buf();
        let history = crate::commands::sessions::store();
        let choice =
            crate::choice::resolve(&options.models, crate::choice::saved(), workspace.env())
                .map_err(Error::internal)?;
        if choice.provider.signed_in_by(workspace.env()).is_none() {
            return Err(Error::new(
                super::auth::REQUIRED,
                choice.provider.how_to_sign_in(),
            ));
        }
        let mode = modes
            .choose(options.mode.as_deref(), options.yes)
            .map_err(Error::internal)?;
        let mut session = history.start();
        session.workspace = cwd.to_string_lossy().into_owned();
        let journal = if let Some(id) = resumed {
            session.id = id.to_string();
            session = load(&history, session)?;
            Some(Journal::open(&history.dir, id)?)
        } else {
            None
        };
        let record = history.hold(&session).map_err(Error::internal)?;
        if resumed.is_some() {
            session = load(&history, session)?;
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let plugins = crate::plugins::Plugins::loaded(&options.plugin_dirs);
        let described = crate::mode::describe(&mode, true, form);
        let answer = crate::context::Answer::Plain;
        let fresh = crate::commands::run::gathered(&cwd, described, answer, plugins.skills(), path);
        let context = fresh.resumed(&session, &cwd);
        let id = session.id.clone();
        let title = (!session.title.is_empty()).then(|| session.title.clone());
        let journal = match journal {
            Some(journal) => journal,
            None => Journal::new(&history.dir, &id, &cwd)?,
        };
        let settings = Settings::new(
            mode.clone(),
            modes.clone(),
            choice.clone(),
            compacting.clone(),
        );
        let mcp = Arc::new(plugins.pool());
        mcp.replace(servers, false).map_err(Error::params)?;
        let shared = Shared {
            compacting: compacting.clone(),
            options: options.clone(),
            workspace,
            history,
            fresh,
            started: mode,
            modes: modes.clone(),
            choice,
            terminal: true,
            asks: form,
            asking: Default::default(),
            drawing: None,
            plugins,
            web: Arc::new(crate::web::Mcp::new()),
        };
        let seat = Seat {
            context,
            session,
            record,
            ui: Some(ui),
            schema: None,
            mcp: Some(Arc::clone(&mcp)),
            mode: Some(settings.cell()),
        };
        let worker = Worker::start(shared, seat, mail).map_err(Error::internal)?;
        Ok((
            id,
            Self {
                cwd,
                journal,
                worker,
                held: VecDeque::new(),
                active: None,
                close_ids: vec![],
                calls: BTreeMap::new(),
                title,
                mcp,
                settings,
            },
        ))
    }

    /// Think with `choice` from the next task on.
    pub(super) fn choose(&self, choice: crate::choice::Choice) -> Result<(), Failure> {
        self.worker.choose(choice)
    }

    pub(super) fn submit(&mut self, held: Held) -> rpc::Result<Option<String>> {
        if let Some(key) = &held.keyed_id {
            if self.journal.contains_user(key) {
                return Ok(Some(key.clone()));
            }
            if let Some(queued) = self
                .held
                .iter_mut()
                .find(|queued| queued.keyed_id.as_ref() == Some(key))
            {
                if queued.ids.len() >= HELD_PROMPTS {
                    return Err(Error::params(
                        "too many retries waiting for the same prompt",
                    ));
                }
                queued.ids.extend(held.ids);
                return Ok(None);
            }
        }
        if self.held.len() >= HELD_PROMPTS
            || self.held.iter().map(|queued| queued.bytes).sum::<usize>() + held.bytes > HELD_BYTES
        {
            return Err(Error::params(
                "too much prompt input waiting for this session",
            ));
        }
        self.held.push_back(held);
        Ok(None)
    }

    pub(super) fn next(
        &mut self,
        pipe: &mut Pipe,
        version: Version,
        id: &str,
    ) -> Result<(), Failure> {
        while self.active.is_none() && self.close_ids.is_empty() {
            let Some(held) = self.held.pop_front() else {
                break;
            };
            let message_id = held.keyed_id.unwrap_or_else(|| self.journal.id("user"));
            let update = prompt::message("user_message", &message_id, &held.content);
            match self.journal.insert(&update) {
                Ok(()) => {
                    let turn = Turn::start(version, pipe, held.ids, &message_id)?;
                    self.active = Some(Active {
                        cancelled: Arc::clone(&held.work.cancelled),
                        turn,
                        error: None,
                        waiting: false,
                    });
                    // v1 clients already display their own prompt; replay it only on load.
                    if version == Version::V2 {
                        version.update(pipe, id, &update)?;
                    }
                    self.state(pipe, version, id)?;
                    self.worker.run(held.work)?;
                }
                Err(error) => {
                    let error = error.into_value();
                    for request in &held.ids {
                        pipe.write(&json!({"jsonrpc":"2.0","id":request,"error":error}))?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn state(&self, pipe: &mut Pipe, version: Version, id: &str) -> Result<(), Failure> {
        let state = match &self.active {
            Some(active) if active.waiting => "requires_action",
            Some(_) => "running",
            None => "idle",
        };
        version.update(
            pipe,
            id,
            &json!({"sessionUpdate":"state_update","state":state}),
        )
    }

    pub(super) fn cancel_held(
        &mut self,
        pipe: &mut Pipe,
        version: Version,
        request: Option<&Value>,
    ) -> Result<(), Failure> {
        let matching = |held: &Held| request.is_none_or(|id| held.ids.contains(id));
        let mut kept = VecDeque::new();
        for held in self.held.drain(..) {
            if matching(&held) {
                for id in held.ids {
                    let result = if version == Version::V1 && request.is_none() {
                        Stop::Cancelled.response()
                    } else {
                        Err(Error::cancelled())
                    };
                    pipe.write(&rpc::response(&id, result))?;
                }
            } else {
                kept.push_back(held);
            }
        }
        self.held = kept;
        Ok(())
    }

    pub(super) fn cancel_work(&self, id: &str) {
        if let Some(active) = &self.active {
            active.cancelled.store(true, Ordering::Release);
            crate::interrupt::stop(id);
        }
    }

    pub(super) fn stop_worker(&mut self) {
        self.worker.stop();
    }
}

fn load(history: &session::Sessions, stub: Session) -> rpc::Result<Session> {
    match history.load(&stub.id) {
        Ok(session) => Ok(session),
        // A never-prompted ACP session has a replay header but no native turns yet.
        Err(HistoryError::NotFound(_)) => Ok(stub),
        Err(
            error @ (HistoryError::Empty
            | HistoryError::Unreadable { .. }
            | HistoryError::Corrupt { .. }
            | HistoryError::Write(_)
            | HistoryError::Held(_)),
        ) => Err(Error::internal(error)),
    }
}
