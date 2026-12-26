//! Encodes a tone with Windows' own encoders and reads it back.

use std::f64::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};

use windows::Win32::Media::MediaFoundation::*;
use windows::core::{GUID, HSTRING, Interface, Result as WinResult};

use super::{DecodeError, decode, media_foundation, probe};
use crate::RATE;
use crate::com::ComGuard;

const HZ: f64 = 440.0;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("soundwheel-decode-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two seconds of a stereo tone at half volume.
fn tone(rate: u32) -> Vec<i16> {
    (0..rate * 2)
        .flat_map(|i| {
            let s = (TAU * HZ * f64::from(i) / f64::from(rate)).sin() * 16_384.0;
            [s as i16; 2]
        })
        .collect()
}

/// A WAV file with any format tag and sample size.
fn write_wav(path: &Path, tag: u16, bits: u16, rate: u32, data: &[u8]) {
    let block = bits / 8 * 2;
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(tag.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(block)).to_le_bytes());
    out.extend(block.to_le_bytes());
    out.extend(bits.to_le_bytes());
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    fs::write(path, out).unwrap();
}

fn pcm_type() -> WinResult<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 44_100)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 44_100 * 4)?;
        Ok(t)
    }
}

/// The first type Windows' encoder offers for 44.1 kHz stereo.
fn encoder_type(format: &GUID) -> WinResult<IMFMediaType> {
    unsafe {
        let all = MFT_ENUM_FLAG_ALL.0 as u32;
        let types = MFTranscodeGetAudioOutputAvailableTypes(format, all, None)?;
        for i in 0..types.GetElementCount()? {
            let t: IMFMediaType = types.GetElement(i)?.cast()?;
            let is = |key: &GUID, value: u32| t.GetUINT32(key) == Ok(value);
            let deep = *format == MFAudioFormat_FLAC && !is(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
            let fits =
                is(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 44_100) && is(&MF_MT_AUDIO_NUM_CHANNELS, 2);
            if fits && !deep {
                return Ok(t);
            }
        }
        Err(MF_E_INVALIDMEDIATYPE.into())
    }
}

fn encode(path: &Path, format: &GUID) -> WinResult<()> {
    let _com = ComGuard::new();
    media_foundation::startup()?;
    unsafe {
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, None)?;
        let stream = writer.AddStream(&encoder_type(format)?)?;
        writer.SetInputMediaType(stream, &pcm_type()?, None)?;
        writer.BeginWriting()?;
        for (i, block) in tone(44_100).chunks(8820).enumerate() {
            let bytes = block.len() as u32 * 2;
            let buffer = MFCreateMemoryBuffer(bytes)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(block.as_ptr().cast(), data, bytes as usize);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(i as i64 * 1_000_000)?;
            sample.SetSampleDuration(1_000_000)?;
            writer.WriteSample(stream, &sample)?;
        }
        writer.Finalize()
    }
}

/// Checks length, level and pitch (by counting zero crossings in the middle second).
fn check(path: &Path) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let sound = decode(path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let ms = sound.duration_ms();
    assert!((1950..=2150).contains(&ms), "{name}: {ms} ms");
    let left: Vec<i16> = sound.samples.iter().step_by(2).copied().collect();
    let middle = &left[RATE as usize / 2..RATE as usize * 3 / 2];
    let crossings = middle.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
    assert!((438..=442).contains(&crossings), "{name}: {crossings} Hz");
    let peak = middle.iter().map(|s| s.unsigned_abs()).max().unwrap();
    assert!((15_000..=17_800).contains(&peak), "{name}: peak {peak}");
    let probed = probe(path).unwrap();
    assert!(
        probed.abs_diff(ms) < 120,
        "{name}: probe {probed}, decoded {ms}"
    );
}

#[test]
fn reads_wav_variants() {
    let dir = folder();
    let pcm = |rate| {
        tone(rate)
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    for rate in [22_050, 44_100, 48_000, 96_000] {
        let path = dir.join(format!("pcm16_{rate}.wav"));
        write_wav(&path, 1, 16, rate, &pcm(rate));
        check(&path);
    }
    let path = dir.join("float.wav");
    let float = tone(48_000)
        .iter()
        .flat_map(|s| (f32::from(*s) / 32768.0).to_le_bytes())
        .collect::<Vec<_>>();
    write_wav(&path, 3, 32, 48_000, &float);
    check(&path);
    let path = dir.join("pcm24.wav");
    let pcm24 = tone(48_000)
        .iter()
        .flat_map(|s| [0, *s as u8, (*s >> 8) as u8])
        .collect::<Vec<_>>();
    write_wav(&path, 1, 24, 48_000, &pcm24);
    check(&path);
}

#[test]
fn reads_compressed_formats() {
    let dir = folder();
    let formats: [(&str, &GUID); 4] = [
        ("tone.m4a", &MFAudioFormat_AAC),
        ("tone.mp3", &MFAudioFormat_MP3),
        ("tone.flac", &MFAudioFormat_FLAC),
        ("tone.wma", &MFAudioFormat_WMAudioV8),
    ];
    for (name, format) in formats {
        let path = dir.join(name);
        encode(&path, format).unwrap_or_else(|e| panic!("encoding {name}: {e}"));
        check(&path);
    }
    // A wrong extension must not matter.
    let misnamed = dir.join("really_m4a.mp3");
    fs::copy(dir.join("tone.m4a"), &misnamed).unwrap();
    check(&misnamed);
}

#[test]
fn unreasonable_sample_rates_are_refused() {
    let path = folder().join("rate.wav");
    for rate in [1, 999, 384_001, u32::MAX / 4] {
        write_wav(&path, 1, 16, rate, &[0; 4000]);
        assert!(
            matches!(decode(&path), Err(DecodeError::Unsupported(_))),
            "{rate} Hz"
        );
    }
}

#[test]
fn bad_files_are_errors() {
    let path = folder().join("garbage.mp3");
    fs::write(&path, b"this is not music").unwrap();
    assert!(matches!(decode(&path), Err(DecodeError::Unsupported(_))));
    assert!(probe(&path).is_err());
    assert!(matches!(
        decode(Path::new("missing.wav")),
        Err(DecodeError::NotFound)
    ));
}
