//! Short messages at the bottom of the window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use soundwheel_core::model::{Board, Sound};

use super::capture::{CaptureTarget, FormerHotkeys};

const MAX_VISIBLE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Error,
}

/// What the button of a notice does.
#[derive(Clone, Debug)]
pub enum NoticeAction {
    Trim(String),
    /// Sounds of one list with their former positions, in ascending order.
    RestoreSounds {
        board_id: String,
        sounds: Vec<(usize, Sound)>,
    },
    RestoreBoard {
        index: usize,
        board: Box<Board>,
    },
    RestoreHotkeys(FormerHotkeys),
    ShowUpdate,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u64,
    pub text: String,
    pub kind: NoticeKind,
    pub action: Option<NoticeAction>,
    pub until: Instant,
}

#[derive(Default)]
struct List {
    next_id: u64,
    /// Shared with the window, which looks at them on every frame.
    notices: Vec<Arc<Notice>>,
}

#[derive(Default)]
pub struct Notices(Mutex<List>);

impl Notices {
    fn push(&self, text: String, kind: NoticeKind, action: Option<NoticeAction>, seconds: u64) {
        let mut list = self.0.lock();
        list.notices.retain(|n| n.text != text);
        let excess = (list.notices.len() + 1).saturating_sub(MAX_VISIBLE);
        list.notices.drain(..excess);
        list.next_id += 1;
        let until = Instant::now() + Duration::from_secs(seconds);
        let id = list.next_id;
        list.notices.push(Arc::new(Notice {
            id,
            text,
            kind,
            action,
            until,
        }));
    }

    pub fn info(&self, text: impl Into<String>) {
        self.push(text.into(), NoticeKind::Info, None, 4);
    }

    pub fn error(&self, text: impl Into<String>) {
        self.push(text.into(), NoticeKind::Error, None, 8);
    }

    pub fn with_action(&self, text: impl Into<String>, action: NoticeAction) {
        self.push(text.into(), NoticeKind::Info, Some(action), 8);
    }

    /// Drops the offers to undo an earlier change of this hotkey.
    pub fn forget_hotkey(&self, target: &CaptureTarget) {
        self.0.lock().notices.retain(|n| match &n.action {
            Some(NoticeAction::RestoreHotkeys(former)) => former.iter().all(|(t, _)| t != target),
            _ => true,
        });
    }

    /// Removes a notice and returns it.
    pub fn take(&self, id: u64) -> Option<Notice> {
        let mut list = self.0.lock();
        let index = list.notices.iter().position(|n| n.id == id)?;
        Some(Arc::unwrap_or_clone(list.notices.remove(index)))
    }

    /// The notices to show now; old ones are dropped.
    pub fn current(&self) -> Vec<Arc<Notice>> {
        let now = Instant::now();
        let mut list = self.0.lock();
        list.notices.retain(|n| n.until > now);
        list.notices.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_hotkey_replaces_the_old_offer() {
        let notices = Notices::default();
        for target in [CaptureTarget::Wheel, CaptureTarget::Stop] {
            let action = NoticeAction::RestoreHotkeys(vec![(target.clone(), None)]);
            notices.with_action(format!("{target:?}"), action);
        }
        notices.forget_hotkey(&CaptureTarget::Wheel);
        let current = notices.current();
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].text, "Stop");
    }

    #[test]
    fn repeated_and_old_notices_do_not_pile_up() {
        let notices = Notices::default();
        for text in ["a", "b", "b", "c", "d"] {
            notices.info(text);
        }
        let current = notices.current();
        let texts: Vec<_> = current.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["b", "c", "d"]);
        assert!(notices.take(current[0].id).is_some());
        assert!(notices.take(current[0].id).is_none());
    }
}
