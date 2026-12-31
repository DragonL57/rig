---
id: DECISION-1
title: Image paste behavior follows pi's inline placeholder and attachment model
date: 2026-12-31
---

## Context
Rig already stored attached pictures under `~/.rig/pasted`, showed `[image: <name>]` in the composer, and sent them inline to the model as `Message::Image`. Upstream pi takes a different route: `pi-clipboard-<uuid>.<ext>` in the system temp directory, a path inserted in the prompt, and the `read` tool attaching the picture; PR #857 to inline images in pi was closed without merging. Linux Ctrl+V image capture was missing from `apps/tui/src/attach/unix.rs`.

## Decision
Keep rig's inline delivery and rig-owned storage, and add Linux Ctrl+V capture through `wl-paste` on Wayland and `xclip` on X11 in `apps/tui/src/attach/unix.rs`. Recognize picture bytes by their magic bytes, cap them at 8 MB, save them under `~/.rig/pasted` and attach the path through the existing composer path (L1-INPUT, L2-STORAGE, L3-CONTEXT). No new tool and no change to the wire contract.

## Alternatives
- Copy pi's temp-file and `read`-tool flow: rejected because rig already sends `Message::Image` inline, so a path would cost a tool call and lose direct visual input.
- Insert raw base64 into the prompt text: rejected because it bloats the conversation and bypasses rig's picture size cap and storage folder.

## Consequences
A pasted screenshot becomes a compact `[image: <name>]` mark in the composer and reaches the model in the next request without a tool call. Linux users need `wl-paste` or `xclip` installed; macOS and Windows keep their AppleScript and PowerShell backends. The pty flow in `apps/cli/tests/suite/tui/attach.rs` and the gallery scene `apps/cli/tests/suite/gallery/attach.rs` check the mark and inline delivery.

## Touched rules
- L1-INPUT
- L2-STORAGE
- L3-CONTEXT
