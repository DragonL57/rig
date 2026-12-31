//! A plugin's MCP server as a task uses it: its tools asked for, one called many times by a program,
//! and a program that fails.

use serde_json::json;

use super::{LONG, Scene};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};
use crate::suite::aps::kit::{Lab, connect, lookup, program};

/// Calls the tool for each of twelve places at once, and prints a line for each.
const MANY: &str = "const places = Array.from({length: 12}, (_, at) => `place ${at + 1}`);
const said = await Promise.all(places.map((q) => weather.lookup({q})));
places.forEach((place, at) => print(place.padEnd(10), said[at]));";

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn plugins() {
    let mut scene = Scene::new("plugins");
    let lab = Lab::new();
    let plugin = lab.plugin("weather-tools");
    let server = lab.server("weather");
    plugin.servers(&[("weather", &server)]);
    let model = Model::start(vec![
        connect("weather"),
        program(MANY),
        lookup("no-such-server"),
        Reply::call("bash", json!({"command": "echo done"})),
        Reply::done("It is sunny."),
    ]);
    let mut term = Term::start(&model, &["--plugin-dir", plugin.path()]);
    term.type_text("what is the weather?").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "mcp-calls");
}
