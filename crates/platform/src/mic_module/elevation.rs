//! Runs installation steps in a copy of the app with administrator rights:
//! `SoundWheel.exe --apo-install {guid}` or `--apo-uninstall {guid}|all`.

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

use super::{ModuleError, endpoint_guid, install, is_guid, uninstall};

const INSTALL: &str = "--apo-install";
const UNINSTALL: &str = "--apo-uninstall";
const ALL: &str = "all";
const TIMEOUT_MS: u32 = 90_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Installs on the microphone with this `{guid}`.
    Install(String),
    /// Removes from one microphone, or from all.
    Uninstall(Option<String>),
}

impl Command {
    pub fn install_on(device_id: &str) -> Self {
        Self::Install(endpoint_guid(device_id).to_owned())
    }

    /// Reads the command line; `None` for a normal start.
    pub fn parse(args: &[String]) -> Option<Self> {
        let target = args.get(1).map(String::as_str).unwrap_or_default();
        match args.first()?.as_str() {
            INSTALL => Some(Self::Install(target.to_owned())),
            UNINSTALL => Some(Self::Uninstall((target != ALL).then(|| target.to_owned()))),
            _ => None,
        }
    }

    fn arguments(&self) -> String {
        match self {
            Self::Install(endpoint) => format!("{INSTALL} \"{endpoint}\""),
            Self::Uninstall(endpoint) => {
                format!("{UNINSTALL} \"{}\"", endpoint.as_deref().unwrap_or(ALL))
            }
        }
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Install(endpoint) | Self::Uninstall(Some(endpoint)) => is_guid(endpoint),
            Self::Uninstall(None) => true,
        }
    }
}

/// The elevated side; returns the exit code of the process.
pub fn execute(command: &Command) -> u32 {
    if !command.is_valid() {
        log::error!("Invalid module command: {command:?}");
        return ModuleError::Failed as u32;
    }
    let result = match command {
        Command::Install(endpoint) => install(endpoint),
        Command::Uninstall(endpoint) => uninstall(endpoint.as_deref()),
    };
    log::info!("Module command {command:?}: {result:?}");
    result.map_or_else(|e| e as u32, |()| 0)
}

/// Shows the UAC prompt, runs the command and waits for it. Blocks for a while.
pub fn run_elevated(command: &Command) -> Result<(), ModuleError> {
    let exe = HSTRING::from(std::env::current_exe()?.as_os_str());
    let arguments = HSTRING::from(command.arguments());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            log::warn!("Elevation failed: {e}");
            let declined = e.code() == ERROR_CANCELLED.to_hresult();
            return Err(if declined {
                ModuleError::Declined
            } else {
                ModuleError::Failed
            });
        }
        let mut code = ModuleError::Timeout as u32;
        if WaitForSingleObject(info.hProcess, TIMEOUT_MS) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code).is_err()
        {
            code = ModuleError::Failed as u32;
        }
        let _ = CloseHandle(info.hProcess);
        if code == 0 {
            Ok(())
        } else {
            Err(ModuleError::from_exit_code(code))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines_round_trip() {
        let guid = "{0A1B2C3D-1234-5678-9ABC-0123456789AB}".to_owned();
        let commands = [
            Command::Install(guid.clone()),
            Command::Uninstall(Some(guid)),
            Command::Uninstall(None),
        ];
        for command in commands {
            let line = command.arguments();
            let args: Vec<String> = line
                .split(' ')
                .map(|a| a.trim_matches('"').to_owned())
                .collect();
            assert_eq!(Command::parse(&args), Some(command.clone()));
            assert!(command.is_valid());
        }
        assert_eq!(Command::parse(&[]), None);
        assert_eq!(Command::parse(&["--autostart".into()]), None);
        assert!(!Command::Install(r"{x}\..".into()).is_valid());
    }
}
