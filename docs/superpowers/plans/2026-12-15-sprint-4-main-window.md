# Sprint 4 — main window, interview cards, pre-start check

Approved design: variant B in `docs/mockups/2026-12-15-main-window.html` (list and card side by
side). Roadmap: `docs/research/2026-12-14-expansion-ideas.md`.

## Constraints
- The window stays invisible: no taskbar, Alt+Tab or native title bar. Network rules unchanged.
- Listening is never interrupted by opening the window or by its audio check.
- All strings in `uk.json` and `en.json`.

## Decisions
1. **Storage** `interviews.json`: `{ interviews, active_id }`. A card: company, role, stage, local
   date-time, preset, their language, job, notes, questions. At most 60 000 characters of text.
2. **Profile becomes "About me"** (experience, general notes, files). On first load an old
   profile's job/company text moves into a card, then leaves the profile.
3. **Prompt:** the active card goes into the cached system prompt after the profile, under the
   same per-preset switch (`use_profile`).
4. **Activating a card** applies its preset and their language to the app settings (restarting
   recognition only if the language changed while listening). Cards always hold explicit values.
5. **Start** (`start_interview(id, fresh)`): activate, optionally clear the old transcript, show the
   overlay, start listening, close the main window. The UI asks when a transcript is left over.
6. **Pre-start check:** recognition blocks the start; microphone, call audio, Anthropic key and
   capture protection only warn. Keys are checked once per window. Level meters use
   `start_preflight_audio`, which does nothing while a session listens.
7. **Window:** the settings window becomes the main one: Interviews, About me, Presets, then the
   settings sections. Opens at launch (switch in General; never on autostart), by Ctrl+Alt+M, from
   the overlay title and ⚙ → "All settings" (lands on General).
8. **Overlay title** shows the active card and opens a switcher.
