//! Reads audio files into 48 kHz stereo 16-bit samples.

mod media_foundation;
mod symphonia;
#[cfg(test)]
mod tests;

use std::fmt;
use std::ops::RangeInclusive;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use crate::{MAX_SECONDS, RATE, SoundData};

/// The converter's memory grows with the rate, so a prepared file must not choose it freely.
const RATES: RangeInclusive<u32> = 1_000..=384_000;

#[derive(Debug)]
pub enum DecodeError {
    NotFound,
    /// Longer than [`MAX_SECONDS`].
    TooLong,
    Unsupported(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("file not found"),
            Self::TooLong => write!(f, "longer than {} minutes", MAX_SECONDS / 60),
            Self::Unsupported(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for DecodeError {}

fn unsupported(e: impl fmt::Display) -> DecodeError {
    DecodeError::Unsupported(e.to_string())
}

fn check_format(channels: usize, rate: u32) -> Result<(), DecodeError> {
    if channels == 0 || !RATES.contains(&rate) {
        return Err(unsupported("invalid audio format"));
    }
    Ok(())
}

/// Fails once more than the allowed length was decoded.
fn check_length(samples: &[i16]) -> Result<(), DecodeError> {
    let limit = MAX_SECONDS as usize * RATE as usize * 2;
    if samples.len() > limit {
        Err(DecodeError::TooLong)
    } else {
        Ok(())
    }
}

/// Windows' own decoders read these; the rest goes to the built-in ones first.
fn prefers_windows(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "m4a" | "aac" | "wma")
}

/// Runs the decoder for the file type, then the other one (misnamed files, rare codecs).
fn with_fallback<T>(
    path: &Path,
    built_in: fn(&Path) -> Result<T, DecodeError>,
    windows: fn(&Path) -> Result<T, DecodeError>,
) -> Result<T, DecodeError> {
    if !path.is_file() {
        return Err(DecodeError::NotFound);
    }
    let order = if prefers_windows(path) {
        [windows, built_in]
    } else {
        [built_in, windows]
    };
    // A decoder that gives up on a damaged file must not end the thread that loads sounds.
    let run = |decoder: fn(&Path) -> Result<T, DecodeError>| {
        catch_unwind(AssertUnwindSafe(|| decoder(path)))
            .unwrap_or_else(|_| Err(unsupported("damaged file")))
    };
    match run(order[0]) {
        Err(DecodeError::Unsupported(reason)) => run(order[1]).map_err(|e| match e {
            DecodeError::Unsupported(_) => DecodeError::Unsupported(reason),
            other => other,
        }),
        result => result,
    }
}

pub fn decode(path: &Path) -> Result<SoundData, DecodeError> {
    let samples = with_fallback(path, symphonia::decode, media_foundation::decode)?;
    if samples.is_empty() {
        return Err(unsupported("no audio in the file"));
    }
    Ok(SoundData::new(samples))
}

/// Length in milliseconds, read from the file header when it has one.
pub fn probe(path: &Path) -> Result<u32, DecodeError> {
    match with_fallback(path, symphonia::duration, media_foundation::duration)? {
        Some(ms) => Ok(ms),
        None => decode(path).map(|d| d.duration_ms()),
    }
}
