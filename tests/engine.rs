//! End-to-end tests of the audio engine. They require a working default output
//! device; a null device (e.g. ALSA's `null` plugin) is enough. Without any device
//! the tests are skipped.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use nava::audio::{AudioEngine, EngineEvent};

/// Write a stereo 16-bit PCM WAV with a sine tone of `seconds` length.
fn write_wav(dir: &PathBuf, name: &str, seconds: f64, rate: u32) -> PathBuf {
    let frames = (seconds * f64::from(rate)) as usize;
    let mut data = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        let t = i as f64 / f64::from(rate);
        let left = (t * 2.0 * std::f64::consts::PI * 440.0).sin() * 0.3;
        let right = (t * 2.0 * std::f64::consts::PI * 660.0).sin() * 0.3;
        data.extend_from_slice(&((left * 32767.0).round() as i16).to_le_bytes());
        data.extend_from_slice(&((right * 32767.0).round() as i16).to_le_bytes());
    }
    let byte_rate = rate * 4;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&2u16.to_le_bytes()); // channels
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);

    let path = dir.join(name);
    std::fs::write(&path, wav).unwrap();
    path
}

struct Harness {
    _engine: AudioEngine,
    events: mpsc::Receiver<EngineEvent>,
}

fn harness() -> Option<Harness> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let (forward, events) = mpsc::channel();
    std::thread::spawn(move || {
        while let Some(event) = rx.blocking_recv() {
            let _ = forward.send(event);
        }
    });
    match AudioEngine::new(tx) {
        Ok(engine) => {
            eprintln!("device: {} {:?}", engine.device_name(), engine.output_format());
            Some(Harness { _engine: engine, events })
        }
        Err(err) => {
            eprintln!("skipping: {err}");
            None
        }
    }
}

fn wait_for(events: &mpsc::Receiver<EngineEvent>, timeout: Duration, pred: impl Fn(&EngineEvent) -> bool) -> Option<EngineEvent> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match events.recv_timeout(remaining) {
            Ok(event) => {
                eprintln!("event: {event:?}");
                if pred(&event) {
                    return Some(event);
                }
            }
            Err(_) => return None,
        }
    }
}

#[test]
fn plays_a_file_to_the_end() {
    let Some(h) = harness() else { return };
    let dir = std::env::temp_dir().join(format!("nava-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_wav(&dir, "three.wav", 3.0, 44_100);

    let started = Instant::now();
    h._engine.load(7, path, Duration::ZERO);
    h._engine.play();

    let event = wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::SegmentStarted { serial: 7 })).expect("SegmentStarted");
    eprintln!("{event:?} after {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_millis(1500));

    std::thread::sleep(Duration::from_millis(1000));
    let position = h._engine.position().expect("position");
    eprintln!("position after ~1s: {position:?}");
    assert!(position >= Duration::from_millis(700) && position <= Duration::from_millis(1400));

    let finished = wait_for(&h.events, Duration::from_secs(4), |e| matches!(e, EngineEvent::Finished)).expect("Finished");
    eprintln!("{finished:?} after {:?}", started.elapsed());
    assert!(started.elapsed() >= Duration::from_millis(2800), "finished too early: {:?}", started.elapsed());

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn queues_tracks_gaplessly_and_seeks() {
    let Some(h) = harness() else { return };
    let dir = std::env::temp_dir().join(format!("nava-test-{}-queue", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = write_wav(&dir, "one.wav", 1.0, 48_000);
    let second = write_wav(&dir, "two.wav", 2.0, 44_100);

    h._engine.load(1, first, Duration::ZERO);
    h._engine.queue_next(2, second);
    h._engine.play();

    let started = Instant::now();
    wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::SegmentStarted { serial: 1 })).expect("first started");
    let second_started = wait_for(&h.events, Duration::from_secs(3), |e| matches!(e, EngineEvent::SegmentStarted { serial: 2 })).expect("second started");
    eprintln!("{second_started:?} after {:?}", started.elapsed());
    assert!(started.elapsed() >= Duration::from_millis(850) && started.elapsed() <= Duration::from_millis(1500), "gapless transition timing off");

    // Seek into the second track.
    std::thread::sleep(Duration::from_millis(300));
    h._engine.seek(Duration::from_millis(1500));
    wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::Seeked { serial: 2, .. })).expect("Seeked");
    let position = h._engine.position().expect("position after seek");
    eprintln!("position after seek: {position:?}");
    assert!(position >= Duration::from_millis(1400));
    let seeked_at = Instant::now();
    wait_for(&h.events, Duration::from_secs(3), |e| matches!(e, EngineEvent::Finished)).expect("Finished after seek");
    let remaining = seeked_at.elapsed();
    eprintln!("finished {remaining:?} after seek");
    assert!(remaining >= Duration::from_millis(350) && remaining <= Duration::from_millis(1200), "seek did not land near 1.5s of a 2s track");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pause_freezes_position() {
    let Some(h) = harness() else { return };
    let dir = std::env::temp_dir().join(format!("nava-test-{}-pause", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_wav(&dir, "five.wav", 5.0, 44_100);
    h._engine.load(3, path, Duration::ZERO);
    h._engine.play();
    wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::SegmentStarted { serial: 3 })).expect("started");
    std::thread::sleep(Duration::from_millis(600));
    h._engine.pause();
    let paused_at = h._engine.position().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let still = h._engine.position().unwrap();
    assert!((paused_at.as_millis() as i64 - still.as_millis() as i64).abs() < 100, "position moved while paused: {paused_at:?} -> {still:?}");
    h._engine.play();
    std::thread::sleep(Duration::from_millis(400));
    assert!(h._engine.position().unwrap() > still + Duration::from_millis(200));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn seek_while_paused_updates_position() {
    let Some(h) = harness() else { return };
    let dir = std::env::temp_dir().join(format!("nava-test-{}-paused-seek", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_wav(&dir, "five.wav", 5.0, 44_100);
    h._engine.load(7, path, Duration::ZERO);
    h._engine.play();
    wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::SegmentStarted { serial: 7 })).expect("started");
    h._engine.pause();
    h._engine.seek(Duration::from_millis(2500));
    wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::Seeked { serial: 7, .. })).expect("Seeked");
    std::thread::sleep(Duration::from_millis(300));
    let position = h._engine.position().expect("position");
    eprintln!("paused position after seek: {position:?}");
    assert!((position.as_millis() as i64 - 2500).abs() < 100, "position {position:?}");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn seek_right_after_load_while_paused() {
    let Some(h) = harness() else { return };
    let dir = std::env::temp_dir().join(format!("nava-test-{}-early-seek", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = write_wav(&dir, "five.wav", 5.0, 44_100);
    h._engine.load(8, path.clone(), Duration::ZERO);
    h._engine.queue_next(9, path);
    h._engine.play();
    h._engine.pause();
    h._engine.seek(Duration::from_secs(3));
    wait_for(&h.events, Duration::from_secs(2), |e| matches!(e, EngineEvent::Seeked { .. })).expect("Seeked");
    std::thread::sleep(Duration::from_millis(500));
    let position = h._engine.position().expect("position");
    eprintln!("early paused position after seek: {position:?}");
    assert!(position > Duration::from_secs(2), "position {position:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}
