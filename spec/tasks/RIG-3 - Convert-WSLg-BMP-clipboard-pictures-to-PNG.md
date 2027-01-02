---
id: RIG-3
title: Convert WSLg BMP clipboard pictures to PNG
status: Done
created_date: 2026-12-31T09:55:00Z
updated_date: 2026-12-31T10:10:00Z
---

## Description
On WSLg/Wayland a Windows screenshot is advertised by `wl-paste --list-types` only as `image/bmp` (often 32-bit `BI_BITFIELDS`), so rig's Linux clipboard reader, which asked for PNG/JPEG/WebP/GIF only, fell through to text and answered "the clipboard holds no picture or text". pi's `readClipboardImage()` fixes this by accepting further `image/*` targets and running `convertToPng()` on unsupported formats before returning; Mistral Vibe similarly normalizes clipboard images into PNG attachments on Linux. Replicate that normalization in `apps/tui`, keeping the picture under `~/.rig/pasted` and leaving the server's inline picture path unchanged.

## Acceptance Criteria
- [x] #1 Ctrl+V on a Wayland clipboard offering only `image/bmp` saves a PNG under the pasted folder, shows a `.png]` placeholder and reaches the model inline; check: `cargo test -p rig-cli --test all suite::tui::attach::ctrl_v_saves_a_windows_bmp_picture_as_png_and_sends_it_inline`
- [x] #2 24-bit `BI_RGB`, 32-bit `BI_RGB` and WSLg's 32-bit `BI_BITFIELDS` BMPs, bottom-up and top-down, decode to valid RGB/RGBA PNGs with correct pixels, and broken or compressed BMPs are refused; check: `cargo test -p tui attach::`
- [x] #3 Every changed path passes the full check suite with ambient `RIG_*` settings exported; check: `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`

## Decisions
- Convert WSLg BMP in std-only Rust instead of adding an image dependency: decided | agent argument

## Touched rules
- L1-INPUT
- L2-STORAGE
- L3-CONTEXT
- L5-TEST

## Evidence
- #1 `cargo test -p rig-cli --test all suite::tui::attach`: 3 passed, 0 failed; includes the red-then-green pty flow from Ctrl+V to the model's inline image.
- #2 `wl-paste --list-types`: this shell offers `image/bmp` only; `wl-paste --type image/bmp` returned a 708x466, 32-bit `BI_BITFIELDS` BMP with masks `0x00ff0000`, `0x0000ff00`, `0x000000ff`.
- #2 `cargo test -p tui attach::`: 16 passed, 0 failed; includes the red-then-green `a_windows_bmp_clipboard_picture_is_saved_as_png` and four BMP converter tests.
- #3 `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`: 5 passed (fmt, clippy, test, windows, secrets); the same command also proved RIG-2's stop condition.
- #3 `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all`: 15 passed in 224s, including `repo` and `size` (7,622,272 B release binary, below the 10 MiB cap).

## Final Summary
`apps/tui/src/attach/unix.rs` now selects the first offered target from preferred picture groups (with aliases for BMP and a fallback to any `image/*`) and calls `bmp::to_png()` when the bytes are a BMP, checking the 8 MB cap again after conversion. `apps/tui/src/attach/bmp.rs` decodes 24/32-bit `BI_RGB` and 32-bit `BI_BITFIELDS` BMPs in std-only Rust and writes a PNG with uncompressed DEFLATE stored blocks, so no new dependency or `Cargo.lock` change is needed. The saved file is a PNG under `~/.rig/pasted`, so the server's `seen::picture` path and L3-CONTEXT are untouched.
