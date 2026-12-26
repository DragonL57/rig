//! Live session transcript, printed in the classic mini-swe-agent console
//! style: a rule line and a `rig (step N, $cost):` header per assistant step,
//! then one `Observation:` block per executed action. Bash blocks label their
//! source command, output, and return code with human-readable tags. Every
//! untrusted string is redacted here through the caller-supplied `Model::redact` closure and
//! sanitized before it reaches the terminal, so command output cannot inject
//! escape sequences.

use crate::message::{Action, ActionKind, EnvOutput, Message, ObservationDetail};
use crate::model::{truncate_head, OFFLOAD_THRESHOLD_BYTES};
use crate::subagent::Notification;

const FALLBACK_RULE_WIDTH: usize = 80;
pub(crate) const ASSISTANT: &str = "\x1b[31m";
pub(crate) const ASSISTANT_BOLD: &str = "\x1b[1;31m";
pub(crate) const SECTION: &str = "\x1b[1;32m";
pub(crate) const SEPARATOR: &str = "\x1b[92m";
pub(crate) const PROMPT: &str = "\x1b[1;33m";
pub(crate) const RESET: &str = "\x1b[0m";

pub(crate) fn paint(color: bool, code: &str, text: &str) -> String {
    if color {
        format!("{code}{text}{RESET}")
    } else {
        text.to_string()
    }
}

pub(crate) fn rule_text(width: usize, color: bool) -> String {
    let rule = if color {
        "\u{2500}".repeat(width)
    } else {
        "-".repeat(width)
    };
    paint(color, SEPARATOR, &rule)
}

/// Render control bytes harmless for terminal display: ESC becomes the
/// visible marker `^[`, other C0 controls, DEL, and C1 are dropped, and
/// `\n`/`\t` are kept.
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' | '\t' => out.push(ch),
            '\x1b' => out.push_str("^["),
            c if (c as u32) < 0x20 || c as u32 == 0x7f || (0x80..=0x9f).contains(&(c as u32)) => {}
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn terminal_width() -> usize {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCGWINSZ only writes into the provided winsize struct.
    let rc = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    if rc == 0 && size.ws_col > 0 {
        size.ws_col as usize
    } else {
        FALLBACK_RULE_WIDTH
    }
}

fn push_line(out: &mut String, text: &str) {
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
}

pub struct Transcript {
    color: bool,
    // None probes the terminal width at every step so a mid-session resize
    // stays correct; tests pin a fixed width through with_width.
    rule_width: Option<usize>,
}

fn action_line(action: &Action, redact: &dyn Fn(&str) -> String) -> String {
    match &action.kind {
        ActionKind::Bash { command } => format!("$ {}", sanitize(&redact(command))),
        ActionKind::Agent(request) => format!(
            "Agent({}) {}",
            sanitize(&redact(&request.subagent_type)),
            sanitize(&redact(&request.description))
        ),
        ActionKind::GetSubagentResult(request) => {
            format!("get_subagent_result({})", sanitize(&redact(&request.agent_id)))
        }
        ActionKind::SteerSubagent(request) => {
            format!("steer_subagent({})", sanitize(&redact(&request.agent_id)))
        }
    }
}

/// Cap the redacted output before sanitizing it for the terminal. None means
/// the capped head was empty; Some can hold an empty sanitized string.
fn output_head(output: &EnvOutput, redact: &dyn Fn(&str) -> String) -> (Option<String>, usize) {
    let redacted = redact(&output.output);
    let (head, elided_chars) = truncate_head(&redacted, OFFLOAD_THRESHOLD_BYTES);
    let head = if head.is_empty() { None } else { Some(sanitize(head)) };
    (head, elided_chars)
}

fn push_output_metadata(
    out: &mut String,
    output: &EnvOutput,
    elided_chars: usize,
    redact: &dyn Fn(&str) -> String,
) {
    if elided_chars > 0 {
        out.push_str(&format!("[... {elided_chars} chars elided]\n"));
    }
    if let Some(path) = &output.offload_path {
        out.push_str(&format!("[full output: {}]\n", sanitize(&redact(path))));
    }
}

fn push_exception_note(out: &mut String, exception_info: &str, redact: &dyn Fn(&str) -> String) {
    if !exception_info.is_empty() {
        out.push_str(&format!("[exception: {}]\n", sanitize(&redact(exception_info))));
    }
}

fn tagged_bash_text(
    command: &str,
    output: &EnvOutput,
    returncode: i32,
    exception_info: &str,
    redact: &dyn Fn(&str) -> String,
) -> String {
    let (head, elided_chars) = output_head(output, redact);
    let mut out = String::from("<command>\n");
    push_line(&mut out, &sanitize(&redact(command)));
    out.push_str("</command>\n<output>\n");
    if let Some(head) = head {
        push_line(&mut out, &head);
    }
    out.push_str("</output>\n");
    push_output_metadata(&mut out, output, elided_chars, redact);
    out.push_str(&format!("<returncode>{returncode}</returncode>\n"));
    push_exception_note(&mut out, exception_info, redact);
    out
}

fn legacy_body_text(output: &EnvOutput, redact: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let (head, elided_chars) = output_head(output, redact);
    if let Some(head) = head {
        push_line(&mut out, &head);
    }
    push_output_metadata(&mut out, output, elided_chars, redact);
    match &output.detail {
        ObservationDetail::Bash {
            returncode,
            exception_info,
        } => {
            if *returncode != 0 {
                out.push_str(&format!("[exit code: {returncode}]\n"));
            }
            push_exception_note(&mut out, exception_info, redact);
        }
        ObservationDetail::Subagent(_) => {}
        ObservationDetail::Skipped { tool, reason } => {
            out.push_str(&format!(
                "{} skipped: {}\n",
                sanitize(&redact(tool)),
                sanitize(&redact(reason))
            ));
        }
    }
    out
}

fn body_text(action: Option<&Action>, output: &EnvOutput, redact: &dyn Fn(&str) -> String) -> String {
    match (action.map(|action| &action.kind), &output.detail) {
        (
            Some(ActionKind::Bash { command }),
            ObservationDetail::Bash {
                returncode,
                exception_info,
            },
        ) => tagged_bash_text(command, output, *returncode, exception_info, redact),
        _ => legacy_body_text(output, redact),
    }
}

impl Transcript {
    pub fn new(color: bool) -> Self {
        Transcript {
            color,
            rule_width: None,
        }
    }

    #[cfg(test)]
    fn with_width(color: bool, rule_width: usize) -> Self {
        Transcript {
            color,
            rule_width: Some(rule_width),
        }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        paint(self.color, code, text)
    }

    pub fn step_text(
        &self,
        step: u32,
        cost_usd: f64,
        message: &Message,
        actions: &[Action],
        redact: &dyn Fn(&str) -> String,
    ) -> String {
        let mut out = String::from("\n");
        let width = self.rule_width.unwrap_or_else(terminal_width);
        out.push_str(&rule_text(width, self.color));
        out.push('\n');
        out.push_str(&self.paint(ASSISTANT_BOLD, "rig"));
        out.push_str(&self.paint(ASSISTANT, " (step "));
        out.push_str(&self.paint(ASSISTANT_BOLD, &step.to_string()));
        out.push_str(&self.paint(ASSISTANT, ", "));
        out.push_str(&self.paint(ASSISTANT_BOLD, &format!("${cost_usd:.6}")));
        out.push_str(&self.paint(ASSISTANT, "):"));
        out.push('\n');
        let mut has_prose = false;
        if let Some(content) = &message.content {
            let content = sanitize(&redact(content));
            if !content.trim().is_empty() {
                push_line(&mut out, &content);
                has_prose = true;
            }
        }
        if has_prose && !actions.is_empty() {
            out.push('\n');
        }
        for action in actions {
            push_line(&mut out, &action_line(action, redact));
        }
        out
    }

    pub fn observation_text(
        &self,
        action: Option<&Action>,
        output: &EnvOutput,
        redact: &dyn Fn(&str) -> String,
    ) -> String {
        let mut out = String::from("\n");
        out.push_str(&self.paint(SECTION, "Observation"));
        out.push_str(":\n");
        out.push_str(&body_text(action, output, redact));
        out
    }

    pub fn background_text(
        &self,
        notifications: &[Notification],
        redact: &dyn Fn(&str) -> String,
    ) -> String {
        let mut out = String::from("\n");
        out.push_str(&self.paint(SECTION, "Background"));
        out.push_str(":\n");
        for notification in notifications {
            let name = notification.name.as_deref().unwrap_or("-");
            let redacted = redact(&notification.submission);
            let (head, elided_chars) = truncate_head(&redacted, OFFLOAD_THRESHOLD_BYTES);
            // One line per notification: flatten newlines in the summary head.
            let head = sanitize(head).replace('\n', " ");
            let mut line = format!(
                "- {} ({}, {}) exit_status={} steps={} cost_usd={:.6} result: {}",
                sanitize(&redact(&notification.agent_id)),
                sanitize(&redact(name)),
                sanitize(&redact(&notification.role)),
                sanitize(&redact(&notification.exit_status)),
                notification.total_steps,
                notification.total_cost_usd,
                head
            );
            if elided_chars > 0 {
                line.push_str(&format!(" [... {elided_chars} chars elided]"));
            }
            push_line(&mut out, &line);
        }
        out
    }

    pub fn format_error_text(&self, content: &str, redact: &dyn Fn(&str) -> String) -> String {
        let mut out = String::from("\n");
        push_line(&mut out, &sanitize(&redact(content)));
        out
    }

    pub fn print_step(
        &self,
        step: u32,
        cost_usd: f64,
        message: &Message,
        actions: &[Action],
        redact: &dyn Fn(&str) -> String,
    ) {
        print!("{}", self.step_text(step, cost_usd, message, actions, redact));
    }

    /// Print each output with the action at the same index, matching the model view.
    pub fn print_observations(
        &self,
        actions: &[Action],
        outputs: &[EnvOutput],
        redact: &dyn Fn(&str) -> String,
    ) {
        for (index, output) in outputs.iter().enumerate() {
            print!("{}", self.observation_text(actions.get(index), output, redact));
        }
    }

    pub fn print_background(&self, notifications: &[Notification], redact: &dyn Fn(&str) -> String) {
        print!("{}", self.background_text(notifications, redact));
    }

    pub fn print_format_error(&self, content: &str, redact: &dyn Fn(&str) -> String) {
        print!("{}", self.format_error_text(content, redact));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Action, AgentRequest, GetSubagentResultRequest, SteerSubagentRequest};

    fn identity(text: &str) -> String {
        text.to_string()
    }

    fn bash(command: &str) -> Action {
        Action {
            tool_call_id: None,
            kind: ActionKind::Bash {
                command: command.to_string(),
            },
        }
    }

    fn agent_action(description: &str, subagent_type: &str) -> Action {
        Action {
            tool_call_id: None,
            kind: ActionKind::Agent(AgentRequest {
                prompt: "p".to_string(),
                description: description.to_string(),
                subagent_type: subagent_type.to_string(),
                name: None,
                model: None,
                max_turns: None,
                run_in_background: true,
                resume: None,
                inherit_context: false,
            }),
        }
    }

    fn get_action(agent_id: &str) -> Action {
        Action {
            tool_call_id: None,
            kind: ActionKind::GetSubagentResult(GetSubagentResultRequest {
                agent_id: agent_id.to_string(),
                wait: false,
                verbose: false,
            }),
        }
    }

    fn steer_action(agent_id: &str) -> Action {
        Action {
            tool_call_id: None,
            kind: ActionKind::SteerSubagent(SteerSubagentRequest {
                agent_id: agent_id.to_string(),
                message: "m".to_string(),
            }),
        }
    }

    fn bash_output(output: &str, returncode: i32) -> EnvOutput {
        EnvOutput {
            output: output.to_string(),
            offload_path: None,
            detail: ObservationDetail::Bash {
                returncode,
                exception_info: String::new(),
            },
        }
    }

    fn notification(submission: &str, cost_usd: f64) -> Notification {
        Notification {
            agent_id: "implementer-1".to_string(),
            name: Some("writer".to_string()),
            role: "implementer".to_string(),
            exit_status: "Submitted".to_string(),
            submission: submission.to_string(),
            total_steps: 3,
            total_cost_usd: cost_usd,
            trajectory: None,
        }
    }

    #[test]
    fn step_header_plain_and_colored() {
        let message = Message {
            role: "assistant".to_string(),
            content: Some("thinking".to_string()),
            ..Message::default()
        };
        let actions = vec![bash("echo hi")];
        let plain = Transcript::with_width(false, 80).step_text(1, 0.001313, &message, &actions, &identity);
        assert!(plain.starts_with(&format!("\n{}", "-".repeat(80))), "rule first: {plain:?}");
        assert!(plain.contains("rig (step 1, $0.001313):"), "header: {plain:?}");
        assert!(plain.contains("thinking\n\n$ echo hi"), "prose and action stay separate: {plain:?}");
        assert!(!plain.contains('\x1b'), "plain carries no escape: {plain:?}");
        let colored =
            Transcript::with_width(true, 80).step_text(1, 0.001313, &message, &actions, &identity);
        let header = concat!(
            "\x1b[1;31mrig\x1b[0m",
            "\x1b[31m (step \x1b[0m",
            "\x1b[1;31m1\x1b[0m",
            "\x1b[31m, \x1b[0m",
            "\x1b[1;31m$0.001313\x1b[0m",
            "\x1b[31m):\x1b[0m"
        );
        assert!(colored.contains(header), "partial bold-red header: {colored:?}");
        let rule = format!("\x1b[92m{}\x1b[0m", "\u{2500}".repeat(80));
        assert!(colored.starts_with(&format!("\n{rule}\n")), "bright-green Unicode rule: {colored:?}");
    }

    #[test]
    fn step_text_full_string_pins_the_line_order() {
        let message = Message {
            role: "assistant".to_string(),
            content: Some("thinking".to_string()),
            ..Message::default()
        };
        let text = Transcript::with_width(false, 10).step_text(1, 0.5, &message, &[bash("echo hi")], &identity);
        let expected = format!("\n{}\nrig (step 1, $0.500000):\nthinking\n\n$ echo hi\n", "-".repeat(10));
        assert_eq!(text, expected, "exact block: {text:?}");
    }

    #[test]
    fn step_text_separation_pins_prose_only_and_actions_only() {
        let transcript = Transcript::with_width(false, 10);
        let prose = Message {
            role: "assistant".to_string(),
            content: Some("thinking".to_string()),
            ..Message::default()
        };
        let prose_only = transcript.step_text(1, 0.5, &prose, &[], &identity);
        let prose_expected = format!("\n{}\nrig (step 1, $0.500000):\nthinking\n", "-".repeat(10));
        assert_eq!(prose_only, prose_expected, "prose-only block: {prose_only:?}");

        let actions_only = transcript.step_text(2, 0.0, &Message::default(), &[bash("echo hi")], &identity);
        let actions_expected = format!("\n{}\nrig (step 2, $0.000000):\n$ echo hi\n", "-".repeat(10));
        assert_eq!(actions_only, actions_expected, "actions-only block: {actions_only:?}");
    }

    #[test]
    fn action_lines_render_each_tool_kind() {
        let message = Message::default();
        let actions = vec![
            agent_action("desc", "implementer"),
            get_action("a1"),
            steer_action("a1"),
        ];
        let text = Transcript::with_width(false, 80).step_text(2, 0.0, &message, &actions, &identity);
        assert!(text.contains("Agent(implementer) desc"), "agent line: {text:?}");
        assert!(text.contains("get_subagent_result(a1)"), "get line: {text:?}");
        assert!(text.contains("steer_subagent(a1)"), "steer line: {text:?}");
    }

    #[test]
    fn observation_tags_command_output_and_returncode() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("printf 'out\\n'");
        let ok = transcript.observation_text(Some(&action), &bash_output("out\n", 0), &identity);
        let expected = "\nObservation:\n<command>\nprintf 'out\\n'\n</command>\n<output>\nout\n</output>\n<returncode>0</returncode>\n";
        assert_eq!(ok, expected, "exact tagged block: {ok:?}");
        assert!(!ok.contains("[exit code:"), "old exit note is replaced: {ok:?}");

        let failed_action = bash("exit 3");
        let failed = transcript.observation_text(Some(&failed_action), &bash_output("", 3), &identity);
        assert_eq!(
            failed,
            "\nObservation:\n<command>\nexit 3\n</command>\n<output>\n</output>\n<returncode>3</returncode>\n",
            "empty output and nonzero return code: {failed:?}"
        );

        let negative_action = bash("false");
        let negative = transcript.observation_text(Some(&negative_action), &bash_output("", -1), &identity);
        assert_eq!(
            negative,
            "\nObservation:\n<command>\nfalse\n</command>\n<output>\n</output>\n<returncode>-1</returncode>\n",
            "negative return code: {negative:?}"
        );
    }

    #[test]
    fn observation_tags_multiline_and_missing_trailing_newline() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("printf 'a\\nb'");
        let expected = "\nObservation:\n<command>\nprintf 'a\\nb'\n</command>\n<output>\na\nb\n</output>\n<returncode>0</returncode>\n";
        let multiline = transcript.observation_text(Some(&action), &bash_output("a\nb\n", 0), &identity);
        assert_eq!(multiline, expected, "multiline body: {multiline:?}");
        let no_trailing_newline = transcript.observation_text(Some(&action), &bash_output("a\nb", 0), &identity);
        assert_eq!(no_trailing_newline, expected, "closing tag starts on a fresh line: {no_trailing_newline:?}");
    }

    #[test]
    fn observation_color_paints_label_and_leaves_colon_and_body_plain() {
        let transcript = Transcript::with_width(true, 80);
        let action = bash("echo hi");
        let mut output = bash_output("hi\n", 1);
        if let ObservationDetail::Bash { exception_info, .. } = &mut output.detail {
            *exception_info = "boom".to_string();
        }
        let text = transcript.observation_text(Some(&action), &output, &identity);
        let expected = "\n\x1b[1;32mObservation\x1b[0m:\n<command>\necho hi\n</command>\n<output>\nhi\n</output>\n<returncode>1</returncode>\n[exception: boom]\n";
        assert_eq!(text, expected, "only the label carries ANSI color: {text:?}");
    }

    #[test]
    fn observation_elides_at_the_head_cap_with_offload_path() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("large");
        let mut output = bash_output(&"x".repeat(10_500), 0);
        output.offload_path = Some("/tmp/out.txt".to_string());
        let text = transcript.observation_text(Some(&action), &output, &identity);
        assert!(text.contains(&"x".repeat(10_000)), "head kept: length {}", text.len());
        assert!(!text.contains(&"x".repeat(10_001)), "head excludes the elided suffix");
        assert!(
            text.contains("</output>\n[... 500 chars elided]\n[full output: /tmp/out.txt]\n<returncode>0</returncode>\n"),
            "metadata stays outside output in order: {text:?}"
        );
    }

    #[test]
    fn observation_cap_boundary_exactly_at_the_limit() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("cap");
        let output = bash_output(&"x".repeat(10_000), 0);
        let text = transcript.observation_text(Some(&action), &output, &identity);
        assert!(!text.contains("chars elided"), "exactly at the cap shows no note: {text:?}");
        assert!(text.contains(&"x".repeat(10_000)), "full head kept: length {}", text.len());
    }

    #[test]
    fn observation_cap_retreats_to_a_char_boundary() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("cap");
        let mut raw = "x".repeat(9_999);
        raw.push('\u{e9}');
        raw.push_str("tail");
        let text = transcript.observation_text(Some(&action), &bash_output(&raw, 0), &identity);
        assert!(text.contains(&"x".repeat(9_999)), "head retreats to the boundary: length {}", text.len());
        assert!(!text.contains('\u{e9}'), "straddling char stays out of the head: {text:?}");
        assert!(text.contains("[... 5 chars elided]"), "elided count is chars: {text:?}");
    }

    #[test]
    fn observation_cap_precedes_control_byte_sanitizing() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("boundary");
        let mut raw = "x".repeat(9_999);
        raw.push('\x1b');
        raw.push_str("tail");
        let text = transcript.observation_text(Some(&action), &bash_output(&raw, 0), &identity);
        let expected = format!(
            "\nObservation:\n<command>\nboundary\n</command>\n<output>\n{}^[\n</output>\n[... 4 chars elided]\n<returncode>0</returncode>\n",
            "x".repeat(9_999)
        );
        assert_eq!(text, expected, "cap runs before ESC sanitizing: {text:?}");
    }

    #[test]
    fn observation_notes_cover_exception_and_skipped() {
        let transcript = Transcript::with_width(false, 80);
        let action = bash("boom");
        let mut output = bash_output("body\n", 0);
        if let ObservationDetail::Bash { exception_info, .. } = &mut output.detail {
            *exception_info = "boom".to_string();
        }
        let text = transcript.observation_text(Some(&action), &output, &identity);
        assert!(
            text.contains("</output>\n<returncode>0</returncode>\n[exception: boom]\n"),
            "exception follows return code outside output: {text:?}"
        );

        let skipped_bash = EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Skipped {
                tool: "bash".to_string(),
                reason: "submit deferred".to_string(),
            },
        };
        let skipped_action = bash("echo later");
        let skipped_text = transcript.observation_text(Some(&skipped_action), &skipped_bash, &identity);
        assert!(skipped_text.contains("bash skipped: submit deferred"), "skipped line: {skipped_text:?}");
        for tag in ["<command>", "<output>", "<returncode>"] {
            assert!(!skipped_text.contains(tag), "skipped bash stays untagged: {skipped_text:?}");
        }

        let skipped_agent = EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Skipped {
                tool: "Agent".to_string(),
                reason: "submit deferred".to_string(),
            },
        };
        let agent = agent_action("desc", "implementer");
        let agent_text = transcript.observation_text(Some(&agent), &skipped_agent, &identity);
        assert!(agent_text.contains("Agent skipped: submit deferred"), "agent skipped line: {agent_text:?}");
    }

    #[test]
    fn observation_falls_back_when_the_action_does_not_match_bash_detail() {
        let transcript = Transcript::with_width(false, 80);
        let output = bash_output("plain\n", 2);
        let missing = transcript.observation_text(None, &output, &identity);
        let wrong_action = agent_action("desc", "implementer");
        let wrong = transcript.observation_text(Some(&wrong_action), &output, &identity);
        assert_eq!(missing, wrong, "both fallbacks use the legacy renderer");
        assert!(!missing.contains("<command>"), "no empty command label: {missing:?}");
        assert!(missing.contains("[exit code: 2]"), "legacy note remains: {missing:?}");
    }

    #[test]
    fn legacy_observation_preserves_zero_exception_and_cap_notes() {
        let transcript = Transcript::with_width(false, 80);
        let zero = transcript.observation_text(None, &bash_output("out\n", 0), &identity);
        assert_eq!(zero, "\nObservation:\nout\n", "legacy zero exit has no note: {zero:?}");

        let mut exception = bash_output("body\n", 0);
        if let ObservationDetail::Bash { exception_info, .. } = &mut exception.detail {
            *exception_info = "boom".to_string();
        }
        let exception_text = transcript.observation_text(None, &exception, &identity);
        assert_eq!(exception_text, "\nObservation:\nbody\n[exception: boom]\n", "legacy exception remains: {exception_text:?}");

        let mut large = bash_output(&"x".repeat(10_500), 0);
        large.offload_path = Some("/tmp/out.txt".to_string());
        let large_text = transcript.observation_text(None, &large, &identity);
        assert!(large_text.contains(&"x".repeat(10_000)), "legacy head remains capped");
        assert!(!large_text.contains(&"x".repeat(10_001)), "legacy head excludes the elided suffix");
        assert!(
            large_text.ends_with("[... 500 chars elided]\n[full output: /tmp/out.txt]\n"),
            "legacy metadata remains in order: {large_text:?}"
        );
        assert!(!large_text.contains("<returncode>"), "legacy path stays untagged: {large_text:?}");
    }

    #[test]
    fn sanitize_renders_esc_and_drops_other_controls() {
        assert_eq!(sanitize("a\x1b[2Jb\x07c\u{85}d\x7fe\r\n\t"), "a^[[2Jbcde\n\t");
        assert_eq!(sanitize("plain text\n"), "plain text\n");
    }

    #[test]
    fn every_text_method_redacts_through_the_given_closure() {
        let redact = |text: &str| text.replace("secret", "<redacted>");
        let transcript = Transcript::with_width(false, 80);
        let message = Message {
            role: "assistant".to_string(),
            content: Some("using secret".to_string()),
            ..Message::default()
        };
        let actions = vec![
            bash("cat secret"),
            agent_action("desc secret", "secret-type"),
            get_action("secret-id"),
            steer_action("secret-id"),
        ];
        let step = transcript.step_text(1, 0.0, &message, &actions, &redact);
        let mut bash_out = bash_output("body secret", 1);
        bash_out.offload_path = Some("/tmp/secret-path".to_string());
        if let ObservationDetail::Bash { exception_info, .. } = &mut bash_out.detail {
            *exception_info = "exc secret".to_string();
        }
        let observation_action = bash("cat secret\u{1b}[2J");
        let observation = transcript.observation_text(Some(&observation_action), &bash_out, &redact);
        let skipped = EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Skipped {
                tool: "secret-tool".to_string(),
                reason: "reason secret".to_string(),
            },
        };
        let skipped_text = transcript.observation_text(None, &skipped, &redact);
        let mut note = notification("sub secret", 0.0);
        note.agent_id = "secret-agent".to_string();
        note.name = Some("secret-name".to_string());
        note.role = "secret-role".to_string();
        note.exit_status = "secret-status".to_string();
        let background = transcript.background_text(&[note], &redact);
        let format_error = transcript.format_error_text("error secret", &redact);
        for (name, text) in [
            ("step", &step),
            ("observation", &observation),
            ("skipped", &skipped_text),
            ("background", &background),
            ("format_error", &format_error),
        ] {
            assert!(!text.contains("secret"), "{name} leaks the raw marker: {text:?}");
            assert!(text.contains("<redacted>"), "{name} applies redaction: {text:?}");
        }
        assert!(
            observation.contains("<command>\ncat <redacted>^[[2J\n</command>"),
            "source command is redacted and sanitized: {observation:?}"
        );
        assert!(!observation.contains('\x1b'), "source command has no raw escape: {observation:?}");
    }

    #[test]
    fn background_text_formats_notifications_without_model_hints() {
        let text = Transcript::with_width(false, 80).background_text(&[notification("done", 0.01)], &identity);
        assert!(text.contains("Background:"), "header: {text:?}");
        assert!(text.contains("implementer-1 (writer, implementer)"), "line: {text:?}");
        assert!(text.contains("exit_status=Submitted steps=3"), "stats: {text:?}");
        assert!(text.contains("cost_usd=0.010000"), "six-decimal cost: {text:?}");
        assert!(!text.contains("hint:"), "no model-facing hint: {text:?}");
        let colored = Transcript::with_width(true, 80).background_text(&[notification("done", 0.01)], &identity);
        assert!(colored.starts_with("\n\x1b[1;32mBackground\x1b[0m:\n"), "plain colon after green label: {colored:?}");
    }

    #[test]
    fn background_text_flattens_multiline_submissions_and_caps_them() {
        let multi = notification("line1\nline2", 0.0);
        let text = Transcript::with_width(false, 80).background_text(&[multi], &identity);
        assert!(text.contains("result: line1 line2"), "newlines flattened: {text:?}");
        assert_eq!(text.lines().count(), 3, "one line per notification plus header and blank: {text:?}");
        let big = notification(&"y".repeat(10_500), 0.0);
        let capped = Transcript::with_width(false, 80).background_text(&[big], &identity);
        assert!(capped.contains("[... 500 chars elided]"), "submission head cap: {capped:?}");
    }

    #[test]
    fn rule_width_uses_the_given_width() {
        let message = Message::default();
        let text = Transcript::with_width(false, 40).step_text(1, 0.0, &message, &[], &identity);
        assert!(text.starts_with(&format!("\n{}", "-".repeat(40))), "40-column rule: {text:?}");
    }
}
