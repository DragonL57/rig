//! What a host runs: the models its `/v1/models` lists, the context each is loaded with, and whether
//! it takes pictures, as the host's own API says it: llama.cpp's `/props` (its one model's), LM
//! Studio's `/api/v0/models`, and Ollama's `/api/ps` (each model loaded) and `/api/tags`. A host is
//! asked in each of these dialects until one answers, so one that listens where another does by
//! default is still read. A context no one says stays unknown (0): a model not loaded yet has none.

use contracts::catalog::{Effort, ModelEntry, Pdf, Price, Sight};
use provider_kit::sight::{AREA, SIDE};
use serde_json::Value;

use crate::{Get, Host, Kind, Unsaid};

/// The most a reply writes, in tokens: a local model writes tens of tokens a second, so a reply
/// that runs away is minutes of nothing; one the limit cuts off is gone on from.
const REPLY: u64 = 8_192;

/// What one that takes pictures sees: no server says how large.
const SIGHT: Sight = Sight {
    side: SIDE,
    area: AREA,
    pdf: Pdf::Refused,
};

/// What a dialect says of a model, or of every model (`None`) where the host runs one: its context,
/// 0 when not that, and whether it takes pictures.
type Named = (Option<String>, u64, bool);

/// The chat models `host` runs, in its order, or why it did not say. Those the settings list are
/// taken as said, the host not asked.
pub fn models(host: &Host, http: &dyn Get) -> Result<Vec<ModelEntry>, Unsaid> {
    let ids: Vec<String> = match host.models.is_empty() {
        false => host.models.clone(),
        true => {
            let body = http.get(&format!("{}/models", host.base), &host.key)?;
            let listed: Value = serde_json::from_str(&body).unwrap_or_default();
            let ids = listed["data"].as_array().ok_or(Unsaid::NoList)?.iter();
            let ids = ids.filter_map(|model| model["id"].as_str());
            ids.filter(|id| !id.to_ascii_lowercase().contains("embed"))
                .map(str::to_string)
                .collect()
        }
    };
    let named = match host.kind {
        Kind::Local => llama(host, http)
            .or_else(|| lm_studio(host, http))
            .or_else(|| ollama(host, http)),
        Kind::Any => None,
    };
    let named = named.unwrap_or_default();
    let model = |id: String| {
        let said = named
            .iter()
            .filter(|(model, ..)| model.as_ref().is_none_or(|m| *m == id));
        let (context, sees) = said.fold((0, false), |(context, sees), (_, its, too)| {
            (context.max(*its), sees || *too)
        });
        // What the settings say of a context comes first.
        let context = if host.context > 0 {
            host.context
        } else {
            context
        };
        ModelEntry {
            sight: sees.then_some(SIGHT),
            ..entry(host, &id, context)
        }
    };
    Ok(ids.into_iter().map(model).collect())
}

/// Model `id` of `host` with `context` (0: unknown): the levels said of the host's models, and the
/// most a reply writes as the settings say it, else the kind's own.
pub fn entry(host: &Host, id: &str, context: u64) -> ModelEntry {
    let output = match (host.output, host.kind, context) {
        (0, Kind::Any, _) => 0,
        (0, Kind::Local, 0) => REPLY,
        // A quarter of a small context: the rest is the conversation's.
        (0, Kind::Local, context) => (context / 4).min(REPLY),
        (own, ..) => own,
    };
    ModelEntry {
        id: id.to_string(),
        name: id.to_string(),
        efforts: host.efforts.clone(),
        default: Effort::Off,
        context,
        output,
        marks: false,
        sight: None,
        price: match host.kind {
            Kind::Local => Price::Own,
            Kind::Any => Price::Even,
        },
    }
}

fn asked(host: &Host, http: &dyn Get, address: &str) -> Option<Value> {
    serde_json::from_str(&http.get(address, &host.key).ok()?).ok()
}

/// The models a dialect lists under `key` at `path`, each read by `said`.
fn list(
    (host, http): (&Host, &dyn Get),
    (path, key): (&str, &str),
    said: impl Fn(&Value) -> (u64, bool),
) -> Option<Vec<Named>> {
    let listed = asked(host, http, &format!("{}/api/{path}", host.root()))?;
    let models = listed.get(key)?.as_array()?.iter().filter_map(|model| {
        let id = ["id", "name", "model"]
            .iter()
            .find_map(|id| model[id].as_str())?;
        let (context, sees) = said(model);
        Some((Some(id.to_string()), context, sees))
    });
    Some(models.collect())
}

/// llama.cpp's server: its one model.
fn llama(host: &Host, http: &dyn Get) -> Option<Vec<Named>> {
    let props = asked(host, http, &format!("{}/props", host.root()))?;
    let context = props.pointer("/default_generation_settings/n_ctx")?;
    let sees = props["modalities"]["vision"] == true;
    Some(vec![(None, context.as_u64()?, sees)])
}

/// LM Studio: each model it has, the context of a loaded one.
fn lm_studio(host: &Host, http: &dyn Get) -> Option<Vec<Named>> {
    list((host, http), ("v0/models", "data"), |model| {
        let context = model["loaded_context_length"].as_u64().unwrap_or(0);
        (context, model["type"] == "vlm")
    })
}

/// Ollama: each running model's context, and what each it has can do.
fn ollama(host: &Host, http: &dyn Get) -> Option<Vec<Named>> {
    let mut named = list((host, http), ("ps", "models"), |model| {
        (model["context_length"].as_u64().unwrap_or(0), false)
    })?;
    let can = |model: &Value| {
        let can = model["capabilities"].as_array().into_iter().flatten();
        (0, can.into_iter().any(|can| can == "vision"))
    };
    named.extend(list((host, http), ("tags", "models"), can).unwrap_or_default());
    Some(named)
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
