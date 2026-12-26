<div align="center">
  <img src="assets/logo.png" alt="" width="96" height="96" />
  <h1>SoundWheel</h1>
  <p><strong>A soundboard with a wheel for games and voice chat, for Windows.</strong></p>
  <p>Hold a key, point at a sound, let go: you hear it in your headphones,<br />and your friends hear it through your normal microphone.</p>
  <p>
    <a href="https://github.com/Nitoeus/SoundWheel/releases/latest"><strong>Download</strong></a> ·
    <a href="docs/guide.md">Guide</a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="LICENSE">GPL-3.0</a>
  </p>
  <p><strong>English</strong> · <a href="README.tr.md">Türkçe</a></p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-en-dark.png" />
    <img src="docs/images/hero-en-light.png" alt="A list of sounds with emojis, hotkeys, volume and speed" width="1000" />
  </picture>
</p>

## What it does

### A wheel over your game

Hold <kbd>Alt</kbd> + <kbd>Q</kbd>, move towards a sound and let go. You need no second screen and no list of hotkeys to remember. Lists with more than 12 sounds get several pages; the mouse wheel switches between pages and lists.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/wheel-en-dark.png" />
    <img src="docs/images/wheel-en-light.png" alt="The wheel with eight sounds, one of them selected" width="420" />
  </picture>
</p>

### Straight into your microphone

A small module adds the sounds to your normal microphone. There is no virtual cable to set up and no other microphone to select in Discord or the game. It can also remove background noise from your voice with RNNoise, without touching the sounds.

If a game or chat needs Push-to-Talk, SoundWheel holds that key while a sound plays, with a different key for every game if you like.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/mic-en-dark.png" />
    <img src="docs/images/mic-en-light.png" alt="The microphone settings" width="900" />
  </picture>
</p>

### Sounds the way you want them

- Every sound has its own emoji, hotkey, volume and speed.
- Trim the start and end without changing the file, repeat a sound, play it only while the key is held, or let one entry pick from several random files.
- **Instant clip** keeps the last 5 to 30 seconds of what you heard in memory and turns them into a new sound with one key. It is off until you turn it on.
- Share a whole list as one `.swpack` file.
- Light and dark theme, eight accent colors, English and Turkish.

Everything is described in the **[guide](docs/guide.md)**.

## Download

Needs Windows 10 or 11 (64-bit). Get one of these from the [latest release](https://github.com/Nitoeus/SoundWheel/releases/latest):

| File | |
| --- | --- |
| `SoundWheel-*-Setup.exe` | Installer, no administrator rights |
| `SoundWheel-*-Portable.zip` | Portable, nothing to install |

The files are not signed, so Windows SmartScreen may warn you. To check a download, compare it with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\SoundWheel-*-Setup.exe
```

## Getting started

1. Drag sound files into the window. WAV, MP3, OGG, FLAC, M4A and WMA work.
2. To let others hear them, open **Settings, Microphone** and press **Install** next to your microphone. Windows asks for administrator permission once.
3. Restart Discord or your game, and play.

| Key | |
| --- | --- |
| <kbd>Alt</kbd> + <kbd>Q</kbd> | Hold to open the wheel |
| <kbd>Alt</kbd> + <kbd>W</kbd> | Stop all sounds |
| <kbd>Alt</kbd> + <kbd>C</kbd> | Save an instant clip, when it is turned on |

All keys can be changed in the settings. Closing the window keeps SoundWheel running next to the clock; right-click that icon to quit.

## Updates

SoundWheel looks for a newer version on GitHub when it starts and once a day, and only tells you about it. Nothing is downloaded until you press **Update**; the installer is then checked against its SHA-256 sum before it runs. The portable version opens the download page instead.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/update-en-dark.png" />
    <img src="docs/images/update-en-light.png" alt="A newer version in the settings" width="640" />
  </picture>
</p>

## Security and privacy

- No account, no tracking. Your sounds and your voice never leave your computer through SoundWheel. It goes online only to look for updates on GitHub, which can be turned off.
- Hotkeys need to see key presses while a game has the focus. SoundWheel only compares them with the keys you chose; what you type is neither stored nor sent.
- Nothing is injected into games. The microphone module runs inside the audio service of Windows. It is optional, and the same page removes it again.
- While the module is installed, other programs running under your account could also send sound to it. Uninstall it if you do not want that.
- Some games forbid programs that press keys. Push-to-Talk does that, so check the rules of your game before you turn it on.
- Settings and copies of your sounds stay in `%APPDATA%\SoundWheel`. They are **not encrypted**.

## Building

Needs [Rust](https://rustup.rs), Visual Studio with C++ and [Inno Setup 6](https://jrsoftware.org/isinfo.php). The steps are in [Developing SoundWheel](docs/development.md).

## License

[GNU GPL v3.0](LICENSE) — © 2026 Nitoeus.

SoundWheel uses [RNNoise](https://github.com/xiph/rnnoise) under the BSD license and [egui](https://github.com/emilk/egui) under MIT or Apache 2.0. The licenses of all parts are in the `licenses` folder of each download.
