//! The playback engine: a decoded-audio ring buffer shared between a decoder
//! thread and the operating system's audio callback.
//!
//! ```text
//!   UI thread ──commands──▶ decoder thread ──chunks──▶ ring buffer ──▶ audio callback
//!                                                           ◀── events ────── (segment started / finished)
//! ```
//!
//! Tracks are queued as *segments*; the decoder appends the next segment before the
//! current one finishes, so consecutive tracks play back-to-back without a gap.

pub mod eq;

mod decoder;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tokio::sync::mpsc::UnboundedSender;

#[allow(unused_imports)]
pub use eq::{BAND_COUNT, BAND_FREQUENCIES, BandGains, MAX_GAIN_DB, band_label};

use decoder::{DecodedChunk, OpenFile};

/// Events reported by the engine to the application.
#[derive(Clone, Debug)]
pub enum EngineEvent {
    /// Playback crossed into the segment with this serial.
    SegmentStarted { serial: u64 },
    /// The last queued segment finished playing.
    Finished,
    /// A file could not be opened or decoded and was skipped.
    TrackFailed { path: PathBuf, message: String },
    /// A seek within the current segment completed.
    Seeked { serial: u64, position: Duration },
    /// The audio device reported an error.
    DeviceError { message: String },
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("No audio output device was found. Connect a speaker or headset and try again.")]
    NoDevice,
    #[error("Audio device error: {0}")]
    Device(String),
}

#[derive(Debug)]
enum Command {
    Load { serial: u64, path: PathBuf, start: Duration },
    Queue { serial: u64, path: PathBuf },
    ClearQueued,
    Seek { position: Duration },
    Stop,
}

/// One queued track inside the shared ring buffer.
struct Segment {
    serial: u64,
    path: PathBuf,
    /// Playback position corresponding to the first decoded frame.
    seek_base: Duration,
    /// Frames pushed into the ring buffer for this segment.
    pushed: u64,
    /// The decoder has pushed everything it has for this segment.
    done: bool,
}

struct State {
    paused: bool,
    /// Target linear gain.
    gain: f32,
    /// Gain applied to the last sample, used to ramp between values.
    gain_applied: f32,
    eq: eq::Equalizer,
    /// Interleaved samples at the output format.
    buffer: VecDeque<f32>,
    segments: VecDeque<Segment>,
    /// Frames played of the front segment.
    played: u64,
    /// Whether `SegmentStarted` was already reported for the front segment.
    started: bool,
    /// Whether `Finished` was already reported for the current queue.
    finished: bool,
}

struct Shared {
    state: Mutex<State>,
    /// Wakes the decoder thread when new work arrives.
    wake: Condvar,
    /// Paces the callback to real time. Only used when the output device has no
    /// clock of its own (e.g. a null device in tests); enabled by setting
    /// `NAVA_PACE_OUTPUT=1`.
    pace: bool,
    last_callback: Mutex<Option<Instant>>,
    rate: u32,
    channels: usize,
    capacity: usize,
    events: UnboundedSender<EngineEvent>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Maximum frames decoded per chunk. Smaller chunks shorten command latency.
const CHUNK_FRAMES: usize = 16_384;

/// Seconds of decoded audio kept ahead of the playback position.
const BUFFER_SECONDS: f32 = 3.0;

/// Probe a file's duration, sample rate and channel count without decoding it.
pub fn probe_duration(path: &Path) -> Result<(Duration, u32, u16), String> {
    decoder::probe(path)
}

/// Decode `path` from start to end at the given output format and return the number
/// of output frames. Intended for diagnostics and tests.
pub fn decode_fully(path: &Path, out_rate: u32, out_channels: usize) -> Result<u64, String> {
    let mut file = OpenFile::open(path, Duration::ZERO, out_rate, out_channels)?;
    let mut frames = 0u64;
    while let Some(chunk) = file.next_chunk(4096)? {
        frames += chunk.frames as u64;
    }
    Ok(frames)
}

/// A handle to the audio output. Dropping it stops playback and joins the decoder.
pub struct AudioEngine {
    shared: Arc<Shared>,
    commands: Option<Sender<Command>>,
    worker: Option<JoinHandle<()>>,
    stream: Option<cpal::Stream>,
    device_name: String,
}

impl AudioEngine {
    /// Open the default output device and start the decoder thread.
    pub fn new(events: UnboundedSender<EngineEvent>) -> Result<Self, EngineError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or(EngineError::NoDevice)?;
        let device_name = device
            .description()
            .map(|description| description.name().to_string())
            .unwrap_or_else(|_| "Audio output".to_string());

        let supported = device
            .default_output_config()
            .map_err(|e| EngineError::Device(e.to_string()))?;
        let config = supported.config();
        let sample_format = supported.sample_format();
        let rate = config.sample_rate;
        let channels = config.channels as usize;

        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                paused: true,
                gain: 0.0,
                gain_applied: 0.0,
                eq: eq::Equalizer::new(rate, channels),
                buffer: VecDeque::with_capacity(rate as usize * channels * 2),
                segments: VecDeque::new(),
                played: 0,
                started: false,
                finished: true,
            }),
            wake: Condvar::new(),
            rate,
            channels,
            capacity: ((rate as f32 * BUFFER_SECONDS) as usize).max(1),
            events: events.clone(),
            pace: std::env::var("NAVA_PACE_OUTPUT").is_ok_and(|v| v != "0"),
            last_callback: Mutex::new(None),
        });

        let stream = build_stream(&device, &config, sample_format, shared.clone())?;
        stream.play().map_err(|e| EngineError::Device(e.to_string()))?;

        let (tx, rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker = std::thread::Builder::new()
            .name("nava-decoder".into())
            .spawn(move || decoder_loop(worker_shared, rx))
            .map_err(|e| EngineError::Device(format!("cannot start decoder thread: {e}")))?;

        Ok(Self {
            shared,
            commands: Some(tx),
            worker: Some(worker),
            stream: Some(stream),
            device_name,
        })
    }

    fn send(&self, command: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(command);
        }
        self.shared.wake.notify_all();
    }

    /// Replace the queue with a single track and start playing it at `start`.
    pub fn load(&self, serial: u64, path: PathBuf, start: Duration) {
        self.send(Command::Load { serial, path, start });
    }

    /// Make `path` the track that follows the current one, replacing anything that
    /// was queued after it. Enables gapless transitions.
    pub fn queue_next(&self, serial: u64, path: PathBuf) {
        self.send(Command::Queue { serial, path });
    }

    /// Drop every track queued after the current one.
    pub fn clear_queued(&self) {
        self.send(Command::ClearQueued);
    }

    /// Seek within the playing track. Everything queued after it is dropped; the
    /// caller receives [`EngineEvent::Seeked`] and may queue the following tracks again.
    pub fn seek(&self, position: Duration) {
        self.send(Command::Seek { position });
    }

    /// Stop playback and clear the queue.
    pub fn stop(&self) {
        self.send(Command::Stop);
        let mut state = self.shared.lock();
        state.paused = true;
    }

    pub fn play(&self) {
        let mut state = self.shared.lock();
        state.paused = false;
    }

    pub fn pause(&self) {
        let mut state = self.shared.lock();
        state.paused = true;
    }

    pub fn is_playing(&self) -> bool {
        !self.shared.lock().paused
    }

    pub fn is_paused(&self) -> bool {
        self.shared.lock().paused
    }

    /// Set the volume in `0.0..=1.0`. The curve is perceptual (squared).
    pub fn set_volume(&self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.shared.lock().gain = volume * volume;
    }

    /// Current volume in `0.0..=1.0`.
    pub fn volume(&self) -> f32 {
        self.shared.lock().gain.sqrt()
    }

    pub fn set_eq_enabled(&self, enabled: bool) {
        self.shared.lock().eq.set_enabled(enabled);
    }

    pub fn set_eq_gains(&self, gains: &BandGains) {
        self.shared.lock().eq.set_gains(gains);
    }

    /// Playback position within the current segment, or `None` if nothing is loaded.
    pub fn position(&self) -> Option<Duration> {
        let state = self.shared.lock();
        let front = state.segments.front()?;
        let extra = state.played as f64 / f64::from(self.shared.rate);
        Some(front.seek_base + Duration::from_secs_f64(extra))
    }

    /// Serial of the segment currently playing.
    pub fn current_serial(&self) -> Option<u64> {
        self.shared.lock().segments.front().map(|s| s.serial)
    }

    /// Whether a track is loaded (even if paused).
    pub fn has_track(&self) -> bool {
        !self.shared.lock().segments.is_empty()
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn output_format(&self) -> (u32, u16) {
        (self.shared.rate, self.shared.channels as u16)
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        if let Some(tx) = self.commands.take() {
            let _ = tx.send(Command::Stop);
        }
        self.shared.wake.notify_all();
        // Stop the callback before tearing down shared state.
        self.stream.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn build_stream(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    sample_format: cpal::SampleFormat,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, EngineError> {
    use cpal::SampleFormat;
    let error = |err: cpal::Error| EngineError::Device(err.to_string());
    let make_error_callback = |shared: Arc<Shared>| {
        move |err: cpal::Error| {
            log::error!("audio output error: {err}");
            let _ = shared.events.send(EngineEvent::DeviceError { message: err.to_string() });
        }
    };

    match sample_format {
        SampleFormat::F32 => {
            let cb_shared = Arc::clone(&shared);
            device
            .build_output_stream(
                config.clone(),
                move |data: &mut [f32], _| fill(&cb_shared, data),
                make_error_callback(Arc::clone(&shared)),
                None,
            )
            .map_err(error)
        }
        SampleFormat::I16 => {
            let cb_shared = Arc::clone(&shared);
            let mut scratch: Vec<f32> = Vec::new();
            device
                .build_output_stream(
                    config.clone(),
                    move |data: &mut [i16], _| {
                        scratch.resize(data.len(), 0.0);
                        fill(&cb_shared, &mut scratch);
                        for (slot, sample) in data.iter_mut().zip(scratch.iter()) {
                            *slot = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
                        }
                    },
                    make_error_callback(Arc::clone(&shared)),
                    None,
                )
                .map_err(error)
        }
        SampleFormat::U16 => {
            let cb_shared = Arc::clone(&shared);
            let mut scratch: Vec<f32> = Vec::new();
            device
                .build_output_stream(
                    config.clone(),
                    move |data: &mut [u16], _| {
                        scratch.resize(data.len(), 0.0);
                        fill(&cb_shared, &mut scratch);
                        for (slot, sample) in data.iter_mut().zip(scratch.iter()) {
                            *slot = ((sample.clamp(-1.0, 1.0) * 32767.0) + 32768.0) as u16;
                        }
                    },
                    make_error_callback(Arc::clone(&shared)),
                    None,
                )
                .map_err(error)
        }
        other => Err(EngineError::Device(format!(
            "unsupported sample format {other:?}"
        ))),
    }
}

/// A file waiting to be decoded by the decoder thread.
struct Pending {
    serial: u64,
    path: PathBuf,
    start: Duration,
    /// Whether to append a new [`Segment`] when the file is opened. Seeks reopen the
    /// playing track, whose segment already exists.
    register: bool,
}

/// Audio callback: mix the next frames from the ring buffer into `data`.
fn fill(shared: &Shared, data: &mut [f32]) {
    let channels = shared.channels;
    let started_at = Instant::now();
    let mut state = shared.lock();
    let frames = data.len() / channels;

    let target = if state.paused { 0.0 } else { state.gain };
    let step = if frames > 0 {
        (target - state.gain_applied) / frames as f32
    } else {
        0.0
    };
    let mut gain = state.gain_applied;
    let has_eq = state.eq.enabled();

    for frame in data.chunks_mut(channels) {
        if state.paused || state.buffer.len() < channels {
            frame.fill(0.0);
            gain += step;
            continue;
        }

        if has_eq {
            state.eq.begin_frame();
            for (channel, slot) in frame.iter_mut().enumerate() {
                let sample = state.buffer.pop_front().unwrap_or(0.0);
                *slot = state.eq.process(channel, sample) * gain;
            }
        } else {
            for slot in frame.iter_mut() {
                let sample = state.buffer.pop_front().unwrap_or(0.0);
                *slot = sample * gain;
            }
        }
        gain += step;
        state.played += 1;

        if !state.started {
            state.started = true;
            if let Some(segment) = state.segments.front() {
                let _ = shared.events.send(EngineEvent::SegmentStarted { serial: segment.serial });
            }
        }

        let exhausted = state
            .segments
            .front()
            .is_some_and(|segment| segment.done && state.played >= segment.pushed);

        if exhausted {
            state.segments.pop_front();
            state.played = 0;
            state.started = false;

            if state.segments.is_empty() {
                if !state.finished {
                    state.finished = true;
                    let _ = shared.events.send(EngineEvent::Finished);
                }
            }
        }
    }

    state.gain_applied = gain;
    drop(state);

    if shared.pace {
        let expected = Duration::from_secs_f64(frames as f64 / f64::from(shared.rate));
        let mut last = shared.last_callback.lock().unwrap_or_else(PoisonError::into_inner);
        let reference = last.unwrap_or(started_at);
        let target = reference + expected;
        let now = Instant::now();
        if target > now {
            std::thread::sleep(target - now);
        }
        *last = Some(target);
    }
}

/// Decoder thread body.
fn decoder_loop(shared: Arc<Shared>, commands: Receiver<Command>) {
    let mut current: Option<(u64, OpenFile)> = None;
    let mut pending: VecDeque<Pending> = VecDeque::new();
    let mut leftover: Option<(u64, DecodedChunk)> = None;

    loop {
        // Handle every pending command before doing more work.
        loop {
            match commands.try_recv() {
                Ok(command) => {
                    handle_command(
                        command,
                        &shared,
                        &mut current,
                        &mut pending,
                        &mut leftover,
                    );
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        // Push leftover audio first; the decoder stalls while the buffer is full.
        if let Some((serial, chunk)) = leftover.as_mut() {
            if push_chunk(&shared, *serial, chunk) {
                leftover = None;
            } else {
                wait(&shared, 4);
                continue;
            }
        }

        if current.is_none() {
            if let Some(job) = pending.pop_front() {
                let Pending { serial, path, start, register } = job;
                match OpenFile::open(&path, start, shared.rate, shared.channels) {
                    Ok(file) => {
                        let mut state = shared.lock();
                        state.finished = false;
                        if register {
                            state.segments.push_back(Segment {
                                serial,
                                path: path.clone(),
                                seek_base: start,
                                pushed: 0,
                                done: false,
                            });
                        } else if let Some(front) = state.segments.front_mut() {
                            front.seek_base = start;
                        }
                        drop(state);
                        current = Some((serial, file));
                    }
                    Err(message) => {
                        log::warn!("skipping {}: {message}", path.display());
                        let _ = shared.events.send(EngineEvent::TrackFailed {
                            path: path.clone(),
                            message,
                        });
                        if register {
                            // Register an empty, finished segment so the callback moves on.
                            let mut state = shared.lock();
                            state.finished = false;
                            state.segments.push_back(Segment {
                                serial,
                                path,
                                seek_base: start,
                                pushed: 0,
                                done: true,
                            });
                        } else {
                            // The reopened file is unusable; finish the existing segment.
                            finish_segment(&shared, serial);
                        }
                    }
                }
            }
        }

        match current.as_mut() {
            Some((serial, file)) if leftover.is_none() => {
                let serial = *serial;
                let path = file.path.clone();
                match file.next_chunk(CHUNK_FRAMES) {
                    Ok(Some(chunk)) => {
                        leftover = Some((serial, chunk));
                    }
                    Ok(None) => {
                        finish_segment(&shared, serial);
                        current = None;
                    }
                    Err(message) => {
                        log::warn!("skipping {}: {message}", path.display());
                        let _ = shared.events.send(EngineEvent::TrackFailed {
                            path: path.clone(),
                            message,
                        });
                        finish_segment(&shared, serial);
                        current = None;
                    }
                }
            }
            Some(_) => {}
            None => wait(&shared, 50),
        }
    }
}

fn finish_segment(shared: &Shared, serial: u64) {
    let mut state = shared.lock();
    if let Some(segment) = state.segments.iter_mut().find(|segment| segment.serial == serial) {
        segment.done = true;
    }
}

fn wait(shared: &Shared, millis: u64) {
    let state = shared.lock();
    let _ = shared.wake.wait_timeout(state, Duration::from_millis(millis));
}

/// Push as much of `chunk` as fits. Returns `true` when the whole chunk was pushed.
fn push_chunk(shared: &Shared, serial: u64, chunk: &mut DecodedChunk) -> bool {
    let mut state = shared.lock();
    let Some(index) = state.segments.iter().position(|segment| segment.serial == serial) else {
        // The segment was dropped (e.g. by a seek); discard the audio.
        chunk.samples.clear();
        chunk.frames = 0;
        return true;
    };

    let room = (shared.capacity * shared.channels).saturating_sub(state.buffer.len());
    let count = room.min(chunk.samples.len());
    if count > 0 {
        state.buffer.extend(&chunk.samples[..count]);
        state.segments[index].pushed += (count / shared.channels) as u64;
        chunk.samples.drain(..count);
        chunk.frames -= count / shared.channels;
    }

    chunk.samples.is_empty()
}

/// Remove every segment after the playing one, together with any decoder work
/// that belongs to them.
fn drop_queued(
    shared: &Shared,
    current: &mut Option<(u64, OpenFile)>,
    pending: &mut VecDeque<Pending>,
    leftover: &mut Option<(u64, DecodedChunk)>,
) {
    let mut state = shared.lock();
    let playing = state.segments.front().map(|segment| segment.serial);
    state.segments.truncate(1);
    drop(state);

    // Until the current track's segment is registered, the job at the head of the
    // queue is the one that will become it (a `Load` the decoder has not opened yet);
    // it must survive, while everything queued behind it is dropped.
    let keep = playing.or_else(|| pending.front().map(|job| job.serial));
    pending.retain(|job| Some(job.serial) == keep);
    if current.as_ref().is_some_and(|(serial, _)| Some(*serial) != keep) {
        *current = None;
    }
    if leftover.as_ref().is_some_and(|(serial, _)| Some(*serial) != keep) {
        *leftover = None;
    }
}

fn handle_command(
    command: Command,
    shared: &Shared,
    current: &mut Option<(u64, OpenFile)>,
    pending: &mut VecDeque<Pending>,
    leftover: &mut Option<(u64, DecodedChunk)>,
) {
    match command {
        Command::Load { serial, path, start } => {
            *current = None;
            pending.clear();
            *leftover = None;
            let mut state = shared.lock();
            state.buffer.clear();
            state.segments.clear();
            state.played = 0;
            state.started = false;
            state.finished = false;
            drop(state);
            pending.push_back(Pending { serial, path, start, register: true });
        }
        Command::Queue { serial, path } => {
            drop_queued(shared, current, pending, leftover);
            let mut state = shared.lock();
            state.finished = false;
            drop(state);
            pending.push_back(Pending { serial, path, start: Duration::ZERO, register: true });
        }
        Command::ClearQueued => {
            drop_queued(shared, current, pending, leftover);
        }
        Command::Seek { position } => {
            // A seek issued right after `Load` may arrive before the segment exists;
            // in that case simply start the pending file at the requested position.
            if shared.lock().segments.is_empty() {
                if let Some(job) = pending.front_mut() {
                    job.start = position;
                    let serial = job.serial;
                    let _ = shared.events.send(EngineEvent::Seeked { serial, position });
                }
                return;
            }
            let (serial, path) = {
                let mut state = shared.lock();
                let Some(front) = state.segments.front() else {
                    return;
                };
                let key = (front.serial, front.path.clone());
                state.buffer.clear();
                state.played = 0;
                state.finished = false;
                state.segments.truncate(1);
                let front = state.segments.front_mut().unwrap();
                front.seek_base = position;
                front.pushed = 0;
                front.done = false;
                key
            };

            // Only the playing track survives a seek; reopen it at the new position.
            *current = None;
            *leftover = None;
            pending.clear();
            pending.push_back(Pending { serial, path, start: position, register: false });
            let _ = shared.events.send(EngineEvent::Seeked { serial, position });
        }
        Command::Stop => {
            *current = None;
            pending.clear();
            *leftover = None;
            let mut state = shared.lock();
            state.buffer.clear();
            state.segments.clear();
            state.played = 0;
            state.started = false;
            state.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_curve_is_reversible() {
        let engine = AudioEngine::new(tokio::sync::mpsc::unbounded_channel().0);
        if engine.is_err() {
            return; // no audio device in this environment
        }
        let engine = engine.unwrap();
        engine.set_volume(0.5);
        assert!((engine.volume() - 0.5).abs() < 1e-6);
    }
}
