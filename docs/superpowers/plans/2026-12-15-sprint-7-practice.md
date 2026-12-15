# Sprint 7 — practice with an AI interviewer

Approved design: variant A in `docs/mockups/2026-12-15-practice.html`.

## Constraints
- Network: only Anthropic and the chosen recogniser. The question is read by a Windows voice that
  works on this computer (`localService`); online voices are never used.
- Only the microphone is captured, and only while an answer is being given and the window is visible.
- Answers reach the disk only if history is on. No audio is ever saved.
- All strings in `uk.json` and `en.json`.

## Decisions
1. **Where:** tab "Practice" on the card chooses the questions; the practice itself takes the whole
   main window. It refuses to start while the overlay is listening.
2. **Questions:** "weak places" = weak answers from the card's debriefs and reviews (the latest
   practice of a question decides), then questions without a draft; "whole interview" = Claude picks
   from the card and adds new ones; "chosen" = the user ticks them.
3. **One recording per answer.** Capture and recognition start after the question was read and end on
   "Done", so the voice never gets into the answer. The timer starts with the first speech.
4. **Computed here, not by Claude:** duration, and filler words. Ambiguous ones ("like", "типу")
   count only when set off by punctuation. Whisper drops some fillers, so the count is a lower bound.
5. **Review:** JSON by schema: point first, structure, specifics, verdict, a better answer. Missing
   facts are asked for in [square brackets], never invented. Without a key or a connection the
   local numbers are still shown.
6. **Saving:** with history on, a run is one saved conversation marked `practice`, its reviews kept
   as a debrief, so "weak places" and "next stage" pick them up.
7. **Draft:** a better answer is saved to the card's question, or adds the question to the card.
