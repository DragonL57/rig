//! Session setup parameters and working-directory validation at the ACP boundary.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::history;
use super::rpc::{self, Error};
use super::wire::Version;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Location {
    cwd: PathBuf,
    #[serde(default)]
    mcp_servers: Vec<Value>,
    system_prompt: Option<Value>,
}

pub(super) struct Place {
    pub(super) workspace: tools::workspace::Workspace,
    pub(super) servers: Vec<tools::mcp::Server>,
}

impl Location {
    pub(super) fn resolve(self, version: Version) -> rpc::Result<Place> {
        // Additional directories are not advertised. The client cannot replace the agent's
        // system instructions.
        if self.system_prompt.is_some() {
            return Err(Error::params("custom system prompts are not supported"));
        }
        if !self.cwd.is_absolute() {
            return Err(Error::params("cwd must be an absolute path"));
        }
        let workspace = crate::commands::run::workspace(&self.cwd).map_err(Error::params)?;
        if workspace.root().to_str().is_none() {
            return Err(Error::params("resolved cwd cannot be represented in ACP"));
        }
        if crate::commands::run::private()
            .into_iter()
            .filter_map(|path| dunce::canonicalize(path).ok())
            .any(|path| workspace.root().starts_with(path))
        {
            return Err(Error::params("cwd is in rig's private storage"));
        }
        let servers =
            tools::mcp::parse(self.mcp_servers, version == Version::V2).map_err(Error::params)?;
        Ok(Place { workspace, servers })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Stored {
    pub(super) session_id: String,
    #[serde(flatten)]
    pub(super) location: Location,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Resume {
    #[serde(flatten)]
    pub(super) stored: Stored,
    pub(super) replay_from: Option<Replay>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Replay {
    Start,
}

pub(super) fn match_cwd(saved: &Path, requested: &Path) -> rpc::Result<()> {
    if saved == requested {
        Ok(())
    } else {
        Err(Error::params("cwd does not match the session"))
    }
}

pub(super) fn saved_cwd(id: &str) -> rpc::Result<PathBuf> {
    history::cwd(&crate::commands::sessions::store().dir, id)
}
