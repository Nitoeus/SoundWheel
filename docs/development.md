# Developing SoundWheel

**English** · [Türkçe](development.tr.md) · [Back to the README](../README.md)

## Setup

1. [Rust](https://rustup.rs) 1.100 or later.
2. Visual Studio or its Build Tools with "Desktop development with C++". Rust and the microphone module need it.
3. [Inno Setup 6](https://jrsoftware.org/isinfo.php), only for the installer.

## Build and test

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run -p soundwheel
```

With `SOUNDWHEEL_DATA_DIR`, a test copy has settings of its own and runs next to an installed SoundWheel:

```powershell
$env:SOUNDWHEEL_DATA_DIR = "$env:TEMP\SoundWheel-Test"
```

Tests that play or record on real devices only run when asked for:

```powershell
cargo test -p soundwheel-audio -- --ignored
```

This builds the microphone module and runs its test. Without `SoundWheelApo.dll` next to the program, everything but installing the module works:

```powershell
powershell -ExecutionPolicy Bypass -File native\build.ps1 -RunTests
```

This writes the installer, the portable version and their checksums to `releases/`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

## Structure

| Folder | Content |
|---|---|
| `crates/` | The program, split by responsibility |
| `native/` | The microphone module and RNNoise |
| `locales/` | All texts, in English and Turkish; every key is in both files |
| `assets/` | Icon, logo and the emoji lists |
| `scripts/` | Collecting licenses and packaging |
| `docs/` | Guide and pictures |

| Crate | Responsibility |
|---|---|
| `app` | `engine` connects the parts and works without a window; `ui` is the window, made with egui |
| `platform` | Hotkeys, the wheel, notifications, tray icon, autostart, setup of the module, updates |
| `audio` | Decoding, mixing, output, instant clips and the connection to the module |
| `core` | Settings, lists, packs, emojis, texts and the geometry of the wheel; no Windows code |

Windows loads the microphone module into its audio service. That needs a COM DLL, so it is written in C++, and it must never wait or allocate memory while it handles sound. The program sends sounds through shared memory; both sides describe its layout, in `crates/audio/src/mic/protocol.rs` and in `native/SoundWheelApo`.

Installing the module needs administrator rights. The program starts itself again for that step only and never runs with them otherwise.

Colors, sizes and fonts are in `crates/app/src/ui/theme.rs`.

## Releasing

Set the version in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, add a section at the top of `CHANGELOG.md`, and push a tag such as `v1.1.0`. GitHub Actions tests, builds and publishes the packages with that section as the release notes. The program finds updates by the name of the repository and of these files, so neither may change.

A changed module needs a higher version in its resource file; installed copies then ask for a repair.
