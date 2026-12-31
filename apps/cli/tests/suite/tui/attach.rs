//! Ctrl+V with a picture on the clipboard: the composer's mark and the model's inline image.

#[cfg(target_os = "linux")]
#[test]
fn ctrl_v_saves_a_clipboard_picture_and_sends_it_inline() {
    use super::LONG;
    use crate::common::model::{Model, Reply, said};
    use crate::common::term::{Term, key};
    use crate::suite::clipboard::Clipboard;

    let clip = Clipboard::new();
    let model = Model::start(vec![Reply::done("A red pixel.")]);
    let mut term = Term::spawn(
        &model,
        &[],
        &[("WAYLAND_DISPLAY", "wayland-0"), ("PATH", &clip.path)],
    );
    term.wait_for("❯", LONG);
    term.press(key::CTRL_V);
    term.wait_for("[image: ", LONG);
    let screen = term.screen();
    assert!(screen.contains(".png]"), "{screen}");
    term.type_text("what is in this picture?").press(key::ENTER);
    term.wait_for("A red pixel.", LONG);
    let asked = said(&model, 0);
    assert!(
        asked.contains("data:image/")
            && asked.contains(";base64,")
            && asked.contains("what is in this picture?"),
        "{asked}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ctrl_v_on_x11_saves_a_clipboard_picture_and_sends_it_inline() {
    use super::LONG;
    use crate::common::model::{Model, Reply, said};
    use crate::common::term::{Term, key};
    use crate::suite::clipboard::Clipboard;

    let clip = Clipboard::new();
    let model = Model::start(vec![Reply::done("A red pixel.")]);
    let mut term = Term::spawn(
        &model,
        &[],
        &[
            ("WAYLAND_DISPLAY", ""),
            ("DISPLAY", ":0"),
            ("PATH", &clip.path),
        ],
    );
    term.wait_for("❯", LONG);
    term.press(key::CTRL_V);
    term.wait_for("[image: ", LONG);
    term.type_text("what is on the X11 clipboard?")
        .press(key::ENTER);
    term.wait_for("A red pixel.", LONG);
    let asked = said(&model, 0);
    assert!(
        asked.contains("data:image/") && asked.contains(";base64,"),
        "{asked}"
    );
}
