//! Reading a plan from the text the model wrote, as JSON or as Markdown (B1, C1): pure, no IO.

use serde_json::Value;

use super::{Milestone, Plan, Step};

/// Parse `text` into a two-level plan, or say what was wrong with it.
pub(crate) fn parse(text: &str) -> Result<Plan, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("the plan is empty".into());
    }
    if text.starts_with('{') {
        json(text)
    } else {
        markdown(text)
    }
}

/// A plan written as one JSON object with `milestones`, each holding `steps`.
fn json(text: &str) -> Result<Plan, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("the plan is not JSON: {error}"))?;
    let list = value
        .get("milestones")
        .and_then(Value::as_array)
        .ok_or("a JSON plan needs `milestones`: a list of milestones")?;
    let mut milestones = Vec::with_capacity(list.len());
    for entry in list {
        let id = field(entry, "id").ok_or("a milestone needs an `id`")?;
        let goal = field(entry, "goal").unwrap_or_default();
        let steps = entry
            .get("steps")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("milestone `{id}` needs `steps`: a list"))?;
        let steps = steps
            .iter()
            .map(|step| {
                Ok(Step {
                    id: field(step, "id").ok_or("a step needs an `id`")?,
                    milestone: id.clone(),
                    goal: field(step, "goal").unwrap_or_default(),
                    input: field(step, "input").unwrap_or_default(),
                    tool: field(step, "tool").unwrap_or_default(),
                    done: field(step, "done").unwrap_or_default(),
                    needs: names(step.get("needs")),
                })
            })
            .collect::<Result<Vec<Step>, String>>()?;
        milestones.push(Milestone { id, goal, steps });
    }
    if milestones.is_empty() {
        return Err("the plan has no milestones".into());
    }
    Ok(Plan { milestones })
}

/// One string field of a JSON object, trimmed.
fn field(value: &Value, key: &str) -> Option<String> {
    let text = value.get(key)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// A list of step ids, or one comma-separated string of them.
fn names(value: Option<&Value>) -> Vec<String> {
    match value.and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .filter_map(Value::as_str)
            .flat_map(|text| text.split(','))
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .collect(),
        None => value.and_then(Value::as_str).map_or_else(Vec::new, |text| {
            text.split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        }),
    }
}

/// A plan written as `## <id>: <goal>` milestones and `- [ ] <id>: <goal> | key: value` steps.
fn markdown(text: &str) -> Result<Plan, String> {
    let mut milestones: Vec<Milestone> = vec![];
    for line in text.lines() {
        let line = line.trim();
        if let Some(head) = line.strip_prefix("## ") {
            let (id, goal) = head
                .split_once(':')
                .map_or((head, ""), |(id, goal)| (id, goal.trim()));
            milestones.push(Milestone {
                id: id.trim().to_string(),
                goal: goal.to_string(),
                steps: vec![],
            });
            continue;
        }
        let Some(body) = line.strip_prefix("- [ ] ") else {
            continue;
        };
        let Some(milestone) = milestones.last_mut() else {
            return Err("a step comes before its milestone (`## <id>: <goal>`)".into());
        };
        let mut pieces = body.split('|');
        let head = pieces.next().unwrap_or_default().trim();
        let (id, goal) = head
            .split_once(':')
            .map_or((head, ""), |(id, goal)| (id.trim(), goal.trim()));
        let mut fields = Fields {
            input: String::new(),
            tool: String::new(),
            done: String::new(),
            needs: vec![],
        };
        for piece in pieces {
            if let Some((key, value)) = piece.split_once(':') {
                fields.read(key.trim(), value.trim());
            }
        }
        milestone.steps.push(Step {
            id: id.to_string(),
            milestone: milestone.id.clone(),
            goal: goal.to_string(),
            input: fields.input,
            tool: fields.tool,
            done: fields.done,
            needs: fields.needs,
        });
    }
    if milestones.is_empty() {
        return Err("a Markdown plan needs `## <id>: <goal>` milestones".into());
    }
    Ok(Plan { milestones })
}

/// The `key: value` fields of one Markdown step.
struct Fields {
    input: String,
    tool: String,
    done: String,
    needs: Vec<String>,
}

impl Fields {
    fn read(&mut self, key: &str, value: &str) {
        match key {
            "input" => self.input = value.to_string(),
            "tool" => self.tool = value.to_string(),
            "done" => self.done = value.to_string(),
            "needs" => {
                self.needs = value
                    .split(',')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            _ => {}
        }
    }
}
