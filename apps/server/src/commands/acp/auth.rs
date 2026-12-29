//! Signing in from the client: the methods `initialize` offers (`ways`), and the sign-in itself.
//! v1 names it `authenticate` and `logout`, v2 `auth/login` and `auth/logout`. A browser sign-in
//! is the one `/login` runs (OAuth back to a local callback), on a thread of its own so the
//! connection keeps serving while the person is in the browser; the reply comes when it ends. A
//! client that opens links (`elicitation.url`) is given the address to open where the person is;
//! a key is asked in the client's form (`elicitation.form`). Both through `asking`.

mod asking;
mod ways;

pub(super) use asking::number as sign_in_number;
pub(super) use ways::methods;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use super::rpc::{self, Error};
use super::signing::{self, Held, SignIn, Stage};
use super::transport::{Input, Mail};
use super::wire::Version;
use super::{Connection, Served};
use crate::cli::ModelOptions;
use crate::providers::login::Login as Browser;
use crate::providers::{Provider, forget_added};
use asking::Answer;
use ways::Way;

/// The ACP code for a request that needs a sign-in first.
pub(super) const REQUIRED: i32 = -32000;

/// How long a browser sign-in may take before it is given up.
const BROWSER_WAIT: Duration = Duration::from_secs(600);

/// Whether the client can run a terminal sign-in: v1 says so with a boolean, v2 with an
/// object.
pub(super) fn terminal(version: Version, capabilities: &Value) -> bool {
    let terminal = &capabilities["auth"]["terminal"];
    match version {
        Version::V1 => terminal.as_bool() == Some(true),
        Version::V2 => terminal.is_object(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Login {
    method_id: String,
}

impl Connection {
    /// `authenticate` (v1) and `auth/login` (v2).
    pub(super) fn login(&mut self, id: Value, params: Value) -> Served {
        let method = match rpc::params::<Login>(params) {
            Ok(Login { method_id }) => method_id,
            Err(error) => return self.reply(&id, Err(error)),
        };
        let Some(client) = self.client() else {
            return self.reply(&id, Err(Error::new(-32000, "Not initialized")));
        };
        match Way::named(&method) {
            Some(Way::Terminal) if client.version == Version::V2 => {
                // v2: a terminal method is no `auth/login` flow, so it is not one this takes.
                let why = "the terminal method is run by the client, not through auth/login";
                self.reply(&id, Err(Error::params(why)))
            }
            Some(Way::Terminal) => {
                // v1 leaves this to the agent: the client ran the terminal sign-in and asks again
                // only to check it took.
                let result = signed_in(&self.common.options.models)
                    .then(|| json!({}))
                    .ok_or_else(|| {
                        Error::new(REQUIRED, "Not signed in yet: finish `rig acp --login`")
                    });
                self.reply(&id, result)
            }
            Some(Way::Browser(_, provider)) => self.sign_in_by_browser(id, provider, client.url),
            Some(Way::Key(provider)) if client.form => self.ask_key(id, provider),
            Some(Way::Key(provider)) => {
                let why = format!(
                    "This client cannot show a form to type a {} key in: sign in from the terminal",
                    provider.name()
                );
                self.reply(&id, Err(Error::new(REQUIRED, why)))
            }
            None => self.reply(&id, Err(Error::params("Unknown authentication method"))),
        }
    }

    /// A browser sign-in for request `id`: the address given to the client to open when it opens
    /// links (`linked`), else opened on this machine.
    fn sign_in_by_browser(&mut self, id: Value, provider: Provider, linked: bool) -> Served {
        let login = match provider.browser_login(None) {
            Some(Ok(login)) => login,
            Some(Err(why)) => return self.reply(&id, Err(Error::new(REQUIRED, why))),
            None => {
                let why = format!("{} has no browser sign-in", provider.name());
                return self.reply(&id, Err(Error::new(REQUIRED, why)));
            }
        };
        let (number, stage) = (signing::number(), Arc::new(Mutex::new(Stage::Waiting)));
        let link = linked
            .then(|| asking::link(number, login.address(), &provider, &id))
            .flatten();
        if let Some(link) = &link {
            let ask = rpc::request(&json!(asking::wire_id(number)), "elicitation/create", link);
            self.pipe.write(&ask)?;
        }
        let abandon = login.abandon();
        let (mail, models) = (self.pipe.mail(), self.common.options.models.clone());
        let (held, open) = (Arc::clone(&stage), link.is_none());
        let started = std::thread::Builder::new()
            .name("rig-acp-sign-in".into())
            .spawn(move || browser(&login, &provider, &models, &mail, (number, &held), open));
        let worker = started.map_err(|why| {
            crate::error::Failure::Environment(format!("could not start the sign-in: {why}"))
        })?;
        let held = Held::Browser {
            abandon,
            worker: Some(worker),
            linked: link.is_some(),
        };
        self.signing.push(SignIn {
            number,
            id: Some(id),
            stage,
            held,
        });
        Ok(())
    }

    /// A key for `provider` asked in the client's form, for request `id`.
    fn ask_key(&mut self, id: Value, provider: Provider) -> Served {
        let Some(form) = asking::key_form(&provider, &id) else {
            return self.reply(&id, Err(Error::params("A sign-in needs a request id")));
        };
        let number = signing::number();
        let ask = rpc::request(&json!(asking::wire_id(number)), "elicitation/create", &form);
        self.pipe.write(&ask)?;
        let stage = Arc::new(Mutex::new(Stage::Waiting));
        let held = Held::Key(provider);
        self.signing.push(SignIn {
            number,
            id: Some(id),
            stage,
            held,
        });
        Ok(())
    }

    /// The client answered sign-in `number`'s `elicitation/create`: a key kept, or the sign-in
    /// given up. A link accepted only means the person went to it: its sign-in goes on.
    pub(super) fn sign_in_answered(&mut self, number: u64, result: &Value) -> Served {
        let Some(at) = self.signing.iter().position(|held| held.number == number) else {
            return Ok(());
        };
        let answer = asking::answer(result);
        match (&mut self.signing[at].held, answer) {
            (Held::Browser { .. }, Answer::Accepted(_)) => Ok(()),
            (Held::Browser { linked, .. }, Answer::Refused) => {
                // Declined: its thread ends as cancelled, and `signed` answers the request.
                *linked = false;
                self.signing[at].cancel();
                Ok(())
            }
            (Held::Key(provider), Answer::Accepted(Some(key))) => {
                let provider = provider.clone();
                let result = (signing::keeping(&self.signing[at].stage))
                    .then(|| provider.save_key(&key).map_err(|why| why.to_string()))
                    .ok_or_else(|| "the sign-in was cancelled".to_string())
                    .and_then(|saved| saved.map(drop))
                    .and_then(|()| adopt(&provider, &self.common.options.models));
                self.signed(number, result)
            }
            (Held::Key(_), Answer::Accepted(None)) => {
                self.signed(number, Err("no key was given".to_string()))
            }
            (Held::Key(_), Answer::Refused) => {
                self.signed(number, Err("the sign-in was declined".to_string()))
            }
        }
    }

    /// Browser sign-in `number` ended: its reply, unless the client cancelled it and was answered.
    pub(super) fn signed(&mut self, number: u64, result: Result<(), String>) -> Served {
        if let Some(at) = self.signing.iter().position(|held| held.number == number) {
            // Its thread has ended, or is about to: it is joined as it goes.
            let ended = self.signing.remove(at);
            if let Held::Browser { linked: true, .. } = ended.held
                && let Some(complete) = asking::complete(number)
            {
                self.pipe
                    .write(&rpc::notice("elicitation/complete", &complete))?;
            }
            if let Some(id) = &ended.id {
                let result = result
                    .map(|()| json!({}))
                    .map_err(|why| Error::new(REQUIRED, why));
                self.reply(id, result)?;
            }
        }
        self.tell_status()
    }

    /// `$/cancel_request` for request `id`, when it is a sign-in still waiting for its browser:
    /// abandoned, and answered at once with `-32800` (v2 authentication). One that already keeps
    /// its key answers as it ends. Whether `id` was a sign-in's.
    pub(super) fn cancel_sign_in(&mut self, id: &Value) -> Result<bool, crate::error::Failure> {
        let Some(held) = (self.signing.iter_mut()).find(|held| held.id.as_ref() == Some(id)) else {
            return Ok(false);
        };
        if held.cancel() {
            held.id = None;
            let asked = match &held.held {
                Held::Browser { linked, .. } => *linked,
                Held::Key(_) => true,
            };
            let number = held.number;
            if let Held::Key(_) = held.held {
                self.signing.retain(|held| held.number != number);
            }
            if asked {
                let withdrawn = json!({"requestId": asking::wire_id(number)});
                self.pipe
                    .write(&rpc::notice("$/cancel_request", &withdrawn))?;
            }
            self.reply(id, Err(Error::cancelled()))?;
        }
        Ok(true)
    }

    /// `logout` (v1) and `auth/logout` (v2): every saved sign-in forgotten, as `rig logout`
    /// does. A key in the environment stays, and still signs in; so does a host's written in the
    /// settings, named on stderr, as the answer has no place for it.
    pub(super) fn logout(&mut self, id: &Value) -> Served {
        let mut failed = None;
        for provider in Provider::all() {
            if let Err(why) = provider.forget() {
                failed = Some(format!("could not sign out of {}: {why}", provider.name()));
            }
        }
        if let Err(why) = forget_added() {
            failed = Some(format!("could not sign out of an added host: {why}"));
        }
        for note in crate::commands::signin::hosts_left() {
            crate::error::note(&note);
        }
        let result = failed.map_or_else(|| Ok(json!({})), |why| Err(Error::internal(why)));
        self.reply(id, result)?;
        self.tell_status()
    }
}

/// Whether the choice a session would start with is signed in to.
pub(super) fn signed_in(models: &ModelOptions) -> bool {
    crate::choice::resolve(models, crate::choice::saved(), None)
        .is_ok_and(|choice| choice.provider.signed_in().is_some())
}

/// Sign in to `provider` in the browser and post how it ended (`Connection::signed` replies); when the choice sessions
/// start with is not signed in to, this provider's default model becomes the saved one.
fn browser(
    login: &Browser,
    provider: &Provider,
    models: &ModelOptions,
    mail: &Mail,
    (number, stage): (u64, &Mutex<Stage>),
    open: bool,
) {
    if open {
        provider_kit::oauth::open(login.address());
    }
    let result = (login.wait(BROWSER_WAIT))
        .ok_or_else(|| "The browser did not come back in time".to_string())
        .and_then(|code| code)
        .and_then(|code| {
            // A cancel that came first keeps the key from being kept; none takes it from now.
            if !signing::keeping(stage) {
                return Err("the sign-in was cancelled".to_string());
            }
            login.finish(&code).map(drop)
        })
        .and_then(|()| adopt(provider, models));
    mail.post(Input::Signed(number, result));
}

/// Make `provider` the saved choice when the one sessions start with is not signed in to.
pub(super) fn adopt(provider: &Provider, models: &ModelOptions) -> Result<(), String> {
    if signed_in(models) {
        return Ok(());
    }
    let only = ModelOptions {
        provider: Some(provider.id().to_string()),
        model: None,
        reasoning: None,
    };
    let choice = crate::choice::resolve(&only, None, None).map_err(|why| why.to_string())?;
    crate::choice::save(&choice)
        .map(drop)
        .map_err(|why| format!("signed in, but the model choice was not saved: {why}"))
}
