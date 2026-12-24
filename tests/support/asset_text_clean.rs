use std::path::Path;

use crate::asset_checks::{assert_allowed_tokens, ASSET_FORBIDDEN};

pub fn assert_asset_text_clean(path: &Path, allowed_tokens: &[&str]) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    for token in ASSET_FORBIDDEN {
        assert!(!text.contains(token), "{}: contains pi-only token {token:?}", path.display());
    }
    assert_allowed_tokens(path, &text, allowed_tokens);
}
