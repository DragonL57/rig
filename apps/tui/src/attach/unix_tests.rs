use super::*;
use crate::test_support::Scratch;

/// A tiny valid PNG header, enough for byte-based recognition.
fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(3u32.to_be_bytes());
    bytes.extend(2u32.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0]);
    bytes
}

/// A fake clipboard tool on `PATH`, answering by its arguments.
fn tool(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn tools(bin: &Path, wayland: bool) -> Tools {
    Tools {
        path: Some(bin.as_os_str().to_os_string()),
        wayland: wayland.then(|| "wayland-0".into()),
    }
}

#[test]
fn a_wayland_picture_is_saved_under_the_pasted_folder() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let picture = png();
    let fixture = scratch.path().join("clip.png");
    std::fs::write(&fixture, &picture).unwrap();
    tool(
        &bin,
        "wl-paste",
        &format!(
            "if [ \"$1\" = --list-types ]; then printf 'text/plain\\nimage/png\\n'; \
             elif [ \"$2\" = image/png ]; then cat '{}'; fi",
            fixture.display()
        ),
    );
    let pasted = scratch.path().join("pasted");
    let (image, text) = clipboard_with(&pasted, &tools(&bin, true)).unwrap();
    assert_eq!(text, "");
    let image = image.unwrap();
    assert!(image.starts_with(&pasted) && image.extension().is_some_and(|e| e == "png"));
    assert_eq!(std::fs::read(image).unwrap(), picture);
}

#[test]
fn an_x11_picture_is_saved_with_its_own_format() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let picture = b"\xff\xd8\xff\xe0rest-of-jpeg".to_vec();
    let fixture = scratch.path().join("clip.jpg");
    std::fs::write(&fixture, &picture).unwrap();
    tool(
        &bin,
        "xclip",
        &format!(
            "if [ \"$4\" = TARGETS ]; then printf 'TARGETS\\nimage/jpeg\\n'; \
             elif [ \"$4\" = image/jpeg ]; then cat '{}'; fi",
            fixture.display()
        ),
    );
    let pasted = scratch.path().join("pasted");
    let (image, text) = clipboard_with(&pasted, &tools(&bin, false)).unwrap();
    assert_eq!(text, "");
    let image = image.unwrap();
    assert!(image.extension().is_some_and(|e| e == "jpg"));
    assert_eq!(std::fs::read(image).unwrap(), picture);
}

#[test]
fn clipboard_text_is_returned_when_there_is_no_picture() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    tool(
        &bin,
        "wl-paste",
        "if [ \"$1\" = --list-types ]; then printf 'text/plain\\n'; \
         else printf 'hello'; fi",
    );
    let pasted = scratch.path().join("pasted");
    assert_eq!(
        clipboard_with(&pasted, &tools(&bin, true)).unwrap(),
        (None, "hello".into())
    );
    assert!(!pasted.exists());
}

#[test]
fn a_picture_over_the_size_cap_is_not_saved() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    tool(
        &bin,
        "wl-paste",
        &format!(
            "if [ \"$1\" = --list-types ]; then printf 'image/png\\n'; \
             else head -c {} /dev/zero; fi",
            super::super::MAX_BYTES + 1
        ),
    );
    let pasted = scratch.path().join("pasted");
    let err = clipboard_with(&pasted, &tools(&bin, true)).unwrap_err();
    assert!(err.contains("8 MB"), "{err}");
    assert!(!pasted.exists());
}

#[test]
fn without_a_clipboard_tool_the_error_names_what_is_needed() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let err = clipboard_with(&scratch.path().join("pasted"), &tools(&bin, false)).unwrap_err();
    assert!(err.contains("xclip"), "{err}");
    let err = clipboard_with(&scratch.path().join("pasted"), &tools(&bin, true)).unwrap_err();
    assert!(err.contains("wl-paste"), "{err}");
}

#[test]
fn a_target_that_lies_about_its_format_is_saved_by_its_bytes() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let picture = b"\xff\xd8\xff\xe0rest-of-jpeg".to_vec();
    let fixture = scratch.path().join("clip.jpg");
    std::fs::write(&fixture, &picture).unwrap();
    tool(
        &bin,
        "wl-paste",
        &format!(
            "if [ \"$1\" = --list-types ]; then printf 'image/png\\n'; \
             elif [ \"$2\" = image/png ]; then cat '{}'; fi",
            fixture.display()
        ),
    );
    let pasted = scratch.path().join("pasted");
    let (image, text) = clipboard_with(&pasted, &tools(&bin, true)).unwrap();
    assert_eq!(text, "");
    let image = image.unwrap();
    assert!(image.extension().is_some_and(|e| e == "jpg"));
    assert_eq!(std::fs::read(image).unwrap(), picture);
}

#[test]
fn webp_and_gif_are_recognized_by_their_bytes() {
    assert_eq!(kind_of(b"RIFF\0\0\0\0WEBP"), Some("webp"));
    assert_eq!(kind_of(b"GIF87a"), Some("gif"));
    assert_eq!(kind_of(b"GIF89a"), Some("gif"));
    assert_eq!(kind_of(b"image/png"), None);
}

#[test]
fn a_target_listing_that_fails_is_said_and_text_is_not_waited_on() {
    let scratch = Scratch::new();
    let bin = scratch.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    tool(
        &bin,
        "wl-paste",
        "if [ \"$1\" = --list-types ]; then exit 1; else sleep 30; fi",
    );
    let pasted = scratch.path().join("pasted");
    let err = clipboard_with(&pasted, &tools(&bin, true)).unwrap_err();
    assert!(err.contains("wl-paste") && err.contains("targets"), "{err}");
    assert!(!pasted.exists());
}

#[test]
fn two_pictures_saved_in_the_same_millisecond_get_different_names() {
    let scratch = Scratch::new();
    let pasted = scratch.path().join("pasted");
    let picture = png();
    let first = save(&pasted, &picture, "png").unwrap();
    let second = save(&pasted, &picture, "png").unwrap();
    assert_ne!(first.0, second.0);
}
