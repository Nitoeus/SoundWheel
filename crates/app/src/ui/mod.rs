//! The window.

mod dialogs;
mod hotkey_button;
mod notices;
mod now_playing;
mod player_bar;
mod settings;
mod sidebar;
mod sounds;
mod theme;
mod widgets;

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    self, Color32, ColorImage, Context, Frame, Key, Margin, Modifiers, PointerButton,
    TextureHandle, TextureOptions, Ui, ViewportCommand,
};
use soundwheel_audio::NowPlaying;
use soundwheel_core::model::AppSettings;
use soundwheel_platform::window_frame::WindowFrame;

use crate::engine::{Engine, NoticeAction, is_light};
use dialogs::Dialog;
use settings::{Section, SettingsPage};
use theme::palette;

/// Redraw pace while a sound plays.
const PLAYING_FRAME: Duration = Duration::from_millis(33);
/// The same while another program, such as a game, is in use.
const BACKGROUND_FRAME: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Library,
    Settings,
}

/// What the current frame shows; read once, so all parts agree.
struct View {
    settings: Arc<AppSettings>,
    playing: Vec<NowPlaying>,
}

impl View {
    fn playing(&self, sound_id: &str) -> Option<&NowPlaying> {
        self.playing
            .iter()
            .rev()
            .find(|p| p.sound_id == sound_id && !p.stopping)
    }
}

/// Colors the window and, when they changed, the title bar above it.
fn apply_theme(ctx: &Context, frame: Option<&WindowFrame>, settings: &AppSettings) {
    let changed = theme::apply(ctx, is_light(settings), settings.accent_rgb());
    if let (true, Some(frame)) = (changed, frame) {
        let p = palette();
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        frame.blend_in(rgb(p.sidebar), rgb(p.secondary));
    }
}

pub struct App {
    engine: Arc<Engine>,
    logo: TextureHandle,
    /// Missing if Windows did not find the window.
    frame: Option<WindowFrame>,
    page: Page,
    settings_page: SettingsPage,
    search: String,
    focus_search: bool,
    selected_sound: Option<String>,
    /// Row to bring into view.
    scroll_to: Option<usize>,
    dialog: Option<Dialog>,
    /// Started by Windows: stay in the tray.
    start_hidden: bool,
}

impl App {
    pub fn new(
        ctx: &Context,
        engine: Arc<Engine>,
        logo: &egui::IconData,
        frame: Option<WindowFrame>,
        start_hidden: bool,
    ) -> Self {
        theme::install_fonts(ctx);
        apply_theme(ctx, frame.as_ref(), &engine.settings.get());
        engine.set_window(ctx);
        let size = [logo.width as usize, logo.height as usize];
        let image = ColorImage::from_rgba_unmultiplied(size, &logo.rgba);
        let options = TextureOptions {
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..TextureOptions::LINEAR
        };
        Self {
            engine,
            logo: ctx.load_texture("logo", image, options),
            frame,
            page: Page::Library,
            settings_page: SettingsPage::default(),
            search: String::new(),
            focus_search: false,
            selected_sound: None,
            scroll_to: None,
            dialog: None,
            start_hidden,
        }
    }

    fn open_settings(&mut self, section: Section) {
        self.page = Page::Settings;
        self.settings_page.section = section;
        self.engine.refresh_devices();
    }

    fn close_page(&mut self) {
        self.page = Page::Library;
        self.settings_page.stop_preview();
        self.engine.cancel_capture();
    }

    fn perform(&mut self, action: NoticeAction) {
        match action {
            NoticeAction::Trim(id) => self.open_trim(&id),
            NoticeAction::ShowUpdate => self.open_settings(Section::App),
            other => self.engine.restore(other),
        }
    }

    fn open_trim(&mut self, sound_id: &str) {
        if let Some(sound) = self.engine.settings.get().sound(sound_id) {
            self.dialog = Some(Dialog::trim(&self.engine, sound));
        }
    }

    /// Keyboard shortcuts of the library page.
    fn shortcuts(&mut self, ctx: &Context, view: &View) {
        if self.dialog.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            self.close_page();
            self.focus_search = true;
        }
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        if self.page == Page::Settings {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.close_page();
            }
            return;
        }
        self.sound_shortcuts(ctx, view);
    }

    fn handle_drops(&self, ctx: &Context, view: &View) {
        let files: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .collect()
        });
        if let (false, Some(board)) = (files.is_empty(), view.settings.selected_board()) {
            self.engine.add_paths(board.id.clone(), files);
        }
    }

    /// Side buttons of the mouse can be push-to-talk keys.
    fn capture_mouse(&self, ctx: &Context) {
        if !self.engine.is_capturing_single_key() {
            return;
        }
        let buttons = [
            (PointerButton::Middle, 4),
            (PointerButton::Extra1, 5),
            (PointerButton::Extra2, 6),
        ];
        for (button, virtual_key) in buttons {
            if ctx.input(|i| i.pointer.button_pressed(button)) {
                self.engine.capture_mouse_button(virtual_key);
            }
        }
    }

    fn drop_hint(&self, ui: &Ui) {
        if !ui.input(|i| !i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = palette();
        let rect = ui.max_rect().shrink(10.0);
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop hint"));
        let painter = ui.ctx().layer_painter(layer);
        painter.rect(
            rect,
            theme::CARD_CORNER,
            p.window.gamma_multiply(0.92),
            egui::Stroke::new(2.0, p.accent),
            egui::StrokeKind::Inside,
        );
        let text = soundwheel_core::i18n::t("drop_hint");
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            theme::bold(20.0),
            p.text,
        );
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // Closing the window keeps the hotkeys alive in the tray.
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.engine.settings.get().close_to_tray {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.settings_page.stop_preview();
            self.engine.cancel_capture();
        }
        // Keys typed into other programs must not become hotkeys.
        if !ctx.input(|i| i.focused) {
            self.engine.cancel_capture();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if std::mem::take(&mut self.start_hidden) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        let view = View {
            settings: self.engine.settings.get(),
            playing: self.engine.board.player.now_playing(),
        };
        apply_theme(&ctx, self.frame.as_ref(), &view.settings);
        self.capture_mouse(&ctx);
        self.shortcuts(&ctx, &view);
        self.handle_drops(&ctx, &view);

        let p = palette();
        let sidebar = Frame::new()
            .fill(p.sidebar)
            .inner_margin(Margin::symmetric(12, 14));
        egui::Panel::left("sidebar")
            .exact_size(232.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(sidebar)
            .show(ui, |ui| self.sidebar(ui, &view));
        let bar = Frame::new().fill(p.window).inner_margin(Margin {
            left: 22,
            right: 22,
            top: 10,
            bottom: 16,
        });
        egui::Panel::bottom("player")
            .exact_size(player_bar::HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(bar)
            .show(ui, |ui| self.player_bar(ui, &view));
        let main = Frame::new().fill(p.window).inner_margin(Margin {
            left: 22,
            right: 22,
            top: 18,
            bottom: 0,
        });
        egui::CentralPanel::default()
            .frame(main)
            .show(ui, |ui| match self.page {
                Page::Library => self.sounds(ui, &view),
                Page::Settings => self.settings(ui, &view),
            });
        self.show_dialog(&ctx, &view);
        self.show_notices(&ctx);
        self.drop_hint(ui);
        if !view.playing.is_empty() {
            let focused = ctx.input(|i| i.focused);
            ctx.request_repaint_after(if focused {
                PLAYING_FRAME
            } else {
                BACKGROUND_FRAME
            });
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        let window: Color32 = palette().window;
        window.to_normalized_gamma_f32()
    }
}
