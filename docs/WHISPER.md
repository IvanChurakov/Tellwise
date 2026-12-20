# Local speech recognition with Whisper

**English** · [Українська](WHISPER.uk.md)

Whisper turns speech into text on your own computer. It is free, needs no account or key, and your audio never leaves the computer. It only needs a one-time download of a model and a graphics card to run fast enough for a live call.

## What you need

- **A graphics card with an up-to-date driver.** NVIDIA, AMD or Intel, including the graphics built into most laptops. Tellwise runs Whisper on it through Vulkan, which current drivers include. You don’t need to install anything else (no Vulkan SDK, no Python, no CUDA).
- **About 2.6 GB of free graphics memory while listening.** On laptops with built-in graphics this comes from regular memory. It is freed after a minute of pause.
- **0.6–1.6 GB of disk space** for the model.
- **Internet once**, to download the model from huggingface.co. After that Whisper works offline.

> If speech recognition is slow or falls behind, update the graphics driver from the NVIDIA, AMD or Intel website first. The driver Windows installs by itself is often old.

## Set it up

### 1. Download a model

Open **Settings → Audio → Speech recognition** in the main window and choose a model in **Whisper model**:

| Model | Download | Best for |
|---|---|---|
| **Large v3 Turbo (compressed, recommended)** | ~575 MB | Most computers: accurate and quick |
| Large v3 Turbo (full, most accurate) | ~1.6 GB | A strong graphics card with plenty of memory |
| Small (fast, weaker Ukrainian) | ~490 MB | Weak graphics; English works well, Ukrainian noticeably worse |

Press **Download model**. A progress bar shows the download. The file is checked (SHA-256) before it is used. When it is done you see “Model downloaded”.

You can also do this in the first-start setup: choose **Whisper** on the *Speech recognition* step and download the model there.

### 2. Put Whisper first

Open **Settings → Models & voice**. In the **Speech to text** column, drag the **Whisper** card to the top (or select it and press **Alt+↑**). Tellwise uses the first card that can work; cards under **Off** are never used.

If you keep Deepgram or Gemini below Whisper, they take over only when Whisper can’t start.

### 3. Choose the languages

Open **Settings → Audio → Conversation language**. Set **My language** and **Their language**, or leave **Auto** and tick only the languages you actually speak: fewer languages means fewer mistakes. Whisper in Tellwise understands English, Ukrainian, Norwegian and Italian.

### 4. Check it

Home shows **Speech recognition: Whisper** with a green tick. Press **Start a call** and say something: your words appear under **Me**.

The first start after launching the app takes about 10 seconds while the model loads into the graphics card and prepares it. After that, text appears within a second or two.

## If something goes wrong

| What you see | What to do |
|---|---|
| “The Whisper model isn’t downloaded” | Step 1: Settings → Audio → Download model. |
| The download stops or the file is reported as corrupted | Press Download model again. If it keeps failing, check that huggingface.co isn’t blocked by a firewall, VPN or company network. |
| “Whisper failed to start” | Update the graphics driver from the manufacturer’s website and restart the computer. Close games and other apps that use the graphics card. |
| Text appears late or the computer gets slow | Switch to **Large v3 Turbo (compressed)** or **Small**, close other heavy apps, and keep the laptop plugged in. |
| Your own words show up under **Them** too | Use headphones: the microphone hears the call from the speakers. |
| Ukrainian is recognised poorly | Don’t use **Small**; use one of the Large v3 Turbo models and set the language instead of Auto. |

Still stuck? Open an issue on GitHub with your graphics card, Windows version and the exact message.

## Where the files are and how to remove them

Models are stored in `%APPDATA%\Tellwise\models`. To free the space, choose another speech engine in **Models & voice** and delete that folder. Uninstalling Tellwise does not remove it.
