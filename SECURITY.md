# Security policy

Tellwise handles your microphone, your call audio and your API keys, so security reports are welcome and taken seriously.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem. Report it privately instead:

1. Open the [Security tab](../../security) of this repository.
2. Click **Report a vulnerability** and describe the problem.

Useful details: the Tellwise version (**Settings → About**), your Windows version, the steps to reproduce, and what an attacker could gain.

You will get an answer within a week. Once a fix is released, the report can be published with credit to you, if you want.

## Supported versions

Only the latest release gets security fixes. Tellwise updates itself when you press **Settings → About → Check for updates**.

## What is in scope

- API keys leaving Windows Credential Manager, or reaching the interface, logs or files.
- Network requests to anything other than the services you turned on, huggingface.co for a Whisper model you chose to download, and github.com when you check for updates.
- An update installed without a valid signature from the key built into the app.
- Conversations, screenshots or audio written to disk when history is off.
- Model answers running code, HTML or links in the app.
- Malicious calendar (`.ics`), transfer or answer-style files that crash the app or run code.

## Out of scope

- What an AI provider does with data you send to it; see that provider's terms.
- Attacks that need administrator rights or full control of your Windows account.
- The SmartScreen warning on unsigned installers; signed builds are planned.
