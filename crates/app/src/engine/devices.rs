//! Audio devices and the microphone module.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use soundwheel_audio::{DeviceInfo, Flow, default_id, devices};
use soundwheel_core::i18n::t;
use soundwheel_platform::mic_module::{self, Command, ModuleError, ModuleStatus};

use super::Engine;

#[derive(Clone, Debug)]
pub struct Microphone {
    pub device: DeviceInfo,
    pub module: ModuleStatus,
}

#[derive(Clone, Debug, Default)]
pub struct DeviceList {
    pub outputs: Vec<DeviceInfo>,
    pub microphones: Vec<Microphone>,
    pub default_microphone: Option<String>,
}

impl DeviceList {
    /// The microphone Windows uses by default, or the first one.
    pub fn preferred_microphone(&self) -> Option<&Microphone> {
        let default = self.default_microphone.as_deref();
        self.microphones
            .iter()
            .find(|m| Some(m.device.id.as_str()) == default)
            .or(self.microphones.first())
    }
}

impl Engine {
    pub fn device_list(&self) -> Arc<DeviceList> {
        self.devices.lock().clone()
    }

    /// Reads the devices again.
    pub fn refresh_devices(self: &Arc<Self>) {
        self.background("devices", |engine| {
            let microphones = devices(Flow::Input)
                .into_iter()
                .map(|device| Microphone {
                    module: mic_module::status(&device.id),
                    device,
                })
                .collect();
            let list = DeviceList {
                outputs: devices(Flow::Output),
                microphones,
                default_microphone: default_id(Flow::Input),
            };
            *engine.devices.lock() = Arc::new(list);
            engine
                .board
                .set_mic_module_installed(!mic_module::installed_on().is_empty());
        });
    }

    /// True while an installation runs.
    pub fn is_module_busy(&self) -> bool {
        self.module_busy.load(Ordering::Acquire)
    }

    /// Installs or removes the microphone module; Windows asks for permission.
    pub fn run_module_command(self: &Arc<Self>, command: Command) {
        if self.module_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        self.background("module setup", move |engine| {
            let result = mic_module::run_elevated(&command);
            engine.module_busy.store(false, Ordering::Release);
            match result {
                Ok(()) if matches!(command, Command::Install(_)) => {
                    engine.notices.info(t("module_installed"));
                }
                Ok(()) => engine.notices.info(t("module_removed")),
                Err(e) => engine.notices.error(error_text(e)),
            }
            engine.refresh_devices();
        });
    }
}

fn error_text(error: ModuleError) -> &'static str {
    match error {
        ModuleError::Failed => t("module_failed"),
        ModuleError::DllMissing => t("module_dll_missing"),
        ModuleError::Unsupported => t("module_unsupported"),
        ModuleError::AccessDenied => t("module_access_denied"),
        ModuleError::ServiceRestart => t("module_service_restart"),
        ModuleError::Declined => t("module_declined"),
        ModuleError::Timeout => t("module_timeout"),
    }
}
