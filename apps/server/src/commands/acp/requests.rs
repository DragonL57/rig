//! ACP methods for the negotiated version, using the same session lanes and history.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::location::{self, Location, Place, Replay, Resume, Stored};
use super::prompt;
use super::rpc::{self, Error};
use super::session::Lane;
use super::wire::Version;
use super::{Client, Connection, Phase, Served};
use crate::server::Ui;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionId {
    session_id: String,
}

#[derive(Deserialize)]
struct List {
    cwd: Option<PathBuf>,
    cursor: Option<String>,
}

impl Connection {
    pub(super) fn request(&mut self, id: Value, method: &str, params: Value) -> Served {
        if method == "initialize" {
            let result = self.initialize(&params);
            return self.reply(&id, result);
        }
        let Some(client) = self.client() else {
            return self.reply(
                &id,
                Err(Error::new(-32600, "Initialize the ACP connection first")),
            );
        };
        self.phase = Phase::Started(client);
        if let Some(error) = self.restricted(method, &params) {
            return self.reply(&id, Err(error));
        }
        match (method, client.version) {
            ("authenticate", Version::V1) | ("auth/login", Version::V2) => {
                return self.login(id, params);
            }
            ("logout", Version::V1) | ("auth/logout", Version::V2) => return self.logout(&id),
            ("auth/status", Version::V2) => return self.auth_status(&id),
            ("session/options", Version::V2) => return self.session_options(&id, params),
            ("providers/list", Version::V2) => return self.providers(&id),
            ("providers/set", Version::V2) => return self.set_provider(&id, params),
            ("providers/disable", Version::V2) => return self.disable_provider(&id, params),
            _ => {}
        }
        match method {
            "session/new" => {
                let result = self.create(params, client);
                let session = (result.as_ref().ok())
                    .and_then(|created| created["sessionId"].as_str().map(str::to_string));
                self.reply(&id, result)?;
                match session {
                    Some(session) => self.offer_commands(&session, client.version),
                    None => Ok(()),
                }
            }
            "session/set_config_option" => self.set_option(&id, params, client.version),
            "session/set_mode" if client.version == Version::V1 => self.set_mode(&id, params),
            "session/list" => self.reply(&id, list(params)),
            "session/resume" => self.resume(&id, params, client, Restore::Resume),
            "session/load" if client.version == Version::V1 => {
                self.resume(&id, params, client, Restore::Load)
            }
            "session/prompt" => self.prompt(&id, params, client.version),
            "session/close" => self.close(id, params, client.version),
            _ => self.reply(&id, Err(Error::new(-32601, "Method not found"))),
        }
    }

    pub(super) fn notify(&mut self, method: &str, params: Value) -> Served {
        let Some(client) = self.client() else {
            return Ok(());
        };
        if method == "session/cancel" {
            if let Ok(SessionId { session_id }) = rpc::params(params)
                && !self.cancel_child(&session_id)?
                && let Some(lane) = self.lanes.get_mut(&session_id)
            {
                lane.cancel_held(&mut self.pipe, client.version, None)?;
                lane.cancel_work(&session_id);
                self.withdraw_session(&session_id)?;
            }
        } else if method == "$/cancel_request"
            && let Some(id) = params.get("requestId")
        {
            if self.cancel_sign_in(id)? {
                return Ok(());
            }
            let mut cancelled = None;
            for (session, lane) in &mut self.lanes {
                lane.cancel_held(&mut self.pipe, client.version, Some(id))?;
                if lane
                    .active
                    .as_ref()
                    .is_some_and(|active| active.turn.holds(id))
                {
                    lane.cancel_work(session);
                    cancelled = Some(session.clone());
                }
            }
            if let Some(session) = cancelled {
                self.withdraw_session(&session)?;
            }
        }
        Ok(())
    }

    fn initialize(&mut self, params: &Value) -> rpc::Result {
        if matches!(self.phase, Phase::Started(_)) {
            return Err(Error::new(
                -32600,
                "Initialize cannot be repeated after another request",
            ));
        }
        let (client, response) = Client::negotiate(params)?;
        self.phase = Phase::Ready(client);
        Ok(response)
    }

    fn create(&mut self, params: Value, client: Client) -> rpc::Result {
        let initial = initial(&params, client.version)?;
        let location: Location = rpc::params(params)?;
        let id = self.open(location.resolve(client.version)?, None, client)?;
        self.set_initial(&id, &initial)?;
        let mut created = self.settled(&id, client.version);
        created["sessionId"] = json!(id);
        Ok(created)
    }

    fn resume(&mut self, id: &Value, params: Value, client: Client, restore: Restore) -> Served {
        // v2's initial values apply on top of the restored configuration, before the history is
        // replayed and before the response (v2 session-config-options, Initial values).
        let prepared = initial(&params, client.version).and_then(|initial| {
            let (session, replay) = self.prepare_resume(params, client, restore)?;
            self.set_initial(&session, &initial)?;
            Ok((session, replay))
        });
        let (session, replay) = match prepared {
            Ok(resumed) => resumed,
            Err(error) => return self.reply(id, Err(error)),
        };
        if let Some(lane) = self.lanes.get(&session) {
            if let Some(Replay::Start) = replay {
                lane.journal
                    .replay(&mut self.pipe, client.version, &session)?;
            }
            if client.version == Version::V2 {
                lane.state(&mut self.pipe, client.version, &session)?;
                client.version.update(
                    &mut self.pipe,
                    &session,
                    &lane.journal.info(lane.title.as_deref()),
                )?;
            }
        }
        let settled = self.settled(&session, client.version);
        self.reply(id, Ok(settled))?;
        self.offer_commands(&session, client.version)
    }

    fn prepare_resume(
        &mut self,
        params: Value,
        client: Client,
        restore: Restore,
    ) -> rpc::Result<(String, Option<Replay>)> {
        let (stored, replay) = match (client.version, restore) {
            (Version::V1, Restore::Load) => (rpc::params(params)?, Some(Replay::Start)),
            (Version::V1, Restore::Resume) => (rpc::params(params)?, None),
            (Version::V2, Restore::Load | Restore::Resume) => {
                let Resume {
                    stored,
                    replay_from,
                } = rpc::params(params)?;
                (stored, replay_from)
            }
        };
        let Stored {
            session_id,
            location,
        } = stored;
        let place = location.resolve(client.version)?;
        if let Some(lane) = self.lanes.get(&session_id) {
            if !lane.close_ids.is_empty() {
                return Err(Error::missing(&session_id));
            }
            location::match_cwd(&lane.cwd, place.workspace.root())?;
            lane.mcp
                .replace(place.servers, lane.active.is_some())
                .map_err(Error::params)?;
        } else {
            location::match_cwd(&location::saved_cwd(&session_id)?, place.workspace.root())?;
            self.open(place, Some(&session_id), client)?;
        }
        Ok((session_id, replay))
    }

    fn open(&mut self, place: Place, resumed: Option<&str>, client: Client) -> rpc::Result<String> {
        if self.lanes.len() >= crate::desk::MAX_LANES {
            return Err(Error::new(
                -32603,
                "Too many active sessions; close one before opening another",
            ));
        }
        let (id, lane) = Lane::open(
            &self.common,
            place,
            resumed,
            Ui::new(Arc::clone(&self.peer)),
            self.pipe.mail(),
            client.form,
        )?;
        self.lanes.insert(id.clone(), lane);
        Ok(id)
    }

    fn prompt(&mut self, id: &Value, params: Value, version: Version) -> Served {
        let request: prompt::Request = match rpc::params(params) {
            Ok(request) => request,
            Err(error) => return self.reply(id, Err(error)),
        };
        let session = request.session_id.clone();
        let Some(lane) = self
            .lanes
            .get_mut(&session)
            .filter(|lane| lane.close_ids.is_empty())
        else {
            return self.reply(id, Err(Error::missing(&session)));
        };
        match request
            .prepare(id.clone(), version)
            .and_then(|held| lane.submit(held))
        {
            Ok(None) => lane.next(&mut self.pipe, version, &session),
            Ok(Some(message_id)) => self.reply(id, Ok(json!({"messageId":message_id}))),
            Err(error) => self.reply(id, Err(error)),
        }
    }

    fn close(&mut self, id: Value, params: Value, version: Version) -> Served {
        let SessionId { session_id } = match rpc::params(params) {
            Ok(session) => session,
            Err(error) => return self.reply(&id, Err(error)),
        };
        let Some(lane) = self.lanes.get_mut(&session_id) else {
            return self.reply(&id, Ok(json!({})));
        };
        lane.close_ids.push(id);
        lane.cancel_held(&mut self.pipe, version, None)?;
        lane.cancel_work(&session_id);
        lane.stop_worker();
        self.withdraw_tree(&session_id)
    }
}

enum Restore {
    Load,
    Resume,
}

fn list(params: Value) -> rpc::Result {
    let params = if params.is_null() { json!({}) } else { params };
    let List { cwd, cursor } = rpc::params(params)?;
    if cursor.is_some() {
        return Err(Error::params("Invalid session list cursor"));
    }
    let cwd = match cwd {
        Some(path) if path.is_absolute() => Some(dunce::canonicalize(&path).unwrap_or(path)),
        Some(_) => return Err(Error::params("cwd must be an absolute path")),
        None => None,
    };
    super::history::list(&crate::commands::sessions::store(), cwd.as_deref())
}

/// A setup request's initial config values: v2's alone (v1 has no such field).
fn initial(params: &Value, version: Version) -> rpc::Result<Vec<(String, String)>> {
    match version {
        Version::V1 => Ok(Vec::new()),
        Version::V2 => super::session_options::initial_values(params),
    }
}
