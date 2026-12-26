//! Installs and removes the microphone module (`SoundWheelApo.dll`).
//!
//! Windows' audio service loads the module as an effect of the microphone, where it mixes
//! the sounds into the voice. The module itself is C++ (see `native/`), because it runs
//! inside `audiodg.exe`. Installing needs administrator rights, so the app starts itself
//! again with a UAC prompt for that step.

mod elevation;
mod files;
mod registry;
mod service;

pub use elevation::{Command, execute, run_elevated};

/// Why an installation step failed. Also the exit code of the elevated copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ModuleError {
    Failed = 1,
    /// `SoundWheelApo.dll` is not next to the app.
    DllMissing = 2,
    /// The microphone has no effect settings.
    Unsupported = 3,
    AccessDenied = 4,
    /// Everything is set up, but the audio service did not restart.
    ServiceRestart = 5,
    /// The user declined the UAC prompt.
    Declined = 6,
    Timeout = 7,
}

impl ModuleError {
    fn from_exit_code(code: u32) -> Self {
        [
            Self::DllMissing,
            Self::Unsupported,
            Self::AccessDenied,
            Self::ServiceRestart,
            Self::Declined,
            Self::Timeout,
        ]
        .into_iter()
        .find(|e| *e as u32 == code)
        .unwrap_or(Self::Failed)
    }
}

impl From<std::io::Error> for ModuleError {
    fn from(e: std::io::Error) -> Self {
        log::error!("Microphone module: {e}");
        match e.kind() {
            std::io::ErrorKind::PermissionDenied => Self::AccessDenied,
            _ => Self::Failed,
        }
    }
}

/// How the module is installed on one microphone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModuleStatus {
    pub installed: bool,
    /// Installing again fixes something: old or missing DLL, effects switched off.
    pub needs_repair: bool,
}

/// Endpoint ids (`{guid}`) of the microphones the module is installed on.
pub fn installed_on() -> Vec<String> {
    registry::attached(&registry::root(), registry::CAPTURE)
}

/// Status for a microphone, by its full device id.
pub fn status(device_id: &str) -> ModuleStatus {
    let endpoint = endpoint_guid(device_id);
    let installed = installed_on()
        .iter()
        .any(|e| e.eq_ignore_ascii_case(endpoint));
    let needs_repair = installed
        && (files::is_missing_or_outdated()
            || registry::is_ineffective(&registry::root(), endpoint));
    ModuleStatus {
        installed,
        needs_repair,
    }
}

/// `{0.0.1.00000000}.{guid}` → `{guid}`.
pub fn endpoint_guid(device_id: &str) -> &str {
    device_id.rfind('{').map_or(device_id, |i| &device_id[i..])
}

/// Endpoint ids end up in registry paths, so nothing but a GUID is accepted.
fn is_guid(text: &str) -> bool {
    text.len() == 38
        && text.starts_with('{')
        && text.ends_with('}')
        && text[1..37].chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn install(endpoint: &str) -> Result<(), ModuleError> {
    let root = registry::root();
    if !registry::supports_effects(&root, endpoint) {
        return Err(ModuleError::Unsupported);
    }
    files::install()?;
    registry::register(&root, &files::installed_path())?;
    registry::attach(&root, endpoint)?;
    service::restart_audio()
}

/// Removes the module from one microphone, or from all.
fn uninstall(endpoint: Option<&str>) -> Result<(), ModuleError> {
    let root = registry::root();
    let endpoints = endpoint.map_or_else(installed_on, |e| vec![e.to_owned()]);
    for endpoint in &endpoints {
        registry::detach(&root, endpoint)?;
    }
    if registry::is_unused(&root) {
        registry::unregister(&root)?;
        files::remove()?;
    }
    service::restart_audio()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_ids() {
        let guid = "{0A1B2C3D-1234-5678-9ABC-0123456789ab}";
        assert_eq!(endpoint_guid(&format!("{{0.0.1.00000000}}.{guid}")), guid);
        assert!(is_guid(guid));
        assert!(!is_guid(r"{0A1B2C3D-1234-5678-9ABC-0123456789\b}"));
        assert!(!is_guid("all"));
        assert!(!is_guid(r"..\..\Something"));
    }

    #[test]
    fn exit_codes_round_trip() {
        for e in [
            ModuleError::DllMissing,
            ModuleError::Unsupported,
            ModuleError::Timeout,
        ] {
            assert_eq!(ModuleError::from_exit_code(e as u32), e);
        }
        assert_eq!(
            ModuleError::from_exit_code(0xC000_0005),
            ModuleError::Failed
        );
    }
}
