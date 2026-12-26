//! Device enumeration and thin wrappers around shared-mode WASAPI streams.
//! Every stream is 48 kHz stereo float; Windows converts to the device format.

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{HSTRING, PWSTR, Result};

use crate::RATE;
use crate::com::{ComGuard, Event};

const HNS_PER_MS: i64 = 10_000;
const CONVERT: u32 = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Output,
    Input,
}

impl Flow {
    fn raw(self) -> EDataFlow {
        if self == Self::Output {
            eRender
        } else {
            eCapture
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// Copies and frees a string allocated by COM.
fn take_string(text: PWSTR) -> String {
    let copy = unsafe { text.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    copy
}

fn device_id(device: &IMMDevice) -> Result<String> {
    unsafe { device.GetId() }.map(take_string)
}

fn friendly_name(device: &IMMDevice) -> Result<String> {
    unsafe {
        let value = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        PropVariantToStringAlloc(&value).map(take_string)
    }
}

/// The active devices, in Windows' order.
pub fn devices(flow: Flow) -> Vec<DeviceInfo> {
    let _com = ComGuard::new();
    let list = || -> Result<Vec<DeviceInfo>> {
        let all = unsafe { enumerator()?.EnumAudioEndpoints(flow.raw(), DEVICE_STATE_ACTIVE)? };
        let count = unsafe { all.GetCount()? };
        let info = |i| -> Result<DeviceInfo> {
            let device = unsafe { all.Item(i)? };
            Ok(DeviceInfo {
                id: device_id(&device)?,
                name: friendly_name(&device)?,
            })
        };
        Ok((0..count).filter_map(|i| info(i).ok()).collect())
    };
    list().unwrap_or_else(|e| {
        log::warn!("Audio devices could not be listed: {e}");
        Vec::new()
    })
}

/// Id of Windows' default device, if there is one.
pub fn default_id(flow: Flow) -> Option<String> {
    let _com = ComGuard::new();
    let device = unsafe {
        enumerator()
            .ok()?
            .GetDefaultAudioEndpoint(flow.raw(), eMultimedia)
            .ok()?
    };
    device_id(&device).ok()
}

/// An opened device and whether it was chosen because it is the default.
pub struct OpenedDevice {
    device: IMMDevice,
    pub id: String,
    pub is_default: bool,
}

/// The wanted device when it is active, otherwise the default one.
pub fn open_device(wanted: Option<&str>, flow: Flow) -> Result<OpenedDevice> {
    let all = enumerator()?;
    if let Some(id) = wanted {
        let device = unsafe { all.GetDevice(&HSTRING::from(id)) };
        match device {
            Ok(d) if unsafe { d.GetState() } == Ok(DEVICE_STATE_ACTIVE) => {
                return Ok(OpenedDevice {
                    device: d,
                    id: id.to_owned(),
                    is_default: false,
                });
            }
            _ => log::warn!("The selected audio device is not available; using the default one"),
        }
    }
    let device = unsafe { all.GetDefaultAudioEndpoint(flow.raw(), eMultimedia)? };
    let id = device_id(&device)?;
    Ok(OpenedDevice {
        device,
        id,
        is_default: true,
    })
}

fn stream_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

fn open_client(device: &OpenedDevice, flags: u32, latency_ms: i64) -> Result<IAudioClient> {
    unsafe {
        let client: IAudioClient = device.device.Activate(CLSCTX_ALL, None)?;
        let duration = latency_ms * HNS_PER_MS;
        let format = stream_format();
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags | CONVERT,
            duration,
            0,
            &format,
            None,
        )?;
        Ok(client)
    }
}

/// A playing output stream.
pub struct RenderStream {
    client: IAudioClient,
    render: IAudioRenderClient,
    event: Event,
    frames: u32,
}

impl RenderStream {
    pub fn open(device: &OpenedDevice, latency_ms: i64) -> Result<Self> {
        let client = open_client(device, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, latency_ms)?;
        unsafe {
            let event = Event::new()?;
            client.SetEventHandle(event.raw())?;
            let frames = client.GetBufferSize()?;
            let render = client.GetService()?;
            Ok(Self {
                client,
                render,
                event,
                frames,
            })
        }
    }

    pub fn start(&self) -> Result<()> {
        unsafe { self.client.Start() }
    }

    /// Waits until the device wants more audio; false on timeout.
    pub fn wait(&self, ms: u32) -> bool {
        self.event.wait(ms)
    }

    /// Lets `write` fill the free part of the buffer with interleaved samples.
    pub fn fill(&self, write: impl FnOnce(&mut [f32])) -> Result<()> {
        unsafe {
            let free = self.frames.saturating_sub(self.client.GetCurrentPadding()?);
            if free == 0 {
                return Ok(());
            }
            let data = self.render.GetBuffer(free)?.cast::<f32>();
            write(std::slice::from_raw_parts_mut(data, free as usize * 2));
            self.render.ReleaseBuffer(free, 0)
        }
    }
}

impl Drop for RenderStream {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// A running capture stream: a microphone, or everything an output device plays (loopback).
pub struct CaptureStream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl CaptureStream {
    pub fn open(device: &OpenedDevice, loopback: bool, buffer_ms: i64) -> Result<Self> {
        let flags = if loopback {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            0
        };
        let client = open_client(device, flags, buffer_ms)?;
        unsafe {
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture })
        }
    }

    /// Hands every waiting packet to `read`; silent packets arrive as zeros.
    pub fn read(&self, mut read: impl FnMut(&[f32])) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let samples = frames as usize * 2;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    read(&vec![0.0; samples]);
                } else if samples > 0 {
                    read(std::slice::from_raw_parts(data.cast::<f32>(), samples));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for CaptureStream {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}
