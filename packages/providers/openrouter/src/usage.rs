//! What a reply's usage says: its tokens (read from the cache, written to it, thought), its cost
//! and who served it, from wherever the host puts each; and how fast a server on the person's
//! machine reads and writes, as llama.cpp's says it.

use std::time::Duration;

use contracts::chat::Usage;
use contracts::pace::Rate;
use provider_kit::reading::Pace;
use serde_json::Value;

/// The usage of the reply `value`, from `model`, which took `millis`.
pub(crate) fn read(value: &Value, model: &str, millis: u64) -> Usage {
    let tokens = |pointer: &str| value.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);
    // The first place that says some: a host may say zero in one and the count in another.
    let said = |places: &[&str]| (places.iter().map(|p| tokens(p)).find(|n| *n > 0)).unwrap_or(0);
    Usage {
        model: value["model"].as_str().unwrap_or(model).to_string(),
        cost: cost(value),
        millis,
        pace: pace(value).map(told),
        input_tokens: tokens("/usage/prompt_tokens"),
        cached_tokens: said(&CACHE_READ),
        written_tokens: said(&CACHE_WRITTEN),
        output_tokens: tokens("/usage/completion_tokens"),
        reasoning_tokens: (value.pointer("/usage/completion_tokens_details/reasoning_tokens"))
            .and_then(Value::as_u64),
        provider: value["provider"].as_str().unwrap_or_default().to_string(),
    }
}

/// How far a host says it is, in an event of its stream or a reply put back together: the prompt
/// while it is read (`prompt_progress`), else the tokens read and written so far (`timings`).
pub(crate) fn pace(value: &Value) -> Option<Pace> {
    let number = |of: &Value, name: &str| of[name].as_u64().unwrap_or(0);
    // Milliseconds, with a fraction from some.
    let ms = |of: &Value, name: &str| {
        let seconds = of[name].as_f64().unwrap_or(0.0) / 1000.0;
        let took = Duration::try_from_secs_f64(seconds).unwrap_or_default();
        u64::try_from(took.as_millis()).unwrap_or(u64::MAX)
    };
    let said = |name: &str| value.get(name).filter(|said| said.is_object());
    if let Some(progress) = said("prompt_progress") {
        let cached = number(progress, "cache");
        return Some(Pace {
            prompt: number(progress, "total"),
            cached,
            read: number(progress, "processed").saturating_sub(cached),
            read_ms: ms(progress, "time_ms"),
            ..Pace::default()
        });
    }
    let timings = said("timings")?;
    let (cached, read) = (number(timings, "cache_n"), number(timings, "prompt_n"));
    Some(Pace {
        prompt: cached + read,
        cached,
        read,
        read_ms: ms(timings, "prompt_ms"),
        written: number(timings, "predicted_n"),
        written_ms: ms(timings, "predicted_ms"),
    })
}

/// The same, as the agent is told it.
pub(crate) fn told(pace: Pace) -> contracts::pace::Pace {
    let rate = |tokens, millis| Rate { tokens, millis };
    contracts::pace::Pace {
        prompt: pace.prompt,
        cached: pace.cached,
        reading: rate(pace.read, pace.read_ms),
        writing: rate(pace.written, pace.written_ms),
        first_ms: 0,
    }
}

/// What a reply cost: OpenRouter's charge, and on the person's own provider key (BYOK) what that
/// provider charged too, which OpenRouter's `cost` leaves out.
fn cost(value: &Value) -> f64 {
    let at = |pointer: &str| {
        value
            .pointer(pointer)
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    let upstream = match value.pointer("/usage/is_byok") == Some(&Value::Bool(true)) {
        true => at("/usage/cost_details/upstream_inference_cost"),
        false => 0.0,
    };
    at("/usage/cost") + upstream
}

/// Where a host says what a request read from its prompt cache: where most do, at the top of the
/// usage (Together's), as DeepSeek's own API does, as a relay passing on Anthropic's counts
/// does, and in llama.cpp's own timings.
const CACHE_READ: [&str; 5] = [
    "/usage/prompt_tokens_details/cached_tokens",
    "/usage/cached_tokens",
    "/usage/prompt_cache_hit_tokens",
    "/usage/cache_read_input_tokens",
    "/timings/cache_n",
];

/// Where a host says what a request wrote to its prompt cache: OpenRouter's place, Anthropic's.
const CACHE_WRITTEN: [&str; 2] = [
    "/usage/prompt_tokens_details/cache_write_tokens",
    "/usage/cache_creation_input_tokens",
];
