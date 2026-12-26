//! Short messages above the player bar.

use std::time::Duration;

use eframe::egui::{Align2, Area, Context, Frame, Id, Label, Margin, Order, RichText, vec2};
use soundwheel_core::i18n::t;

use super::App;
use super::player_bar::HEIGHT;
use super::theme::{CARD_CORNER, bold, font, icon_font, icons, palette};
use super::widgets::{CONTROL_HEIGHT, Kind, button, icon_button};
use crate::engine::{Notice, NoticeAction, NoticeKind};

const REFRESH: Duration = Duration::from_millis(500);

fn action_text(action: &NoticeAction) -> &'static str {
    match action {
        NoticeAction::Trim(_) => t("trim_action"),
        NoticeAction::ShowUpdate => t("show"),
        NoticeAction::RestoreSounds { .. }
        | NoticeAction::RestoreBoard { .. }
        | NoticeAction::RestoreHotkeys(_) => t("undo"),
    }
}

impl App {
    pub(super) fn show_notices(&mut self, ctx: &Context) {
        let notices = self.engine.notices.current();
        if notices.is_empty() {
            return;
        }
        ctx.request_repaint_after(REFRESH);
        let mut bottom = -(HEIGHT + 4.0);
        for notice in notices.iter().rev() {
            let area = Area::new(Id::unique(("notice", notice.id)))
                .order(Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, vec2(-22.0, bottom))
                .show(ctx, |ui| self.notice(ui, notice));
            bottom -= area.response.rect.height() + 8.0;
        }
    }
    fn notice(&mut self, ui: &mut eframe::egui::Ui, notice: &Notice) {
        let p = palette();
        let (icon, color) = match notice.kind {
            NoticeKind::Info => (icons::INFO, p.accent),
            NoticeKind::Error => (icons::INFO, p.danger),
        };
        let frame = Frame::new()
            .fill(p.raised)
            .corner_radius(CARD_CORNER)
            .shadow(ui.visuals().popup_shadow)
            .inner_margin(Margin::symmetric(14, 8));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).font(icon_font(16.0)).color(color));
                let text = RichText::new(&notice.text).font(font(13.5)).color(p.text);
                let width = bounded_width(ui, &notice.text);
                ui.add_sized([width, CONTROL_HEIGHT], Label::new(text).wrap());
                if let Some(action) = &notice.action
                    && button(ui, Kind::Normal, None, action_text(action)).clicked()
                    && let Some(action) = self.engine.notices.take(notice.id).and_then(|n| n.action)
                {
                    self.perform(action);
                }
                if icon_button(ui, icons::CLOSE, t("close"), false).clicked() {
                    self.engine.notices.take(notice.id);
                }
            });
        });
    }
}

/// Long messages wrap instead of leaving the window.
fn bounded_width(ui: &eframe::egui::Ui, text: &str) -> f32 {
    const MAX: f32 = 340.0;
    super::theme::text_size(ui, text, bold(13.5)).x.min(MAX)
}
