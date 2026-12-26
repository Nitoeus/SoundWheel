//! Windows in front of the main window; one at a time.

mod emoji;
mod rename;
mod trim;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{Align, Color32, Context, Frame, Id, Layout, Margin, Modal, RichText, Ui};
use soundwheel_core::clips::format_bytes;
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::Sound;

use super::theme::{bold, icons, palette};
use super::widgets::{Kind, button, icon_button};
use super::{App, View};
use crate::engine::Engine;

pub use emoji::EmojiTarget;
pub use rename::RenameTarget;

use emoji::EmojiDialog;
use rename::RenameDialog;
use trim::TrimDialog;

pub enum Dialog {
    Rename(RenameDialog),
    Emoji(EmojiDialog),
    Trim(Box<TrimDialog>),
    /// Files to delete, with their size.
    CleanClips(Vec<(PathBuf, u64)>),
}

impl Dialog {
    pub fn rename(target: RenameTarget, name: &str) -> Self {
        Self::Rename(RenameDialog::new(target, name))
    }

    pub fn emoji(target: EmojiTarget) -> Self {
        Self::Emoji(EmojiDialog::new(target))
    }

    pub fn trim(engine: &Arc<Engine>, sound: &Sound) -> Self {
        Self::Trim(Box::new(TrimDialog::new(engine, sound)))
    }

    fn width(&self) -> f32 {
        match self {
            Self::Rename(_) => 360.0,
            Self::Emoji(_) => 452.0,
            Self::Trim(_) => 640.0,
            Self::CleanClips(_) => 400.0,
        }
    }

    /// Returns true when the dialog is finished.
    fn show(&mut self, ui: &mut Ui, engine: &Arc<Engine>, view: &View) -> bool {
        match self {
            Self::Rename(dialog) => dialog.show(ui, engine),
            Self::Emoji(dialog) => dialog.show(ui, engine),
            Self::Trim(dialog) => dialog.show(ui, engine, view),
            Self::CleanClips(files) => clean_clips(ui, engine, files),
        }
    }

    fn close(&self, engine: &Engine) {
        if let Self::Trim(dialog) = self {
            dialog.stop_preview(engine);
        }
    }
}

impl App {
    pub(super) fn show_dialog(&mut self, ctx: &Context, view: &View) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let p = palette();
        let frame = Frame::new()
            .fill(p.raised)
            .corner_radius(14)
            .shadow(ctx.global_style().visuals.window_shadow)
            .inner_margin(Margin::same(20));
        let modal = Modal::new(Id::unique("dialog"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(130))
            .show(ctx, |ui| {
                let limit = ctx.content_rect().width() - 80.0;
                ui.set_width(dialog.width().min(limit));
                dialog.show(ui, &self.engine, view)
            });
        if modal.inner || modal.should_close() {
            dialog.close(&self.engine);
        } else {
            self.dialog = Some(dialog);
        }
    }
}

/// Title with a close button; returns true when that was clicked.
fn title(ui: &mut Ui, text: &str) -> bool {
    let mut closed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).font(bold(17.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            closed = icon_button(ui, icons::CLOSE, t("close"), false).clicked();
        });
    });
    ui.add_space(8.0);
    closed
}

fn clean_clips(ui: &mut Ui, engine: &Engine, files: &mut Vec<(PathBuf, u64)>) -> bool {
    let mut done = title(ui, t("cleanup_unused"));
    let size = format_bytes(files.iter().map(|(_, bytes)| bytes).sum());
    ui.label(tf(
        "cleanup_question",
        &[("count", &files.len()), ("size", &size)],
    ));
    ui.add_space(14.0);
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        if button(ui, Kind::Danger, Some(icons::REMOVE), t("delete")).clicked() {
            engine.delete_clips(std::mem::take(files));
            done = true;
        }
        done |= button(ui, Kind::Normal, None, t("cancel")).clicked();
    });
    done
}
