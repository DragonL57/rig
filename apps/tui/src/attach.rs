//! What the person attaches to a message, on the interface's side: a file dragged in or pasted
//! as its path, or the clipboard's image (Ctrl+V), kept where it outlives its source. A picture
//! goes to the server as its path, which reads it for the model; any other file is named by its
//! path (`@`), and the agent reads it.

use std::path::{Path, PathBuf};

/// A file named in what the person typed or dropped in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Dropped {
    /// A picture: sent to the model as one.
    Image(PathBuf),
    /// Any other file or folder: named by its path, for the agent to read.
    File(PathBuf),
}

/// What `token` names, when it is a path that exists: as a terminal writes a dropped file
/// (quoted, its spaces escaped, or as a `file://` address) or as typed (`~/x`).
pub(crate) fn resolve(token: &str) -> Option<Dropped> {
    let token = token.trim();
    let unquoted = token
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .or_else(|| token.strip_prefix('"').and_then(|t| t.strip_suffix('"')));
    // On Windows a backslash parts names; with `/` the agent's shell reads the path as it is too.
    let path = match cfg!(windows) {
        true => unquoted.unwrap_or(token).replace('\\', "/"),
        false => unquoted.map_or_else(|| unescape(token), str::to_string),
    };
    let path = match path.strip_prefix("file://") {
        Some(address) => {
            let named = unescaped(address.strip_prefix("localhost").unwrap_or(address));
            match named.strip_prefix('/') {
                // `file:///C:/x` is `C:/x`.
                Some(drive) if cfg!(windows) => drive.to_string(),
                Some(_) | None => named,
            }
        }
        None => path,
    };
    let path = match path.strip_prefix("~/") {
        Some(rest) => home()?.join(rest),
        None => PathBuf::from(&path),
    };
    if !path.is_absolute() || !path.exists() {
        return None;
    }
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let picture = [".png", ".jpg", ".jpeg", ".gif", ".webp"]
        .iter()
        .any(|ext| lower.ends_with(ext));
    Some(if picture && path.is_file() {
        Dropped::Image(path)
    } else {
        Dropped::File(path)
    })
}

/// A shell word's backslash escapes undone: `a\ b` is `a b`.
fn unescape(word: &str) -> String {
    let mut out = String::new();
    let mut chars = word.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}

/// The path an address names, its bytes no longer escaped: `my%20notes` is `my notes`. A `%` that
/// escapes nothing stays.
fn unescaped(address: &str) -> String {
    let mut bytes = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let digit = |at: usize| char::from(*after.get(at)?).to_digit(16);
        let escaped = digit(0).zip(digit(1)).filter(|_| first == b'%');
        let byte = escaped.and_then(|(high, low)| u8::try_from(high * 16 + low).ok());
        bytes.push(byte.unwrap_or(first));
        rest = match byte {
            Some(_) => after.get(2..).unwrap_or_default(),
            None => after,
        };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A copy of the picture at `path` under `dir`, so a file the system removes soon (a screenshot's
/// temporary file) is still there when the message is sent; the original when it cannot be made.
pub(crate) fn keep(path: &Path, dir: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let stamp = super::time::now_ms();
    let copy = dir.join(format!("{stamp}-{name}"));
    match std::fs::create_dir_all(dir).and_then(|()| std::fs::copy(path, &copy)) {
        Ok(_) => copy,
        Err(_) => path.to_path_buf(),
    }
}

/// Where pictures the person pasted or dropped in are kept: beside the sessions, so they outlive
/// the files they came from.
pub(crate) fn pasted_dir() -> PathBuf {
    home().unwrap_or_default().join(".rig").join("pasted")
}

/// The person's home directory: `HOME`, or `USERPROFILE`, which Windows sets instead.
fn home() -> Option<PathBuf> {
    let set = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    set.map(PathBuf::from)
}

/// What the clipboard held as the person pressed Ctrl-V: a picture, saved as this PNG, else text. A
/// terminal pastes text by itself, but for Windows' own console, which hands the key on.
pub(crate) type Pasted = (Option<PathBuf>, String);

/// The clipboard's picture, saved as a PNG under `dir`; why not when there is none.
#[cfg(target_os = "macos")]
pub(crate) fn clipboard(dir: &Path) -> Result<Pasted, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let stamp = super::time::now_ms();
    let path = dir.join(format!("pasted-{stamp}.png"));
    // AppleScript writes the clipboard's PNG data to the file; it fails when there is none.
    let script = format!(
        "set f to open for access POSIX file \"{}\" with write permission\n\
         write (the clipboard as «class PNGf») to f\nclose access f",
        path.display()
    );
    let mut osascript = std::process::Command::new("osascript");
    osascript.args(["-e", &script]);
    let ran = super::within::within(osascript, std::time::Duration::from_secs(5));
    match ran {
        Some(_) if path.metadata().is_ok_and(|m| m.len() > 0) => Ok((Some(path), String::new())),
        _ => {
            let _ = std::fs::remove_file(&path);
            Err("the clipboard holds no picture".into())
        }
    }
}

/// The clipboard's picture, saved as a PNG under `dir`, else its text; why not when it has neither.
#[cfg(windows)]
pub(crate) fn clipboard(dir: &Path) -> Result<Pasted, String> {
    /// Saves the picture where `RIG_PASTED` says, or prints the text as UTF-8.
    const SCRIPT: &str = "$picture = Get-Clipboard -Format Image; \
         if ($picture) { \
         $picture.Save($env:RIG_PASTED, [Drawing.Imaging.ImageFormat]::Png) } else { \
         [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
         [Console]::Out.Write((Get-Clipboard -Raw)) }";
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let path = dir.join(format!("pasted-{}.png", super::time::now_ms()));
    let mut powershell = std::process::Command::new("powershell");
    powershell
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("RIG_PASTED", &path);
    let printed = super::within::within(powershell, std::time::Duration::from_secs(10));
    if path.metadata().is_ok_and(|picture| picture.len() > 0) {
        return Ok((Some(path), String::new()));
    }
    let text = String::from_utf8(printed.unwrap_or_default()).unwrap_or_default();
    match text.is_empty() {
        true => Err("the clipboard holds no picture and no text".into()),
        false => Ok((None, text)),
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn clipboard(_: &Path) -> Result<Pasted, String> {
    Err("pasting a picture is not supported here yet: drag the file in instead".into())
}

#[cfg(test)]
#[path = "attach_tests.rs"]
mod tests;
