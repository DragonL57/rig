use std::time::{Duration, Instant};

use super::{HtmlTool, copy_html, copy_selection_with, copy_with, osc52, osc52_with};

/// Known-answer base64 vectors for the OSC 52 payload, independent of the encoder.
const A_E_BASE64: &str = "YcOp";
const HI_BASE64: &str = "aGk=";

#[test]
fn osc52_encodes_utf8_in_a_bel_terminated_sequence() {
    let seq = osc52_with("aé", false);
    assert!(
        seq.contains(&format!("\x1b]52;c;{A_E_BASE64}\x07")),
        "{seq:?}"
    );
    assert!(osc52("aé").contains(&format!("\x1b]52;c;{A_E_BASE64}\x07")));
}

#[test]
fn osc52_wraps_every_sequence_in_tmux_dcs() {
    let seq = osc52_with("hi", true);
    assert!(seq.starts_with("\x1bPtmux;\x1b\x1b]52;"), "{seq:?}");
    assert!(seq.ends_with("\x1b\\"), "{seq:?}");
    let plain = osc52_with("hi", false);
    assert_eq!(
        seq.replace("\x1bPtmux;\x1b", "").replace("\x1b\\", ""),
        plain
    );
}

#[cfg(target_os = "linux")]
#[test]
fn osc52_sets_primary_selection_on_linux_too() {
    let seq = osc52("hi");
    assert!(
        seq.contains(&format!("\x1b]52;p;{HI_BASE64}\x07")),
        "{seq:?}"
    );
    assert!(osc52_with("hi", true).contains("\x1b]52;p;"), "{seq:?}");
}

#[cfg(not(target_os = "linux"))]
#[test]
fn osc52_sets_only_the_clipboard_off_linux() {
    let seq = osc52("hi");
    assert!(!seq.contains("\x1b]52;p;"), "{seq:?}");
}

#[test]
fn selection_copy_takes_html_when_a_tool_supports_it() {
    let dir = std::env::temp_dir().join(format!("rig-html-test-{}", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let path = dir.to_string_lossy().into_owned();
    let tool = HtmlTool {
        name: "sh",
        args: &["-c", "cat > \"$0\"", &path],
        stdin: true,
    };
    let said = copy_selection_with(
        "hello world",
        Some("<b>hello</b> world"),
        &[&["rig-no-such-tool"]],
        Some(tool),
        false,
    );
    let got = std::fs::read_to_string(&dir).unwrap_or_default();
    let _ = std::fs::remove_file(&dir);
    assert_eq!(got, "<b>hello</b> world");
    assert_eq!(said, "Copied the selection (11 characters).\n");
}

#[test]
fn selection_copy_passes_html_as_an_argument_when_the_tool_needs_it() {
    let dir = std::env::temp_dir().join(format!("rig-html-arg-test-{}", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let path = dir.to_string_lossy().into_owned();
    let tool = HtmlTool {
        name: "sh",
        args: &["-c", "printf %s \"$1\" > \"$0\"", &path],
        stdin: false,
    };
    let mut command = std::process::Command::new(tool.name);
    command.args(tool.args).arg("<i>hi</i>");
    assert!(copy_html("<i>hi</i>", Some(tool)));
    let got = std::fs::read_to_string(&dir).unwrap_or_default();
    let _ = std::fs::remove_file(&dir);
    assert_eq!(got, "<i>hi</i>");
}

#[test]
fn selection_copy_says_honestly_when_no_tool_and_no_osc52_took_it() {
    let said = copy_selection_with(
        "hello",
        Some("<b>hello</b>"),
        &[&["rig-no-such-tool"]],
        None,
        false,
    );
    assert!(said.contains("rig-no-such-tool"), "{said}");
    assert!(said.contains("OSC 52"), "{said}");
}

#[test]
fn a_tool_that_leaves_a_child_holding_its_output_has_copied_once_it_exits() {
    // xclip's shape: it takes the text, then a child of its own keeps serving the selection
    // with the output it inherited still open.
    let serving = ["sh", "-c", "cat >/dev/null; sleep 5 & exit 0"];
    let asked = Instant::now();
    let said = copy_with("hello", &[&serving]);
    assert_eq!(said, "Copied the last answer (5 characters).\n");
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "{:?}",
        asked.elapsed()
    );
}

#[test]
fn with_no_tool_the_person_is_told_the_tools_looked_for() {
    let said = copy_with("hello", &[&["rig-no-such-tool"], &["rig-nor-this-one"]]);
    assert_eq!(
        said,
        "No clipboard tool here (rig-no-such-tool, rig-nor-this-one).\n"
    );
}
