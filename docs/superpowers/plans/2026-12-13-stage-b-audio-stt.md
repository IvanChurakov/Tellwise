# Stage (b) — Audio capture + streaming STT — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two independent audio channels («Я» = microphone, «Співрозмовник» = WASAPI loopback) are captured, resampled to 16 kHz mono PCM16 in 100 ms chunks, streamed to Deepgram nova-3 over WebSocket, and shown in the overlay as a live transcript with speaker labels, interim text and level meters.

**Architecture:** cpal capture thread per channel → `AudioChunk` mpsc → async pump (emits level, forwards PCM) → STT session task (owns the WebSocket, reconnects, keep-alive) → `SttEvent` mpsc → `TranscriptStore` → `transcript://update` events → Svelte. API keys live in Windows Credential Manager (direct Win32 `Cred*` calls).

**Tech Stack:** cpal 0.18 (WASAPI; input stream on a render device = loopback), tokio-tungstenite 0.30 (native-tls/schannel), tokio, futures-util, `windows` 0.62 `Win32_Security_Credentials`.

**Spec:** `docs/superpowers/specs/2026-12-13-interview-helper-design.md` (§4, §9)

## Global Constraints

- PCM to STT: `linear16`, 16 000 Hz, mono, 100 ms chunks (1 600 samples).
- Deepgram URL: `wss://api.deepgram.com/v1/listen?model=nova-3&encoding=linear16&sample_rate=16000&channels=1&interim_results=true&punctuate=true&smart_format=true&endpointing=300&utterance_end_ms=1000&vad_events=true&language=<uk|en|multi>`; for `multi` add `language_hint=uk&language_hint=en`.
- Auth header `Authorization: Token <key>`. KeepAlive `{"type":"KeepAlive"}` (text frame) when no audio sent for 4 s (server closes after ~12 s idle). Stop = `{"type":"CloseStream"}`.
- Reconnect backoff 0.5 s → 1 → 2 → 4 → 8 s (cap); buffer ≤ 2 s of audio while disconnected. HTTP 401/403/400 on handshake = fatal, no retry.
- Keys never leave Rust; UI only learns "set / not set". Credential target names `InterviewHelper/anthropic_api_key`, `InterviewHelper/deepgram_api_key`.
- Listening starts **paused** (Deepgram bills streamed audio); Ctrl+Alt+P / ▶ toggles.
- Speakers serialise as `"me"` / `"them"`; UI labels «Я» / «Співрозмовник».

## Review Focus

1. Nothing is playing → WASAPI loopback delivers no frames → connection must stay open via KeepAlive (test with fake server: idle session sends KeepAlive).
2. Network drop mid-sentence → reconnect, transcript continues, buffered audio is not lost beyond 2 s (fake-server test: server closes, client reconnects and resends buffered chunk).
3. Wrong / missing Deepgram key → one clear toast, no reconnect storm (test: 401 → single fatal `Error` event, task ends).
4. Device unplugged or default device changed → capture error surfaces as a toast; listening can be restarted (manual).
5. Rapid pause/resume → no leaked capture threads or WebSocket tasks (manual: toggle 10×, thread count stable).

---

### Task 1: Secrets store
**Files:** `src-tauri/src/secrets.rs`
**Produces:** `enum SecretName { Anthropic, Deepgram }` (serde `snake_case`); `fn get(SecretName) -> Result<Option<String>, SecretError>`, `fn set(SecretName, &str) -> Result<(), SecretError>`, `fn delete(SecretName) -> Result<(), SecretError>`; commands `set_api_key(name, value)`, `delete_api_key(name)`, `api_key_status() -> { anthropic: bool, deepgram: bool }`.
- [ ] Test `roundtrip_in_credential_manager` (unique test target, set → get → overwrite → get → delete → get == None); `set_rejects_empty_value`.

### Task 2: Audio DSP
**Files:** `src-tauri/src/audio/{mod.rs,resample.rs,level.rs,chunker.rs}`
**Produces:** `Resampler::new(in_rate, channels)`, `process(&mut self, interleaved: &[f32], out: &mut Vec<i16>)`; `level(samples: &[i16]) -> f32` (−60 dBFS → 0, 0 dBFS → 1); `Chunker::new(1600)`, `push(&mut self, &[i16]) -> Vec<Vec<i16>>`.
- [ ] Tests: `passthrough_16k_mono`, `downsample_48k_count`, `chunking_invariant` (one call vs many small calls → identical output), `downsample_44k1_count`, `stereo_downmix`, `dc_level_preserved`, `sine_1khz_amplitude_preserved`; `silence_level_zero`, `full_scale_level_one`, `minus_30db_is_half`; `chunker_emits_full_chunks_and_keeps_rest`.

### Task 3: Capture
**Files:** `src-tauri/src/audio/capture.rs`
**Produces:** `AudioDeviceInfo { id, name, is_default }`; `list_devices() -> Result<AudioDevices{inputs, outputs}, AudioError>`; `Source::{Microphone(Option<String>), Loopback(Option<String>)}`; `start(source, tx: mpsc::Sender<AudioChunk>) -> Result<CaptureHandle, AudioError>` (stream owned by a dedicated thread; dropping the handle stops it); `AudioChunk { samples: Vec<i16>, level: f32 }`.
- [ ] Verified manually (level meters move with mic / playback).

### Task 4: STT trait + Deepgram
**Files:** `src-tauri/src/stt/{mod.rs,deepgram.rs}`
**Produces:** `Speaker`, `SttLanguage { Uk, En, Auto }`, `SttEvent { Transcript{text,is_final,speech_final}, UtteranceEnd, SpeechStarted, Connected, Reconnecting{attempt,reason}, Fatal(String) }`; `trait SttProvider { fn spawn(&self, lang, audio: mpsc::Receiver<Vec<i16>>, events: mpsc::UnboundedSender<SttEvent>) -> JoinHandle<()> }`; `DeepgramProvider::new(api_key)` / `with_base_url`.
- [ ] Pure tests: `url_monolingual_uk`, `url_auto_uses_multi_with_hints`, `parse_results_final`, `parse_results_interim`, `parse_utterance_end`, `parse_utterance_end_minus_one_ignored`, `parse_metadata_ignored`, `parse_error_message`, `backoff_sequence`.
- [ ] Fake-server tests (tokio TcpListener + accept_hdr_async): `sends_auth_header_and_audio`, `emits_transcripts`, `idle_sends_keepalive` (paused time), `reconnects_and_flushes_buffer`, `stop_sends_close_stream`, `unauthorized_is_fatal_without_retry`.

### Task 5: Transcript store + session wiring
**Files:** `src-tauri/src/transcript.rs`, `src-tauri/src/session.rs`, modify `settings.rs`, `overlay.rs` (hotkeys), `lib.rs`
**Produces:** `TranscriptStore::apply(speaker, &SttEvent) -> Option<SegmentView>`; `SegmentView { id, speaker, final_text, interim_text, closed }`; settings `audio { mic_device, output_device }`, `stt { language_me, language_them }`; commands `start_listening`, `stop_listening`, `get_session_state`, `list_audio_devices`, `set_audio_settings`, `clear_transcript`; events `transcript://update`, `transcript://cleared`, `audio://level {speaker, level}`, `session://state {listening, channels: {me, them}: idle|connecting|live|reconnecting|error}`.
- [ ] Tests: `interim_then_final_then_speech_final`, `interim_replaced_not_appended`, `speakers_independent`, `utterance_end_closes`, `empty_final_with_speech_final_closes_without_text`, `new_utterance_gets_new_id`, `clear_resets`; settings `audio_and_stt_defaults`.

### Task 6: UI
**Files:** `src/lib/ipc.ts`, `src/lib/overlay/{Transcript.svelte,QuickMenu.svelte,TopBar.svelte,StatusBar.svelte}`, `src/App.svelte`
- [ ] Transcript list with speaker colour, dimmed interim, auto-scroll only when at bottom; ▶/⏸ and clear buttons; level meters; quick menu: devices, STT language per channel, API keys (write-only).
- [ ] `npm run check` → 0 errors.

### Task 7: Verify
- [ ] `cargo test`, `cargo clippy -D warnings`, `npm run check`.
- [ ] Live: meters react to mic and to playback; with a Deepgram key entered by the user, both channels transcribe with labels; pause/resume ×10 leaves no extra threads.
