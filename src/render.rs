use std::collections::BTreeMap;

use crate::error::{RigError, Result};

/// Replace `{{ name }}` with the matching variable. Unknown, empty, or unterminated
/// variables are errors, so a missing template variable never renders as blank.
pub fn render(template: &str, vars: &BTreeMap<String, String>) -> Result<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            return Err(RigError::Config(format!(
                "unterminated template variable at byte {open}"
            )));
        };
        let name = after[..close].trim();
        if name.is_empty() {
            return Err(RigError::Config(format!(
                "empty template variable at byte {open}"
            )));
        }
        let Some(value) = vars.get(name) else {
            return Err(RigError::Config(format!(
                "unknown template variable `{name}`"
            )));
        };
        out.push_str(value);
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_known_variables_and_rejects_unknown_ones() {
        let mut vars = BTreeMap::new();
        vars.insert("task".to_string(), "demo".to_string());
        assert_eq!(render("do {{ task }}", &vars).unwrap(), "do demo");
        let err = render("do {{ missing }}", &vars).unwrap_err();
        assert!(err.to_string().contains("missing"));
        assert!(render("open {{ task", &vars).is_err());
    }
}
