//! v2's `session/options` and the initial config options `session/new` takes, which the
//! `session.options` capability promises together (v2 session-config-options): the options and
//! commands a session would start with, asked before it is opened (or an open one's, when the
//! request names it), and values for them given with `session/new` or `session/resume`. Both read
//! the schema's own types (`acp::v2`, L11). A malformed list (an option given twice, a value type
//! rig does not know) refuses the request before anything opens; an entry the session cannot take
//! when it is applied (an unknown option, a value its option does not offer, a boolean for one of
//! rig's selects) is left out, and the setup response says what the session has.

use std::collections::HashSet;

use acp::v2::{InitialSessionConfigOption, SessionOptionsRequest};
use serde::Deserialize;
use serde_json::{Value, json};

use super::config::Settings;
use super::location;
use super::rpc::{self, Error};
use super::wire::Version;
use super::{Connection, Served, commands};

/// What a setup request carries for this, beside its own fields.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct Initial {
    #[serde(default)]
    config_options: Vec<InitialSessionConfigOption>,
}

impl Initial {
    /// The values given, in order, each an option's id and the id of its value. rig's options
    /// are all selects, so a boolean is a type no option takes and is left out; a value type
    /// outside the schema's, or an option given twice, refuses the request (-32602).
    fn values(self) -> rpc::Result<Vec<(String, String)>> {
        let mut seen = HashSet::new();
        let mut values = Vec::new();
        for option in self.config_options {
            let (option, value) = match option {
                InitialSessionConfigOption::Object(select) => {
                    (select.config_id, Some(select.value))
                }
                InitialSessionConfigOption::Object2(boolean) => (boolean.config_id, None),
                InitialSessionConfigOption::Object3(other) => {
                    let why = format!(
                        "the value type {:?} of the option {} is not one rig takes",
                        other.r#type, other.config_id
                    );
                    return Err(Error::params(why));
                }
            };
            if !seen.insert(option.clone()) {
                return Err(Error::params(format!("the option {option} is given twice")));
            }
            if let Some(value) = value {
                values.push((option, value));
            }
        }
        Ok(values)
    }
}

/// A setup request's initial values, checked for its shape alone: what each entry comes to is
/// settled when it is applied (`Connection::set_initial`).
pub(super) fn initial_values(params: &Value) -> rpc::Result<Vec<(String, String)>> {
    rpc::params::<Initial>(params.clone())?.values()
}

impl Connection {
    /// The settings a new session starts with: the person's model choice and mode.
    fn starting(&self) -> rpc::Result<Settings> {
        let saved = crate::choice::saved();
        let choice = crate::choice::resolve(&self.common.options.models, saved, None);
        let mode = (self.common.modes)
            .choose(self.common.options.mode.as_deref(), self.common.options.yes);
        Ok(Settings::new(
            mode.map_err(Error::internal)?,
            self.common.modes.clone(),
            choice.map_err(Error::internal)?,
            self.common.compacting.clone(),
        ))
    }

    /// `session/options`.
    pub(super) fn session_options(&mut self, id: &Value, params: Value) -> Served {
        let request: SessionOptionsRequest = match rpc::params(params) {
            Ok(request) => request,
            Err(error) => return self.reply(id, Err(error)),
        };
        if let Some(Some(session)) = &request.session_id {
            if self.lanes.contains_key(session) {
                let settled = self.settled(session, Version::V2);
                return self.reply(id, Ok(settled));
            }
            // A stored session not open here is answered as its resume would start; one that
            // does not exist is not found (-32002).
            if let Err(error) = location::saved_cwd(session) {
                return self.reply(id, Err(error));
            }
        }
        let result = self.starting().map(|settings| {
            json!({"configOptions":settings.options(Version::V2),
                "availableCommands":commands::available(Version::V2)})
        });
        self.reply(id, result)
    }

    /// The initial values set on the session just opened or resumed, in order, as
    /// `session/set_config_option` would; each checked against the options as they are when it
    /// comes, an entry the session does not offer left out.
    pub(super) fn set_initial(
        &mut self,
        session: &str,
        values: &[(String, String)],
    ) -> rpc::Result<()> {
        for (option, value) in values {
            let offered =
                (self.lanes.get(session)).is_some_and(|lane| lane.settings.offers(option, value));
            if offered {
                self.change(session, option, value)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "session_options_tests.rs"]
mod tests;
