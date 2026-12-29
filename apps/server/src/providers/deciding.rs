//! The decision model: OpenRouter's (`/systemone`), the one provider that serves decision models,
//! so it needs an OpenRouter key whichever provider the agent thinks with. `rig decide` asks it
//! one question, about stdin or each file it is given; no task of a session does (C9).

use std::time::Duration;

use contracts::model::Decider;

use super::{Provider, key_from, openrouter_client};

/// The decision model `model`, each decision waited for `patience` at most, OpenRouter's key read
/// from the process's environment: its variable as its package names it, not as the catalog does,
/// so that `rig decide` reads no catalog (A4: the fact is the package's).
pub(crate) fn decider(model: &str, patience: Option<Duration>) -> Option<Box<dyn Decider>> {
    let names = [openrouter::auth::KEY_VARIABLE.to_string()];
    let key = key_from(&names, None, Provider::openrouter().key_path()).map(|(key, _)| key);
    Some(Box::new(openrouter::system_one::SystemOne {
        client: openrouter_client(key?, None).deciding(),
        model: model.to_string(),
        patience,
    }))
}
