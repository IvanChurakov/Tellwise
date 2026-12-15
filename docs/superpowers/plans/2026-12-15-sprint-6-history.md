# Sprint 6 — history, debrief, next stage, answer actions

Approved design: variant A in `docs/mockups/2026-12-15-history.html`.

## Constraints
- History stays off by default. Nothing is written unless it is on or the user presses "Debrief".
- Network: only Anthropic. The app sends no mail.
- All strings in `uk.json` and `en.json`.

## Decisions
1. **Storage:** one JSON file per conversation, `sessions/YYYY-MM-DD_HH-MM-SS.json`: card snapshot,
   lines, answers, debrief, letter. It replaces the Markdown files (export still gives Markdown;
   old `.md` files stay in the folder untouched).
2. **The current conversation** is always held in memory (as the transcript already is) and written
   after each line only when saving is on or the user kept it. Edits (debrief, letter) go through
   the recorder, so it never overwrites them. A deleted running conversation is not saved again.
3. **Debrief:** JSON by schema, Sonnet 5.5. The transcript is numbered; the model names line
   numbers and the app takes quotes and times from those lines, so a quote is always real.
   Share of talk (by words), questions heard and the longest answer are computed locally.
4. **A weak answer** can go to the card's questions. "Next stage" duplicates the card and adds all
   weak questions of its debriefed conversations.
5. **Letter:** language of choice, edited and copied by the user.
6. **Search** over lines, answers and company names of all saved conversations.
7. **Overlay:** "Debrief" replaces "Summary" after a call: it keeps the conversation and opens it in
   the main window. The `summarize_call` command and its task are removed; the preset stays.
8. **Answer actions:** "again" re-runs the same request (the last 50; images for the last 3), "pin"
   puts the answer on the cheat sheet until the session is cleared.
