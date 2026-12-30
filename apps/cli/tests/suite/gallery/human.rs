//! A Human Writing reply drawn with its native forms: prose, one quote block, steps and tabs.

use super::{LONG, Scene};
use crate::common::model::{Model, Reply};
use crate::common::term::{Term, key};

#[test]
#[ignore = "the gallery: scripts/gallery"]
fn human() {
    let mut scene = Scene::new("human");
    let model = Model::start(vec![Reply::done(
        "You can fix the parser in two steps.\n\n\
         > The parser reads one token at a time.\n\n\
         > [!STEPS] Fix the parser\n\
         1. **Read the tokenizer.**\n\
         2. **Add a test.**\n\n\
         Here is where your situation sits.\n\n\
         > [!TABS]\n\
         #### Best case\n\
         - Small change, one test.\n\n\
         #### Neutral case\n\
         - Two files, one check.\n\n\
         #### Worst case\n\
         - Rewrite the parser.\n\n\
         ---\n\
         Pick the best case for a small fix.\n\n\
         **What's next?** Run **Read the tokenizer**.",
    )]);
    let mut term = Term::start(&model, &[]);
    scene.shot(&term, "first-screen");
    term.type_text("how do I fix the parser").press(key::ENTER);
    term.wait_for("Worked for", LONG);
    scene.shot(&term, "human-answer");
}
