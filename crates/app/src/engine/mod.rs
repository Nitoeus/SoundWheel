//! Everything that works without the window: hotkeys, sounds, wheel, clips, saving.
//!
//! The window only shows the settings and calls the methods of [`Engine`]. Slow work runs
//! on threads of its own and reports with a [`Notice`].

mod capture;
mod clips;
mod devices;
mod dialogs;
mod library;
mod notices;
mod runner;
mod updates;

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Sender, channel, sync_channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use eframe::egui;
use parking_lot::Mutex;
use soundwheel_audio::mic::MicFeed;
use soundwheel_audio::{ClipConfig, ClipRecorder, ComGuard, SoundEvent, Soundboard};
use soundwheel_core::i18n;
use soundwheel_core::model::{AppSettings, Language, Theme, set_layout_names};
use soundwheel_core::shared::SharedSettings;
use soundwheel_core::store::SettingsStore;
use soundwheel_platform::hidden_start::HiddenStart;
use soundwheel_platform::input::{Hooks, InputEvent, layout_key_name};
use soundwheel_platform::locale;
use soundwheel_platform::overlay::{OsdRequest, Overlay, WheelResult};
use soundwheel_platform::tray::Tray;

pub use capture::CaptureTarget;
pub use devices::{DeviceList, Microphone};
pub use notices::{Notice, NoticeAction, NoticeKind};
pub use updates::UpdateState;

use dialogs::Dialogs;
use notices::Notices;

/// Something the engine thread must react to.
enum Event {
    Input(InputEvent),
    WheelClosed(WheelResult),
    Sound(SoundEvent),
    SettingsChanged,
    /// Release keys and save, then answer.
    ShutDown(Sender<()>),
}

pub struct Engine {
    pub settings: SharedHandle,
    pub board: Arc<Soundboard>,
    pub notices: Notices,
    pub(crate) devices: Mutex<Arc<DeviceList>>,
    pub(crate) update: Mutex<UpdateState>,
    store: SettingsStore,
    clips: ClipRecorder,
    overlay: Option<Overlay>,
    hooks: Option<Hooks>,
    capture: Mutex<Option<CaptureTarget>>,
    module_busy: AtomicBool,
    dialogs: Dialogs,
    window: OnceLock<egui::Context>,
    hidden_start: Mutex<Option<HiddenStart>>,
    tray: OnceLock<Tray>,
    events: Sender<Event>,
}

pub type SharedHandle = Arc<SharedSettings>;

impl Engine {
    pub fn start(store: SettingsStore) -> Arc<Self> {
        // New settings get a list with a name in the language of Windows.
        i18n::set_turkish(locale::system_is_turkish());
        set_layout_names(layout_key_name);
        let first = store.load();
        apply_language(&first);
        let settings = Arc::new(SharedSettings::new(first.clone()));
        let (events, receiver) = channel();

        let to_board = events.clone();
        let on_sound = move |e| drop(to_board.send(Event::Sound(e)));
        let to_overlay = events.clone();
        let on_closed = move |r| drop(to_overlay.send(Event::WheelClosed(r)));
        let to_hooks = events.clone();
        let on_input = move |e| drop(to_hooks.send(Event::Input(e)));

        let overlay = Overlay::start(on_closed)
            .inspect_err(|e| log::error!("The wheel is not available: {e}"))
            .ok();
        let hooks = Hooks::start(on_input)
            .inspect_err(|e| log::error!("Hotkeys are not available: {e}"))
            .ok();
        let engine = Arc::new(Self {
            board: Soundboard::new(settings.clone(), MicFeed::new(), on_sound),
            clips: ClipRecorder::new(clip_config(&first)),
            settings,
            notices: Notices::default(),
            devices: Mutex::default(),
            update: Mutex::default(),
            store,
            overlay,
            hooks,
            capture: Mutex::default(),
            module_busy: AtomicBool::new(false),
            dialogs: Dialogs::default(),
            window: OnceLock::new(),
            hidden_start: Mutex::default(),
            tray: OnceLock::new(),
            events,
        });
        if engine.hooks.is_none() || engine.overlay.is_none() {
            engine.notices.error(i18n::t("notice_hotkeys_unavailable"));
        }
        runner::start(engine.clone(), receiver);
        engine.refresh_devices();
        engine.board.preload(&first);
        if first.auto_check_updates {
            engine.check_for_updates(false);
        }
        engine
    }

    fn send(&self, event: Event) {
        if self.events.send(event).is_err() {
            log::error!("The engine thread is gone");
        }
    }

    /// Changes the settings; they take effect at once and are saved a moment later.
    pub fn edit<R>(&self, change: impl FnOnce(&mut AppSettings) -> R) -> R {
        let result = self.settings.edit(change);
        self.send(Event::SettingsChanged);
        self.repaint();
        result
    }

    /// Runs slow work on its own thread, with COM ready to use.
    fn background(self: &Arc<Self>, name: &str, work: impl FnOnce(&Arc<Self>) + Send + 'static) {
        self.on_thread(name, move |engine| {
            let _com = ComGuard::new();
            work(engine);
        });
    }

    /// Runs `work` on a thread where COM is not initialized.
    fn on_thread(self: &Arc<Self>, name: &str, work: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let engine = self.clone();
        let run = move || {
            work(&engine);
            engine.repaint();
        };
        if let Err(e) = thread::Builder::new().name(name.to_owned()).spawn(run) {
            log::error!("{name} could not be started: {e}");
        }
    }

    pub fn data_dir(&self) -> &std::path::Path {
        self.store.directory()
    }

    // ---- Window ---------------------------------------------------------------------

    pub fn set_window(&self, context: &egui::Context) {
        let _ = self.window.set(context.clone());
    }

    /// The window stays invisible until it is asked for.
    pub fn set_hidden_start(&self, hidden: Option<HiddenStart>) {
        *self.hidden_start.lock() = hidden;
    }

    pub fn set_tray(&self, tray: Tray) {
        let _ = self.tray.set(tray);
    }

    pub fn repaint(&self) {
        if let Some(context) = self.window.get() {
            context.request_repaint();
        }
    }

    pub fn show_window(&self) {
        let Some(context) = self.window.get() else {
            return;
        };
        if let Some(hidden) = self.hidden_start.lock().take() {
            hidden.reveal();
        }
        context.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        context.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        context.send_viewport_cmd(egui::ViewportCommand::Focus);
        context.request_repaint();
    }

    /// Ends the app from any thread.
    pub fn quit(&self) {
        self.shut_down();
        std::process::exit(0);
    }

    /// Releases held keys, saves and removes the tray icon.
    pub fn shut_down(&self) {
        const TIMEOUT: Duration = Duration::from_secs(3);
        self.board.stop_all();
        let (done, finished) = channel();
        self.send(Event::ShutDown(done));
        if finished.recv_timeout(TIMEOUT).is_err() {
            log::error!("The engine did not finish in time");
        }
        if let Some(tray) = self.tray.get() {
            tray.remove();
        }
    }

    // ---- Notifications over games -----------------------------------------------------

    /// Shows a small notification over the game.
    pub fn show_osd(&self, icon: Option<&str>, text: &str) {
        let s = self.settings.get();
        if let Some(overlay) = &self.overlay {
            overlay.notify(OsdRequest {
                icon: icon.map(str::to_owned),
                text: text.to_owned(),
                light: is_light(&s),
                accent: s.accent_rgb(),
            });
        }
    }
}

/// Runs `work` on a thread and returns where its result will arrive.
pub fn load_in_background<T: Send + 'static>(
    engine: &Arc<Engine>,
    work: impl FnOnce(&Arc<Engine>) -> T + Send + 'static,
) -> std::sync::mpsc::Receiver<T> {
    let (sender, receiver) = sync_channel(1);
    engine.background("loader", move |engine| drop(sender.send(work(engine))));
    receiver
}

pub fn apply_language(s: &AppSettings) {
    i18n::set_turkish(match s.language {
        Language::Tr => true,
        Language::En => false,
        Language::System => locale::system_is_turkish(),
    });
}

pub fn is_light(s: &AppSettings) -> bool {
    match s.theme {
        Theme::Light => true,
        Theme::Dark => false,
        Theme::System => locale::system_is_light(),
    }
}

fn clip_config(s: &AppSettings) -> ClipConfig {
    ClipConfig {
        enabled: s.clip_enabled,
        seconds: s.clip_seconds as u32,
        device: s.output_device_id.clone(),
    }
}
