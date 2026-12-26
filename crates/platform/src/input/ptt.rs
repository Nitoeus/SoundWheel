//! Holds the push-to-talk key while sounds play into the microphone.

use std::time::{Duration, Instant};

use soundwheel_core::model::{AppSettings, PttProfile};

use super::send;
use crate::process::foreground_process;

/// The keyboard, replaceable in tests.
pub trait Keyboard {
    fn send(&mut self, vk: i32, down: bool) -> bool;
    fn is_down(&self, vk: i32) -> bool;
    fn foreground(&self) -> Option<String>;
}

pub struct WindowsKeyboard;

impl Keyboard for WindowsKeyboard {
    fn send(&mut self, vk: i32, down: bool) -> bool {
        send::key(vk, down)
    }

    fn is_down(&self, vk: i32) -> bool {
        send::is_down(vk)
    }

    fn foreground(&self) -> Option<String> {
        foreground_process()
    }
}

pub struct PushToTalk<K: Keyboard = WindowsKeyboard> {
    keyboard: K,
    enabled: bool,
    key: i32,
    release_delay: Duration,
    profiles: Vec<PttProfile>,
    /// The key pressed by us.
    held: Option<i32>,
    release_at: Option<Instant>,
}

impl PushToTalk {
    pub fn new() -> Self {
        Self::with_keyboard(WindowsKeyboard)
    }
}

impl Default for PushToTalk {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Keyboard> PushToTalk<K> {
    fn with_keyboard(keyboard: K) -> Self {
        Self {
            keyboard,
            enabled: false,
            key: 0,
            release_delay: Duration::ZERO,
            profiles: Vec::new(),
            held: None,
            release_at: None,
        }
    }

    pub fn configure(&mut self, s: &AppSettings) {
        let changed = self.key != s.ptt_key || self.profiles != s.ptt_profiles;
        self.enabled = s.ptt_enabled;
        self.key = s.ptt_key;
        self.profiles.clone_from(&s.ptt_profiles);
        self.release_delay = Duration::from_millis(s.ptt_release_delay_ms.max(0) as u64);
        if !self.enabled || changed {
            self.release();
        }
    }

    /// The key for the app in front, or the default one.
    fn current_key(&self) -> Option<i32> {
        let app = if self.profiles.is_empty() {
            None
        } else {
            self.keyboard.foreground()
        };
        let profile = app.and_then(|app| {
            self.profiles
                .iter()
                .find(|p| p.key > 0 && p.process_name.to_lowercase() == app.to_lowercase())
        });
        Some(profile.map_or(self.key, |p| p.key)).filter(|key| *key > 0)
    }

    /// Call regularly; `on_mic` tells whether a sound plays into the microphone.
    pub fn update(&mut self, on_mic: bool, now: Instant) {
        if on_mic {
            self.release_at = None;
            if self.enabled && self.held.is_none() {
                self.press();
            }
            return;
        }
        if self.held.is_none() {
            return;
        }
        let release_at = *self.release_at.get_or_insert(now + self.release_delay);
        if now >= release_at {
            self.release();
        }
    }

    fn press(&mut self) {
        let Some(key) = self.current_key() else {
            return;
        };
        // Already down: the user is talking.
        if !self.keyboard.is_down(key) && self.keyboard.send(key, true) {
            self.held = Some(key);
        }
    }

    pub fn release(&mut self) {
        self.release_at = None;
        if let Some(key) = self.held.take() {
            self.keyboard.send(key, false);
        }
    }

    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }
}

impl<K: Keyboard> Drop for PushToTalk<K> {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct State {
        sent: Vec<(i32, bool)>,
        user_holds: bool,
        app: Option<String>,
    }

    struct Fake(Rc<RefCell<State>>);

    impl Keyboard for Fake {
        fn send(&mut self, vk: i32, down: bool) -> bool {
            self.0.borrow_mut().sent.push((vk, down));
            true
        }
        fn is_down(&self, _: i32) -> bool {
            self.0.borrow().user_holds
        }
        fn foreground(&self) -> Option<String> {
            self.0.borrow().app.clone()
        }
    }

    fn setup() -> (Rc<RefCell<State>>, PushToTalk<Fake>) {
        let state = Rc::new(RefCell::new(State::default()));
        let mut ptt = PushToTalk::with_keyboard(Fake(state.clone()));
        ptt.configure(&AppSettings {
            ptt_enabled: true,
            ptt_key: 0x56,
            ptt_release_delay_ms: 300,
            ptt_profiles: vec![PttProfile {
                process_name: "CS2".into(),
                key: 5,
            }],
            ..Default::default()
        });
        (state, ptt)
    }

    #[test]
    fn holds_and_releases_after_the_delay() {
        let (state, mut ptt) = setup();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        ptt.update(true, at(0));
        ptt.update(true, at(50));
        ptt.update(false, at(100));
        ptt.update(true, at(300)); // the next sound keeps the key down
        ptt.update(false, at(1000));
        ptt.update(false, at(1299));
        assert!(ptt.is_holding());
        ptt.update(false, at(1300));
        assert_eq!(state.borrow().sent, [(0x56, true), (0x56, false)]);
    }

    #[test]
    fn uses_the_profile_of_the_app_in_front() {
        let (state, mut ptt) = setup();
        state.borrow_mut().app = Some("cs2".into());
        ptt.update(true, Instant::now());
        drop(ptt);
        assert_eq!(state.borrow().sent, [(5, true), (5, false)]);
    }

    #[test]
    fn leaves_the_key_alone_while_the_user_talks() {
        let (state, mut ptt) = setup();
        state.borrow_mut().user_holds = true;
        ptt.update(true, Instant::now());
        assert!(state.borrow().sent.is_empty());
        state.borrow_mut().user_holds = false;
        ptt.update(true, Instant::now());
        assert!(ptt.is_holding());
        ptt.configure(&AppSettings::default());
        assert!(!ptt.is_holding());
    }
}
