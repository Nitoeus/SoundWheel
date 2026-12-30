//! Changes to the lists and their sounds.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use soundwheel_audio::{Length, suggest_volume};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{AppSettings, Board, Sound, clean_file_name};
use soundwheel_core::pack::{self, PACK_EXTENSION, audio_files_in, find_missing, is_pack_file};
use soundwheel_core::{AUDIO_EXTENSIONS, emoji, importer, is_audio_file};

use super::{Engine, NoticeAction, capture};

const PACKS_FOLDER: &str = "Packs";
const RANDOM_ICON: &str = "🎲";
const DEFAULT_ICON: &str = "🎵";

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Creates the library entry for a file.
fn new_sound(file: &Path, stored: &Path, s: &AppSettings) -> Sound {
    let stem = file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let name = if s.auto_format_names {
        clean_file_name(&text(file))
    } else {
        stem.clone()
    };
    let icon = if s.auto_emoji {
        emoji::guess(&stem).map(str::to_owned)
    } else {
        None
    };
    Sound {
        name,
        icon,
        path: text(stored),
        ..Default::default()
    }
}

/// Removes a sound and returns what is needed to restore it.
fn take_sound(s: &mut AppSettings, id: &str) -> Option<(String, usize, Sound)> {
    let board = s
        .boards
        .iter_mut()
        .find(|b| b.sounds.iter().any(|x| x.id == id))?;
    let index = board.sounds.iter().position(|x| x.id == id)?;
    Some((board.id.clone(), index, board.sounds.remove(index)))
}

/// Moves a sound in front of position `index` of a list (its own or another one).
fn move_sound(s: &mut AppSettings, id: &str, board_id: &str, index: usize) {
    if s.board(board_id).is_none() {
        return;
    }
    let Some((from, old_index, sound)) = take_sound(s, id) else {
        return;
    };
    let Some(board) = s.board_mut(board_id) else {
        return;
    };
    // Removing it from the same list shifted the later positions.
    let shift = usize::from(from == board_id && old_index < index);
    board
        .sounds
        .insert((index - shift).min(board.sounds.len()), sound);
}

/// Moves a list in front of position `index`.
fn move_board(s: &mut AppSettings, id: &str, index: usize) {
    let Some(from) = s.boards.iter().position(|b| b.id == id) else {
        return;
    };
    let board = s.boards.remove(from);
    let target = index - usize::from(from < index);
    s.boards.insert(target.min(s.boards.len()), board);
}

/// Removes the sounds with one of these files and returns them with their positions.
fn take_files(board: &mut Board, files: &HashSet<String>) -> Vec<(usize, Sound)> {
    let (taken, kept) = std::mem::take(&mut board.sounds)
        .into_iter()
        .enumerate()
        .partition(|(_, x)| files.contains(&x.path));
    let kept: Vec<(usize, Sound)> = kept;
    board.sounds = kept.into_iter().map(|(_, x)| x).collect();
    taken
}

/// Undoes a removal.
fn restore(s: &mut AppSettings, action: NoticeAction) {
    match action {
        NoticeAction::RestoreSounds {
            board_id,
            mut sounds,
        } => {
            for (_, sound) in &mut sounds {
                drop_taken_hotkey(s, sound);
            }
            // The list may be gone by now; then the sounds go to the selected one.
            let id = s
                .board(&board_id)
                .or(s.selected_board())
                .map(|b| b.id.clone());
            let Some(board) = id.and_then(|id| s.board_mut(&id)) else {
                return;
            };
            for (index, sound) in sounds {
                board.sounds.insert(index.min(board.sounds.len()), sound);
            }
        }
        NoticeAction::RestoreBoard { index, mut board } => {
            for sound in &mut board.sounds {
                drop_taken_hotkey(s, sound);
            }
            s.selected_board_id = Some(board.id.clone());
            s.boards.insert(index.min(s.boards.len()), *board);
        }
        NoticeAction::RestoreHotkeys(former) => capture::restore(s, former),
        NoticeAction::Trim(_) | NoticeAction::ShowUpdate => {}
    }
}

/// While the sound was removed, its hotkey may have been given to something else.
fn drop_taken_hotkey(s: &AppSettings, sound: &mut Sound) {
    sound.hotkey = sound.hotkey.filter(|h| !s.is_bound(*h));
}

impl Engine {
    // ---- Playing ------------------------------------------------------------------------

    pub fn toggle_sound(&self, id: &str) {
        if let Some(sound) = self.settings.get().sound(id) {
            self.board.toggle(sound);
        }
    }

    pub fn play_random(&self, by_hotkey: bool) {
        let settings = self.settings.get();
        let Some(board) = settings.selected_board() else {
            return;
        };
        if let (Some(sound), true) = (self.board.play_random(board), by_hotkey)
            && settings.osd_enabled
            && settings.osd_on_play
        {
            self.show_osd(Some(RANDOM_ICON), &sound.name);
        }
    }

    pub(super) fn osd_for_sound(&self, sound: &Sound) {
        let s = self.settings.get();
        if s.osd_enabled && s.osd_on_play {
            self.show_osd(
                Some(sound.icon.as_deref().unwrap_or(DEFAULT_ICON)),
                &sound.name,
            );
        }
    }

    /// Why a sound cannot be played, in words.
    pub fn problem(&self, sound: &Sound) -> Option<&'static str> {
        match self.board.cache.length(&sound.path)? {
            Length::Missing => Some(t("missing_row_hint")),
            Length::Unreadable => Some(t("unreadable_row_hint")),
            Length::Ms(_) => None,
        }
    }

    // ---- Lists --------------------------------------------------------------------------

    pub fn select_board(&self, id: &str) {
        let settings = self.settings.get();
        let Some(board) = settings.board(id) else {
            return;
        };
        self.edit(|s| s.selected_board_id = Some(id.to_owned()));
        self.board.preload_board(board);
    }

    /// Returns the id of the new list.
    pub fn add_board(&self) -> String {
        let board = Board::named(t("new_list"), DEFAULT_ICON);
        let id = board.id.clone();
        self.edit(|s| {
            s.selected_board_id = Some(board.id.clone());
            s.boards.push(board);
        });
        id
    }

    /// Deletes a list; the notice can bring it back. One list always stays.
    pub fn delete_board(&self, id: &str) {
        let removed = self.edit(|s| {
            let index = s
                .boards
                .iter()
                .position(|b| b.id == id)
                .filter(|_| s.boards.len() > 1)?;
            let board = s.boards.remove(index);
            if s.selected_board_id.as_deref() == Some(id) {
                let next = &s.boards[index.min(s.boards.len() - 1)];
                s.selected_board_id = Some(next.id.clone());
            }
            Some((index, board))
        });
        if let Some((index, board)) = removed {
            for sound in &board.sounds {
                self.board.stop(&sound.id);
            }
            let text = tf("notice_list_deleted", &[("name", &board.name)]);
            let board = Box::new(board);
            self.notices
                .with_action(text, NoticeAction::RestoreBoard { index, board });
        }
    }

    pub fn move_board(&self, id: &str, index: usize) {
        self.edit(|s| move_board(s, id, index));
    }

    // ---- Sounds -------------------------------------------------------------------------

    pub fn move_sound(&self, id: &str, board_id: &str, index: usize) {
        self.edit(|s| move_sound(s, id, board_id, index));
    }

    /// Removes a sound from its list; the notice can bring it back. The file stays.
    pub fn remove_sound(&self, id: &str) {
        self.board.stop(id);
        if let Some((board_id, index, sound)) = self.edit(|s| take_sound(s, id)) {
            let text = tf("notice_sound_removed", &[("name", &sound.name)]);
            let sounds = vec![(index, sound)];
            self.notices
                .with_action(text, NoticeAction::RestoreSounds { board_id, sounds });
        }
    }

    /// Undoes a removal.
    pub fn restore(&self, action: NoticeAction) {
        self.edit(|s| restore(s, action));
    }

    /// Adds files, folders and sound packs to a list.
    pub fn add_paths(self: &Arc<Self>, board_id: String, paths: Vec<PathBuf>) {
        self.background("add sounds", move |engine| {
            let (packs, others): (Vec<_>, Vec<_>) =
                paths.into_iter().partition(|p| is_pack_file(p));
            packs.iter().for_each(|p| engine.import_pack(p));
            let files: Vec<PathBuf> = others
                .iter()
                .flat_map(|p| {
                    if p.is_dir() {
                        audio_files_in(p)
                    } else {
                        vec![p.clone()]
                    }
                })
                .filter(|p| is_audio_file(p))
                .collect();
            if files.is_empty() {
                if packs.is_empty() {
                    engine.notices.info(t("notice_no_audio"));
                }
                return;
            }
            let settings = engine.settings.get();
            let sounds: Vec<Sound> = files
                .iter()
                .map(|f| new_sound(f, &importer::import(f, engine.data_dir()), &settings))
                .collect();
            for sound in &sounds {
                engine.board.cache.enqueue(&sound.path, false);
            }
            let added = engine.edit(|s| {
                let Some(board) = s.board_mut(&board_id) else {
                    return 0;
                };
                let before = board.sounds.len();
                for sound in sounds {
                    if !board.contains_path(&sound.path) {
                        board.sounds.push(sound);
                    }
                }
                board.sounds.len() - before
            });
            let text = match (added, files.len() - added) {
                (0, _) => t("notice_already_added").to_owned(),
                (n, 0) => tf("notice_added", &[("count", &n)]),
                (n, skipped) => tf("notice_added_some", &[("count", &n), ("skipped", &skipped)]),
            };
            engine.notices.info(text);
        });
    }

    pub fn choose_files(self: &Arc<Self>, board_id: String) {
        self.with_dialog(
            |d| {
                d.add_filter(t("filter_audio"), &AUDIO_EXTENSIONS)
                    .add_filter(t("filter_pack"), &[PACK_EXTENSION])
                    .pick_files()
            },
            move |engine, files| engine.add_paths(board_id, files),
        );
    }

    pub fn choose_folder(self: &Arc<Self>, board_id: String) {
        self.with_dialog(
            |d| d.pick_folder(),
            move |engine, folder| engine.add_paths(board_id, vec![folder]),
        );
    }

    /// Sets the volume so that the sound is as loud as the others. Returns false when the
    /// file cannot be read.
    fn normalize_now(&self, sound: &Sound) -> bool {
        let Ok(data) = self.board.cache.get(&sound.path) else {
            return false;
        };
        let volume = suggest_volume(&data, sound.trim_start_ms, sound.trim_end_ms);
        self.edit(|s| {
            if let Some(sound) = s.sound_mut(&sound.id) {
                sound.volume = volume;
            }
        });
        true
    }

    pub fn normalize_sounds(self: &Arc<Self>, sounds: Vec<Sound>) {
        self.background("normalize", move |engine| {
            let done = sounds.iter().filter(|s| engine.normalize_now(s)).count();
            engine
                .notices
                .info(tf("notice_normalized", &[("count", &done)]));
        });
    }

    /// Gives every sound without an emoji a matching one.
    pub fn fill_emojis(&self, board_id: &str) {
        let filled = self.edit(|s| {
            let Some(board) = s.board_mut(board_id) else {
                return 0;
            };
            let mut filled = 0;
            for sound in board.sounds.iter_mut().filter(|x| x.icon.is_none()) {
                sound.icon = emoji::guess(&sound.name).map(str::to_owned);
                filled += usize::from(sound.icon.is_some());
            }
            filled
        });
        self.notices
            .info(tf("notice_emojis_filled", &[("count", &filled)]));
    }

    pub fn choose_variants(self: &Arc<Self>, sound_id: String) {
        self.with_dialog(
            |d| {
                d.add_filter(t("filter_audio"), &AUDIO_EXTENSIONS)
                    .pick_files()
            },
            move |engine, files| {
                let stored: Vec<String> = files
                    .iter()
                    .map(|f| text(&importer::import(f, engine.data_dir())))
                    .collect();
                engine.edit(|s| {
                    if let Some(sound) = s.sound_mut(&sound_id) {
                        sound.variants.get_or_insert_default().extend(stored);
                        sound.normalize(); // removes duplicates
                    }
                });
            },
        );
    }

    // ---- Missing files --------------------------------------------------------------------

    /// Points sounds to new files.
    fn relink(&self, found: Vec<(String, PathBuf)>) -> usize {
        let found: Vec<(String, String)> = found
            .into_iter()
            .map(|(id, file)| (id, text(&importer::import(&file, self.data_dir()))))
            .collect();
        for (_, path) in &found {
            self.board.cache.forget(path);
            self.board.cache.enqueue(path, false);
        }
        let count = found.len();
        self.edit(|s| {
            for (id, path) in found {
                if let Some(sound) = s.sound_mut(&id) {
                    sound.path = path;
                }
            }
        });
        count
    }

    pub fn choose_new_file(self: &Arc<Self>, sound_id: String) {
        self.with_dialog(
            |d| {
                d.add_filter(t("filter_audio"), &AUDIO_EXTENSIONS)
                    .pick_file()
            },
            move |engine, file| {
                engine.relink(vec![(sound_id, file)]);
            },
        );
    }

    pub fn find_missing_in_folder(self: &Arc<Self>, board_id: String) {
        self.with_dialog(
            |d| d.pick_folder(),
            move |engine, folder| {
                let settings = engine.settings.get();
                let Some(board) = settings.board(&board_id) else {
                    return;
                };
                let count = engine.relink(find_missing(board, &folder));
                let text = if count == 0 {
                    t("notice_none_found").to_owned()
                } else {
                    tf("notice_relinked", &[("count", &count)])
                };
                engine.notices.info(text);
            },
        );
    }

    /// Removes sounds whose file no longer exists; the notice can bring them back.
    pub fn remove_missing(self: &Arc<Self>, board_id: String) {
        self.background("remove missing", move |engine| {
            let settings = engine.settings.get();
            let Some(board) = settings.board(&board_id) else {
                return;
            };
            // Drives that sleep or are gone answer late, so nothing may wait for this.
            let missing: HashSet<String> = board
                .sounds
                .iter()
                .filter(|x| !Path::new(&x.path).exists())
                .map(|x| x.path.clone())
                .collect();
            let sounds = engine.edit(|s| {
                s.board_mut(&board_id)
                    .map(|b| take_files(b, &missing))
                    .unwrap_or_default()
            });
            let text = tf("notice_missing_removed", &[("count", &sounds.len())]);
            if sounds.is_empty() {
                engine.notices.info(text);
                return;
            }
            for (_, sound) in &sounds {
                engine.board.stop(&sound.id);
            }
            engine
                .notices
                .with_action(text, NoticeAction::RestoreSounds { board_id, sounds });
        });
    }

    // ---- Packs ------------------------------------------------------------------------------

    pub fn choose_export(self: &Arc<Self>, board_id: String) {
        let settings = self.settings.get();
        let Some(board) = settings.board(&board_id).cloned() else {
            return;
        };
        let allowed = |c: &char| !r#"\/:*?"<>|"#.contains(*c) && !c.is_control();
        let name: String = board.name.chars().filter(allowed).collect();
        self.with_dialog(
            move |d| {
                d.add_filter(t("filter_pack"), &[PACK_EXTENSION])
                    .set_file_name(format!("{name}.{PACK_EXTENSION}"))
                    .save_file()
            },
            move |engine, target| match pack::export(&board, &target) {
                Ok(r) if r.missing > 0 => engine.notices.info(tf(
                    "notice_exported_some",
                    &[("count", &r.exported), ("missing", &r.missing)],
                )),
                Ok(r) => engine
                    .notices
                    .info(tf("notice_exported", &[("count", &r.exported)])),
                Err(e) => engine
                    .notices
                    .error(tf("notice_export_failed", &[("error", &e)])),
            },
        );
    }

    pub fn choose_import(self: &Arc<Self>) {
        self.with_dialog(
            |d| {
                d.add_filter(t("filter_pack"), &[PACK_EXTENSION])
                    .pick_files()
            },
            |engine, files| files.iter().for_each(|f| engine.import_pack(f)),
        );
    }

    fn import_pack(&self, file: &Path) {
        match pack::import(file, &self.data_dir().join(PACKS_FOLDER)) {
            Ok(board) => {
                board
                    .sounds
                    .iter()
                    .for_each(|s| self.board.cache.enqueue(&s.path, false));
                let count = board.sounds.len();
                let text = tf(
                    "notice_imported",
                    &[("name", &board.name), ("count", &count)],
                );
                self.edit(|s| {
                    s.selected_board_id = Some(board.id.clone());
                    s.boards.push(board);
                });
                self.notices.info(text);
            }
            Err(e) => {
                log::warn!("{} could not be imported: {e}", file.display());
                self.notices.error(t("notice_import_failed"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soundwheel_core::model::{ALT, HotkeyBinding};

    fn settings() -> AppSettings {
        let board = |id: &str, sounds: &[&str]| Board {
            id: id.into(),
            sounds: sounds
                .iter()
                .map(|x| Sound {
                    id: (*x).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let boards = vec![
            board("A", &["1", "2", "3"]),
            board("B", &["4"]),
            board("C", &[]),
        ];
        AppSettings {
            boards,
            ..Default::default()
        }
    }

    fn order(s: &AppSettings, board: &str) -> String {
        s.board(board)
            .unwrap()
            .sounds
            .iter()
            .map(|x| x.id.as_str())
            .collect()
    }

    #[test]
    fn sounds_move_within_and_between_lists() {
        let mut s = settings();
        move_sound(&mut s, "1", "A", 3);
        assert_eq!(order(&s, "A"), "231");
        move_sound(&mut s, "1", "A", 0);
        assert_eq!(order(&s, "A"), "123");
        move_sound(&mut s, "2", "A", 2); // dropped right below itself
        assert_eq!(order(&s, "A"), "123");
        move_sound(&mut s, "2", "B", usize::MAX);
        assert_eq!((order(&s, "A"), order(&s, "B")), ("13".into(), "42".into()));
        move_sound(&mut s, "2", "missing", 0);
        assert_eq!(order(&s, "B"), "42");
    }

    #[test]
    fn lists_can_be_reordered() {
        let mut s = settings();
        let order = |s: &AppSettings| s.boards.iter().map(|b| b.id.as_str()).collect::<String>();
        move_board(&mut s, "A", 3);
        assert_eq!(order(&s), "BCA");
        move_board(&mut s, "A", 0);
        assert_eq!(order(&s), "ABC");
        move_board(&mut s, "B", 2);
        assert_eq!(order(&s), "ABC");
    }

    #[test]
    fn undo_does_not_assign_a_hotkey_twice() {
        let mut s = settings();
        let hotkey = Some(HotkeyBinding::new(ALT, 0x31));
        s.sound_mut("2").unwrap().hotkey = hotkey;
        let (board_id, index, sound) = take_sound(&mut s, "2").unwrap();
        s.sound_mut("4").unwrap().hotkey = hotkey;
        let sounds = vec![(index, sound)];
        restore(&mut s, NoticeAction::RestoreSounds { board_id, sounds });
        assert_eq!(order(&s, "A"), "123");
        assert_eq!(
            (s.sound("2").unwrap().hotkey, s.sound("4").unwrap().hotkey),
            (None, hotkey)
        );

        let board = Box::new(s.boards.remove(1));
        s.sound_mut("1").unwrap().hotkey = hotkey;
        restore(&mut s, NoticeAction::RestoreBoard { index: 1, board });
        assert_eq!(s.sound("4").unwrap().hotkey, None);
        assert_eq!(s.boards.len(), 3);
    }

    #[test]
    fn undo_works_after_the_list_was_deleted() {
        let mut s = settings();
        let (board_id, index, sound) = take_sound(&mut s, "4").unwrap();
        s.boards.remove(1);
        s.selected_board_id = Some("C".into());
        let sounds = vec![(index, sound)];
        restore(&mut s, NoticeAction::RestoreSounds { board_id, sounds });
        assert_eq!(order(&s, "C"), "4");
    }

    #[test]
    fn removed_missing_sounds_return_to_their_places() {
        let mut s = settings();
        s.sound_mut("2").unwrap().path = "kept.wav".into();
        let missing = HashSet::from([String::new()]);
        let sounds = take_files(s.board_mut("A").unwrap(), &missing);
        assert_eq!(order(&s, "A"), "2");
        let board_id = "A".to_owned();
        restore(&mut s, NoticeAction::RestoreSounds { board_id, sounds });
        assert_eq!(order(&s, "A"), "123");
    }

    #[test]
    fn new_sounds_follow_the_settings() {
        let file = Path::new(r"C:\x\crazy_cat-meow.mp3");
        let mut s = AppSettings::default();
        let sound = new_sound(file, Path::new(r"D:\s.mp3"), &s);
        assert_eq!(
            (sound.name.as_str(), sound.path.as_str()),
            ("Crazy Cat Meow", r"D:\s.mp3")
        );
        assert!(sound.icon.is_some());
        s.auto_emoji = false;
        s.auto_format_names = false;
        let sound = new_sound(file, file, &s);
        assert_eq!((sound.name.as_str(), sound.icon), ("crazy_cat-meow", None));
    }
}
