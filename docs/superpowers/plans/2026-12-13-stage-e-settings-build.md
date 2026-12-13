# Stage (e) — Settings window, tray, history, build — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything configurable from one settings window (keys, devices, STT, answers, presets, hotkeys, window/protection, tray, history), a way to quit, optional tray icon and local session history, and a release build (NSIS installer + portable exe) with full README.

**Architecture:** A normal decorated `settings` window loads the same bundle with `?view=settings` and reuses the quick-menu sections plus a hotkey editor and the preset editor. Rust gains `set_hotkeys` (validate → save → re-register → warnings), a tray module created/destroyed at runtime, a history writer appending markdown per session, `quit_app`, and the single-instance plugin.

**Tech Stack:** tauri `tray-icon` feature, `tauri-plugin-single-instance`, Svelte 5.

**Spec:** `docs/superpowers/specs/2026-12-13-interview-helper-design.md` (§3.2, §3.3, §8, §9, §10 e)

## Global Constraints

- Tray off by default; history off by default; history files `%APPDATA%\InterviewHelper\sessions\YYYY-MM-DD_HH-MM-SS.md`, transcript lines and final answers only, never audio or images.
- Hotkey editor records combos as `Ctrl+Alt+<Key>` strings the global-hotkey parser accepts; conflicts and invalid combos are reported, the rest still register.
- Quit is reachable without the tray (⚙ menu and settings window).
- A second launch focuses the running overlay instead of starting another instance.
- Release: `npm run tauri build` → NSIS installer; `interview-helper.exe` is the portable build (WebView2 ships with Windows 11).

## Review Focus

1. Hotkey set to a combo another app owns → warning shown, other hotkeys keep working.
2. History enabled mid-session → file starts from that moment; disabling stops writing; write errors become a toast, never a crash.
3. Settings window open while overlay changes the same setting → both show the current value (events).
4. Tray toggled on/off repeatedly → exactly one icon.
5. Second instance → first overlay shown, no duplicate hotkey registration.

---

### Task 1: Hotkey editor — TS `comboFromEvent(KeyboardEvent)` (vitest), Rust `get_hotkeys`/`set_hotkeys` returning warnings (uses `plan_registration`).
### Task 2: Settings window — `open_settings` command, `?view=settings` page reusing QuickMenu sections (page layout), PresetEditor, HotkeyEditor; ⚙ menu gets «Усі налаштування…» and «Вийти».
### Task 3: Tray — `tray.rs` create/remove with menu (Показати/сховати, Налаштування, Вийти); `show_tray` setting applied live.
### Task 4: History — `history.rs` (session file, `append_segment`, `append_answer`, markdown formatting tested); answer task accumulates text for history.
### Task 5: Polish — region window as tool window (no Alt+Tab), single-instance plugin, `quit_app`.
### Task 6: Release build + README (install, keys, build, portable), verify installer and exe launch.
