//! Ctrl+V with a clipboard picture: what the composer shows before and after it is sent.

#[test]
#[cfg(target_os = "linux")]
#[ignore = "the gallery: scripts/gallery"]
fn clipboard_picture() {
    use super::{LONG, Scene};
    use crate::common::model::{Model, Reply};
    use crate::common::term::{Term, key};
    use crate::suite::clipboard::Clipboard;

    let clip = Clipboard::new();
    let model = Model::start(vec![Reply::done("A red pixel.")]);
    let mut scene = Scene::new("attach");
    let mut term = Term::spawn(
        &model,
        &[],
        &[("WAYLAND_DISPLAY", "wayland-0"), ("PATH", &clip.path)],
    );
    term.wait_for("❯", LONG);
    term.press(key::CTRL_V);
    term.wait_for("[image: ", LONG);
    scene.shot(&term, "pasted-picture");
    term.type_text("what is in this picture?").press(key::ENTER);
    term.wait_for("A red pixel.", LONG);
    scene.shot(&term, "sent-inline");
}
