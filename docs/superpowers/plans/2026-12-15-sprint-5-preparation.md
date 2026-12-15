# Sprint 5 — preparation: likely questions, story bank, cheat sheet

Approved design: `docs/mockups/2026-12-15-preparation.html`, overlay variant A (cheat sheet as a
tab next to the answer).

## Constraints
- Network: only Anthropic. Stories, questions and the sheet stay on this computer.
- Claude never invents the user's experience: without a fitting story it says so.
- All strings in `uk.json` and `en.json`.

## Decisions
1. **Stories** (`stories.json`, shared by all interviews): title, tags, situation, task, action,
   result, one short line for the sheet. 40 000 characters in total.
2. **Questions** live in the card (`prep`): topic (technical, experience, company, own), question,
   draft answer, story id, `needs_story`, `pinned`. At most 80 per card.
3. **Sheet** lives in the card (`sheet`): facts (one per line) and chosen story ids. Pinned
   questions and the card's "my questions for them" complete it. The sheet shows a pinned
   answer's first sentence and emphasises numbers.
4. The card form does not own `prep` and `sheet`: `save_interview` keeps the stored ones, so a
   slow generation and typing in the form cannot overwrite each other. Duplicating for the next
   stage keeps the sheet and drops the questions (they belong to the old stage).
5. **Generation:** one streaming request with `output_config.format` (JSON schema), Sonnet 5.5,
   medium effort. First run 12–15 questions, later "5 more" that avoid the existing ones. A single
   question can be drafted again. Cost is shown after the request; it is not part of the session
   cost, which limits auto answers.
6. **"Complete with Claude"** for a story only rearranges what the user wrote, lists what is
   missing, and can be undone.
7. **Answers during a call** get the stories and prepared answers in the cached system prompt
   (same per-preset switch). An answer built on a story starts with `<story>title</story>`; the
   backend strips that line (`SourceTag`) and sends `answer://source`, so copies, follow-ups and
   history never contain it.
8. **Overlay:** tabs "Answer | Cheat sheet" while a card is active. A new answer does not switch
   the tab; a dot marks it. Hotkey `toggle_sheet`, Ctrl+Alt+G.
