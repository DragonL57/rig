//! The specification's schemas as rig checks them: flowschema behind `plugins::Check` (G1, P8),
//! each schema or definition compiled once, when it is first needed.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ::plugins::{Check, Definition};
use flowschema::Schema;
use serde_json::{Value, json};

use crate::sync::lock;

/// The schemas compiled so far, by their document and definition.
#[derive(Default)]
pub(crate) struct Schemas {
    compiled: Mutex<HashMap<(usize, &'static str), Arc<Schema>>>,
}

impl Schemas {
    /// `definition`, compiled once; `None` when its document is not JSON (never: it is built in).
    fn schema(&self, definition: &Definition) -> Option<Arc<Schema>> {
        let key = (definition.document.as_ptr() as usize, definition.name);
        if let Some(schema) = lock(&self.compiled).get(&key) {
            return Some(Arc::clone(schema));
        }
        let mut document: Value = serde_json::from_str(definition.document).ok()?;
        if !definition.name.is_empty() {
            // The definition alone, its references into the document kept.
            let object = document.as_object_mut()?;
            for key in ["properties", "required", "additionalProperties", "type"] {
                object.remove(key);
            }
            object.insert("$ref".into(), json!(format!("#/$defs/{}", definition.name)));
        }
        let schema = Arc::new(Schema::new(&document));
        lock(&self.compiled).insert(key, Arc::clone(&schema));
        Some(schema)
    }
}

impl Check for Schemas {
    fn mismatches(&self, definition: &Definition, value: &Value) -> Vec<String> {
        match self.schema(definition) {
            Some(schema) => schema.mismatches(value),
            None => vec!["rig cannot read the specification's schema".into()],
        }
    }
}
