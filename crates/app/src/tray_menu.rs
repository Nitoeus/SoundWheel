//! What the tray icon offers.

use std::sync::Arc;

use soundwheel_core::i18n::t;
use soundwheel_platform::tray::{MenuItem, Tray, TrayEvent};

use crate::engine::Engine;

const ICON: &[u8] = include_bytes!("../../../assets/SoundWheel.ico");

const OPEN: u32 = 1;
const STOP: u32 = 2;
const MICROPHONE: u32 = 3;
const QUIT: u32 = 4;

fn items(engine: &Engine) -> Vec<MenuItem> {
    let entry = |id, text: &str, checked| MenuItem::Entry {
        id,
        text: text.to_owned(),
        checked,
    };
    vec![
        entry(OPEN, t("tray_open"), false),
        MenuItem::Separator,
        entry(STOP, t("stop_all_title"), false),
        entry(
            MICROPHONE,
            t("send_to_mic_title"),
            engine.settings.get().send_to_mic,
        ),
        MenuItem::Separator,
        entry(QUIT, t("tray_quit"), false),
    ]
}

pub fn start(engine: &Arc<Engine>) {
    let (for_menu, for_events) = (engine.clone(), engine.clone());
    let on_event = move |event| match event {
        TrayEvent::Open | TrayEvent::Menu(OPEN) => for_events.show_window(),
        TrayEvent::Menu(STOP) => for_events.board.stop_all(),
        TrayEvent::Menu(MICROPHONE) => for_events.edit(|s| s.send_to_mic = !s.send_to_mic),
        TrayEvent::Menu(QUIT) => for_events.quit(),
        TrayEvent::Menu(_) => {}
    };
    match Tray::start(ICON, "SoundWheel", move || items(&for_menu), on_event) {
        Ok(tray) => engine.set_tray(tray),
        Err(e) => log::error!("No tray icon: {e}"),
    }
}
