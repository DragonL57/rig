//! The clipboard's picture on macOS, taken through AppleScript and kept as a PNG.

use std::path::Path;

use crate::attach::Pasted;

/// The clipboard's picture, saved as a PNG under `dir`; why not when there is none.
pub(crate) fn clipboard(dir: &Path) -> Result<Pasted, String> {
    // Write to a scratch file first, so no folder is made under `dir` when the clipboard has no
    // picture. AppleScript strings escape backslashes and quotes.
    let scratch = std::env::temp_dir().join(super::pasted_name("png"));
    let escaped = scratch
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let script = format!(
        "set f to open for access POSIX file \"{escaped}\" with write permission\n\
         write (the clipboard as «class PNGf») to f\nclose access f"
    );
    let mut osascript = std::process::Command::new("osascript");
    osascript.args(["-e", &script]);
    let ran = crate::within::within(osascript, std::time::Duration::from_secs(5));
    let size = scratch.metadata().ok().map(|m| m.len()).unwrap_or_default();
    if ran.is_none() || size == 0 {
        let _ = std::fs::remove_file(&scratch);
        return Err("the clipboard holds no picture".into());
    }
    if size > super::MAX_BYTES as u64 {
        let _ = std::fs::remove_file(&scratch);
        return Err("the clipboard's picture is over 8 MB".into());
    }
    if let Err(error) = std::fs::create_dir_all(dir) {
        let _ = std::fs::remove_file(&scratch);
        return Err(format!("{}: {error}", dir.display()));
    }
    let path = dir.join(super::pasted_name("png"));
    match std::fs::rename(&scratch, &path) {
        Ok(()) => Ok((Some(path), String::new())),
        Err(_) => match std::fs::copy(&scratch, &path) {
            Ok(_) => {
                let _ = std::fs::remove_file(&scratch);
                Ok((Some(path), String::new()))
            }
            Err(error) => {
                let _ = std::fs::remove_file(&scratch);
                let _ = std::fs::remove_file(&path);
                Err(format!("{}: {error}", path.display()))
            }
        },
    }
}
