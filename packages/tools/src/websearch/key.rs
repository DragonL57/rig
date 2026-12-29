//! API key resolution: the environment only, never a file in the workspace or the model's text.

pub(super) fn from<F: Fn(&str) -> Option<String>>(get: F) -> Result<String, String> {
    match get("EXA_API_KEY") {
        Some(key) if !key.trim().is_empty() => Ok(key.trim().to_owned()),
        _ => Err(
            "Exa search requires EXA_API_KEY in the environment (ask the person to set it)"
                .to_owned(),
        ),
    }
}

pub(super) fn read() -> Result<String, String> {
    from(|name| std::env::var(name).ok())
}
