# SoundWheel guide

**English** · [Türkçe](guide.tr.md) · [Back to the README](../README.md)

The window can be closed at any time: hotkeys and the wheel keep working, and the icon next to the clock opens it again. "Quit" in the menu of that icon ends everything.

## Sounds and lists

Drag files or whole folders into the window, or use the buttons at the top. WAV, MP3, OGG, FLAC, M4A and WMA work. SoundWheel copies them into its own folder, so the originals may be moved or deleted.

- **Play:** double-click a sound, press its round button, or use its hotkey.
- **Hotkey:** click the field in its row and press the new key or combination. The cross removes it.
- **Volume and speed:** in the row of each sound. The speed also changes the pitch.
- **Order:** drag sounds up and down, or onto another list on the left. Lists can be dragged as well.
- **Right-click** a sound, or press its three dots, for everything else:
  - "Trim" cuts the start and the end. The file itself does not change.
  - "Loop playback" repeats the sound until you stop it. "Hold to play" plays it only while its key is held.
  - "Normalize level" sets the volume so that the sound is about as loud as the others.
  - "Add random variants" lets one entry pick a random file every time.
  - "Relink file" finds a sound again whose file was moved.

Removing a sound or a list can be undone in the message that appears. The files stay in the folder.

| Key in the window | |
|---|---|
| Ctrl + F | Search |
| Up, Down | Select a sound |
| Enter | Play or stop it |
| F2 | Rename |
| Ctrl + K | Trim |
| Delete | Remove from the list |

## The wheel

Hold its hotkey (Alt + Q), move towards a sound and let go. In the middle, or with a right click, nothing plays. The mouse wheel shows the next page, and after the last page the next list. The menu of a list decides whether it is on the wheel at all.

In "Wheel & Hotkeys" you choose the size, whether it opens in the center or at the pointer, and whether the game receives keys and mouse movement meanwhile. Games in exclusive fullscreen cover the wheel; use windowed or borderless mode there.

## Microphone

"Install" in the microphone settings adds a module to that microphone. Windows asks for administrator permission, and all sound stops for a moment, because the audio service restarts. Restart Discord or the game afterwards. Keep your normal microphone selected everywhere.

- **Status** says whether others hear your sounds right now.
- **Sound level in microphone** is independent of what you hear yourself.
- **Mute my mic while playing** sends only the sound, not your voice.
- **Clean background noise** filters your voice, not the sounds. Turn off the noise suppression of Discord, or it will remove your sounds.
- **Lower mic when not speaking** also blocks key and mouse clicks between words. Raise the threshold if too much gets through.
- **Hear myself** plays your microphone in your headphones.

"Needs repair" appears when a new version brings a new module, or when an update of Windows or of a driver switched it off. "Repair" installs it again.

## Push-to-Talk

If the game or Discord only transmits while a key is held, choose the same key here. SoundWheel holds it while a sound goes to the microphone and lets go shortly after. Profiles choose another key for the program in front; enter its name without `.exe`, for example `cs2`.

Some games forbid programs that press keys. Check the rules first.

## Instant clip

When it is on, the last 5 to 30 seconds of everything you hear are kept in memory. Alt + C saves them to the list "Clips". Nothing is written before that. "Clean up unused" deletes clip files that no list uses any more, after asking.

Other people may be in the recording. Ask them before you share it.

## Packs

The menu of a list saves it as a `.swpack` file with its sounds, emojis and settings. To open one, drag it into the window or use the arrow next to "Lists". A pack can hold up to 5000 sounds and 2 GB. Hotkeys are not part of it.

## Files and settings

Everything is in `%APPDATA%\SoundWheel`: `settings.json`, the copied sounds (`Sounds`) and a log. "Open data folder" in the settings shows it. If you used SoundWheel 2 before version 1.0, its folder `SoundWheel 2` stays in use. Settings and sounds of SoundWheel Lite are copied at the first start.

The environment variable `SOUNDWHEEL_DATA_DIR` sets another folder.

## Uninstalling

The uninstaller asks whether to remove the microphone module too, and Windows then asks for permission. If you use the portable version, remove the module in the microphone settings before you delete the program. Your sounds and settings stay in the data folder until you delete it.
