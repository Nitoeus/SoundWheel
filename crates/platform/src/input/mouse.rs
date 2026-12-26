//! Decides what happens with the mouse while the wheel is open. Pure logic.

use super::InputEvent;

const NOTCH: i32 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MouseInput {
    Move { x: i32, y: i32 },
    Wheel(i32),
    HorizontalWheel,
    Down(Button),
    Up(Button),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Button {
    Left = 1,
    Right = 2,
    Middle = 4,
    X1 = 8,
    X2 = 16,
}

pub(super) struct MouseEngine {
    /// Between opening and closing of the wheel.
    active: bool,
    block_all: bool,
    /// Cursor position while blocked.
    origin: (i32, i32),
    scrolled: i32,
    /// Buttons whose press was swallowed: their release must be, too.
    swallowed: u8,
}

impl MouseEngine {
    pub const fn new() -> Self {
        Self {
            active: false,
            block_all: false,
            origin: (0, 0),
            scrolled: 0,
            swallowed: 0,
        }
    }

    pub fn start(&mut self, block_all: bool, origin: (i32, i32)) {
        *self = Self {
            active: true,
            block_all,
            origin,
            scrolled: 0,
            swallowed: self.swallowed,
        };
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    /// True when the hook can be removed.
    pub fn is_done(&self) -> bool {
        !self.active && self.swallowed == 0
    }

    /// Returns whether to swallow the input, and what to report.
    pub fn handle(&mut self, input: MouseInput) -> (bool, Option<InputEvent>) {
        if let MouseInput::Up(button) = input {
            let swallow = self.swallowed & button as u8 != 0;
            self.swallowed &= !(button as u8);
            return (swallow, None);
        }
        if !self.active {
            return (false, None);
        }
        match input {
            MouseInput::Wheel(delta) => {
                self.scrolled += delta;
                let notches = self.scrolled / NOTCH;
                self.scrolled -= notches * NOTCH;
                (
                    true,
                    (notches != 0).then_some(InputEvent::Scrolled(notches)),
                )
            }
            MouseInput::Down(Button::Right) => {
                self.swallowed |= Button::Right as u8;
                (true, Some(InputEvent::RightClicked))
            }
            _ if !self.block_all => (false, None),
            MouseInput::Down(button) => {
                self.swallowed |= button as u8;
                (true, None)
            }
            MouseInput::Move { x, y } => {
                let (dx, dy) = (x - self.origin.0, y - self.origin.1);
                (
                    true,
                    (dx != 0 || dy != 0).then_some(InputEvent::BlockedMove { dx, dy }),
                )
            }
            MouseInput::HorizontalWheel | MouseInput::Up(_) => (true, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MouseInput::*;

    #[test]
    fn scrolling_reports_whole_notches() {
        let mut m = MouseEngine::new();
        assert_eq!(m.handle(Wheel(120)), (false, None));
        m.start(false, (0, 0));
        assert_eq!(m.handle(Wheel(60)), (true, None));
        assert_eq!(m.handle(Wheel(60)), (true, Some(InputEvent::Scrolled(1))));
        assert_eq!(
            m.handle(Wheel(-240)),
            (true, Some(InputEvent::Scrolled(-2)))
        );
        assert_eq!(m.handle(Down(Button::Left)), (false, None));
        assert_eq!(m.handle(Move { x: 5, y: 5 }), (false, None));
    }

    #[test]
    fn a_swallowed_press_also_loses_its_release() {
        let mut m = MouseEngine::new();
        m.start(false, (0, 0));
        assert_eq!(
            m.handle(Down(Button::Right)),
            (true, Some(InputEvent::RightClicked))
        );
        m.stop();
        assert!(!m.is_done());
        assert_eq!(m.handle(Up(Button::Left)), (false, None));
        assert_eq!(m.handle(Up(Button::Right)), (true, None));
        assert!(m.is_done());
    }

    #[test]
    fn blocking_holds_everything_back() {
        let mut m = MouseEngine::new();
        m.start(true, (100, 100));
        let moved = Some(InputEvent::BlockedMove { dx: 3, dy: -2 });
        assert_eq!(m.handle(Move { x: 103, y: 98 }), (true, moved));
        assert_eq!(m.handle(Down(Button::X2)), (true, None));
        assert_eq!(m.handle(HorizontalWheel), (true, None));
        assert_eq!(m.handle(Up(Button::X2)), (true, None));
    }
}
