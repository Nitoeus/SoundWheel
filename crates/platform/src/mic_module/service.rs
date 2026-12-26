//! Restarts the Windows audio service, so microphones load the changed effects.

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_NOT_ACTIVE};
use windows::Win32::System::Services::*;
use windows::core::{Error, Result, w};

use super::ModuleError;

const TIMEOUT: Duration = Duration::from_secs(20);

struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

pub(super) fn restart_audio() -> std::result::Result<(), ModuleError> {
    restart().map_err(|e| {
        log::error!("Audio service could not be restarted: {e}");
        ModuleError::ServiceRestart
    })
}

fn restart() -> Result<()> {
    unsafe {
        let manager = Handle(OpenSCManagerW(None, None, SC_MANAGER_CONNECT)?);
        let access = SERVICE_STOP | SERVICE_START | SERVICE_QUERY_STATUS;
        let service = Handle(OpenServiceW(manager.0, w!("Audiosrv"), access)?);
        let mut status = SERVICE_STATUS::default();
        tolerate(
            ControlService(service.0, SERVICE_CONTROL_STOP, &mut status),
            ERROR_SERVICE_NOT_ACTIVE.to_hresult(),
        )?;
        wait_for(&service, SERVICE_STOPPED)?;
        // Another program that needs sound may have started it already.
        tolerate(
            StartServiceW(service.0, None),
            ERROR_SERVICE_ALREADY_RUNNING.to_hresult(),
        )?;
        wait_for(&service, SERVICE_RUNNING)
    }
}

fn tolerate(result: Result<()>, expected: windows::core::HRESULT) -> Result<()> {
    match result {
        Err(e) if e.code() == expected => Ok(()),
        other => other,
    }
}

fn wait_for(service: &Handle, state: SERVICE_STATUS_CURRENT_STATE) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < TIMEOUT {
        let mut status = SERVICE_STATUS::default();
        unsafe { QueryServiceStatus(service.0, &mut status)? };
        let current = status.dwCurrentState;
        if current == state
            || (state == SERVICE_STOPPED
                && current == SERVICE_RUNNING
                && start.elapsed() > Duration::from_secs(1))
        {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(Error::new(E_FAIL, "timeout"))
}
