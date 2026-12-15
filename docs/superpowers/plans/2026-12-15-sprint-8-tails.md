# Sprint 8 — echo, devices, several screenshots, coding format, preset files

Approved design: variant A in `docs/mockups/2026-12-15-shots-presets.html`.

## Decisions
1. **Echo:** loudness of the microphone over time is compared with the call audio (lag −0.3…1 s).
   A whole utterance that follows it is left out; short ones must match better. Measured on real
   speakers: echo 0.82–0.97, unrelated speech rarely above 0.6 in 4.5 s. Can be turned off.
2. **Devices:** polled every 2 s while listening or while a window lists them. A channel whose
   device is gone moves to the default one and back when the device returns.
3. **Screenshots:** up to five go with one question, oldest first. They stay if there is no key.
4. **Coding task:** a switch next to the screenshots, remembered. Approach, code, complexity, what
   to check; at least 8000 tokens and medium effort, whatever the preset says.
5. **Preset files:** export writes all presets without ids. Import lists the file first, skips
   identical ones, adds namesakes as copies and never changes the user's own.
6. **Credential Manager** loses parallel writes, so access within the process is serialised.
