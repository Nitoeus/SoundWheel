//! Instant clips: saves the last seconds and puts them into their own list.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use soundwheel_core::clips::{self, CLIPS_FOLDER};
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{AppSettings, Board, Sound};

use super::{Engine, NoticeAction};

const CLIP_ICON: &str = "🎬";

impl Engine {
    pub fn clips_folder(&self) -> PathBuf {
        self.data_dir().join(CLIPS_FOLDER)
    }

    /// Saves what was heard in the last seconds.
    pub fn save_clip(self: &Arc<Self>) {
        self.background("save clip", |engine| {
            let trim = engine.settings.get().clip_auto_trim_silence;
            let text = match engine.clips.save(&engine.clips_folder(), trim) {
                Ok(Some(file)) => {
                    let sound = clip_sound(&file);
                    let id = sound.id.clone();
                    let text = tf("notice_clip_saved", &[("name", &sound.name)]);
                    engine.board.cache.enqueue(&sound.path, true);
                    engine.edit(|s| insert_clip(s, sound));
                    engine
                        .notices
                        .with_action(text.clone(), NoticeAction::Trim(id));
                    text
                }
                Ok(None) => {
                    engine.notices.info(t("notice_clip_empty"));
                    t("notice_clip_empty").to_owned()
                }
                Err(e) => {
                    log::error!("Clip could not be saved: {e}");
                    engine.notices.error(t("notice_clip_failed"));
                    t("notice_clip_failed").to_owned()
                }
            };
            let s = engine.settings.get();
            if s.osd_enabled && s.osd_on_clip {
                engine.show_osd(Some(CLIP_ICON), &text);
            }
        });
    }

    /// Number and size of the saved clips.
    pub fn clip_storage(&self) -> (usize, u64) {
        clips::storage_info(&self.clips_folder())
    }

    /// Clip files that no list uses any more.
    pub fn unused_clips(&self) -> Vec<(PathBuf, u64)> {
        let settings = self.settings.get();
        let used = settings
            .sounds()
            .flat_map(|s| std::iter::once(&s.path).chain(s.variants.iter().flatten()))
            .map(String::as_str);
        clips::unused(&self.clips_folder(), used)
    }

    pub fn delete_clips(&self, files: Vec<(PathBuf, u64)>) {
        let (count, bytes) = clips::delete(files);
        let size = clips::format_bytes(bytes);
        self.notices.info(tf(
            "notice_clips_cleaned",
            &[("count", &count), ("size", &size)],
        ));
    }
}

fn clip_sound(file: &Path) -> Sound {
    Sound {
        name: file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        icon: Some(CLIP_ICON.to_owned()),
        path: file.to_string_lossy().into_owned(),
        ..Default::default()
    }
}

/// Puts the clip at the top of the clips list, which is created when needed.
fn insert_clip(s: &mut AppSettings, sound: Sound) {
    let id = s.clip_board_id.clone().unwrap_or_default();
    if let Some(board) = s.board_mut(&id) {
        board.sounds.insert(0, sound);
        return;
    }
    let mut board = Board::named(t("clips_list"), CLIP_ICON);
    s.clip_board_id = Some(board.id.clone());
    board.sounds.push(sound);
    s.boards.push(board);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_share_one_list_with_the_newest_first() {
        let mut s = AppSettings::default();
        s.normalize();
        insert_clip(&mut s, clip_sound(Path::new(r"C:\c\first.wav")));
        insert_clip(&mut s, clip_sound(Path::new(r"C:\c\second.wav")));
        assert_eq!(s.boards.len(), 2);
        let names: Vec<_> = s.boards[1].sounds.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["second", "first"]);
        s.boards.pop(); // the user deleted the list
        insert_clip(&mut s, clip_sound(Path::new("third.wav")));
        assert_eq!(s.boards[1].sounds.len(), 1);
    }
}
