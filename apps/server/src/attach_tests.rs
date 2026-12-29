use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::*;
use crate::testing::Scratch;

/// A red PNG, 48 by 32.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAADAAAAAgCAIAAADbtmxLAAAAM0lEQVR42u3OAQ0AMAgAIH0aQ9h/xnoN5yABOV2xyYtlhISEhISEhISEhISEhISEhG6HPpNBAWwLGmYPAAAAAElFTkSuQmCC";

fn png() -> Vec<u8> {
    STANDARD.decode(PNG).unwrap()
}

#[test]
fn a_picture_is_read_as_base64_with_its_name() {
    let dir = Scratch::new();
    let path = dir.path().join("shot one.png");
    std::fs::write(&path, png()).unwrap();
    let attached = read(&path).unwrap();
    assert_eq!(attached.name, "shot one.png");
    assert_eq!((attached.image.width, attached.image.height), (48, 32));
    assert_eq!(attached.image.data, PNG);
    // A broken one is said to be none: a host would refuse the whole message for it.
    std::fs::write(&path, &png()[..60]).unwrap();
    assert!(
        read(&path)
            .unwrap_err()
            .contains("shot one.png is not a PNG")
    );
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "hi").unwrap();
    assert!(
        read(&text)
            .unwrap_err()
            .contains("not a PNG, JPEG, GIF or WebP")
    );
}

#[test]
fn a_picture_too_large_says_its_size_rounded_up() {
    let dir = Scratch::new();
    let path = dir.path().join("big.png");
    let mut bytes = png();
    bytes.resize((8 << 20) + (512 << 10), 0);
    std::fs::write(&path, bytes).unwrap();
    let refused = read(&path).unwrap_err();
    assert!(
        refused.ends_with("big.png is 9 MB; a picture may be at most 8 MB"),
        "{refused}"
    );
}

#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's fixture: the command ends by itself"
)]
#[test]
fn a_picture_from_a_pipe_is_read_no_further_than_the_limit() {
    use std::io::Write;
    let dir = Scratch::new();
    let pipe = dir.path().join("shot");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    let writing = pipe.clone();
    let writer = std::thread::Builder::new()
        .name("rig-test-pipe".into())
        .spawn(move || {
            let mut sink = std::fs::OpenOptions::new()
                .write(true)
                .open(writing)
                .unwrap();
            // Far past the limit, as `--image <(command)` may give.
            let chunk = vec![0_u8; 1 << 20];
            (0..64).try_for_each(|_| sink.write_all(&chunk))
        })
        .unwrap();
    let refused = read(&pipe).unwrap_err();
    assert!(
        refused.ends_with("shot is more than 8 MB; a picture may be at most 8 MB"),
        "{refused}"
    );
    assert!(writer.join().unwrap().is_err(), "the rest was never read");
}
