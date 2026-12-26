//! Built-in decoders: WAV, MP3, OGG Vorbis and FLAC.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use super::{DecodeError, check_format, check_length, unsupported};
use crate::resample::Converter;

fn open(path: &Path) -> Result<Box<dyn FormatReader>, DecodeError> {
    let file = File::open(path).map_err(unsupported)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(unsupported)
}

pub fn decode(path: &Path) -> Result<Vec<i16>, DecodeError> {
    let mut format = open(path)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| unsupported("no audio track"))?;
    let track_id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio());
    let params = params.ok_or_else(|| unsupported("unknown codec"))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(unsupported)?;

    let mut converter: Option<Converter> = None;
    let mut block = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) | Err(Error::IoError(_) | Error::ResetRequired) => break,
            Err(e) => return Err(unsupported(e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(Error::DecodeError(_) | Error::IoError(_)) => continue, // skip a damaged block
            Err(e) => return Err(unsupported(e)),
        };
        let spec = buffer.spec();
        let (channels, rate) = (spec.channels().count(), spec.rate());
        check_format(channels, rate)?;
        block.resize(buffer.samples_interleaved(), 0.0f32);
        buffer.copy_to_slice_interleaved(&mut block);
        let converter = converter.get_or_insert_with(|| Converter::new(channels, rate));
        converter.push(&block);
        check_length(&converter.samples)?;
    }
    converter
        .map(Converter::finish)
        .ok_or_else(|| unsupported("no audio in the file"))
}

pub fn duration(path: &Path) -> Result<Option<u32>, DecodeError> {
    let format = open(path)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| unsupported("no audio track"))?;
    let rate = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .and_then(|p| p.sample_rate);
    let (Some(frames), Some(rate @ 1..)) = (track.num_frames, rate) else {
        return Ok(None);
    };
    Ok(Some(
        (frames * 1000 / u64::from(rate)).min(u64::from(u32::MAX)) as u32,
    ))
}
