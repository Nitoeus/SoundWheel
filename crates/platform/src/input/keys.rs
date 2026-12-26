//! Decides what happens with each key press. Pure logic; the hook itself is in `hooks`.

use soundwheel_core::model::HotkeyBinding;

use super::{HotkeyId, InputEvent};

/// Pressed "repeats" this far apart mean the release was missed (secure desktop, timeout).
const MISSED_KEY_UP_MS: u32 = 1500;
const VK_ESCAPE: usize = 0x1B;

struct Registration {
    id: HotkeyId,
    binding: HotkeyBinding,
    held: bool,
    last_down: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture {
    Combination,
    SingleKey,
}

/// What the hook must do after a key.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Verdict {
    /// The key does not reach other programs.
    pub swallow: bool,
    /// Send an unassigned key, so a lone Alt or Win does not open a menu.
    pub mask: bool,
    pub events: Vec<InputEvent>,
}

impl Verdict {
    fn swallow() -> Self {
        Self {
            swallow: true,
            ..Self::default()
        }
    }
}

pub(super) struct KeyEngine {
    registrations: Vec<Registration>,
    capture: Option<Capture>,
    /// Swallow everything else too (wheel open with "block game input").
    pub block_others: bool,
    swallowed: [bool; 256],
    /// Keys whose press reached other programs, so their release must as well.
    passed: [bool; 256],
}

impl KeyEngine {
    pub const fn new() -> Self {
        Self {
            registrations: Vec::new(),
            capture: None,
            block_others: false,
            swallowed: [false; 256],
            passed: [false; 256],
        }
    }

    /// Replaces all hotkeys. Unchanged ones keep their "held" state.
    pub fn set_bindings(&mut self, bindings: Vec<(HotkeyId, HotkeyBinding)>) {
        let old = std::mem::take(&mut self.registrations);
        let find = |id: &HotkeyId, b: &HotkeyBinding| {
            old.iter()
                .find(|r| r.id == *id && r.binding == *b)
                .map_or((false, 0), |r| (r.held, r.last_down))
        };
        self.registrations = bindings
            .into_iter()
            .filter(|(_, binding)| binding.is_valid())
            .map(|(id, binding)| {
                let (held, last_down) = find(&id, &binding);
                Registration {
                    id,
                    binding,
                    held,
                    last_down,
                }
            })
            .collect();
        // "Ctrl + Q" must win over "Q".
        self.registrations
            .sort_by_key(|r| std::cmp::Reverse(r.binding.modifiers.count_ones()));
    }

    pub fn begin_capture(&mut self, single_key: bool) {
        self.capture = Some(if single_key {
            Capture::SingleKey
        } else {
            Capture::Combination
        });
    }

    pub fn cancel_capture(&mut self) {
        self.capture = None;
    }

    /// `modifiers` are the modifier bits held right now, `time` is in milliseconds.
    pub fn handle(&mut self, vk: u32, down: bool, time: u32, modifiers: u32) -> Verdict {
        let vk = vk as usize & 0xFF;
        if let Some(capture) = self.capture {
            return self.handle_capture(capture, vk, down, modifiers);
        }
        let hotkey = if down {
            self.press(vk, time, modifiers)
        } else {
            self.release(vk)
        };
        hotkey.unwrap_or_else(|| self.other_key(vk, down))
    }

    fn handle_capture(
        &mut self,
        capture: Capture,
        vk: usize,
        down: bool,
        modifiers: u32,
    ) -> Verdict {
        let combining = capture == Capture::Combination && is_modifier(vk);
        if !down {
            return Verdict {
                swallow: std::mem::take(&mut self.swallowed[vk]),
                ..Verdict::default()
            };
        }
        if combining {
            self.passed[vk] = true;
            return Verdict::default(); // modifiers pass, so they can be combined
        }
        self.capture = None;
        self.swallowed[vk] = true;
        let modifiers = if capture == Capture::SingleKey {
            0
        } else {
            modifiers
        };
        let binding = (vk != VK_ESCAPE).then(|| HotkeyBinding::new(modifiers, vk as i32));
        Verdict {
            events: vec![InputEvent::Captured(binding)],
            ..Verdict::swallow()
        }
    }

    fn press(&mut self, vk: usize, time: u32, modifiers: u32) -> Option<Verdict> {
        let mut events = Vec::new();
        for r in self
            .registrations
            .iter_mut()
            .filter(|r| r.binding.virtual_key as usize == vk)
        {
            if r.held {
                if time.wrapping_sub(r.last_down) < MISSED_KEY_UP_MS {
                    r.last_down = time;
                    return Some(Verdict::swallow()); // auto-repeat
                }
                r.held = false;
                events.push(InputEvent::Hotkey {
                    id: r.id.clone(),
                    pressed: false,
                });
            }
            if modifiers & r.binding.modifiers != r.binding.modifiers {
                continue;
            }
            r.held = true;
            r.last_down = time;
            events.push(InputEvent::Hotkey {
                id: r.id.clone(),
                pressed: true,
            });
            let mask = r.binding.modifiers
                & (soundwheel_core::model::ALT | soundwheel_core::model::WIN)
                != 0;
            return Some(Verdict {
                swallow: true,
                mask,
                events,
            });
        }
        (!events.is_empty()).then(|| Verdict {
            events,
            ..Verdict::default()
        })
    }

    fn release(&mut self, vk: usize) -> Option<Verdict> {
        let r = self
            .registrations
            .iter_mut()
            .find(|r| r.held && r.binding.virtual_key as usize == vk)?;
        r.held = false;
        let event = InputEvent::Hotkey {
            id: r.id.clone(),
            pressed: false,
        };
        Some(Verdict {
            events: vec![event],
            ..Verdict::swallow()
        })
    }

    fn other_key(&mut self, vk: usize, down: bool) -> Verdict {
        if !down {
            self.passed[vk] = false;
            return Verdict {
                swallow: std::mem::take(&mut self.swallowed[vk]),
                ..Verdict::default()
            };
        }
        if self.block_others {
            // A key held since before (walking with W) keeps its release, or it would get stuck.
            self.swallowed[vk] |= !self.passed[vk];
            return Verdict::swallow();
        }
        self.passed[vk] = true;
        Verdict::default()
    }
}

fn is_modifier(vk: usize) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use soundwheel_core::model::{ALT, CTRL};

    const Q: u32 = 0x51;
    const W: u32 = 0x57;

    fn engine() -> KeyEngine {
        let mut e = KeyEngine::new();
        e.set_bindings(vec![
            (HotkeyId::Stop, HotkeyBinding::new(0, Q as i32)),
            (HotkeyId::Wheel, HotkeyBinding::new(ALT, Q as i32)),
        ]);
        e
    }

    fn hotkey(id: HotkeyId, pressed: bool) -> InputEvent {
        InputEvent::Hotkey { id, pressed }
    }

    #[test]
    fn press_repeat_and_release() {
        let mut e = engine();
        let v = e.handle(Q, true, 0, ALT);
        assert_eq!(
            v,
            Verdict {
                swallow: true,
                mask: true,
                events: vec![hotkey(HotkeyId::Wheel, true)]
            }
        );
        assert_eq!(e.handle(Q, true, 500, ALT), Verdict::swallow());
        // The release counts even when Alt was released first.
        let v = e.handle(Q, false, 600, 0);
        assert_eq!(
            (v.swallow, v.events),
            (true, vec![hotkey(HotkeyId::Wheel, false)])
        );
        assert_eq!(e.handle(Q, false, 700, 0), Verdict::default());
    }

    #[test]
    fn more_modifiers_win_and_extra_ones_are_allowed() {
        let mut e = engine();
        assert_eq!(
            e.handle(Q, true, 0, ALT | CTRL).events,
            [hotkey(HotkeyId::Wheel, true)]
        );
        e.handle(Q, false, 1, 0);
        assert_eq!(
            e.handle(Q, true, 2, CTRL).events,
            [hotkey(HotkeyId::Stop, true)]
        );
    }

    #[test]
    fn a_missed_release_is_recovered() {
        let mut e = engine();
        e.handle(Q, true, 0, ALT);
        let v = e.handle(Q, true, 5000, ALT);
        assert_eq!(
            v.events,
            [
                hotkey(HotkeyId::Wheel, false),
                hotkey(HotkeyId::Wheel, true)
            ]
        );
    }

    #[test]
    fn blocking_never_leaves_a_key_stuck() {
        let mut e = engine();
        assert!(!e.handle(W, true, 0, 0).swallow);
        e.block_others = true;
        assert!(e.handle(W, true, 30, 0).swallow, "repeats are blocked");
        assert!(!e.handle(W, false, 40, 0).swallow, "but its release passes");
        assert!(e.handle(0x41, true, 50, 0).swallow);
        e.block_others = false;
        assert!(
            e.handle(0x41, false, 60, 0).swallow,
            "no lone release for the game"
        );
        assert!(!e.handle(0x41, true, 70, 0).swallow);
    }

    #[test]
    fn capture_takes_the_next_combination() {
        let mut e = engine();
        e.begin_capture(false);
        assert_eq!(e.handle(0xA2, true, 0, 0), Verdict::default());
        let v = e.handle(Q, true, 1, CTRL);
        let expected = HotkeyBinding::new(CTRL, Q as i32);
        assert_eq!(v.events, [InputEvent::Captured(Some(expected))]);
        assert!(v.swallow && e.handle(Q, false, 2, 0).swallow);
        e.begin_capture(false);
        assert_eq!(
            e.handle(VK_ESCAPE as u32, true, 3, 0).events,
            [InputEvent::Captured(None)]
        );
        e.begin_capture(true);
        let v = e.handle(0xA2, true, 4, CTRL);
        assert_eq!(
            v.events,
            [InputEvent::Captured(Some(HotkeyBinding::new(0, 0xA2)))]
        );
    }

    #[test]
    fn unchanged_bindings_stay_held() {
        let mut e = engine();
        e.handle(Q, true, 0, ALT);
        e.set_bindings(vec![(HotkeyId::Wheel, HotkeyBinding::new(ALT, Q as i32))]);
        assert_eq!(
            e.handle(Q, false, 1, 0).events,
            [hotkey(HotkeyId::Wheel, false)]
        );
    }
}
