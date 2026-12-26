//! File dialogs, opened without blocking the window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::CreationContext;
use parking_lot::Mutex;
use rfd::FileDialog;

use super::Engine;

/// A second click this soon is a double click, not a wish for another dialog.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Dialogs {
    /// An empty dialog that belongs to the main window, so it cannot get lost behind it.
    /// Locked while a dialog is open.
    template: Mutex<FileDialog>,
    last_request: Mutex<Option<Instant>>,
}

impl Dialogs {
    /// False for the second click of a double click.
    fn accept(&self, now: Instant) -> bool {
        let last = self.last_request.lock().replace(now);
        last.is_none_or(|last| now.duration_since(last) >= DOUBLE_CLICK)
    }
}

impl Engine {
    pub fn set_dialog_owner(&self, window: &CreationContext) {
        *self.dialogs.template.lock() = FileDialog::new().set_parent(window);
    }

    /// Opens a file dialog. `then` gets what was chosen.
    ///
    /// The window cannot be used while a dialog is open. Windows needs a moment to clean up
    /// after it was closed; a click in that time waits instead of being ignored.
    pub(super) fn with_dialog<T: Send + 'static>(
        self: &Arc<Self>,
        show: impl FnOnce(FileDialog) -> Option<T> + Send + 'static,
        then: impl FnOnce(&Arc<Self>, T) + Send + 'static,
    ) {
        if !self.dialogs.accept(Instant::now()) {
            return;
        }
        // Not `background`: the dialog refuses to open where COM already runs in the mode
        // that audio needs.
        self.on_thread("file dialog", move |engine| {
            let template = engine.dialogs.template.lock();
            let chosen = show(template.clone());
            drop(template);
            if let Some(chosen) = chosen {
                engine.background("chosen files", move |engine| then(engine, chosen));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_opens_one_dialog() {
        let (dialogs, start) = (Dialogs::default(), Instant::now());
        assert!(dialogs.accept(start));
        assert!(!dialogs.accept(start + DOUBLE_CLICK / 2));
        assert!(dialogs.accept(start + DOUBLE_CLICK * 2));
    }
}
