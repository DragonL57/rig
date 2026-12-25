//! Live session transcript, printed in the classic mini-swe-agent console
//! style: a rule line and a `rig (step N, $cost):` header per assistant step,
//! then one `Observation:` block per executed action. Every untrusted string
//! is redacted here through the caller-supplied `Model::redact` closure and
//! sanitized before it reaches the terminal, so command output cannot inject
//! escape sequences.

use crate::message::{Action, ActionKind, EnvOutput, Message, ObservationDetail};
use crate::model::{truncate_head, OFFLOAD_THRESHOLD_BYTES};
use crate::subagent::Notification;

const FALLBACK_RULE_WIDTH: usize = 80;
const RED_BOLD: &str = "\x1b[1;31m";
const GREEN_BOLD: &str = "\x1b[1;32m";
const RESET: &str = "\x1b[0m";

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

fn terminal_width() -> usize {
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

/// One head-capped body plus its elision, offload, exit-code, and exception
/// notes, each on its own line. The head cap applies to the redacted text,
/// the same call the model view makes, so the live head and elision count
/// match the trajectory exactly; sanitize runs on the head for printing only.
fn body_text(output: &EnvOutput, redact: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let redacted = redact(&output.output);
    let (head, elided_chars) = truncate_head(&redacted, OFFLOAD_THRESHOLD_BYTES);
    if !head.is_empty() {
        push_line(&mut out, &sanitize(head));
    }
    if elided_chars > 0 {
        out.push_str(&format!("[... {elided_chars} chars elided]\n"));
    }
    if let Some(path) = &output.offload_path {
        out.push_str(&format!("[full output: {}]\n", sanitize(&redact(path))));
    }
    match &output.detail {
        ObservationDetail::Bash {
            returncode,
            exception_info,
        } => {
            if *returncode != 0 {
                out.push_str(&format!("[exit code: {returncode}]\n"));
            }
            if !exception_info.is_empty() {
                out.push_str(&format!("[exception: {}]\n", sanitize(&redact(exception_info))));
            }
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
        if self.color {
            format!("{code}{text}{RESET}")
        } else {
            text.to_string()
        }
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
        out.push_str(&"-".repeat(width));
        out.push('\n');
        out.push_str(&self.paint(RED_BOLD, &format!("rig (step {step}, ${cost_usd:.6}):")));
        out.push('\n');
        if let Some(content) = &message.content {
            let content = sanitize(&redact(content));
            if !content.trim().is_empty() {
                push_line(&mut out, &content);
            }
        }
        for action in actions {
            push_line(&mut out, &action_line(action, redact));
        }
        out
    }

    pub fn observation_text(&self, output: &EnvOutput, redact: &dyn Fn(&str) -> String) -> String {
        let mut out = String::from("\n");
        out.push_str(&self.paint(GREEN_BOLD, "Observation:"));
        out.push('\n');
        out.push_str(&body_text(output, redact));
        out
    }

    pub fn background_text(
        &self,
        notifications: &[Notification],
        redact: &dyn Fn(&str) -> String,
    ) -> String {
        let mut out = String::from("\n");
        out.push_str(&self.paint(GREEN_BOLD, "Background:"));
        out.push('\n');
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

    pub fn print_observations(&self, outputs: &[EnvOutput], redact: &dyn Fn(&str) -> String) {
        for output in outputs {
            print!("{}", self.observation_text(output, redact));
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
        assert!(plain.contains("thinking"), "content: {plain:?}");
        assert!(plain.contains("$ echo hi"), "command line: {plain:?}");
        assert!(!plain.contains('\x1b'), "plain carries no escape: {plain:?}");
        let colored =
            Transcript::with_width(true, 80).step_text(1, 0.001313, &message, &actions, &identity);
        assert!(colored.contains("\x1b[1;31mrig (step 1, $0.001313):\x1b[0m"), "red header: {colored:?}");
    }

    #[test]
    fn step_text_full_string_pins_the_line_order() {
        let message = Message {
            role: "assistant".to_string(),
            content: Some("thinking".to_string()),
            ..Message::default()
        };
        let text = Transcript::with_width(false, 10).step_text(1, 0.5, &message, &[bash("echo hi")], &identity);
        let expected = format!("\n{}\nrig (step 1, $0.500000):\nthinking\n$ echo hi\n", "-".repeat(10));
        assert_eq!(text, expected, "exact block: {text:?}");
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
    fn observation_shows_exit_code_only_when_nonzero() {
        let transcript = Transcript::with_width(false, 80);
        let ok = transcript.observation_text(&bash_output("out\n", 0), &identity);
        assert!(!ok.contains("[exit code:"), "zero exit shows no line: {ok:?}");
        assert!(ok.contains("Observation:"), "header: {ok:?}");
        assert!(ok.contains("out"), "body: {ok:?}");
        let failed = transcript.observation_text(&bash_output("", 3), &identity);
        assert!(failed.contains("[exit code: 3]"), "nonzero exit shown: {failed:?}");
    }

    #[test]
    fn observation_elides_at_the_head_cap_with_offload_path() {
        let mut output = bash_output(&"x".repeat(10_500), 0);
        output.offload_path = Some("/tmp/out.txt".to_string());
        let text = Transcript::with_width(false, 80).observation_text(&output, &identity);
        assert!(text.contains(&"x".repeat(10_000)), "head kept: length {}", text.len());
        assert!(text.contains("[... 500 chars elided]"), "elision note: {text:?}");
        assert!(text.contains("[full output: /tmp/out.txt]"), "offload path: {text:?}");
    }

    #[test]
    fn observation_cap_boundary_exactly_at_the_limit() {
        let output = bash_output(&"x".repeat(10_000), 0);
        let text = Transcript::with_width(false, 80).observation_text(&output, &identity);
        assert!(!text.contains("chars elided"), "exactly at the cap shows no note: {text:?}");
        assert!(text.contains(&"x".repeat(10_000)), "full head kept: length {}", text.len());
    }

    #[test]
    fn observation_cap_retreats_to_a_char_boundary() {
        let mut raw = "x".repeat(9_999);
        raw.push('\u{e9}');
        raw.push_str("tail");
        let text = Transcript::with_width(false, 80).observation_text(&bash_output(&raw, 0), &identity);
        assert!(text.contains(&"x".repeat(9_999)), "head retreats to the boundary: length {}", text.len());
        assert!(!text.contains('\u{e9}'), "straddling char stays out of the head: {text:?}");
        assert!(text.contains("[... 5 chars elided]"), "elided count is chars: {text:?}");
    }

    #[test]
    fn observation_notes_cover_exception_and_skipped() {
        let transcript = Transcript::with_width(false, 80);
        let mut output = bash_output("body\n", 0);
        if let ObservationDetail::Bash { exception_info, .. } = &mut output.detail {
            *exception_info = "boom".to_string();
        }
        let text = transcript.observation_text(&output, &identity);
        assert!(text.contains("[exception: boom]"), "exception note: {text:?}");
        let skipped = EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Skipped {
                tool: "Agent".to_string(),
                reason: "submit deferred".to_string(),
            },
        };
        let skipped_text = transcript.observation_text(&skipped, &identity);
        assert!(skipped_text.contains("Agent skipped: submit deferred"), "skipped line: {skipped_text:?}");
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
        let observation = transcript.observation_text(&bash_out, &redact);
        let skipped = EnvOutput {
            output: String::new(),
            offload_path: None,
            detail: ObservationDetail::Skipped {
                tool: "secret-tool".to_string(),
                reason: "reason secret".to_string(),
            },
        };
        let skipped_text = transcript.observation_text(&skipped, &redact);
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
    }

    #[test]
    fn background_text_formats_notifications_without_model_hints() {
        let text = Transcript::with_width(false, 80).background_text(&[notification("done", 0.01)], &identity);
        assert!(text.contains("Background:"), "header: {text:?}");
        assert!(text.contains("implementer-1 (writer, implementer)"), "line: {text:?}");
        assert!(text.contains("exit_status=Submitted steps=3"), "stats: {text:?}");
        assert!(text.contains("cost_usd=0.010000"), "six-decimal cost: {text:?}");
        assert!(!text.contains("hint:"), "no model-facing hint: {text:?}");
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
