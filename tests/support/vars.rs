use std::collections::BTreeMap;

pub fn base_vars(task: &str) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    vars.insert("task".to_string(), task.to_string());
    vars
}
