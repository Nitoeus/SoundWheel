//! Keyboard shortcuts of the list.

use eframe::egui::{Context, Key};

use super::matching;
use crate::ui::{App, View};

impl App {
    /// Keys for the selected sound: arrows, Enter, F2, Delete, Ctrl+K.
    pub(in crate::ui) fn sound_shortcuts(&mut self, ctx: &Context, view: &View) {
        let Some(board) = view.settings.selected_board() else {
            return;
        };
        let shown = matching(board, &self.search);
        let current = shown
            .iter()
            .position(|(_, s)| Some(&s.id) == self.selected_sound.as_ref());
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        let step = i32::from(pressed(Key::ArrowDown)) - i32::from(pressed(Key::ArrowUp));
        if step != 0 && !shown.is_empty() {
            let last = shown.len() as i32 - 1;
            let next = current.map_or(0, |i| (i as i32 + step).clamp(0, last));
            self.selected_sound = Some(shown[next as usize].1.id.clone());
            self.scroll_to = Some(next as usize);
            return;
        }
        let Some(sound) = current.map(|i| shown[i].1) else {
            return;
        };
        if pressed(Key::Enter) {
            self.engine.toggle_sound(&sound.id);
        } else if pressed(Key::F2) {
            self.rename_sound(sound);
        } else if pressed(Key::Delete) {
            self.engine.remove_sound(&sound.id);
        } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::K)) {
            self.open_trim(&sound.id);
        }
    }
}
