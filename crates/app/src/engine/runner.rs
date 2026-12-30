//! The engine thread: reacts to hotkeys, sounds and changed settings.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use soundwheel_audio::SoundEvent;
use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{AppSettings, HotkeyBinding, Sound};
use soundwheel_core::wheel::{build_pages, initial_page};
use soundwheel_platform::input::{HotkeyId, InputEvent, PushToTalk};
use soundwheel_platform::overlay::{WheelRequest, WheelResult};
use soundwheel_platform::screen;

use super::{Engine, Event, apply_language, clip_config, is_light};

/// Pace while something plays or the wheel is open.
const ACTIVE_TICK: Duration = Duration::from_millis(40);
/// Settings are saved when nothing changed for this long.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// Pause before saving is tried again after a failure.
const SAVE_RETRY: Duration = Duration::from_secs(10);

const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub(super) fn start(engine: Arc<Engine>, events: Receiver<Event>) {
    let run = move || Runner::new(engine).run(&events);
    if let Err(e) = thread::Builder::new().name("engine".into()).spawn(run) {
        log::error!("The engine could not be started: {e}");
    }
}

struct Runner {
    engine: Arc<Engine>,
    ptt: PushToTalk,
    wheel_open: bool,
    saved_version: u64,
    save_at: Option<Instant>,
    save_failed: bool,
    /// When to look for an update again; the first look is at the start of the app.
    check_at: Instant,
}

impl Runner {
    fn new(engine: Arc<Engine>) -> Self {
        let mut this = Self {
            engine,
            ptt: PushToTalk::new(),
            wheel_open: false,
            saved_version: 0,
            save_at: None,
            save_failed: false,
            check_at: Instant::now() + UPDATE_CHECK_INTERVAL,
        };
        this.apply_settings();
        this
    }

    fn run(mut self, events: &Receiver<Event>) {
        loop {
            match events.recv_timeout(self.next_tick()) {
                Ok(Event::ShutDown(done)) => {
                    self.ptt.release();
                    self.save();
                    let _ = done.send(());
                    return;
                }
                Ok(event) => self.handle(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.tick();
        }
    }

    /// How long to sleep when nothing happens.
    fn next_tick(&self) -> Duration {
        let playing = !self.engine.board.player.now_playing().is_empty();
        // Asked last: a failure is noted before the sounds end.
        let failed = self.engine.board.player.has_failed();
        if playing || failed || self.wheel_open || self.ptt.is_holding() {
            return ACTIVE_TICK;
        }
        let next = self
            .save_at
            .map_or(self.check_at, |at| at.min(self.check_at));
        next.saturating_duration_since(Instant::now())
    }

    fn tick(&mut self) {
        let player = &self.engine.board.player;
        let playing = player.now_playing();
        let on_mic = playing.iter().any(|p| p.on_mic && !p.stopping);
        self.ptt.update(on_mic, Instant::now());
        if player.take_failure() {
            self.engine.notices.error(t("notice_output_failed"));
            self.engine.repaint();
        }
        if self.wheel_open
            && let Some(overlay) = &self.engine.overlay
        {
            let progress: HashMap<_, _> = playing
                .into_iter()
                .map(|p| (p.sound_id, p.progress))
                .collect();
            overlay.set_progress(progress);
        }
        if self.save_at.is_some_and(|at| at <= Instant::now()) {
            self.save();
        }
        if self.check_at <= Instant::now() {
            self.check_at = Instant::now() + UPDATE_CHECK_INTERVAL;
            if self.engine.settings.get().auto_check_updates {
                self.engine.check_for_updates(false);
            }
        }
    }

    fn save(&mut self) {
        self.save_at = None;
        let version = self.engine.settings.version();
        if version == self.saved_version {
            return;
        }
        match self.engine.store.save(&self.engine.settings.get()) {
            Ok(()) => {
                self.saved_version = version;
                self.save_failed = false;
            }
            Err(e) => {
                self.save_at = Some(Instant::now() + SAVE_RETRY);
                if std::mem::replace(&mut self.save_failed, true) {
                    return; // already reported
                }
                log::error!("Settings could not be saved: {e}");
                self.engine
                    .notices
                    .error(tf("notice_save_failed", &[("error", &e)]));
                self.engine.repaint();
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Input(input) => self.handle_input(input),
            Event::WheelClosed(result) => self.wheel_closed(&result),
            Event::Sound(event) => self.handle_sound_event(event),
            Event::SettingsChanged => {
                self.apply_settings();
                self.save_at = Some(Instant::now() + SAVE_DELAY);
            }
            Event::ShutDown(_) => {}
        }
    }

    fn apply_settings(&mut self) {
        let s = self.engine.settings.get();
        apply_language(&s);
        if let Some(hooks) = &self.engine.hooks {
            hooks.set_bindings(bindings(&s));
        }
        self.engine.board.apply_settings();
        self.engine.clips.configure(clip_config(&s));
        self.ptt.configure(&s);
    }

    fn handle_sound_event(&self, event: SoundEvent) {
        let e = &self.engine;
        match event {
            SoundEvent::Started | SoundEvent::LengthKnown => {}
            SoundEvent::PlayFailed { name } => {
                e.notices
                    .error(tf("notice_play_failed", &[("name", &name)]));
                if e.settings.get().osd_enabled {
                    e.show_osd(Some("⚠️"), &tf("notice_play_failed", &[("name", &name)]));
                }
            }
            SoundEvent::StudioOwnsMic => e.notices.info(t("notice_studio_owns_mic")),
        }
        e.repaint();
    }

    fn handle_input(&mut self, input: InputEvent) {
        match input {
            InputEvent::Hotkey { id, pressed } => self.hotkey(id, pressed),
            InputEvent::Captured(binding) => self.engine.finish_capture(binding),
            InputEvent::Scrolled(notches) => {
                self.engine.overlay.iter().for_each(|o| o.scroll(notches));
            }
            InputEvent::BlockedMove { dx, dy } => {
                self.engine
                    .overlay
                    .iter()
                    .for_each(|o| o.move_blocked(dx, dy));
            }
            InputEvent::RightClicked => self.close_wheel(false),
        }
    }

    fn hotkey(&mut self, id: HotkeyId, pressed: bool) {
        match (id, pressed) {
            (HotkeyId::Wheel, true) => self.open_wheel(),
            (HotkeyId::Wheel, false) => self.close_wheel(true),
            (HotkeyId::Stop, true) => self.stop_all(),
            (HotkeyId::Random, true) => self.engine.play_random(true),
            (HotkeyId::Clip, true) => self.engine.save_clip(),
            (HotkeyId::Sound(id), _) => self.sound_hotkey(&id, pressed),
            _ => {}
        }
        self.engine.repaint();
    }

    fn sound_hotkey(&self, id: &str, pressed: bool) {
        let settings = self.engine.settings.get();
        let Some(sound) = settings.sound(id) else {
            return;
        };
        match (sound.hold_to_play, pressed) {
            (true, true) => {
                self.engine.board.play(sound);
                self.engine.osd_for_sound(sound);
            }
            (true, false) => {
                self.engine.board.stop(id);
            }
            (false, true) => self.toggle(sound),
            (false, false) => {}
        }
    }

    fn toggle(&self, sound: &Sound) {
        if self.engine.board.toggle(sound) {
            self.engine.osd_for_sound(sound);
        }
    }

    fn stop_all(&self) {
        let was_playing = !self.engine.board.player.now_playing().is_empty();
        self.engine.board.stop_all();
        let s = self.engine.settings.get();
        if was_playing && s.osd_enabled && s.osd_on_play {
            self.engine.show_osd(Some("⏹️"), t("osd_stopped"));
        }
    }

    fn open_wheel(&mut self) {
        let e = &self.engine;
        let (Some(overlay), Some(hooks), false) = (&e.overlay, &e.hooks, self.wheel_open) else {
            return;
        };
        let s = e.settings.get();
        let pages = build_pages(&s);
        if pages.is_empty() {
            return;
        }
        if let Some(board) = s.selected_board() {
            e.board.preload_board(board);
        }
        let first_page = initial_page(&s, &pages);
        hooks.open_wheel(s.wheel_block_input, screen::cursor());
        overlay.open_wheel(WheelRequest {
            pages,
            first_page,
            size: s.wheel_size as f32,
            at_center: s.wheel_at_center,
            light: is_light(&s),
            accent: s.accent_rgb(),
            cancel_text: t("cancel").to_owned(),
        });
        self.wheel_open = true;
    }

    fn close_wheel(&mut self, choose: bool) {
        if !self.wheel_open {
            return;
        }
        self.wheel_open = false;
        self.engine.hooks.iter().for_each(|h| h.close_wheel());
        if let Some(overlay) = &self.engine.overlay {
            if choose {
                overlay.release_wheel()
            } else {
                overlay.cancel_wheel()
            }
        }
    }

    fn wheel_closed(&self, result: &WheelResult) {
        if let Some(board_id) = &result.board_id {
            self.engine.select_board(board_id);
        }
        let settings = self.engine.settings.get();
        if let Some(sound) = result.sound_id.as_ref().and_then(|id| settings.sound(id)) {
            self.toggle(sound);
        }
        self.engine.repaint();
    }
}

fn bindings(s: &AppSettings) -> Vec<(HotkeyId, HotkeyBinding)> {
    let clip = s.clip_hotkey.filter(|_| s.clip_enabled);
    let global = [
        (HotkeyId::Wheel, s.wheel_hotkey),
        (HotkeyId::Stop, s.stop_hotkey),
        (HotkeyId::Random, s.random_hotkey),
        (HotkeyId::Clip, clip),
    ];
    let sounds = s
        .sounds()
        .map(|sound| (HotkeyId::Sound(sound.id.clone()), sound.hotkey));
    global
        .into_iter()
        .chain(sounds)
        .filter_map(|(id, b)| Some((id, b?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clip_hotkey_is_free_while_clips_are_off() {
        let mut s = AppSettings::default();
        let has_clip = |s: &AppSettings| bindings(s).iter().any(|(id, _)| *id == HotkeyId::Clip);
        assert!(!has_clip(&s));
        s.clip_enabled = true;
        assert!(has_clip(&s));
        assert_eq!(bindings(&s).len(), 3);
    }
}
