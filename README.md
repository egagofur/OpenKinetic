<p align="center"><img src="docs/logo/icon.svg" alt="" width="88" height="88"></p>

<h1 align="center">OpenKinetic</h1>

<p align="center"><b>Make every word move.</b><br>
Free, open-source animated captions for macOS, Windows and Linux. What you say appears as kinetic subtitles on your screen and in OBS, in real time, for calls, classes, demos and live streams.</p>

<p align="center">
  <a href="#install"><img alt="macOS 13+, Windows, Linux" src="https://img.shields.io/badge/macOS%2013%2B%20%C2%B7%20Windows%20%C2%B7%20Linux-1c1c1e"></a>
  <img alt="Tauri + Rust" src="https://img.shields.io/badge/Tauri%202-Rust-fc6404?logo=rust&logoColor=white">
  <img alt="OBS Browser Source" src="https://img.shields.io/badge/OBS-Browser%20Source-302e31?logo=obsstudio&logoColor=white">
  <img alt="Offline mode" src="https://img.shields.io/badge/offline-Whisper.cpp-34c759">
  <a href="LICENSE"><img alt="Apache 2.0 License" src="https://img.shields.io/badge/license-Apache%202.0-8a8a90"></a>
</p>

<p align="center"><a href="https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-macos-arm64.dmg"><b>Download for Mac</b></a> · <a href="https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-windows-x64.exe"><b>Windows</b></a> · <a href="https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-linux-x64.AppImage"><b>Linux</b></a> · <a href="../../releases">All releases</a></p>

<p align="center"><img src="docs/images/hero-caption.png" alt="The OpenKinetic panel next to a code editor with a live caption on top: the spoken sentence appears word by word and the newest word pops onto an orange pill" width="100%"></p>

Captions on a stream usually mean an editor after the fact, or a plain line of text from a meeting app. OpenKinetic listens while you talk and animates each word as it is recognised: the newest word pops onto a highlight, sentences fill two lines and turn the page, and a word the recogniser corrects changes in place.

## Why OpenKinetic

- **Reads like a sentence.** The panel is two lines: “Recognise speech with **Chrome (online)**, show it as **orange highlight**.” Tap a blue word to change it, then press Start.
- **On your screen and in OBS.** Captions float over every app in a transparent window, and the same captions are served to OBS as a Browser Source at `http://127.0.0.1:8787/`.
- **Stays on top, where you want it.** Pin the overlay above every window, full-screen apps and presentations included, and put it in any of nine spots on the screen with a live preview in the panel.
- **Switch styles mid-sentence.** Pick another caption style while you talk; the words on screen change look at once, in the overlay and in OBS.
- **No double captions.** The floating overlay is left out of screen recordings by default, so OBS display capture, Zoom and Meet shares only show the OBS caption. One switch puts it back in.
- **16 caption styles, plus 3 live-stream looks for OBS.** From a calm dark card and clean streaming subtitles to liquid glass, comic bubbles, a terminal and a 3D stack, with bundled fonts so they look the same everywhere.
- **Online or fully offline.** Use Google's recognizer through Chrome (free, no API key), or Whisper.cpp on your computer with no network at all.

<p align="center"><img src="docs/images/caption-styles.png" alt="Nine caption styles over a live stream, a slide and a code editor: orange highlight, dark card, news, karaoke, comic, terminal, neon, 3D stack and highlighter" width="100%"></p>

## Caption styles

| Group | Styles |
|---|---|
| Basic | **Orange highlight** (the newest word on an orange pill), **Dark card** |
| Formal | **Streaming**, **News**, **Class**, **Documentary** |
| Fun | **Creator**, **Karaoke**, **Comic**, **Terminal** |
| Wow | **Neon**, **3D stack**, **Glitch**, **Highlighter** |

Words appear as they are spoken, partial words are replaced when the recogniser changes its mind, and long sentences turn the page instead of scrolling off screen. Animations use only transform and opacity and follow your Reduce Motion setting.

## The overlay

The **Overlay di layar** card in the panel holds three settings. Each one applies at once, also during a session, and is remembered for the next launch.

| Setting | Choices |
|---|---|
| Screen recordings | **tidak ikut terekam** (default): left out of OBS display capture, Zoom and Meet shares · **ikut terekam** |
| Layer | **selalu paling atas** (default): above every window, the menu bar and full-screen apps, on every Space · **di atas jendela biasa** |
| Position | Nine spots on a miniature screen, bottom centre by default. On the bottom row the last line of text sits in a subtitle safe area, 8% of the screen height above the Dock, like streaming subtitles. |

The caption style picker stays open while a session runs, so you can change the look without stopping.

## Speech recognition

| | Google via Chrome (default) | Whisper.cpp |
|---|---|---|
| Audio leaves your computer | Yes, Chrome sends it to Google | No |
| Needs internet | Yes | No |
| Cost | Free, no API key | Free |
| Listens to | The microphone chosen in Chrome | A microphone, or system audio on macOS only |
| Setup | Allow the microphone in the Chrome tab it opens | Put a model in the models folder (below) |

OpenKinetic itself has no code that connects to the internet. In Chrome mode it opens a local page in Chrome, protected by a one-time token, and only Chrome talks to Google. Spoken text is never written to logs.

## Use it with OBS

1. Press **Start** in OpenKinetic.
2. In OBS, add a **Browser Source** with the URL `http://127.0.0.1:8787/` (the **Copy** button in the panel copies it), at the size of your canvas.
3. The captions appear in OBS with the style you chose. Stop and Start again to switch styles.

Using OBS Virtual Camera for Google Meet or Zoom? The captions come along in the video.

## Install

Download from the [latest release](../../releases/latest). System audio capture works on macOS only. On Windows and Linux the app listens to the microphone. Chrome (Web Speech) and Whisper.cpp are the supported engines on every system. Whisper.cpp runs offline on the CPU on Windows and Linux, and on Metal on Apple silicon.

### macOS

1. Download **[OpenKinetic-macos-arm64.dmg](https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-macos-arm64.dmg)** (Apple silicon, macOS 13 or later). A `.zip` of the app is there too.
2. Open the DMG and drag **OpenKinetic** to Applications.
3. The app is not notarized yet, so on first launch macOS says it can't verify it. Click **Done**, open **System Settings > Privacy & Security**, scroll down and click **Open Anyway**. Or run:
   ```bash
   xattr -dr com.apple.quarantine /Applications/OpenKinetic.app
   ```
4. Allow the microphone when asked. For system audio in Whisper mode, allow **Screen & System Audio Recording** in System Settings > Privacy & Security.

### Windows

1. Download **[OpenKinetic-windows-x64.exe](https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-windows-x64.exe)** (installer), or the `.msi` from the same release page: [OpenKinetic-windows-x64.msi](https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-windows-x64.msi).
2. The installer is not signed, so SmartScreen shows **Windows protected your PC**. Click **More info**, then **Run anyway**.
3. WebView2 is embedded in the installer; there is nothing else to install. Allow the microphone when Windows asks.

### Linux

1. Download **[OpenKinetic-linux-x64.AppImage](https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-linux-x64.AppImage)** and run:
   ```bash
   chmod +x OpenKinetic-linux-x64.AppImage
   ./OpenKinetic-linux-x64.AppImage
   ```
2. Or download [OpenKinetic-linux-x64.deb](https://github.com/egagofur/OpenKinetic/releases/latest/download/OpenKinetic-linux-x64.deb) and install it with `sudo apt install ./OpenKinetic-linux-x64.deb`.
3. The microphone needs a working ALSA, PulseAudio or PipeWire setup.
4. The Linux builds are produced on Ubuntu 24.04, because the prebuilt ONNX Runtime library needs glibc 2.38 or newer. The AppImage and `.deb` therefore need glibc 2.39+ (Ubuntu 24.04 or newer, Debian 13 or newer, Fedora 40 or newer). Older distributions such as Ubuntu 22.04 are not supported.

### Offline mode (Whisper.cpp)

OpenKinetic does not download models. Put a multilingual Whisper model (for example `ggml-base.bin` from [whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp/tree/main)) and the [Silero VAD](https://github.com/snakers4/silero-vad) model `silero_vad.onnx` in the models folder:

| System | Models folder |
|---|---|
| macOS | `~/Library/Application Support/dev.openkinetic.desktop/models/` |
| Windows | `%APPDATA%\dev.openkinetic.desktop\models\` |
| Linux | `$XDG_DATA_HOME/dev.openkinetic.desktop/models/` (default `~/.local/share/dev.openkinetic.desktop/models/`) |

Set `OPENKINETIC_MODELS` to use another folder. Then choose **Whisper.cpp (offline)** in the panel. Details: [docs/setup-models.md](docs/setup-models.md).

## Build from source

Install Node.js with pnpm and Rust 1.92 or newer (`rustup update stable`), then the tools for your system:

| System | You need |
|---|---|
| macOS | Rust, Xcode Command Line Tools, `cmake` (`brew install cmake`) |
| Windows | Rust with the MSVC toolchain, Visual Studio Build Tools with the C++ workload, `cmake`, LLVM (libclang) |
| Linux | Rust and the packages below |

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev cmake pkg-config build-essential libclang-dev
```

```bash
pnpm install
pnpm bundle:release        # macOS: src-tauri/target/release/bundle/macos/OpenKinetic.app
pnpm bundle:release:dmg    # macOS: also bundle/dmg
pnpm bundle:win            # Windows: bundle/nsis and bundle/msi
pnpm bundle:linux          # Linux: bundle/appimage and bundle/deb
```

All output folders are under `src-tauri/target/release/bundle/`.

Development:

```bash
pnpm tauri dev
pnpm test && pnpm typecheck && pnpm validate:ui
cd src-tauri && cargo test     # also generates the TypeScript event types
```

How the pieces fit: [docs/diagrams/openkinetic-architecture.png](docs/diagrams/openkinetic-architecture.png).

## Extras

`obs-theme/ael-live/` is a complete OBS scene collection (starting soon, camera, screen + camera, split, be right back and ending scenes) with the OpenKinetic caption built in. `python3 scripts/obs_ael_live.py install` sets it up in OBS; the stream details live in `config.js`.

## Status

OpenKinetic is young. It runs on macOS, Windows and Linux; the panel is in Indonesian. System audio uses ScreenCaptureKit and is macOS-only. Issues and pull requests are welcome.

## License

[Apache 2.0](LICENSE)
