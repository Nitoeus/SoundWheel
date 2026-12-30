//! Tests that need real audio devices. They play a barely audible tone, so they only run
//! when asked for: `cargo test -p soundwheel-audio --test devices -- --ignored`

use std::f64::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use soundwheel_audio::mic::MicFeed;
use soundwheel_audio::{
    ClipConfig, ClipRecorder, Flow, SoundEvent, Soundboard, default_id, devices,
};
use soundwheel_core::model::{AppSettings, Sound};
use soundwheel_core::shared::SharedSettings;

fn write_tone(path: &Path, seconds: u32) {
    let frames = 48_000 * seconds;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + frames * 4).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(192_000u32.to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend((frames * 4).to_le_bytes());
    for i in 0..frames {
        let s = ((TAU * 300.0 * f64::from(i) / 48_000.0).sin() * 16_000.0) as i16;
        wav.extend(s.to_le_bytes());
        wav.extend(s.to_le_bytes());
    }
    std::fs::write(path, wav).unwrap();
}

fn setup(
    name: &str,
    change: impl FnOnce(&mut AppSettings),
) -> (PathBuf, Arc<Soundboard>, Receiver<SoundEvent>) {
    let dir =
        std::env::temp_dir().join(format!("soundwheel-devices-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = AppSettings {
        volume: 6,
        ..Default::default()
    };
    change(&mut settings);
    let (send, events) = channel();
    let mic = MicFeed::with_mapping(r"Local\SoundWheelTest.None");
    let board = Soundboard::new(Arc::new(SharedSettings::new(settings)), mic, move |e| {
        let _ = send.send(e);
    });
    (dir, board, events)
}

fn sound(dir: &Path, name: &str, seconds: u32) -> Sound {
    let path = dir.join(format!("{name}.wav"));
    write_tone(&path, seconds);
    Sound {
        id: name.into(),
        name: name.into(),
        path: path.to_string_lossy().into_owned(),
        ..Default::default()
    }
}

fn eventually(what: &str, check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "timed out: {what}"
        );
        sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "uses the audio device"]
fn lists_devices() {
    let outputs = devices(Flow::Output);
    assert!(
        !outputs.is_empty()
            && outputs
                .iter()
                .all(|d| !d.name.is_empty() && !d.id.is_empty())
    );
    let default = default_id(Flow::Output).unwrap();
    assert!(outputs.iter().any(|d| d.id == default));
}

#[test]
#[ignore = "uses the audio device"]
fn plays_records_and_stops() {
    let (dir, board, events) = setup("play", |_| ());
    let recorder = ClipRecorder::new(ClipConfig {
        enabled: true,
        seconds: 5,
        device: None,
    });
    sleep(Duration::from_millis(500));
    let long = sound(&dir, "long", 3);
    board.play(&long);
    eventually("playing", || board.player.is_playing("long"));
    let started = Instant::now();
    sleep(Duration::from_millis(1000));
    let progress = board.player.now_playing()[0].progress;
    let expected = started.elapsed().as_secs_f32() / 3.0;
    assert!(
        (progress - expected).abs() < 0.06,
        "real time: {progress} vs {expected}"
    );

    board.toggle(&long);
    assert!(!board.player.is_playing("long"));
    eventually("faded out", || board.player.now_playing().is_empty());

    // The clip recorder heard it.
    let clip = recorder
        .save(&dir.join("clips"), true)
        .unwrap()
        .expect("nothing recorded");
    let data = board.cache.get(&clip.to_string_lossy()).unwrap();
    assert!(
        (900..2600).contains(&data.duration_ms()),
        "clip of {} ms",
        data.duration_ms()
    );
    assert!(
        events
            .try_iter()
            .all(|e| matches!(e, SoundEvent::LengthKnown | SoundEvent::Started))
    );

    recorder.configure(ClipConfig {
        enabled: false,
        seconds: 5,
        device: None,
    });
    eventually("buffer released", || {
        recorder.save(&dir, false).unwrap().is_none()
    });
}

#[test]
#[ignore = "uses the audio device"]
fn a_new_sound_replaces_or_overlaps() {
    for overlap in [false, true] {
        let (dir, board, _events) = setup("overlap", |s| s.overlap = overlap);
        board.play(&sound(&dir, "one", 2));
        eventually("first plays", || board.player.is_playing("one"));
        board.play(&sound(&dir, "two", 2));
        eventually("second plays", || board.player.is_playing("two"));
        assert_eq!(board.player.is_playing("one"), overlap);
        board.stop_all();
        eventually("silence", || board.player.now_playing().is_empty());
    }
}

#[test]
#[ignore = "uses the audio device"]
fn stopping_cancels_sounds_that_still_load() {
    let (dir, board, events) = setup("cancel", |_| ());
    let slow = sound(&dir, "slow", 60);
    board.play(&slow);
    board.stop_all();
    eventually("loaded", || board.cache.loaded(&slow.path).is_some());
    sleep(Duration::from_millis(50));
    assert!(board.player.now_playing().is_empty());

    // A second press while it loads stops it.
    let other = sound(&dir, "other", 60);
    assert!(board.toggle(&other) && !board.toggle(&other));
    eventually("loaded", || board.cache.loaded(&other.path).is_some());
    sleep(Duration::from_millis(50));
    assert!(board.player.now_playing().is_empty());

    board.play(&slow);
    eventually("held sound plays", || board.player.is_playing("slow"));
    assert!(board.stop("slow"));
    eventually("released", || board.player.now_playing().is_empty());

    board.play(&Sound {
        name: "gone".into(),
        path: "Z:\\gone.wav".into(),
        ..Default::default()
    });
    let failed = SoundEvent::PlayFailed {
        name: "gone".into(),
    };
    let start = Instant::now();
    while events.recv_timeout(Duration::from_secs(2)).unwrap() != failed {
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
