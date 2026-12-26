//! Small HTTPS client on top of Windows' own (no TLS library in the app).

use std::ffi::c_void;
use std::io;

use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, PCWSTR, w};

const HTTPS_PORT: u16 = 443;
const TIMEOUT_MS: i32 = 15_000;

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            Err(Error::from_thread().into())
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn split(url: &str) -> io::Result<(&str, String)> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "only https is allowed"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    Ok((host, format!("/{path}")))
}

/// Downloads `url`. `on_progress` gets the number of bytes so far.
pub(super) fn get(url: &str, limit: usize, on_progress: impl Fn(usize)) -> io::Result<Vec<u8>> {
    let (host, path) = split(url)?;
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("SoundWheel"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)?;
        let connection = Handle::new(WinHttpConnect(
            session.0,
            &HSTRING::from(host),
            HTTPS_PORT,
            0,
        ))?;
        // Redirects from https to http are refused by default.
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let status = status_code(&request)?;
        if status == 404 {
            return Err(io::Error::new(io::ErrorKind::NotFound, "HTTP 404"));
        }
        if status != 200 {
            return Err(io::Error::other(format!("HTTP {status}")));
        }
        read_body(&request, limit, on_progress)
    }
}

fn status_code(request: &Handle) -> io::Result<u32> {
    let (mut status, mut length) = (0u32, size_of::<u32>() as u32);
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut length,
            std::ptr::null_mut(),
        )?;
    }
    Ok(status)
}

fn read_body(request: &Handle, limit: usize, on_progress: impl Fn(usize)) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut block = vec![0u8; 64 << 10];
    loop {
        let mut read = 0;
        unsafe {
            WinHttpReadData(
                request.0,
                block.as_mut_ptr().cast(),
                block.len() as u32,
                &mut read,
            )?;
        }
        if read == 0 {
            return Ok(body);
        }
        body.extend_from_slice(&block[..read as usize]);
        if body.len() > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "answer is too large",
            ));
        }
        on_progress(body.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_must_be_https() {
        assert_eq!(
            split("https://a.b/c?d=1").unwrap(),
            ("a.b", "/c?d=1".into())
        );
        assert_eq!(split("https://a.b").unwrap(), ("a.b", "/".into()));
        assert!(split("http://a.b/c").is_err());
    }
}
