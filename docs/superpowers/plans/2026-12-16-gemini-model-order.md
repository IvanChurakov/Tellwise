# Gemini, model choice and the priority board

Approved design: variant A in `docs/mockups/2026-12-15-model-order.html`.

## Decisions
1. **Three orders** (`order.rs`): answers, preparation, speech. The first that can work is used. What
   is off is never contacted. At least one stays on.
2. **Who rests:** rate limit → `retry-after` or a minute, that model; daily quota → until it resets
   (midnight Pacific), that model; no money → an hour, everything behind the key; refused key → until
   the key changes; overloaded → 30 s. If all rest, they are tried anyway. Kept in memory only.
3. **Takeover in the middle of an answer** (`llm/relay.rs`): the text is cleared, the next model is
   shown what was written and writes the whole answer again; a line above says who took over and why.
4. **Speech:** both channels move to the next engine at once and keep recording; sound waits up to
   30 s while Whisper loads. Three failed reconnections count as a failure if another engine works.
5. **Gemini gets the same data as Claude**, on the free tier too (the user's decision). The keys page
   and the wizard say that Google uses it there.
6. **Presets** follow the order; a model chosen in a preset goes first and the order backs it up.
   Older presets with Sonnet, which was the default, now follow the order.
7. **Dragging** uses pointer events: the system's drag picture is a window of its own that screen
   sharing could see. Alt + arrows do the same from the keyboard.

## Not verified live
Gemini was tested against local fake servers and, for the request format and the error for a wrong
key, against Google with a made-up key. Whether Transcribe Live takes several languages at once is
not documented; if it refuses, the session starts again without them.
