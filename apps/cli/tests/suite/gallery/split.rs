//! The pieces of a job done at the same time: the parts at work under the prompt, one part's own
//! view, some done while others go on, and what is left once all are.

use serde_json::json;

use super::{LONG, Scene, until_file};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn split() {
    let mut scene = Scene::new("split");
    let names = ["money", "cart", "router"];
    let parts: Vec<_> = (names.iter())
        .map(|name| {
            json!({
                "name": name, "files": [format!("{name}.ts")], "check": format!("grep -q export {name}.ts"),
            })
        })
        .collect();
    let mut script = vec![
        Reply::call("bash", json!({"command": "ls"})),
        Reply::call(
            "agents",
            json!({"action": "split", "task": "write it", "parts": parts, "then": "cat *.ts"}),
        ),
    ];
    for name in names {
        let brief = format!("You are `{name}`,");
        let wait = Reply::call("bash", json!({"command": until_file(name)}));
        let write = Reply::create(&format!("{name}.ts"), &format!("export const {name} = 1;"));
        script.push(Reply::only_for(&brief, wait));
        script.push(Reply::only_for(&brief, write));
    }
    script.push(Reply::only_for(
        "All the parts have ended",
        Reply::done("The three modules are written, and their checks pass."),
    ));
    let model = Model::start(script);
    let mut term = Term::start(&model, &[]);
    term.type_text("write the three modules").press(key::ENTER);
    term.wait_for("Running for i in", LONG);
    scene.shot(&term, "parts-at-work");
    term.press(key::DOWN).press(key::DOWN).press(key::ENTER);
    term.wait_for("◆ agent money", LONG);
    scene.shot(&term, "one-parts-view");
    term.press(key::LEFT);
    term.wait_for("write the three modules", LONG);
    std::fs::write(term.file("money"), "").unwrap();
    term.wait_for("done", LONG);
    scene.shot(&term, "one-done");
    for name in ["cart", "router"] {
        std::fs::write(term.file(name), "").unwrap();
    }
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "all-done");
}
