# Stage (a) — Overlay, opacity, click-through, hotkeys — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri 2 overlay window that is transparent, always-on-top, hidden from taskbar/Alt+Tab, excluded from screen capture, toggles click-through and opacity via global hotkeys, and remembers its position/size.

**Architecture:** Rust owns state (settings, window flags, hotkeys) and pushes changes to the Svelte UI via Tauri events; the UI is a passive shell for later stages. Pure logic (settings load/save, opacity stepping, geometry clamping, hotkey conflicts) lives in small modules with unit tests; Win32 glue is thin and verified by running the app.

**Tech Stack:** Tauri 2, Rust (stable 1.100), `tauri-plugin-global-shortcut`, `windows` crate, `serde`/`serde_json`, Svelte 5 + TypeScript + Vite.

**Spec:** `docs/superpowers/specs/2026-12-13-interview-helper-design.md` (§3.3, §8, §9)

## Global Constraints

- Windows 11 only; no cross-platform code paths.
- Process/binary name `interview-helper.exe`, product name "Interview Helper", identifier `com.interviewhelper.app`.
- App data dir: `%APPDATA%\InterviewHelper\`; settings file `settings.json`, atomic write (tmp + rename).
- No network access from the frontend; CSP `default-src 'self'; connect-src ipc: http://ipc.localhost`.
- No telemetry, no CDN assets.
- Opacity range 0.10–1.00, hotkey step 0.10, default 0.90.
- Capture protection default ON; tray default OFF.
- Default hotkeys exactly as spec §8.
- Click-through is never persisted as ON (starting locked-out would trap the user).

## Review Focus

1. Saved window position on a monitor that is no longer connected → window must reappear on the primary monitor (test in Task 4).
2. Corrupt or partially-written `settings.json` → app starts with defaults and keeps a `.bak` of the bad file (test in Task 2).
3. A hotkey already taken by another app → app still starts, other hotkeys work, a warning event is emitted (handled in Task 3, verified manually).
4. Two actions bound to the same accelerator in settings → detected, second one skipped with warning (test in Task 3).
5. Opacity at bounds pressed repeatedly → stays exactly at 0.10 / 1.00 without float drift (test in Task 3).

---

### Task 1: Scaffold

**Files:** project root (`package.json`, `vite.config.ts`, `src/`, `src-tauri/`), `.gitignore`

- [ ] `npm create vite@latest . -- --template svelte-ts`, then `npm i -D @tauri-apps/cli@^2` and `npx tauri init` (app name "Interview Helper", dist `../dist`, dev url `http://localhost:1420`).
- [ ] Set `src-tauri/Cargo.toml` package name `interview-helper`; `tauri.conf.json`: identifier, productName, single window `overlay` (`decorations:false, transparent:true, alwaysOnTop:true, skipTaskbar:true, shadow:false, focus:false, visible:false, width:460, height:620`), CSP from Global Constraints.
- [ ] `git init`; `.gitignore` covers `node_modules`, `dist`, `src-tauri/target`.
- [ ] Verify: `npm run tauri build -- --debug` compiles. Expected: exit 0.

### Task 2: Settings store

**Files:** Create `src-tauri/src/settings.rs`

**Interfaces — Produces:**
- `pub struct WindowGeometry { x: i32, y: i32, width: u32, height: u32 }`
- `pub struct HotkeyMap { toggle_visibility, answer_now, screenshot, screenshot_region, stop_generation, toggle_click_through, opacity_up, opacity_down, next_preset, prev_preset, toggle_pause, clear_session: String }` with `fn iter(&self) -> impl Iterator<Item=(HotkeyAction, &str)>`
- `pub struct Settings { window: Option<WindowGeometry>, opacity: f64, capture_protection: bool, show_tray: bool, hotkeys: HotkeyMap }` — `#[serde(default)]` on every field.
- `pub fn load(path: &Path) -> Settings`, `pub fn save(path: &Path, s: &Settings) -> Result<(), SettingsError>`

- [ ] Tests: `missing_file_gives_defaults` (opacity 0.9, capture_protection true, show_tray false, hotkeys.answer_now == "Ctrl+Alt+Enter"); `roundtrip_preserves_values`; `corrupt_file_gives_defaults_and_backup` (`settings.json.bak` exists with the original bytes); `partial_json_fills_defaults` (`{"opacity":0.5}` → opacity 0.5, other defaults); `opacity_clamped_on_load` (`{"opacity":5}` → 1.0, `{"opacity":0}` → 0.1); `save_is_atomic` (no `.tmp` left after save).
- [ ] Implement; run `cargo test settings` → all pass.

### Task 3: Hotkeys + opacity logic + window controller

**Files:** Create `src-tauri/src/hotkeys.rs`, `src-tauri/src/overlay.rs`; modify `src-tauri/src/lib.rs`

**Interfaces — Produces:**
- `pub enum HotkeyAction { ToggleVisibility, AnswerNow, Screenshot, ScreenshotRegion, StopGeneration, ToggleClickThrough, OpacityUp, OpacityDown, NextPreset, PrevPreset, TogglePause, ClearSession }` (serde `snake_case`, in `hotkeys.rs`)
- `pub fn step_opacity(current: f64, delta_steps: i32) -> f64` — works in integer tenths, clamps to [1, 10].
- `pub fn find_conflicts(map: &HotkeyMap) -> Vec<(HotkeyAction, HotkeyAction)>` — normalised accelerator comparison (case-insensitive, modifier order ignored).
- `pub fn register_all(app: &AppHandle, map: &HotkeyMap) -> Vec<String>` — returns warnings; never panics.
- Overlay controller in `overlay.rs`: `toggle_visibility`, `set_click_through(bool)`, `change_opacity(i32)`, `set_capture_protection(bool)`, `apply_window_styles` (WS_EX_TOOLWINDOW on, WS_EX_APPWINDOW off), `reassert_topmost` (timer every 2 s, `SetWindowPos(HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE)`).
- Events to UI: `overlay://state` payload `{ opacity: f64, click_through: bool, capture_protection: bool }`; `overlay://warning` payload `String`; `hotkey://action` payload `HotkeyAction` (for actions owned by later stages).
- Tauri commands: `get_overlay_state`, `set_opacity(value: f64)`, `set_click_through(enabled: bool)`, `set_capture_protection(enabled: bool)`.

- [ ] Tests: `step_opacity_up_from_09_is_1`, `step_opacity_clamps_high` (1.0 + 5 steps = 1.0), `step_opacity_clamps_low` (0.1 − 3 = 0.1), `step_opacity_no_drift` (0.1 up 9 times == 1.0 exactly); `conflicts_detected_case_and_order_insensitive` ("Ctrl+Alt+K" vs "alt+ctrl+k"), `no_conflicts_in_defaults`.
- [ ] Implement; capture protection uses Tauri `set_content_protected` if it maps to `WDA_EXCLUDEFROMCAPTURE` (check tao source), otherwise `SetWindowDisplayAffinity` directly.
- [ ] `cargo test` → pass.

### Task 4: Geometry persistence

**Files:** Create `src-tauri/src/geometry.rs`; modify `lib.rs`

**Interfaces — Produces:** `pub struct Rect { x: i32, y: i32, w: u32, h: u32 }`; `pub fn fit_to_monitors(saved: Rect, monitors: &[Rect], primary: usize) -> Rect`

- [ ] Tests: `fully_visible_unchanged`; `offscreen_moves_to_primary` (saved at x=5000 with one 1920×1080 monitor → placed inside primary); `larger_than_monitor_shrinks`; `partially_visible_kept_if_titlebar_reachable` (≥ 100 px of top 32 px strip visible).
- [ ] Wire: restore on startup; save on `Moved`/`Resized` with 500 ms debounce.
- [ ] `cargo test` → pass.

### Task 5: Overlay UI shell

**Files:** `src/App.svelte`, `src/lib/overlay/{TopBar,StatusBar,ResizeHandles}.svelte`, `src/lib/ipc.ts`, `src/app.css`

- [ ] Dark translucent panel (bg `rgba(18,18,22,0.92)`, radius 10 px), root CSS `opacity` bound to `overlay://state.opacity`.
- [ ] TopBar: `data-tauri-drag-region`, title, opacity slider popover (10–100 %), capture-protection toggle, hide button.
- [ ] Two zones: transcript (placeholder) and answer (placeholder).
- [ ] StatusBar: mic/system level bars (static 0), preset name, model, status text, click-through indicator.
- [ ] ResizeHandles: 8 edge/corner hit-zones calling `getCurrentWindow().startResizeDragging(direction)`.
- [ ] `npm run check` → 0 errors.

### Task 6: Run and verify

- [ ] `npm run tauri dev`; overlay appears top-right without taking focus.
- [ ] PowerShell probe: find window by PID → `GetWindowLongPtr(GWL_EXSTYLE)` has WS_EX_TOOLWINDOW|WS_EX_TOPMOST, `GetWindowDisplayAffinity` == 0x11.
- [ ] Desktop screenshot does not contain the overlay; with protection OFF it does.
- [ ] Hotkeys: Ctrl+Alt+T toggles click-through (WS_EX_TRANSPARENT appears in probe), Ctrl+Alt+=/− change opacity, Ctrl+Alt+H hides/shows.
- [ ] Move/resize, restart → same geometry.
