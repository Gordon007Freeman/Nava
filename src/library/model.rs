//! Core data model of the music library.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Stable identifier of a track inside the library file.
pub type TrackId = u32;

/// Stable identifier of a playlist.
pub type PlaylistId = u32;

/// A single audio file with its metadata.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub path: PathBuf,
    pub title: String,
    /// Primary artist, used for sorting and display.
    pub artist: String,
    /// Every artist credited on the track.
    pub artists: Vec<String>,
    pub album: String,
    pub album_artist: String,
    /// Whether the album title was derived from the file's folder (no album tag).
    /// Such groups follow the user's folder layout instead of the tagged credits.
    #[serde(default)]
    pub album_from_folder: bool,
    pub genre: String,
    pub year: Option<u16>,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    /// Length of the track in seconds.
    pub duration: f64,
    pub sample_rate: Option<u32>,
    pub bitrate: Option<u32>,
    /// File modification time (unix seconds) used to detect changes.
    pub modified: u64,
    pub size: u64,
    /// When the track was added to the library (unix seconds).
    pub added: u64,
    pub play_count: u32,
    pub last_played: Option<u64>,
    pub loved: bool,
}

impl Track {
    pub fn duration_std(&self) -> Duration {
        Duration::from_secs_f64(self.duration)
    }

    /// Grouping key of the album a track belongs to: its folder and its album
    /// title. Two tracks share an album when they carry the same album title in
    /// the same folder — real album tags may differ in the credited artist, and
    /// untagged files inherit the folder as their album (see `tag::read`).
    pub fn album_key(&self) -> String {
        let folder = self.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
        format!("{folder}\u{0}{}", self.album)
    }

    /// Name of the folder that holds the track (its "own" folder, not the full path).
    pub fn folder_name(&self) -> String {
        self.path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    /// Artist used to group the track into albums.
    pub fn album_artist_or(&self) -> &str {
        if self.album_artist.is_empty() {
            &self.artist
        } else {
            &self.album_artist
        }
    }

    pub fn file_name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Unknown")
    }

    pub fn is_same_file(&self, path: &Path) -> bool {
        self.path == path
    }
}

/// A user-created playlist.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    pub track_ids: Vec<TrackId>,
    pub created: u64,
}

/// An album, derived from the tracks' metadata.
#[derive(Clone, Debug)]
pub struct Album {
    /// Deterministic key: `(album artist, album title)`.
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub track_ids: Vec<TrackId>,
    /// Track used to look up cover art (prefers the first disc's first track).
    pub art_track: TrackId,
    pub duration: f64,
}

impl Album {
    pub fn track_count(&self) -> usize {
        self.track_ids.len()
    }
}

/// An artist, derived from track credits.
#[derive(Clone, Debug)]
pub struct Artist {
    pub name: String,
    pub album_keys: Vec<String>,
    pub track_ids: Vec<TrackId>,
    /// Track used to look up a portrait (any album cover of the artist).
    pub art_track: TrackId,
}

/// A genre with its tracks.
#[derive(Clone, Debug)]
pub struct Genre {
    pub name: String,
    pub track_ids: Vec<TrackId>,
}

/// A release year with its tracks.
#[derive(Clone, Debug)]
pub struct Year {
    pub year: u16,
    pub track_ids: Vec<TrackId>,
}

/// Sort keys for track lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortBy {
    Title,
    Artist,
    Album,
    Duration,
    Year,
    DateAdded,
    Default,
}

/// Normalise a string for searching and sorting: lowercase, trimmed, and without a
/// leading article ("The", "A", "An").
pub fn normalize(text: &str) -> String {
    let lower = text.trim().to_lowercase();
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = lower.strip_prefix(article) {
            return rest.trim().to_string();
        }
    }
    lower
}

/// Sort key of an artist or album title.
pub fn sort_key(text: &str) -> String {
    normalize(text)
}

/// Format a duration as `m:ss` (or `h:mm:ss` for long tracks).
pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Format a duration in words, e.g. "1 h 12 min" or "45 min".
pub fn format_duration_long(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    match (hours, minutes) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Formats a unix timestamp as a relative label such as "Today" or "3 days ago".
pub fn format_time_ago(unix: u64, now: u64) -> String {
    let delta = now.saturating_sub(unix);
    let days = delta / 86_400;
    match days {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => format!("{days} days ago"),
        7..=13 => "1 week ago".to_string(),
        14..=29 => format!("{} weeks ago", days / 7),
        30..=59 => "1 month ago".to_string(),
        60..=364 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", (days / 365).max(1)),
    }
}

/// Fallback title when a file has no title tag: the file name without extension.
pub fn title_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown title".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_formatted() {
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(59.6), "1:00");
        assert_eq!(format_duration(615.0), "10:15");
        assert_eq!(format_duration(3725.0), "1:02:05");
        assert_eq!(format_duration_long(2700.0), "45 min");
        assert_eq!(format_duration_long(4320.0), "1 h 12 min");
    }

    #[test]
    fn normalize_strips_articles() {
        assert_eq!(normalize("The Beatles"), "beatles");
        assert_eq!(normalize("  A Tribe Called Quest "), "tribe called quest");
        assert_eq!(normalize("Another"), "another");
    }
}
