//! Update check and installation.

use std::io::ErrorKind;
use std::sync::Arc;

use soundwheel_core::i18n::{t, tf};
use soundwheel_platform::shell;
use soundwheel_platform::update::{self, CheckResult, Release};

use super::{Engine, NoticeAction};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum UpdateState {
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Available(Release),
    /// 0..=1
    Downloading(f32),
    Failed,
}

impl UpdateState {
    fn is_busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading(_))
    }
}

impl Engine {
    pub fn update_state(&self) -> UpdateState {
        self.update.lock().clone()
    }

    fn set_update_state(&self, state: UpdateState) {
        *self.update.lock() = state;
        self.repaint();
    }

    /// `manual`: the user asked, so problems are worth telling.
    pub fn check_for_updates(self: &Arc<Self>, manual: bool) {
        let before = self.update_state();
        if before.is_busy() {
            return;
        }
        self.set_update_state(UpdateState::Checking);
        self.background("update check", move |engine| match update::check() {
            Ok(CheckResult::UpToDate) => engine.set_update_state(UpdateState::UpToDate),
            Ok(CheckResult::Available(release)) => {
                // The daily check must not repeat what was already told.
                if !matches!(&before, UpdateState::Available(known) if known.version == release.version)
                {
                    let text = tf("notice_update", &[("version", &release.version)]);
                    engine.notices.with_action(text, NoticeAction::ShowUpdate);
                }
                engine.set_update_state(UpdateState::Available(release));
            }
            Err(e) => {
                log::warn!("Update check failed: {e}");
                engine.set_update_state(if manual {
                    UpdateState::Failed
                } else {
                    before
                });
            }
        });
    }

    /// Downloads and installs the release, then restarts the app. A portable copy opens the
    /// download page instead.
    pub fn install_update(self: &Arc<Self>, release: Release) {
        if !update::is_installed_build() {
            shell::open_url(&release.page);
            return;
        }
        if self.update_state().is_busy() {
            return;
        }
        self.set_update_state(UpdateState::Downloading(0.0));
        self.background("update", move |engine| {
            let progress = |p| engine.set_update_state(UpdateState::Downloading(p));
            match update::install(&release, progress) {
                Ok(()) => engine.quit(),
                Err(e) => {
                    log::error!("Update failed: {e}");
                    // Nothing to install automatically: the page has the files.
                    if e.kind() == ErrorKind::NotFound {
                        shell::open_url(&release.page);
                    } else {
                        engine.notices.error(t("notice_update_failed"));
                    }
                    engine.set_update_state(UpdateState::Available(release));
                }
            }
        });
    }
}
