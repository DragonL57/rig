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
    let saved = std::fs::read_dir(term.home().join(".rig").join("pasted"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(saved.extension().and_then(|e| e.to_str()), Some("png"));
    let bytes = std::fs::read(&saved).unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(&bytes[16..24], &[0, 0, 0, 1, 0, 0, 0, 1]);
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
fn ctrl_v_saves_a_windows_bmp_picture_as_png_and_sends_it_inline() {
    use super::LONG;
    use crate::common::model::{Model, Reply, said};
    use crate::common::term::{Term, key};
    use crate::suite::clipboard::{BMP, Clipboard};

    let clip = Clipboard::with_picture("image/bmp", BMP);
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
