//! Linux clipboard pictures, taken from Wayland or X11 and kept under the rig's pasted folder.
//! Like pi and Mistral Vibe: ask once what the clipboard offers, take the first picture type it
//! has, and keep a copy of the bytes so the message outlives the clipboard.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::attach::Pasted;
use crate::within::within;

use super::bmp;

/// How long a clipboard tool may take to answer (R10).
const WAIT: Duration = Duration::from_secs(5);
/// Picture types asked for, in order of preference; aliases of one format share a group.
const TYPES: &[&[&str]] = &[
    &["image/png"],
    &["image/jpeg", "image/jpg"],
    &["image/webp"],
    &["image/gif"],
    &[
        "image/bmp",
        "image/x-bmp",
        "image/x-ms-bmp",
        "image/x-ms-bitmap",
    ],
];

/// Where the clipboard tools are and whether a Wayland compositor is present.
pub(super) struct Tools {
    pub(super) path: Option<OsString>,
    pub(super) wayland: Option<OsString>,
}

impl Tools {
    fn from_env() -> Self {
        Self {
            path: std::env::var_os("PATH"),
            wayland: std::env::var_os("WAYLAND_DISPLAY").filter(|v| !v.is_empty()),
        }
    }

    /// Whether `name` is an executable on `PATH`.
    fn has(&self, name: &str) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        std::env::split_paths(path).any(|dir| {
            let file = dir.join(name);
            file.is_file()
                && file
                    .metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
        })
    }

    /// A command with these tools first on `PATH`, so tests can supply their own clipboard tools
    /// while the tool's own helpers (`cat`, `sed`) still resolve.
    fn command(&self, name: &str) -> Command {
        let mut command = Command::new(name);
        if let Some(path) = &self.path {
            let mut paths: Vec<PathBuf> = std::env::split_paths(path).collect();
            if let Some(system) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&system));
            }
            if let Ok(joined) = std::env::join_paths(paths) {
                command.env("PATH", joined);
            }
        }
        command
    }

    /// Which clipboard tool to use: Wayland's own, or X11's xclip. Wayland does not fall through
    /// to a stale X11 clipboard.
    fn backend(&self) -> Result<Backend, String> {
        if self.wayland.is_some() {
            return self
                .has("wl-paste")
                .then_some(Backend::Wayland)
                .ok_or_else(|| "wl-paste is needed to paste pictures on Wayland".into());
        }
        self.has("xclip")
            .then_some(Backend::X11)
            .ok_or_else(|| "xclip is needed to paste pictures on X11".into())
    }
}

#[derive(Clone, Copy)]
enum Backend {
    Wayland,
    X11,
}

impl Backend {
    /// The tool's name and the arguments that list the clipboard's targets.
    fn targets(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Wayland => ("wl-paste", &["--list-types"]),
            Self::X11 => ("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"]),
        }
    }

    /// The arguments that read one offered `target`.
    fn read(self, target: &str) -> Vec<String> {
        match self {
            Self::Wayland => vec!["--type", target, "--no-newline"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            Self::X11 => vec![
                "-selection".to_string(),
                "clipboard".to_string(),
                "-t".to_string(),
                target.to_string(),
                "-o".to_string(),
            ],
        }
    }

    /// The arguments that read clipboard text when no picture is offered.
    fn text(self) -> &'static [&'static str] {
        match self {
            Self::Wayland => &["--no-newline"],
            Self::X11 => &["-selection", "clipboard", "-o"],
        }
    }
}

/// The clipboard's picture, saved under `dir`, else its text; why not when it has neither.
pub(crate) fn clipboard(dir: &Path) -> Result<Pasted, String> {
    clipboard_with(dir, &Tools::from_env())
}

fn clipboard_with(dir: &Path, tools: &Tools) -> Result<Pasted, String> {
    let backend = tools.backend()?;
    let (name, args) = backend.targets();
    let mut listed = tools.command(name);
    listed.args(args);
    let Some(targets) = within(listed, WAIT) else {
        return Err(format!(
            "{name} could not list the clipboard's targets; it failed or timed out"
        ));
    };
    let targets = String::from_utf8_lossy(&targets);
    let offered: Vec<&str> = targets.lines().map(str::trim).collect();
    if let Some(target) = selected(&offered) {
        let mut read = tools.command(name);
        read.args(backend.read(target));
        let Some(bytes) = within(read, WAIT) else {
            return Err(format!(
                "{name} could not read the clipboard's {target} picture; it failed or timed out"
            ));
        };
        if bytes.len() > super::MAX_BYTES {
            return Err("the clipboard's picture is over 8 MB".into());
        }
        // A picture is known by its own bytes, never by the target's name (B13).
        if let Some(ext) = kind_of(&bytes) {
            let (bytes, ext) = match ext {
                "bmp" => (
                    bmp::to_png(&bytes).ok_or_else(|| {
                        "the clipboard's BMP picture could not be read".to_owned()
                    })?,
                    "png",
                ),
                ext => (bytes, ext),
            };
            if bytes.len() > super::MAX_BYTES {
                return Err("the clipboard's picture is over 8 MB".into());
            }
            return save(dir, &bytes, ext);
        }
    }
    let mut read = tools.command(name);
    read.args(backend.text());
    let bytes = within(read, WAIT).unwrap_or_default();
    match String::from_utf8(bytes) {
        Ok(text) if !text.is_empty() => Ok((None, text)),
        _ => Err("the clipboard holds no picture or text".into()),
    }
}

/// The first offered target of a preferred picture type, else any `image/*` target (pi's MIME
/// selection): WSLg advertises a Windows screenshot only as `image/bmp`.
fn selected<'a>(offered: &[&'a str]) -> Option<&'a str> {
    TYPES
        .iter()
        .find_map(|group| {
            offered
                .iter()
                .find(|target| group.iter().any(|kind| target.eq_ignore_ascii_case(kind)))
                .copied()
        })
        .or_else(|| {
            offered
                .iter()
                .find(|target| {
                    target
                        .split(';')
                        .next()
                        .unwrap_or(target)
                        .trim()
                        .to_ascii_lowercase()
                        .starts_with("image/")
                })
                .copied()
        })
}

/// The extension of a picture recognized by its first bytes.
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

fn save(dir: &Path, bytes: &[u8], ext: &str) -> Result<Pasted, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let path = dir.join(super::pasted_name(ext));
    match std::fs::write(&path, bytes) {
        Ok(()) => Ok((Some(path), String::new())),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

#[cfg(test)]
#[path = "unix_tests.rs"]
mod tests;
