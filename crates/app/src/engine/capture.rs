//! Assigning hotkeys: the next pressed combination goes to the chosen target.

use soundwheel_core::i18n::{t, tf};
use soundwheel_core::model::{AppSettings, HotkeyBinding};

use super::{Engine, NoticeAction};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    Wheel,
    Stop,
    Random,
    Clip,
    /// Hotkey of the sound with this id.
    Sound(String),
    PushToTalk,
    /// Push-to-talk key for the program with this name.
    Profile(String),
}

impl CaptureTarget {
    /// Push-to-talk takes one key, which may be a mouse button.
    pub fn is_single_key(&self) -> bool {
        matches!(self, Self::PushToTalk | Self::Profile(_))
    }

    fn hotkey_slot<'a>(&self, s: &'a mut AppSettings) -> Option<&'a mut Option<HotkeyBinding>> {
        match self {
            Self::Wheel => Some(&mut s.wheel_hotkey),
            Self::Stop => Some(&mut s.stop_hotkey),
            Self::Random => Some(&mut s.random_hotkey),
            Self::Clip => Some(&mut s.clip_hotkey),
            Self::Sound(id) => s.sound_mut(id).map(|sound| &mut sound.hotkey),
            Self::PushToTalk | Self::Profile(_) => None,
        }
    }

    /// Assigns the combination, taking it away from whatever used it before.
    fn assign(&self, s: &mut AppSettings, binding: HotkeyBinding) {
        match self {
            Self::PushToTalk => s.ptt_key = binding.virtual_key,
            Self::Profile(name) => {
                if let Some(p) = s.ptt_profiles.iter_mut().find(|p| p.process_name == *name) {
                    p.key = binding.virtual_key;
                }
            }
            _ => {
                s.release_binding(binding);
                if let Some(slot) = self.hotkey_slot(s) {
                    *slot = Some(binding);
                }
            }
        }
    }

    fn clear(&self, s: &mut AppSettings) {
        match self {
            Self::PushToTalk => s.ptt_key = 0,
            Self::Profile(name) => s
                .ptt_profiles
                .iter_mut()
                .filter(|p| p.process_name == *name)
                .for_each(|p| p.key = 0),
            _ => self
                .hotkey_slot(s)
                .into_iter()
                .for_each(|slot| *slot = None),
        }
    }

    fn binding(&self, s: &AppSettings) -> Option<HotkeyBinding> {
        let single = |key: i32| (key != 0).then(|| HotkeyBinding::new(0, key));
        match self {
            Self::Wheel => s.wheel_hotkey,
            Self::Stop => s.stop_hotkey,
            Self::Random => s.random_hotkey,
            Self::Clip => s.clip_hotkey,
            Self::Sound(id) => s.sound(id)?.hotkey,
            Self::PushToTalk => single(s.ptt_key),
            Self::Profile(name) => {
                let mut profiles = s.ptt_profiles.iter();
                single(profiles.find(|p| p.process_name == *name)?.key)
            }
        }
    }

    /// What the user calls it.
    fn name(&self, s: &AppSettings) -> String {
        match self {
            Self::Wheel => t("wheel_open_title").to_owned(),
            Self::Stop => t("stop_all_title").to_owned(),
            Self::Random => t("random_play_title").to_owned(),
            Self::Clip => t("clip").to_owned(),
            Self::Sound(id) => s.sound(id).map(|x| x.name.clone()).unwrap_or_default(),
            Self::PushToTalk => t("ptt_default_key").to_owned(),
            Self::Profile(name) => name.clone(),
        }
    }
}

/// Hotkeys as they were before a change.
pub type FormerHotkeys = Vec<(CaptureTarget, Option<HotkeyBinding>)>;

/// Everything that a combination triggers now.
fn users_of(s: &AppSettings, binding: HotkeyBinding) -> Vec<CaptureTarget> {
    use CaptureTarget::{Clip, Random, Sound, Stop, Wheel};
    let sounds = s.boards.iter().flat_map(|b| &b.sounds);
    [Wheel, Stop, Random, Clip]
        .into_iter()
        .chain(sounds.map(|x| Sound(x.id.clone())))
        .filter(|target| target.binding(s) == Some(binding))
        .collect()
}

/// Undoes a change. A combination that was given to something else meanwhile stays there.
pub(super) fn restore(s: &mut AppSettings, former: FormerHotkeys) {
    former.iter().for_each(|(target, _)| target.clear(s));
    for (target, binding) in former {
        let Some(binding) = binding else { continue };
        if target.is_single_key() || !s.is_bound(binding) {
            target.assign(s, binding);
        }
    }
}

impl Engine {
    pub fn is_capturing(&self, target: &CaptureTarget) -> bool {
        self.capture.lock().as_ref() == Some(target)
    }

    /// True while a push-to-talk key is awaited, which may be a mouse button.
    pub fn is_capturing_single_key(&self) -> bool {
        self.capture
            .lock()
            .as_ref()
            .is_some_and(CaptureTarget::is_single_key)
    }

    pub fn begin_capture(&self, target: CaptureTarget) {
        let Some(hooks) = &self.hooks else { return };
        hooks.begin_capture(target.is_single_key());
        *self.capture.lock() = Some(target);
    }

    pub fn cancel_capture(&self) {
        if self.capture.lock().take().is_some() {
            self.hooks.iter().for_each(|h| h.cancel_capture());
        }
    }

    /// `None` = cancelled.
    pub(super) fn finish_capture(&self, binding: Option<HotkeyBinding>) {
        let target = self.capture.lock().take();
        if let (Some(target), Some(binding)) = (target, binding) {
            self.assign_hotkey(&target, binding);
        }
        self.repaint();
    }

    /// Tells when the combination was taken away from something else.
    fn assign_hotkey(&self, target: &CaptureTarget, binding: HotkeyBinding) {
        let moved = self.edit(|s| {
            let mut former = vec![(target.clone(), target.binding(s))];
            let mut losers = Vec::new();
            if !target.is_single_key() {
                for user in users_of(s, binding).into_iter().filter(|u| u != target) {
                    losers.push(user.name(s));
                    former.push((user, Some(binding)));
                }
            }
            target.assign(s, binding);
            (!losers.is_empty()).then(|| (target.name(s), losers.join(", "), former))
        });
        self.notices.forget_hotkey(target);
        if let Some((to, from, former)) = moved {
            let text = tf(
                "notice_hotkey_moved",
                &[("key", &binding), ("to", &to), ("from", &from)],
            );
            self.notices
                .with_action(text, NoticeAction::RestoreHotkeys(former));
        }
    }

    pub fn clear_hotkey(&self, target: &CaptureTarget) {
        let cleared = self.edit(|s| {
            let binding = target.binding(s)?;
            target.clear(s);
            Some((target.name(s), binding))
        });
        self.notices.forget_hotkey(target);
        if let Some((name, binding)) = cleared {
            let text = tf(
                "notice_hotkey_removed",
                &[("key", &binding), ("name", &name)],
            );
            let former = vec![(target.clone(), Some(binding))];
            self.notices
                .with_action(text, NoticeAction::RestoreHotkeys(former));
        }
    }

    /// A mouse button pressed in the window while a push-to-talk key is awaited.
    pub fn capture_mouse_button(&self, virtual_key: i32) {
        if self.is_capturing_single_key() {
            self.hooks.iter().for_each(|h| h.cancel_capture());
            self.finish_capture(Some(HotkeyBinding::new(0, virtual_key)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soundwheel_core::model::{ALT, Board, PttProfile, Sound};

    #[test]
    fn a_combination_belongs_to_one_action_only() {
        let mut s = AppSettings::default();
        s.boards.push(Board {
            sounds: vec![Sound::default()],
            ..Default::default()
        });
        let id = s.boards[0].sounds[0].id.clone();
        let wheel = s.wheel_hotkey.unwrap();
        CaptureTarget::Sound(id.clone()).assign(&mut s, wheel);
        assert_eq!(
            (s.wheel_hotkey, s.sound(&id).unwrap().hotkey),
            (None, Some(wheel))
        );
        CaptureTarget::Sound(id.clone()).clear(&mut s);
        assert_eq!(s.sound(&id).unwrap().hotkey, None);
    }

    #[test]
    fn changes_can_be_undone() {
        let mut s = AppSettings::default();
        s.boards.push(Board {
            sounds: vec![Sound::default()],
            ..Default::default()
        });
        let sound = CaptureTarget::Sound(s.boards[0].sounds[0].id.clone());
        let wheel = s.wheel_hotkey.unwrap();
        assert_eq!(users_of(&s, wheel), [CaptureTarget::Wheel]);
        let former = vec![
            (sound.clone(), sound.binding(&s)),
            (CaptureTarget::Wheel, Some(wheel)),
        ];
        sound.assign(&mut s, wheel);
        assert_eq!(users_of(&s, wheel), std::slice::from_ref(&sound));
        restore(&mut s, former);
        assert_eq!((sound.binding(&s), s.wheel_hotkey), (None, Some(wheel)));

        // Given to something else in the meantime: it stays there.
        CaptureTarget::Wheel.clear(&mut s);
        sound.assign(&mut s, wheel);
        restore(&mut s, vec![(CaptureTarget::Wheel, Some(wheel))]);
        assert_eq!((sound.binding(&s), s.wheel_hotkey), (Some(wheel), None));
    }

    #[test]
    fn push_to_talk_keys_can_be_removed() {
        let mut s = AppSettings::default();
        s.ptt_profiles.push(PttProfile {
            process_name: "cs2".into(),
            key: 5,
        });
        let target = CaptureTarget::Profile("cs2".into());
        let former = vec![(target.clone(), target.binding(&s))];
        target.clear(&mut s);
        assert_eq!(target.binding(&s), None);
        restore(&mut s, former);
        assert_eq!(s.ptt_profiles[0].key, 5);
    }

    #[test]
    fn push_to_talk_does_not_take_hotkeys_away() {
        let mut s = AppSettings::default();
        s.ptt_profiles.push(PttProfile {
            process_name: "cs2".into(),
            key: 1,
        });
        let stop = s.stop_hotkey;
        CaptureTarget::PushToTalk.assign(&mut s, HotkeyBinding::new(0, 0x57));
        CaptureTarget::Profile("cs2".into()).assign(&mut s, HotkeyBinding::new(ALT, 5));
        assert_eq!(
            (s.ptt_key, s.ptt_profiles[0].key, s.stop_hotkey),
            (0x57, 5, stop)
        );
    }
}
