//! File decoding pipeline: container demuxing, codec decoding, sample-rate
//! conversion and channel mapping, all normalised to the output device format.
//!
//! The pipeline is pulled one chunk at a time by the decoder thread, so the
//! caller can apply back-pressure between chunks without blocking the audio
//! callback.

use std::collections::VecDeque;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};
use symphonia::core::audio::AudioSpec;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia::core::{codecs::audio::AudioDecoder, units::TimeBase};

/// Size of the FFT resampler chunks. Larger values are more efficient but add latency.
const RESAMPLER_CHUNK: usize = 1024;

/// A block of audio ready for the output ring buffer, interleaved at the output
/// channel count.
pub(crate) struct DecodedChunk {
    pub samples: Vec<f32>,
    pub frames: usize,
}

/// An open audio file being decoded sequentially.
pub(crate) struct OpenFile {
    pub path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    #[allow(dead_code)]
    time_base: Option<TimeBase>,
    src_rate: u32,
    src_channels: usize,
    out_rate: u32,
    out_channels: usize,

    /// Frames to discard from the very start of the decoded stream (encoder delay or
    /// the remainder of a seek).
    skip_frames: u64,
    /// Frames to discard from the end of the stream (encoder padding).
    trim_end_frames: u64,

    resampler: Option<Fft<f32>>,
    /// Interleaved input at the source channel count waiting for the resampler.
    in_queue: Vec<f32>,
    /// Interleaved frames at the source channel count, resampled and ready to map.
    out_queue: VecDeque<f32>,
    /// Latency of the resampler, dropped from the start of its output.
    resampler_delay: usize,
    /// Total frames pushed into the output stage after skipping.
    frames_fed: u64,
    /// Total frames produced by the output stage (before end trimming).
    frames_emitted: u64,
    scratch: Vec<f32>,
    eof: bool,
    flushed: bool,
}

impl OpenFile {
    /// Open `path` and position the stream at `start`.
    pub fn open(
        path: &Path,
        start: Duration,
        out_rate: u32,
        out_channels: usize,
    ) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("cannot open file: {e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let mut format = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| format!("unsupported format: {e}"))?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| "no audio track found".to_string())?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|c| c.audio())
            .ok_or_else(|| "no audio parameters".to_string())?;

        let spec = AudioSpec::new(
            params.sample_rate.ok_or("unknown sample rate")?,
            params.channels.clone().ok_or("unknown channel layout")?,
        );

        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| format!("unsupported codec: {e}"))?;

        let track_id = track.id;
        let time_base = track.time_base;
        let encoder_delay = u64::from(track.delay.unwrap_or(0));
        let encoder_padding = u64::from(track.padding.unwrap_or(0));

        let mut skip_frames = 0;
        if start > Duration::ZERO {
            let time = Time::try_from_secs_f64(start.as_secs_f64())
                .ok_or_else(|| "invalid seek position".to_string())?;
            let seek_to = SeekTo::Time { time, track_id: Some(track_id) };
            let seeked = format
                .seek(SeekMode::Accurate, seek_to)
                .map_err(|e| format!("cannot seek: {e}"))?;
            decoder.reset();

            // Seek lands on the nearest seek point before the target; the remainder is
            // discarded sample-accurately once decoding resumes.
            if let Some(tb) = time_base {
                let delta = seeked.required_ts.get() - seeked.actual_ts.get();
                if delta > 0 {
                    let seconds = delta as f64 * f64::from(tb.numer.get()) / f64::from(tb.denom.get());
                    skip_frames = (seconds * f64::from(spec.rate())).round() as u64;
                }
            }
        } else {
            skip_frames = encoder_delay;
        }

        let src_rate = spec.rate();
        let src_channels = spec.channels().count();
        let resampler = if src_rate != out_rate {
            Some(
                Fft::<f32>::new(
                    src_rate as usize,
                    out_rate as usize,
                    RESAMPLER_CHUNK,
                    src_channels,
                    FixedSync::Input,
                )
                .map_err(|e| format!("cannot create resampler: {e}"))?,
            )
        } else {
            None
        };
        let resampler_delay = resampler.as_ref().map_or(0, |r| r.output_delay());

        Ok(Self {
            path: path.to_path_buf(),
            format,
            decoder,
            track_id,
            time_base,
            src_rate,
            src_channels,
            out_rate,
            out_channels,
            skip_frames,
            trim_end_frames: encoder_padding,
            resampler,
            in_queue: Vec::new(),
            out_queue: VecDeque::new(),
            resampler_delay,
            frames_fed: 0,
            frames_emitted: 0,
            scratch: Vec::new(),
            eof: false,
            flushed: false,
        })
    }

    /// Duration of audio (at the source rate) that has been decoded so far. Used
    /// only for diagnostics.
    #[allow(dead_code)]
    pub fn source_rate(&self) -> u32 {
        self.src_rate
    }

    /// Pull the next chunk of up to `max_frames` frames. Returns `Ok(None)` once the
    /// file has been fully decoded and flushed.
    pub fn next_chunk(&mut self, max_frames: usize) -> Result<Option<DecodedChunk>, String> {
        loop {
            // Anything already converted and waiting?
            let available = self.out_queue.len() / self.src_channels;
            if available > 0 {
                let frames = available.min(max_frames);
                let samples = self.take_mapped(frames);
                return Ok(Some(DecodedChunk { samples, frames }));
            }

            if self.eof {
                if !self.flushed {
                    self.flush()?;
                    self.flushed = true;
                    continue;
                }
                return Ok(None);
            }

            // Make room in the resampler by converting whatever it can consume, then
            // read the next packet.
            self.run_resampler()?;
            self.decode_packet()?;
        }
    }

    fn decode_packet(&mut self) -> Result<(), String> {
        let packet = match self.format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => {
                self.eof = true;
                return Ok(());
            }
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                self.eof = true;
                return Ok(());
            }
            Err(SymphoniaError::ResetRequired) => {
                // The demuxer lost its place; try to continue from the current position.
                self.decoder.reset();
                return Ok(());
            }
            Err(e) => return Err(format!("demux error: {e}")),
        };

        if packet.track_id != self.track_id {
            return Ok(());
        }

        let decoded = match self.decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) => return Ok(()),
            Err(e) => return Err(format!("decode error: {e}")),
        };

        let frames = decoded.frames();
        let channels = decoded.spec().channels().count();
        let mut samples: Vec<f32> = vec![0.0; frames * channels];
        decoded.copy_to_slice_interleaved(&mut samples);

        let mut start = 0;
        if self.skip_frames > 0 {
            let drop = (self.skip_frames as usize).min(frames);
            self.skip_frames -= drop as u64;
            start = drop * channels;
        }

        if samples.len() > start {
            self.frames_fed += ((samples.len() - start) / channels) as u64;
            self.in_queue.extend_from_slice(&samples[start..]);
        }

        self.run_resampler()?;
        Ok(())
    }

    /// Feed everything the resampler can currently consume.
    fn run_resampler(&mut self) -> Result<(), String> {
        if self.resampler.is_none() {
            if !self.in_queue.is_empty() {
                let pending: Vec<f32> = std::mem::take(&mut self.in_queue);
                self.frames_emitted += (pending.len() / self.src_channels) as u64;
                self.out_queue.extend(pending);
            }
            return Ok(());
        }

        let channels = self.src_channels;
        loop {
            let need = self.resampler.as_ref().expect("resampler").input_frames_next();
            if self.in_queue.len() < need * channels {
                break;
            }

            let written = {
                let resampler = self.resampler.as_mut().expect("resampler");
                let capacity = resampler.output_frames_max();
                self.scratch.resize(capacity * channels, 0.0);

                let input = InterleavedSlice::new(&self.in_queue[..need * channels], channels, need)
                    .map_err(|e| format!("resampler input: {e}"))?;
                let mut output = InterleavedSlice::new_mut(&mut self.scratch, channels, capacity)
                    .map_err(|e| format!("resampler output: {e}"))?;

                resampler
                    .process_into_buffer(&input, &mut output, Some(&Indexing::new()))
                    .map_err(|e| format!("resampler: {e}"))?
                    .1
            };

            self.in_queue.drain(..need * channels);
            let scratch = std::mem::take(&mut self.scratch);
            self.push_converted(&scratch[..written * channels]);
            self.scratch = scratch;
        }

        Ok(())
    }

    /// Append converted frames to the output queue, dropping the resampler's warm-up
    /// latency from the beginning of the stream.
    fn push_converted(&mut self, interleaved: &[f32]) {
        let channels = self.src_channels;
        let frames = interleaved.len() / channels;
        let mut start = 0;

        if self.resampler_delay > 0 {
            let drop = self.resampler_delay.min(frames);
            self.resampler_delay -= drop;
            start = drop * channels;
        }

        self.out_queue.extend(&interleaved[start..]);
        self.frames_emitted += (frames - start / channels) as u64;
    }

    /// Final flush at end of file: push the resampler's tail and trim any padding.
    fn flush(&mut self) -> Result<(), String> {
        if let Some(resampler) = self.resampler.as_mut() {
            let channels = self.src_channels;
            // Pad the final partial chunk with silence so the resampler emits its tail.
            let need = resampler.input_frames_next();
            if !self.in_queue.is_empty() {
                self.in_queue.resize(need * channels, 0.0);
                let capacity = resampler.output_frames_max();
                self.scratch.resize(capacity * channels, 0.0);

                let written = {
                    let input = InterleavedSlice::new(&self.in_queue, channels, need)
                        .map_err(|e| format!("resampler input: {e}"))?;
                    let mut output = InterleavedSlice::new_mut(&mut self.scratch, channels, capacity)
                        .map_err(|e| format!("resampler output: {e}"))?;
                    resampler
                        .process_into_buffer(&input, &mut output, Some(&Indexing::new()))
                        .map_err(|e| format!("resampler: {e}"))?
                        .1
                };

                self.in_queue.clear();
                let scratch = std::mem::take(&mut self.scratch);
                self.push_converted(&scratch[..written * channels]);
                self.scratch = scratch;
            }
        } else if !self.in_queue.is_empty() {
            let pending: Vec<f32> = std::mem::take(&mut self.in_queue);
            self.frames_emitted += (pending.len() / self.src_channels) as u64;
            self.out_queue.extend(pending);
        }

        // The padded flush and encoder padding can leave extra frames at the tail.
        let expected = ((self.frames_fed.saturating_sub(self.trim_end_frames)) as f64
            * f64::from(self.out_rate)
            / f64::from(self.src_rate))
        .round() as u64;
        if self.frames_emitted > expected {
            let excess = ((self.frames_emitted - expected) as usize)
                .min(self.out_queue.len() / self.src_channels);
            let keep = self.out_queue.len() - excess * self.src_channels;
            self.out_queue.truncate(keep);
            self.frames_emitted = expected;
        }

        Ok(())
    }

    /// Move `frames` frames out of the output queue, mapping them to the output
    /// channel layout.
    fn take_mapped(&mut self, frames: usize) -> Vec<f32> {
        let channels = self.src_channels;
        let count = frames * channels;
        let mut source: Vec<f32> = Vec::with_capacity(count);
        for _ in 0..count {
            if let Some(sample) = self.out_queue.pop_front() {
                source.push(sample);
            }
        }
        map_channels(&source, channels, self.out_channels)
    }
}

/// Convert interleaved audio from `src_channels` to `dst_channels`.
///
/// Mono is duplicated to every output channel, multi-channel audio is folded into
/// the output layout, and identical layouts pass through untouched.
fn map_channels(src: &[f32], src_channels: usize, dst_channels: usize) -> Vec<f32> {
    let frames = src.len() / src_channels;
    let mut dst = vec![0.0; frames * dst_channels];

    for frame in 0..frames {
        let input = &src[frame * src_channels..(frame + 1) * src_channels];
        let output = &mut dst[frame * dst_channels..(frame + 1) * dst_channels];

        if src_channels == 1 {
            output.fill(input[0]);
        } else if dst_channels == 1 {
            output[0] = input.iter().sum::<f32>() / src_channels as f32;
        } else if src_channels == dst_channels {
            output.copy_from_slice(input);
        } else if dst_channels == 2 {
            let half = src_channels / 2;
            output[0] = input[..half].iter().sum::<f32>() / half as f32;
            output[1] = input[half..].iter().sum::<f32>() / (src_channels - half) as f32;
        } else if src_channels == 2 {
            for (index, slot) in output.iter_mut().enumerate() {
                *slot = input[index % 2];
            }
        } else {
            for (index, slot) in output.iter_mut().enumerate() {
                *slot = input[index % src_channels];
            }
        }
    }

    dst
}

/// Probe a file's duration and stream information without decoding it fully.
/// Returns `(duration, sample_rate, channels)`.
pub fn probe(path: &Path) -> Result<(Duration, u32, u16), String> {
    let file = File::open(path).map_err(|e| format!("cannot open file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("unsupported format: {e}"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "no audio track found".to_string())?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .ok_or_else(|| "no audio parameters".to_string())?;

    let rate = params.sample_rate.unwrap_or(44_100);
    let channels = params.channels.clone().map_or(2, |c| c.count() as u16);

    let seconds = track.time_base.and_then(|tb| {
        let unit = f64::from(tb.numer.get()) / f64::from(tb.denom.get());
        if let Some(frames) = track.num_frames {
            Some(frames as f64 * unit)
        } else {
            track.duration.map(|d| d.get() as f64 * unit)
        }
    });
    let duration = seconds.map(Duration::from_secs_f64).unwrap_or(Duration::ZERO);

    Ok((duration, rate, channels))
}
