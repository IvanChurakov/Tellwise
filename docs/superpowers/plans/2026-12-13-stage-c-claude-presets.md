# Stage (c) — Claude streaming, context, triggers, presets — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Answers from Claude stream token by token into the overlay, triggered automatically when the interviewer finishes a question, manually by hotkey, or for selected transcript text; presets choose prompt, model and style.

**Architecture:** Rust owns the Anthropic key and the HTTP stream (raw HTTPS + SSE via reqwest; there is no official Rust SDK). Pure modules build the prompt (cache-stable prefix), parse SSE, detect questions and decide triggers; an `answer` orchestrator runs one generation at a time and emits `answer://*` events. The UI renders markdown incrementally per block (only the last block re-renders while streaming), sanitised with DOMPurify.

**Tech Stack:** reqwest 0.13 (native-tls, stream), serde_json; marked 18, DOMPurify 3, highlight.js 11.

**Spec:** `docs/superpowers/specs/2026-12-13-interview-helper-design.md` (§5, §6, §8)

## Global Constraints

- Endpoint `https://api.anthropic.com/v1/messages`, headers `x-api-key`, `anthropic-version: 2026-10-21`, `content-type: application/json`; body `stream: true`.
- Models: `claude-sonnet-5-5` (default), `claude-opus-5-5`, `claude-haiku-5-5`; summariser `claude-haiku-5-5`.
- No `temperature` / `top_p` / `top_k` (400 on API version 2026-10-21). Depth via `output_config.effort`: `low` (concise presets) / `medium` (detailed); `thinking` omitted (adaptive default). Only `text_delta` is rendered.
- Sonnet 5.5 / Opus 5.5 requests carry `fallbacks: "default"` + `anthropic-beta: server-side-fallback-2026-07-01`; Haiku 5.5 none.
- Caching: `cache_control: {type: "ephemeral"}` on the system block and on the stable transcript block; stable boundary moves in ≥ 1 500-token steps.
- Context: verbatim transcript budget 6 000 tokens (estimate = chars / 3); above 8 000 the oldest part is summarised by Haiku (≤ 400 tokens, cumulative), asynchronously.
- Auto trigger: «Співрозмовник» utterance closed with text → 600 ms debounce (cancelled by their next SpeechStarted) → question detector (or "any phrase" sensitivity) → answer; a new auto trigger aborts the running answer.
- Manual: last 60 s of transcript. Selection: selected text wins over manual window.
- Errors: missing key → toast; 401 → «Невірний ключ Anthropic»; 429 → with `retry-after`, no retry; 529/5xx → one retry after 1 s; network → toast.
- Presets JSON `%APPDATA%\InterviewHelper\presets.json` `{version:1, active_id, presets:[…]}`, atomic write; deleting the last preset is refused.

## Review Focus

1. Transcript text containing HTML/JS (spoken or injected) must never execute in the webview → sanitised render (test in UI util).
2. Rapid triggers (auto + hotkey) → exactly one generation streams; stale deltas from an aborted one never reach the UI (answer id check).
3. SSE chunk boundaries splitting a line or a UTF-8 char → parser still yields correct text (test).
4. Very long sessions (2 h) → request size stays bounded by the context budget (test on ContextWindow).
5. Corrupt `presets.json` → defaults + `.bak`, never a crash (test).

---

### Task 1: Presets
`src-tauri/src/presets.rs` — `Preset {id, name, prompt, model, max_tokens, effort, length, language}`, `PresetStore {load, save, upsert, delete, duplicate, set_active, cycle(±1), reset}`; tests: defaults (5 starters, ids unique), roundtrip, corrupt → bak, delete-last refused, duplicate gets new id + «(копія)», cycle wraps. Commands + `presets://changed` event; hotkeys next/prev preset.

### Task 2: Prompt + request builder
`src-tauri/src/llm/prompt.rs` — `system_text(&Preset) -> String`, `build_request(&Preset, &PromptContext, &Task) -> serde_json::Value`; tests: no temperature, effort mapping, fallbacks only for sonnet/opus, cache_control on system and stable block only, tail carries task text.

### Task 3: SSE + Claude client
`src-tauri/src/llm/sse.rs` (`SseParser::push(&[u8]) -> Vec<SseEvent>`), `src-tauri/src/llm/claude.rs` (`parse_event`, `stream(...)`, error classification); tests: split lines/UTF-8, CRLF, event mapping, fake-server: deltas, 401, 429 + retry-after, 529 retried once, mid-stream `error` event.

### Task 4: Conversation logic
`src-tauri/src/conversation.rs` — `is_question(&str) -> bool`, `ContextWindow` (stable/tail split, budget, summary hand-off), `segments_since(ms)`; tests per spec §5.3 word lists, budget bound on 2 h synthetic transcript.

### Task 5: Answer orchestrator
`src-tauri/src/answer.rs` — one generation at a time (abort handle + answer id), auto-trigger debounce fed by session events, commands `answer_now(selection)`, `stop_answer`, `get_answer_settings`/`set_answer_settings`; events `answer://start|delta|done|error`.

### Task 6: UI
Answer panel (incremental markdown, highlight closed code blocks, copy, stop, Esc), preset switcher in status bar, preset editor panel, auto/manual toggle, "answer selection" button.

### Task 7: Verify
`cargo test`, clippy, `npm run check`; live: with the user's Anthropic key, a spoken/played question streams an answer.
