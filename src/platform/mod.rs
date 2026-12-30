//! Desktop integration: the operating system's media controls.
//!
//! On Windows this registers Nava with the System Media Transport Controls, so
//! hardware media keys, Bluetooth remotes and the volume fly-out can control
//! playback, and the current track's title, artist and cover art show up in the
//! system UI.
//!
//! The registration happens on the UI thread (which owns the window) as soon as the
//! window handle is known; all later updates run on a background thread so the
//! cover-art loading never blocks the interface.

use std::path::PathBuf;
use std::time::Duration;

/// Seek step used when the operating system asks to skip without an amount.
pub const DEFAULT_SEEK_STEP: Duration = Duration::from_secs(10);

/// A command issued by the operating system's media controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaEvent {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    /// Jump to an absolute position within the current track.
    SeekTo(Duration),
    /// Jump forwards or backwards by a relative amount.
    SeekBy { forward: bool, amount: Duration },
}

/// What the system should display for the current track.
#[derive(Clone, Debug, Default)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Total duration in seconds.
    pub duration: f64,
    /// Playback position in seconds.
    pub position: f64,
    pub playing: bool,
    /// Path of a cover image the operating system can load.
    pub cover_path: Option<PathBuf>,
}

/// Register the media controls for the application window. `raw_window` is the
/// native window handle as reported by the windowing system.
pub fn attach(raw_window: u64) {
    #[cfg(windows)]
    windows_impl::attach(raw_window);
    #[cfg(not(windows))]
    let _ = raw_window;
}

/// Push the current playback state to the operating system. Cheap to call often;
/// the implementation only talks to the OS when something changed.
pub fn update(info: MediaInfo) {
    #[cfg(windows)]
    windows_impl::update(info);
    #[cfg(not(windows))]
    let _ = info;
}

/// Take the events the operating system sent since the last call.
pub fn drain_events() -> Vec<MediaEvent> {
    #[cfg(windows)]
    {
        windows_impl::drain_events()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::{MediaEvent, MediaInfo};
    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig, SeekDirection,
    };
    use std::path::PathBuf;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    /// Minimum interval between progress updates while playing.
    const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);

    static EVENTS: Mutex<Vec<MediaEvent>> = Mutex::new(Vec::new());
    static ATTACHED: AtomicBool = AtomicBool::new(false);
    static UPDATES: OnceLock<Sender<MediaInfo>> = OnceLock::new();

    pub fn attach(raw_window: u64) {
        if ATTACHED.swap(true, Ordering::SeqCst) {
            return;
        }
        let config = PlatformConfig {
            display_name: "Nava",
            dbus_name: "nava",
            hwnd: Some(raw_window as *mut std::ffi::c_void),
        };
        let mut controls = match MediaControls::new(config) {
            Ok(controls) => controls,
            Err(err) => {
                log::warn!("media controls unavailable: {err:?}");
                return;
            }
        };
        let attached = controls.attach(|event: MediaControlEvent| {
            let mapped = match event {
                MediaControlEvent::Play => MediaEvent::Play,
                MediaControlEvent::Pause => MediaEvent::Pause,
                MediaControlEvent::Toggle => MediaEvent::Toggle,
                MediaControlEvent::Next => MediaEvent::Next,
                MediaControlEvent::Previous => MediaEvent::Previous,
                MediaControlEvent::Stop => MediaEvent::Stop,
                MediaControlEvent::SetPosition(position) => MediaEvent::SeekTo(position.0),
                MediaControlEvent::Seek(direction) => MediaEvent::SeekBy {
                    forward: matches!(direction, SeekDirection::Forward),
                    amount: super::DEFAULT_SEEK_STEP,
                },
                MediaControlEvent::SeekBy(direction, amount) => MediaEvent::SeekBy {
                    forward: matches!(direction, SeekDirection::Forward),
                    amount,
                },
                MediaControlEvent::SetVolume(_) => return,
                _ => return,
            };
            if let Ok(mut events) = EVENTS.lock() {
                events.push(mapped);
            }
        });
        if let Err(err) = attached {
            log::warn!("media controls: cannot attach: {err:?}");
            return;
        }

        let (tx, rx) = mpsc::channel::<MediaInfo>();
        if UPDATES.set(tx).is_err() {
            return;
        }
        std::thread::Builder::new()
            .name("nava-media-controls".into())
            .spawn(move || run(rx, controls))
            .ok();
    }

    pub fn update(info: MediaInfo) {
        if let Some(tx) = UPDATES.get() {
            let _ = tx.send(info);
        }
    }

    pub fn drain_events() -> Vec<MediaEvent> {
        EVENTS.lock().map(|mut events| std::mem::take(&mut *events)).unwrap_or_default()
    }

    fn run(rx: Receiver<MediaInfo>, mut controls: MediaControls) {
        // WinRT needs COM on the calling thread. A multithreaded apartment lets the
        // thumbnail loader finish on a system worker thread without a message loop.
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        }

        let mut last_track: Option<String> = None;
        let mut last_cover: Option<PathBuf> = None;
        let mut last_playing: Option<bool> = None;
        let mut last_progress = Instant::now() - PROGRESS_INTERVAL;
        while let Ok(info) = rx.recv() {
            // Skip stale snapshots if several arrived while the system was busy.
            let mut info = info;
            while let Ok(newer) = rx.try_recv() {
                info = newer;
            }

            let track_key = format!("{}\u{1}{}\u{1}{}", info.title, info.artist, info.album);
            if last_track.as_deref() != Some(track_key.as_str()) || last_cover != info.cover_path {
                let cover = info
                    .cover_path
                    .as_ref()
                    .map(|path| format!("file://{}", path.display()));
                let result = controls.set_metadata(MediaMetadata {
                    title: Some(&info.title),
                    artist: Some(&info.artist),
                    album: Some(&info.album),
                    cover_url: cover.as_deref(),
                    duration: Some(Duration::from_secs_f64(info.duration.max(0.0))),
                });
                if let Err(err) = result {
                    log::debug!("media controls: metadata update failed: {err:?}");
                }
                last_track = Some(track_key);
                last_cover = info.cover_path.clone();
                last_playing = None;
            }

            if last_playing != Some(info.playing)
                || (info.playing && last_progress.elapsed() >= PROGRESS_INTERVAL)
            {
                let progress =
                    Some(MediaPosition(Duration::from_secs_f64(info.position.max(0.0))));
                let playback = if info.title.is_empty() {
                    MediaPlayback::Stopped
                } else if info.playing {
                    MediaPlayback::Playing { progress }
                } else {
                    MediaPlayback::Paused { progress }
                };
                let _ = controls.set_playback(playback);
                last_playing = Some(info.playing);
                last_progress = Instant::now();
            }
        }
    }
}
