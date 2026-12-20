# Home screen and call lifecycle

Mockup (approved): `docs/mockups/2026-12-20-home-and-session.html`.

## Design

The app opens on the main window, not on the overlay. The overlay exists only during a call.

- **Start of the app:** not onboarded → setup wizard (unchanged); started by Windows (`--autostart`) → no window, reminders only; otherwise → main window on **Home**. The overlay stays hidden. The "open the main window at start" setting goes away (it is now always so); the stored field stays for old files.
- **Home** (new first nav item, the default section): readiness line, «Швидкий старт», today's and upcoming cards with «Почати» (today) or «Підготуватися» (later), recent conversations, and, when present, the «Розмова завершена» card and the reminder banner.
- **A call** (`in_call` flag in the backend): «Почати» on Home, on a card's pre-call check, or Ctrl+Alt+Shift+V with no call → `start_interview(id|null, fresh)`: active card, overlay shown, listening starts, main window closed. Ctrl+Alt+J during a call opens the main window; the call goes on.
- **Finishing:** «Завершити» in the overlay's top bar (in place of ✕), Ctrl+Alt+Shift+End, or Alt+F4 on the overlay → `finish_call`: stop listening and the answer, hide the overlay, remember a call summary, open the main window on Home. Pause does not finish.
- **«Розмова завершена»** (`get_last_call`): title, minutes, lines, cost; «Розбір» (keep + open in Conversations), «Експорт у Markdown» (answers from the in-memory conversation, no overlay needed), «Копіювати транскрипт», «Не зберігати» (clears the conversation), ✕ dismiss. Gone once a new call starts. The overlay's after-call panel is removed.
- **Closing the main window:** during a call it only closes the window; with no call it quits the app (asking first if a conversation is unsaved, as quitting does now).
- **Reminders:** with no call the main window opens on Home with the banner (Почати / Відкрити дзвінок / ✕); during a call the banner waits for the main window. Nothing pops over a running call.
- **Relaunch / tray:** a running call → show the overlay; otherwise → main window.

## Tasks

1. Backend lifecycle: `in_call` state; `start_interview` sets it; `finish_call` command + `FinishCall` hotkey (Ctrl+Alt+Shift+End, settings migration adds it); overlay Alt+F4 → finish; startup and relaunch per the design; `get_last_call`, `dismiss_last_call`, `export_current_session`; main-window close → quit when no call; reminders to the main window with a pending slot (`take_reminder`). Unit tests for the summary and the hotkey default.
2. Home page (`Home.svelte`): sections per the mockup, reusing readiness, interview grouping and session summaries; ended card and reminder banner; nav item first and default.
3. Overlay: «Завершити» button replaces ✕; after-call panel removed; ✕ hotkey sheet entry.
4. Settings: remove the "open main at start" toggle; hotkey editor lists the new action.
5. Locales (uk/en/no/it), mock preview support, svelte-check, vitest, clippy, cargo test, release build, real-app run.
