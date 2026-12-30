//! The person's clipboard, the interface's own (K2): `/copy`'s text and a selection go where the
//! person is, by the system's tool or by OSC 52, whichever reaches their terminal.

use std::fmt::Write as _;
use std::io::Write as _;
use std::process::Command;
use std::time::Duration;

use super::within::exits_within;

/// How long the system's tool may take to take the text and exit (R10).
const WAIT: Duration = Duration::from_secs(3);

/// The system's tools, each with its arguments, tried in order.
#[cfg(target_os = "macos")]
const TOOLS: &[&[&str]] = &[&["pbcopy"]];
/// PowerShell's own, told that what it reads is UTF-8 (`clip` takes no other than the old code page).
#[cfg(windows)]
const TOOLS: &[&[&str]] = &[&[
    "powershell",
    "-NoProfile",
    "-NonInteractive",
    "-Command",
    "[Console]::InputEncoding = [Text.UTF8Encoding]::new($false); \
     Set-Clipboard -Value ([Console]::In.ReadToEnd())",
]];
#[cfg(not(any(target_os = "macos", windows)))]
const TOOLS: &[&[&str]] = &[
    &["wl-copy"],
    &["xclip", "-selection", "clipboard"],
    &["xsel", "-ib"],
];

/// A tool that takes HTML on stdin or as its last argument, where the platform has one.
pub(super) struct HtmlTool<'a> {
    pub(super) name: &'a str,
    pub(super) args: &'a [&'a str],
    pub(super) stdin: bool,
}

#[cfg(target_os = "macos")]
pub(super) const HTML_TOOL: Option<HtmlTool<'static>> = Some(HtmlTool {
    name: "osascript",
    args: &[
        "-e",
        "on run argv",
        "-e",
        "set the clipboard to (item 1 of argv as «class HTML»)",
        "-e",
        "end run",
    ],
    stdin: false,
});

#[cfg(windows)]
pub(super) const HTML_TOOL: Option<HtmlTool<'static>> = Some(HtmlTool {
    name: "powershell",
    args: &[
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "[Console]::InputEncoding = [Text.UTF8Encoding]::new($false); \
         Set-Clipboard -AsHtml -Value ([Console]::In.ReadToEnd())",
    ],
    stdin: true,
});

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) const HTML_TOOL: Option<HtmlTool<'static>> = None;

/// The OSC 52 targets: the clipboard everywhere, and PRIMARY on Linux, where the terminal also
/// holds the mouse selection.
#[cfg(target_os = "linux")]
const OSC52_TARGETS: &[&str] = &["c", "p"];
#[cfg(not(target_os = "linux"))]
const OSC52_TARGETS: &[&str] = &["c"];

/// Write `text` to the system clipboard; what came of it, for the person.
pub(super) fn copy(text: &str) -> String {
    copy_with(text, TOOLS)
}

/// Copies a selection as clean literal text and, where supported, as styled HTML. OSC 52 reaches
/// terminals over SSH and those whose clipboard is not on this machine.
pub(super) fn copy_selection(plain: &str, html: Option<&str>) -> String {
    let sent = emit_osc52(&osc52(plain));
    copy_selection_with(plain, html, TOOLS, HTML_TOOL, sent)
}

fn copy_selection_with(
    plain: &str,
    html: Option<&str>,
    tools: &[&[&str]],
    html_tool: Option<HtmlTool<'_>>,
    sent: bool,
) -> String {
    let plain_ok = took(plain, tools);
    let rich_ok = html.is_some_and(|marked| copy_html(marked, html_tool));
    if plain_ok || rich_ok || sent {
        let count = plain.chars().count();
        return format!("Copied the selection ({count} characters).\n");
    }
    let names = tools
        .iter()
        .filter_map(|tool| tool.first().copied())
        .collect::<Vec<_>>()
        .join(", ");
    format!("No clipboard tool here ({names}); OSC 52 was not accepted.\n")
}

fn copy_html(html: &str, tool: Option<HtmlTool<'_>>) -> bool {
    let Some(tool) = tool else {
        return false;
    };
    let mut command = Command::new(tool.name);
    command.args(tool.args);
    if tool.stdin {
        exits_within(command, html.as_bytes().to_vec(), WAIT)
    } else {
        command.arg(html);
        exits_within(command, vec![], WAIT)
    }
}

/// The OSC 52 sequences for `text`, wrapped in tmux DCS when inside tmux.
pub(super) fn osc52(text: &str) -> String {
    osc52_with(text, std::env::var_os("TMUX").is_some())
}

fn osc52_with(text: &str, tmux: bool) -> String {
    let encoded = base64(text.as_bytes());
    let mut out = String::new();
    for target in OSC52_TARGETS {
        if tmux {
            out.push_str("\x1bPtmux;\x1b");
        }
        let _ = write!(
            &mut out,
            "\x1b]52;{target};{encoded}\x07{}",
            if tmux { "\x1b\\" } else { "" }
        );
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = u32::from_be_bytes([
            0,
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ]);
        out.push(char::from(ALPHABET[((n >> 18) & 63) as usize]));
        out.push(char::from(ALPHABET[((n >> 12) & 63) as usize]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[((n >> 6) & 63) as usize])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[(n & 63) as usize])
        } else {
            '='
        });
    }
    out
}

fn emit_osc52(seq: &str) -> bool {
    #[cfg(unix)]
    {
        if let Ok(mut tty) = std::fs::OpenOptions::new().write(true).open("/dev/tty")
            && tty.write_all(seq.as_bytes()).is_ok()
        {
            return true;
        }
        let mut out = std::io::stdout();
        out.write_all(seq.as_bytes()).is_ok() && out.flush().is_ok()
    }
    #[cfg(windows)]
    {
        let mut out = std::io::stdout();
        out.write_all(seq.as_bytes()).is_ok() && out.flush().is_ok()
    }
}

fn took(text: &str, tools: &[&[&str]]) -> bool {
    tools.iter().any(|args| {
        let Some((name, args)) = args.split_first() else {
            return false;
        };
        let mut command = Command::new(name);
        command.args(args);
        exits_within(command, text.as_bytes().to_vec(), WAIT)
    })
}

/// `text` given to the first of `tools` that takes it.
fn copy_with(text: &str, tools: &[&[&str]]) -> String {
    if took(text, tools) {
        let count = text.chars().count();
        return format!("Copied the last answer ({count} characters).\n");
    }
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool.first().copied())
        .collect();
    format!("No clipboard tool here ({}).\n", names.join(", "))
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
