//! Reading tags and stream properties from audio files.

use std::path::Path;
use std::time::Duration;

use lofty::file::AudioFile;
use lofty::prelude::{Accessor, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use serde::{Deserialize, Serialize};

use super::model::title_from_path;

/// Audio file extensions the library understands.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    // MP3 family, FLAC, PCM WAV (incl. RF64), Ogg Vorbis, AAC/ALAC in MP4 or ADTS, AIFF.
    "mp3", "mp2", "mp1", "flac", "wav", "ogg", "oga", "m4a", "m4b", "mp4", "aac", "alac", "aiff",
    "aif",
];

/// Whether a file looks like an audio file the player can handle.
pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let ext = ext.to_ascii_lowercase();
            AUDIO_EXTENSIONS.contains(&ext.as_str())
        })
        .unwrap_or(false)
}

/// Raw metadata read from a file before it is merged into the library.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TagData {
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub album_artists: Vec<String>,
    /// Whether `album` was derived from the folder because the file had no album
    /// tag. Such groups follow the user's folder layout rather than the credits.
    pub album_from_folder: bool,
    pub genre: String,
    pub year: Option<u16>,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub duration: f64,
    pub sample_rate: Option<u32>,
    pub bitrate: Option<u32>,
}

impl TagData {
    /// Primary artist for sorting and display.
    pub fn artist(&self) -> String {
        self.artists
            .first()
            .or(self.album_artists.first())
            .cloned()
            .unwrap_or_else(|| "Unknown artist".to_string())
    }

    /// Artist used for grouping tracks into albums.
    pub fn album_artist(&self) -> String {
        self.album_artists
            .first()
            .or(self.artists.first())
            .cloned()
            .unwrap_or_else(|| "Unknown artist".to_string())
    }

    pub fn album(&self) -> String {
        if self.album.is_empty() {
            "Unknown album".to_string()
        } else {
            self.album.clone()
        }
    }
}

fn split_artists(value: &str) -> Vec<String> {
    value
        .split([';', '/', '\0'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn strings_of(tag: &Tag, key: ItemKey, split: bool) -> Vec<String> {
    let mut values: Vec<String> = tag.get_strings(key).map(str::to_string).collect();
    if split {
        values = values.iter().flat_map(|v| split_artists(v)).collect();
    }
    values.retain(|v| !v.trim().is_empty());
    values
}

fn first_string(tag: &Tag, key: ItemKey) -> Option<String> {
    tag.get_string(key).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn parse_year(text: &str) -> Option<u16> {
    let digits: String = text.chars().take(4).filter(char::is_ascii_digit).collect();
    if digits.len() < 4 {
        return None;
    }
    digits.parse().ok()
}

/// Extract tags and properties from `path`. Pictures are not read; they are loaded
/// separately on demand (see [`super::art`]).
pub fn read(path: &Path) -> Result<TagData, String> {
    let options = lofty::config::ParseOptions::new()
        .read_properties(true)
        .read_cover_art(false)
        .parsing_mode(lofty::config::ParsingMode::Relaxed);
    let tagged = Probe::open(path)
        .map_err(|e| format!("cannot open: {e}"))?
        .options(options)
        .read()
        .map_err(|e| format!("cannot parse: {e}"))?;

    let mut data = TagData {
        title: title_from_path(path),
        artists: Vec::new(),
        album: String::new(),
        album_artists: Vec::new(),
        album_from_folder: false,
        genre: String::new(),
        year: None,
        track_number: None,
        disc_number: None,
        duration: 0.0,
        sample_rate: None,
        bitrate: None,
    };

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        if let Some(title) = tag.title() {
            let title = title.trim();
            if !title.is_empty() {
                data.title = title.to_string();
            }
        }
        data.artists = strings_of(tag, ItemKey::TrackArtist, true);
        if data.artists.is_empty() {
            if let Some(artist) = tag.artist() {
                data.artists = split_artists(artist.trim());
            }
        }
        data.album_artists = strings_of(tag, ItemKey::AlbumArtist, true);
        if data.album_artists.is_empty() {
            data.album_artists = strings_of(tag, ItemKey::AlbumArtists, false);
        }
        data.album = tag.album().map(|a| a.trim().to_string()).unwrap_or_default();
        data.genre = tag
            .genre()
            .map(|g| g.trim().to_string())
            .or_else(|| first_string(tag, ItemKey::Genre))
            .unwrap_or_default();
        data.track_number = tag.track().map(|n| n as u16);
        data.disc_number = tag.disk().map(|n| n as u16);

        data.year = tag.date().and_then(|date| u16::try_from(date.year).ok());
        if data.year.is_none() {
            data.year = tag.get_string(ItemKey::Year).and_then(parse_year);
        }
        if data.year.is_none() {
            for key in [ItemKey::ReleaseDate, ItemKey::OriginalReleaseDate] {
                if let Some(year) = tag.get_string(key.clone()).and_then(parse_year) {
                    data.year = Some(year);
                    break;
                }
            }
        }
    }

    // Files without an album tag are grouped by the folder that holds them: the
    // user organised their music that way, so the folder name is the album — and,
    // when no album artist is tagged either, the folder is the album artist.
    // (Per-track performers stay credited in `artists`.) Without this, a folder of
    // classical movements tagged with fifty different soloists becomes fifty
    // one-track "albums" by fifty "artists".
    if data.album.is_empty() {
        if let Some(folder) = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().trim().to_string())
            .filter(|n| !n.is_empty())
        {
            data.album = folder.clone();
            data.album_from_folder = true;
            if data.album_artists.is_empty() {
                data.album_artists = vec![folder];
            }
        }
    }

    let properties = tagged.properties();
    data.duration = properties.duration().as_secs_f64();
    data.sample_rate = properties.sample_rate();
    data.bitrate = properties.audio_bitrate();

    // Symphonia is often more accurate for duration (it understands Xing/LAME headers and
    // container-level frame counts), so prefer its answer when it has one.
    if let Ok((duration, rate, _)) = super::super::audio::probe_duration(path) {
        if duration > Duration::ZERO {
            data.duration = duration.as_secs_f64();
        }
        if data.sample_rate.is_none() {
            data.sample_rate = Some(rate);
        }
    }

    if data.duration <= 0.0 {
        return Err("no audio duration".to_string());
    }

    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_parsing_takes_first_four_digits() {
        assert_eq!(parse_year("2021-05-01"), Some(2021));
        assert_eq!(parse_year("1999"), Some(1999));
        assert_eq!(parse_year("ABCD"), None);
        assert_eq!(parse_year("20"), None);
    }

    #[test]
    fn artists_are_split_on_separators() {
        assert_eq!(split_artists("A; B / C"), vec!["A", "B", "C"]);
        assert!(split_artists(" ; ").is_empty());
    }
}
