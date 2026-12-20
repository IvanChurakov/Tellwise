<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="Tellwise logo">
</p>

<h1 align="center">Tellwise</h1>

<p align="center"><b>Say it right, without the rush.</b><br>
Live transcription and quiet AI answers during calls, in a small window on Windows 11.</p>

<p align="center"><b>English</b> · <a href="README.uk.md">Українська</a></p>

<p align="center">
  <a href="https://github.com/IvanChurakov/tellwise/releases/latest"><img src="https://img.shields.io/github/v/release/IvanChurakov/tellwise?color=4ade80" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-11-0078D4?logo=windows11&logoColor=white" alt="Windows 11">
  <img src="https://img.shields.io/badge/license-MIT-4ade80" alt="MIT License">
  <img src="https://img.shields.io/badge/telemetry-none-4ade80" alt="No telemetry">
  <img src="https://img.shields.io/badge/AI-Claude%20%C2%B7%20Gemini-fbbf24" alt="Claude and Gemini">
  <a href="https://ko-fi.com/ivanchurakov"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white" alt="Support on Ko-fi"></a>
</p>

<p align="center"><img src="docs/screenshots/hero.png" alt="Tellwise: interview card with a pre-call check, and the overlay with a live transcript and an AI answer" width="900"></p>

**Tellwise is an open-source AI assistant for interviews and calls on Windows.** It listens to your microphone and to the call, writes both sides down as you talk (real-time speech-to-text), and suggests a short answer from Claude or Gemini when the other person asks a question. It lives in a small always-on-top window that you can move, resize, make transparent or click through.

It is built for calls you want to get right: job interviews, client meetings, practice sessions in a second language.

**Get started in three steps:** [download the installer](../../releases/latest), add an API key (Gemini has a free tier in many countries), press **Ctrl+Alt+Shift+V** when the call starts.

<p align="center"><img src="docs/screenshots/demo.gif" alt="The other person asks a question; a first sentence appears in a second, then the full answer streams in" width="460"></p>

## What it does

- **Live transcript of both sides.** “Me” from your microphone, “Them” from the call audio of any app (Zoom, Meet, Teams, a browser tab). Speech recognition runs in the cloud (Deepgram or Gemini) or fully on your computer (Whisper).
- **Answers while you talk.** When a question ends, an answer starts streaming right away, with a first sentence ready in about a second. You can also ask for one with a hotkey, answer a highlighted part of the transcript, or type your own question.
- **Reading help.** The answer opens with a ready first sentence and 3–6 key points. A prompter follows your voice through the text, and a camera line puts the current sentence right under your webcam.
- **Screenshots.** Send a screen, a window or an area to the model together with the conversation, for example a coding task.
- **Preparation.** Interview cards with the company, role and job text, your CV and stories, a question bank with spaced repetition, and voice practice with feedback.
- **After the call.** A debrief, a follow-up letter, meeting notes with decisions and tasks. Saved only if you choose to.
- **Calendar invites.** Drop an `.ics` file to create a card with the time and call link; a reminder appears before the call.
- **Four languages.** English, Ukrainian, Norwegian (bokmål) and Italian, for the interface and for the answers.

## Screenshots

| | |
|---|---|
| <img src="docs/screenshots/prompter.png" alt="Reading help: key points and a prompter that follows your voice" width="400"> | <img src="docs/screenshots/setup.png" alt="First-start setup" width="420"> |
| **Reading help.** Key points stay on top; the prompter greys out what you have said and underlines where you are. | **Set up in a few minutes.** A short first-start setup: language, speech recognition, audio, keys, hotkeys. |
| <img src="docs/screenshots/models.png" alt="Models and voice: API keys and the order of models" width="420"> | <img src="docs/screenshots/cards.png" alt="Interview card with a pre-call check" width="420"> |
| **Your keys, your models.** Put models in the order you like, with the estimated price per hour; the next one takes over if one fails. | **Ready before the call.** An interview card checks speech recognition, microphone, call audio and the answer model before you start. |

## Use it responsibly

Many interviews, exams and certification tests forbid outside help, including AI. Some companies, schools and countries also require the other person’s consent before a conversation is recorded or transcribed.

**Check the rules that apply to your call and follow them.** You are responsible for how you use Tellwise. It is meant to help you prepare, practise and keep track of a conversation, not to deceive the people you talk to.

## Requirements

- Windows 11, 64-bit. WebView2 is already part of Windows 11.
- A graphics driver with Vulkan support. Current NVIDIA, AMD and Intel drivers have it; it is needed even if you only use cloud speech recognition.
- An internet connection for cloud models.
- At least one API key, see [Keys and costs](#keys-and-costs).
- Headphones. If the call plays through speakers, your microphone hears the other person and their words appear twice.

## Install

1. Download `tellwise_<version>_x64-setup.exe` from the [latest release](../../releases/latest).
2. Run it. It installs for your user only, without administrator rights, and adds a Start menu shortcut.
3. **Windows may warn you.** The installer is not signed with a code-signing certificate yet, so SmartScreen says “Windows protected your PC”. Click **More info**, then **Run anyway**.
   If **Smart App Control** is on, Windows blocks unsigned apps without offering a way around it. Signed builds are planned.
4. On the first start, a short setup asks for your speech recognition, keys and audio devices. After that Tellwise always opens on **Home**: a quick start, today’s interviews and meetings, and recent conversations.

The window does not appear on the taskbar, in Alt+Tab or in the tray. Bring it back with **Ctrl+Alt+J**, or start Tellwise again from the Start menu. Its process in Task Manager is honestly named `tellwise.exe`.

## Keys and costs

Tellwise has no account and no subscription. You use your own API keys and pay the providers directly for what you use. Keys are entered in **Settings → Models & voice → API keys** and stored in Windows Credential Manager, never in files.

| Service | Used for | Where to get a key | Cost |
|---|---|---|---|
| Anthropic (Claude) | Answers, preparation, debriefs | [console.anthropic.com](https://console.anthropic.com/) | Pay per use, billed separately from a claude.ai subscription |
| Google (Gemini) | Answers and speech recognition | [aistudio.google.com/apikey](https://aistudio.google.com/apikey) | Free tier with daily limits, then pay per use |
| Deepgram | Speech recognition with the lowest delay | [console.deepgram.com](https://console.deepgram.com/) | Pay per minute of audio; new accounts get starter credit |
| Whisper | Speech recognition on your computer | No key: [set-up guide](docs/WHISPER.md) | Free; downloads a 0.6–1.6 GB model once |

**Want it free and fully offline?** Follow the [Whisper guide](docs/WHISPER.md): download a model once, put Whisper first, and speech recognition runs on your graphics card.

The price on each model card in **Models & voice** is an estimate per hour of conversation. Cards run in the order you set: when one runs out of quota or loses its connection, the next one takes over.

> **Gemini free tier.** On the free tier Google may use what you send to improve its products, and people may read it. There is no free tier in the EU, EEA, Switzerland, Norway or the UK.

## Everyday use

Press **Start a call** on Home, **Start** next to an interview, or **Ctrl+Alt+Shift+V**. The main window hides, and the small window appears on top of your call and starts listening right away. **Finish** (or **Ctrl+Alt+Shift+End**) ends the call: the small window goes, and the main window comes back with a debrief, an export, or “Don’t save”. Closing the main window quits Tellwise.

| Action | Default hotkey |
|---|---|
| Start a call / pause and resume | Ctrl+Alt+Shift+V |
| Finish the call | Ctrl+Alt+Shift+End |
| Show or hide the window during a call | Ctrl+Alt+H |
| Answer now (or answer the highlighted text) | Ctrl+Alt+Enter |
| Stop the answer | Ctrl+Alt+Backspace |
| Screenshot / screenshot of an area | Ctrl+Alt+Shift+F / Ctrl+Alt+Shift+R |
| Click through the window | Ctrl+Alt+Shift+K |
| Camera line (under the webcam and back) | Ctrl+Alt+Shift+H |
| Open the main window | Ctrl+Alt+J |
| Cheat sheet of all hotkeys | Ctrl+Alt+Shift+G |

Every hotkey can be changed in **Settings → Hotkeys**. The defaults avoid combinations that type characters through AltGr on common keyboard layouts.

## Privacy

- **No telemetry, no analytics, no account.**
- The app connects only to the services you turn on in **Models & voice** (Anthropic, Google, Deepgram), to huggingface.co once if you download a Whisper model, and to github.com only when you press **Check for updates**.
- Conversations are not written to disk unless you turn on history or press **Debrief** or **Export**. Audio and screenshots are never saved.
- “About me”, your stories and interview cards stay on this computer and are sent to the chosen model together with your requests.
- The window is hidden from screen capture by default, so it does not appear in your own screenshots, recordings or screen shares. You can turn this off.
- Your data lives in `%APPDATA%\Tellwise`; exports go to `Documents\Tellwise`. **Settings → Privacy → Delete all my data** removes your keys, saved conversations, interview cards, stories and “About me”.

## Updates

Tellwise never updates on its own. **Settings → About → Check for updates** looks for a new release on GitHub. An update is installed only if its signature matches the key built into the app. The app closes and opens again during the update, so don’t start it during a call.

## Uninstall

Windows **Settings → Apps → Installed apps → Tellwise → Uninstall**. Uninstalling keeps your data. To remove it too, first use **Settings → Privacy → Delete all my data** in Tellwise (this also removes the keys), then delete the `%APPDATA%\Tellwise` folder, which holds the remaining settings and any downloaded Whisper models.

## FAQ

**Is it free?** The app is free and open source. You pay only the AI providers for what you use, with your own keys; Gemini has a free tier, and Whisper speech recognition runs on your computer for free.

**Does it work on macOS or Linux?** Not yet: Tellwise is for Windows 11.

**Which call apps does it work with?** Any app that plays sound on your computer: Zoom, Google Meet, Microsoft Teams, Webex, Slack, Discord or a browser tab. Tellwise captures the system audio, so no plugin or bot joins your call.

**Does my audio leave my computer?** With Whisper, never ([how to set it up](docs/WHISPER.md)). With Deepgram or Gemini, audio goes only to that provider for speech recognition. Tellwise itself has no server.

**Which languages does it understand?** English, Ukrainian, Norwegian and Italian, for speech recognition, answers and the interface. You can set the language of each side, or let it detect the language among the ones you tick.

## Build from source

See the [developer guide](docs/DEVELOPMENT.md) (in Ukrainian): requirements, development mode, signed releases, adding an interface language and tests.

## Support Tellwise

Tellwise is free and has no ads, accounts or paid features. If it helps you, you can support its development:

<a href="https://ko-fi.com/ivanchurakov"><img src="https://ko-fi.com/img/githubbutton_sm.svg" alt="Support Tellwise on Ko-fi"></a>

A star on GitHub, a bug report or telling a friend helps too.

## License

Tellwise is open source under the [MIT License](LICENSE). It includes open-source components by other authors, each under its own license; they are listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) and in **Settings → About → License and components**.
