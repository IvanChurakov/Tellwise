# Stage (d) — Screenshots — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A global hotkey captures the monitor under the cursor, the active window or a selected region; the image is shrunk and shown as a thumbnail with an optional note; sending it asks Claude (image + transcript + active preset) and streams the answer like any other.

**Architecture:** `screenshot.rs` (xcap capture, pure image preparation) keeps one pending shot in Rust; the UI only gets a small thumbnail data URL. Region mode freezes the monitor first, then opens a borderless `region` window over it showing that frozen image; the selected CSS rectangle is converted to physical pixels and cropped in Rust. `answer.rs` gains a screenshot trigger that puts a base64 JPEG image block before the task text.

**Tech Stack:** xcap 0.10 (GDI capture on Windows — respects `WDA_EXCLUDEFROMCAPTURE`), image 0.25 (resize + JPEG), base64.

**Spec:** `docs/superpowers/specs/2026-12-13-interview-helper-design.md` (§7, §8)

## Global Constraints

- Long side ≤ 1568 px, JPEG quality 85; thumbnail long side 320 px. Nothing is written to disk.
- Ctrl+Alt+S = default mode (setting: monitor under cursor / active window / region; default monitor); Ctrl+Alt+A = region.
- The overlay never appears in a shot: with capture protection on it is excluded by the OS; with it off the overlay is hidden for the capture.
- Active-window mode falls back to the monitor under the cursor if the foreground window is ours or unavailable.
- One pending shot at a time; a new shot replaces it. Ctrl+Alt+Enter sends a pending shot (with the typed note) instead of a text answer.
- Region window: Esc or right click cancels; selections smaller than 8×8 px are ignored.

## Review Focus

1. HiDPI monitor (scale 1.25/1.5) → region crop must match what the user dragged (test on rect conversion).
2. Selection dragged outside the image or backwards (right-to-left) → normalised and clamped (test).
3. Very large monitors (5120×1440) → JPEG stays under the size limit (test fit + encode).
4. Hotkey pressed twice quickly → second region window is not opened while one is open.
5. Sending with no pending shot → falls back to a normal manual answer.

---

### Task 1: Image preparation — `fit_within`, `prepare` (JPEG ≤1568, base64), `thumbnail_data_url`; tests incl. aspect ratio, no upscaling, huge input.
### Task 2: Prompt image block — `Task::Screenshot { note }`, `build_request(..., image: Option<&str>)`; tests: image block before text, media type, note text.
### Task 3: Region maths — `Selection { x, y, w, h }` CSS → physical with scale, normalise + clamp; tests.
### Task 4: Capture + pending state + commands (`take_screenshot(mode)`, `region_background`, `finish_region(rect|null)`, `discard_screenshot`, `send_screenshot(note)`), hotkeys, settings `screenshot.default_mode`.
### Task 5: UI — region view (`index.html?view=region`), pending shot card (thumbnail, note, Send/✕), default-mode select in ⚙.
### Task 6: Verify — cargo test/clippy, `npm run check`, vitest; live: each mode produces a shot without the overlay in it.
