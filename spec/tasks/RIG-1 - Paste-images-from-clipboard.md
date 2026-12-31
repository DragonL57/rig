---
id: RIG-1
title: Paste images from clipboard
status: Done
created_date: 2026-12-31T08:06:47Z
updated_date: 2026-12-31T09:30:00Z
---

## Description
Rig already stores attached pictures under `~/.rig/pasted`, shows `[image: <name>]` in the composer, and sends them inline to the model through `Message::Image`. Upstream pi takes a different route: it saves `pi-clipboard-<uuid>.<ext>` in the temp directory, inserts the path in the prompt, and lets the `read` tool attach the image; PR #857 to inline images was closed without merging. Research on Mistral Vibe, Claude Code, Codex CLI and OpenCode confirms that Wayland `wl-paste` plus X11 `xclip` is the standard Linux clipboard path. The remaining gap is Linux Ctrl+V image capture in `apps/tui/src/attach/unix.rs`, so this change adds that backend under L1-INPUT and L2-STORAGE while keeping the existing inline delivery under L3-CONTEXT.

## Acceptance Criteria
- [x] #1 Ctrl+V on Wayland and X11 saves a clipboard picture under `~/.rig/pasted` and attaches it inline to the next message; check: `cargo test -p tui attach::os:: && cargo test -p rig-cli --test all suite::tui::attach`
- [x] #2 The spec task code is derived from each project's name (up to four ASCII alphanumeric characters, uppercased: `RIG-<n>` here, `MYCO-<n>` in `my-cool-app`), with no hardcoded `TASK-<n>` or `RIG-<n>` left in rig's code; check: `cargo test -p server spec::`
- [x] #3 The binary's `spec init` and `spec validate` agree on the `RIG-1` layout; check: `cargo test -p rig-cli --test all suite::everywhere`

## Touched rules
- L1-INPUT
- L2-STORAGE
- L3-CONTEXT
- L4-ARCH
- L5-TEST

Changing a rule's meaning, adding a layer or breaking a contract requires a decision file under
`spec/decisions/` and an edit to `spec/ARCHITECTURE.md` before the code changes.

## Evidence
- `rg -n "pasted_dir" apps/tui/src/attach.rs`: `~/.rig/pasted` is rig's storage folder for attached pictures.
- `rg -n "checked by|Checked by" spec/ARCHITECTURE.md`: rules L1-INPUT through L5-TEST each have a check command.
- `cargo test -p rig-cli --test all suite::tui::attach`: 1 passed; Ctrl+V showed `[image: pasted-1798706744613.png]` and the model received an inline `data:image/` part.
- `scripts/gallery attach`: 1 passed; `target/rig-gallery/attach/01-pasted-picture.txt` and `02-sent-inline.txt` show the composer before and after sending.

## Final Summary
Research compared pi, Mistral Vibe, Claude Code, Codex CLI and OpenCode with rig's existing image path. Rig keeps pasted pictures in `~/.rig/pasted` and sends them inline to the model, which goes beyond upstream pi's temp file and `read` tool path. This task added Linux Ctrl+V capture via `wl-paste` (Wayland) and `xclip` (X11) in `apps/tui/src/attach/unix.rs`, with macOS and Windows backends alongside it, and generalized the spec task code to each project's name. A pty flow and gallery scene verify the composer mark and inline delivery, and `scripts/check` passes.
