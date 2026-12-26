//! Windows' decoders (Media Foundation): AAC, M4A, WMA and anything else Windows can read.

use std::path::Path;
use std::sync::OnceLock;

use windows::Win32::Media::MediaFoundation::*;
use windows::core::{HSTRING, Result as WinResult};

use super::{DecodeError, check_format, check_length, unsupported};
use crate::com::ComGuard;
use crate::resample::Converter;

const AUDIO_STREAM: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const MEDIA_SOURCE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;

/// Starts Media Foundation once; it stays loaded until the process ends.
pub(crate) fn startup() -> WinResult<()> {
    static STARTED: OnceLock<WinResult<()>> = OnceLock::new();
    STARTED
        .get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) })
        .clone()
}

fn open(path: &Path) -> WinResult<IMFSourceReader> {
    startup()?;
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None)?;
        reader.SetStreamSelection(ALL_STREAMS, false)?;
        reader.SetStreamSelection(AUDIO_STREAM, true)?;
        Ok(reader)
    }
}

/// Asks for 32-bit float output and returns `(channels, sample rate)`.
fn select_float(reader: &IMFSourceReader) -> WinResult<(usize, u32)> {
    unsafe {
        let wanted = MFCreateMediaType()?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        reader.SetCurrentMediaType(AUDIO_STREAM, None, &wanted)?;
        let actual = reader.GetCurrentMediaType(AUDIO_STREAM)?;
        let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
        Ok((
            channels as usize,
            actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
        ))
    }
}

pub fn decode(path: &Path) -> Result<Vec<i16>, DecodeError> {
    let _com = ComGuard::new();
    let reader = open(path).map_err(unsupported)?;
    let (channels, rate) = select_float(&reader).map_err(unsupported)?;
    check_format(channels, rate)?;
    let mut converter = Converter::new(channels, rate);
    loop {
        let mut flags = 0;
        let mut sample = None;
        unsafe {
            reader.ReadSample(
                AUDIO_STREAM,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )
        }
        .map_err(unsupported)?;
        if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
            return Err(unsupported("damaged file"));
        }
        if let Some(sample) = sample {
            push_sample(&sample, &mut converter).map_err(unsupported)?;
            check_length(&converter.samples)?;
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return Ok(converter.finish());
        }
    }
}

fn push_sample(sample: &IMFSample, converter: &mut Converter) -> WinResult<()> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut data, mut bytes) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut bytes))?;
        // Media Foundation buffers are at least 16-byte aligned.
        converter.push(std::slice::from_raw_parts(
            data.cast::<f32>(),
            bytes as usize / 4,
        ));
        buffer.Unlock()
    }
}

pub fn duration(path: &Path) -> Result<Option<u32>, DecodeError> {
    let _com = ComGuard::new();
    let reader = open(path).map_err(unsupported)?;
    // 100 ns units; absent for some raw streams.
    let value = unsafe { reader.GetPresentationAttribute(MEDIA_SOURCE, &MF_PD_DURATION) };
    let Ok(value) = value else { return Ok(None) };
    let ticks = unsafe {
        windows::Win32::System::Com::StructuredStorage::PropVariantToUInt64WithDefault(&value, 0)
    };
    Ok((ticks > 0).then(|| (ticks / 10_000).min(u64::from(u32::MAX)) as u32))
}
