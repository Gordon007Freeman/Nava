//! User settings and the location of the application's data directory.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::library::model::TrackId;

/// Repeat mode of the play queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// Visual theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Playback state restored on the next launch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub queue: Vec<TrackId>,
    pub current: TrackId,
    pub position: f64,
    pub was_playing: bool,
}

/// All persistent user settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    /// Individual songs the user picked by hand (they may live outside `folders`).
    pub extra_files: Vec<PathBuf>,
    pub volume: f32,
    pub muted: bool,
    pub eq_enabled: bool,
    pub eq_gains: Vec<f32>,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub theme: ThemeMode,
    /// Accent colour as a hex string (`#rrggbb`).
    pub accent: String,
    pub adaptive_color: bool,
    pub window_width: u32,
    pub window_height: u32,
    pub window_maximized: bool,
    pub scan_on_startup: bool,
    pub restore_session: bool,
    pub session: Option<Session>,
    pub show_remaining_time: bool,
    pub onboarding_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            extra_files: Vec::new(),
            volume: 0.8,
            muted: false,
            eq_enabled: false,
            eq_gains: vec![0.0; crate::audio::BAND_COUNT],
            shuffle: false,
            repeat: Repeat::Off,
            theme: ThemeMode::Dark,
            accent: "#7c6cff".to_string(),
            adaptive_color: true,
            window_width: 1180,
            window_height: 760,
            window_maximized: false,
            scan_on_startup: true,
            restore_session: true,
            session: None,
            show_remaining_time: false,
            onboarding_done: false,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
                log::error!("settings file is invalid ({err}); using defaults");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    pub fn accent_rgb(&self) -> [u8; 3] {
        parse_hex_color(&self.accent).unwrap_or([0x7c, 0x6c, 0xff])
    }

    pub fn eq_gains(&self) -> crate::audio::BandGains {
        let mut gains = [0.0; crate::audio::BAND_COUNT];
        for (slot, value) in gains.iter_mut().zip(self.eq_gains.iter()) {
            *slot = value.clamp(-crate::audio::MAX_GAIN_DB, crate::audio::MAX_GAIN_DB);
        }
        gains
    }
}

/// Parse `#rrggbb` or `rrggbb`.
pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let text = text.trim().trim_start_matches('#');
    if text.len() != 6 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Build a hex colour string.
pub fn hex_color(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// Clamp a playback position to a value `Duration::from_secs_f64` accepts.
///
/// `from_secs_f64` panics on negative, NaN or infinite values, and a half-written or
/// hand-edited `settings.json` can hold any of those. Every position that enters the
/// engine (session restore, seeks, the funnel in `start_track`) goes through here.
pub fn safe_position(position: f64) -> f64 {
    if position.is_finite() { position.max(0.0) } else { 0.0 }
}

/// A selection of accent colours offered in settings.
pub const ACCENT_PRESETS: &[(&str, [u8; 3])] = &[
    ("Violet", [0x7c, 0x6c, 0xff]),
    ("Coral", [0xff, 0x6b, 0x57]),
    ("Amber", [0xf5, 0xb4, 0x2b]),
    ("Mint", [0x2d, 0xd4, 0xbf]),
    ("Sky", [0x3d, 0x9b, 0xff]),
    ("Rose", [0xf4, 0x5b, 0x9c]),
    ("Lime", [0x9b, 0xe1, 0x5d]),
];

/// Directories and files used by the application.
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    /// Resolve the data directory: `NAVA_DATA_DIR` (portable mode) or the
    /// platform's local data directory.
    pub fn resolve() -> Self {
        if let Some(dir) = std::env::var_os("NAVA_DATA_DIR") {
            return Self { root: PathBuf::from(dir) };
        }
        // Portable mode: a marker file named `portable` next to the executable keeps
        // everything in a `data` folder beside it (handy on a USB stick).
        if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
            if dir.join("portable").exists() {
                return Self { root: dir.join("data") };
            }
        }
        let root = dirs::data_local_dir()
            .map(|d| d.join("Nava"))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("nava-data"));
        Self { root }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.root.join("art"))
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn library(&self) -> PathBuf {
        self.root.join("library.json")
    }

    pub fn art_dir(&self) -> PathBuf {
        self.root.join("art")
    }

    pub fn log(&self) -> PathBuf {
        self.root.join("nava.log")
    }

    pub fn display(&self) -> String {
        self.root.display().to_string()
    }
}

static SAVE_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Monotonic id used to debounce disk writes.
pub fn next_save_id() -> usize {
    SAVE_COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_deserialise_with_missing_fields() {
        let parsed: Settings = serde_json::from_str(r#"{"volume":0.25}"#).unwrap();
        assert_eq!(parsed.volume, 0.25);
        assert_eq!(parsed.repeat, Repeat::Off);
        assert_eq!(parsed.eq_gains.len(), crate::audio::BAND_COUNT);
    }

    #[test]
    fn hex_colors_round_trip() {
        assert_eq!(parse_hex_color("#7C6CFF"), Some([0x7c, 0x6c, 0xff]));
        assert_eq!(parse_hex_color("abc"), None);
        assert_eq!(parse_hex_color("zzzzzz"), None);
        assert_eq!(hex_color([1, 2, 3]), "#010203");
    }

    #[test]
    fn positions_are_safe_for_duration() {
        assert_eq!(safe_position(42.5), 42.5);
        assert_eq!(safe_position(0.0), 0.0);
        assert_eq!(safe_position(-3.0), 0.0);
        assert_eq!(safe_position(f64::NAN), 0.0);
        assert_eq!(safe_position(f64::INFINITY), 0.0);
        assert_eq!(safe_position(f64::NEG_INFINITY), 0.0);
    }
}
