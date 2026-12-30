//! The music library: tracks, playlists, derived indexes and persistence.

pub mod art;
pub mod model;
pub mod scanner;
pub mod tag;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use model::{Album, Artist, Genre, Playlist, PlaylistId, Track, TrackId, Year};

pub use scanner::{KnownFile, ScanEvent, ScanResult};

/// Result of a library search.
#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub tracks: Vec<TrackId>,
    pub albums: Vec<String>,
    pub artists: Vec<String>,
}

/// Derived, read-only views of the library handed to the UI.
#[derive(Clone, Debug, Default)]
pub struct Indexes {
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub genres: Vec<Genre>,
    pub years: Vec<Year>,
    /// Album key → position in `albums`.
    pub album_by_key: HashMap<String, usize>,
}

/// Everything the player knows about the user's music.
#[derive(Debug, Default)]
pub struct Library {
    tracks: Vec<Track>,
    by_id: HashMap<TrackId, usize>,
    by_path: HashMap<PathBuf, TrackId>,
    next_id: TrackId,
    pub playlists: Vec<Playlist>,
    next_playlist_id: PlaylistId,
    pub indexes: Indexes,
    /// Bumped whenever tracks or playlists change.
    pub version: u64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Persisted {
    version: u32,
    tracks: Vec<Track>,
    next_id: TrackId,
    playlists: Vec<Playlist>,
    next_playlist_id: PlaylistId,
}

const PERSIST_VERSION: u32 = 1;

impl Library {
    pub fn new() -> Self {
        Self::default()
    }

    /// Load the library from `path`, or start an empty one if the file is missing.
    pub fn load(path: &Path) -> (Self, bool) {
        match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice::<Persisted>(&bytes) {
                Ok(saved) => {
                    let mut library = Library {
                        next_id: saved.next_id,
                        playlists: saved.playlists,
                        next_playlist_id: saved.next_playlist_id,
                        ..Library::default()
                    };
                    for track in saved.tracks {
                        library.insert_track(track);
                    }
                    library.rebuild_indexes();
                    log::info!("loaded {} tracks", library.tracks.len());
                    (library, true)
                }
                Err(err) => {
                    log::error!("library file is corrupt ({err}); starting fresh");
                    let _ = std::fs::rename(path, path.with_extension("corrupt.json"));
                    (Self::new(), false)
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Self::new(), false),
            Err(err) => {
                log::error!("cannot read library: {err}");
                (Self::new(), false)
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = Persisted {
            version: PERSIST_VERSION,
            tracks: self.tracks.clone(),
            next_id: self.next_id,
            playlists: self.playlists.clone(),
            next_playlist_id: self.next_playlist_id,
        };
        let json = serde_json::to_vec_pretty(&data)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    fn insert_track(&mut self, track: Track) {
        self.next_id = self.next_id.max(track.id + 1);
        self.by_path.insert(track.path.clone(), track.id);
        self.by_id.insert(track.id, self.tracks.len());
        self.tracks.push(track);
    }

    /// Known files for change detection during a scan.
    pub fn known_files(&self) -> HashMap<PathBuf, KnownFile> {
        self.tracks
            .iter()
            .map(|t| {
                (
                    t.path.clone(),
                    KnownFile { id: t.id, modified: t.modified, size: t.size },
                )
            })
            .collect()
    }

    /// Merge a finished scan into the library.
    pub fn apply_scan(&mut self, result: &ScanResult) {
        let now = unix_now();
        let mut touched: HashSet<TrackId> = HashSet::new();

        for file in &result.removed {
            if let Some(id) = self.by_path.remove(file.as_path()) {
                if let Some(index) = self.by_id.remove(&id) {
                    if index < self.tracks.len() {
                        self.tracks.swap_remove(index);
                        if index < self.tracks.len() {
                            let moved = self.tracks[index].id;
                            self.by_id.insert(moved, index);
                        }
                    }
                }
                touched.insert(id);
            }
        }

        let mut apply = |library: &mut Library, file: &scanner::ScannedFile, id: TrackId| {
            let existing = library.track_mut(id);
            let (play_count, last_played, loved, added) = match existing {
                Some(t) => (t.play_count, t.last_played, t.loved, t.added),
                None => (0, None, false, now),
            };
            let track = Track {
                id,
                path: file.path.clone(),
                title: file.tags.title.clone(),
                artist: file.tags.artist(),
                artists: if file.tags.artists.is_empty() {
                    vec![file.tags.artist()]
                } else {
                    file.tags.artists.clone()
                },
                album: file.tags.album(),
                album_artist: file.tags.album_artist(),
                album_from_folder: file.tags.album_from_folder,
                genre: file.tags.genre.clone(),
                year: file.tags.year,
                track_number: file.tags.track_number,
                disc_number: file.tags.disc_number,
                duration: file.tags.duration,
                sample_rate: file.tags.sample_rate,
                bitrate: file.tags.bitrate,
                modified: file.modified,
                size: file.size,
                added,
                play_count,
                last_played,
                loved,
            };
            match library.by_id.get(&id) {
                Some(&index) => library.tracks[index] = track,
                None => library.insert_track(track),
            }
            touched.insert(id);
        };

        for file in &result.added {
            let id = self.next_id;
            self.next_id += 1;
            apply(self, file, id);
        }
        for file in &result.updated {
            if let Some(&id) = self.by_path.get(&file.path) {
                apply(self, file, id);
            }
        }

        // Drop removed tracks from playlists.
        if !result.removed.is_empty() {
            let alive: HashSet<TrackId> = self.tracks.iter().map(|t| t.id).collect();
            for playlist in &mut self.playlists {
                playlist.track_ids.retain(|id| alive.contains(id));
            }
        }

        self.rebuild_indexes();
        self.version += 1;
    }

    /// Recompute albums, artists, genres and years from the tracks.
    pub fn rebuild_indexes(&mut self) {
        /// Accumulator for one album group while indexing.
        struct Group {
            key: String,
            folder: String,
            title: String,
            /// The album title came from the folder (no album tag on the files).
            from_folder: bool,
            artist_candidates: Vec<String>,
            year: Option<u16>,
            track_ids: Vec<TrackId>,
            art_track: TrackId,
            duration: f64,
        }

        let mut groups: HashMap<String, Group> = HashMap::new();
        let mut genres: HashMap<String, Vec<TrackId>> = HashMap::new();
        let mut years: HashMap<u16, Vec<TrackId>> = HashMap::new();

        for track in &self.tracks {
            let key = track.album_key();
            let group = groups.entry(key.clone()).or_insert_with(|| Group {
                key,
                folder: track.folder_name(),
                title: if track.album.is_empty() { "Unknown album".to_string() } else { track.album.clone() },
                from_folder: track.album_from_folder,
                artist_candidates: Vec::new(),
                year: track.year,
                track_ids: Vec::new(),
                art_track: track.id,
                duration: 0.0,
            });
            group.from_folder |= track.album_from_folder;
            group.track_ids.push(track.id);
            group.duration += track.duration;
            // Prefer the first track of the first disc for cover art.
            let better_art = (track.disc_number.unwrap_or(1), track.track_number.unwrap_or(u16::MAX))
                < (self
                    .track(group.art_track)
                    .map(|t| (t.disc_number.unwrap_or(1), t.track_number.unwrap_or(u16::MAX)))
                    .unwrap_or((u16::MAX, u16::MAX)));
            if better_art {
                group.art_track = track.id;
            }
            if group.year.is_none() {
                group.year = track.year;
            }
            let candidate = track.album_artist_or().trim().to_string();
            let candidate = if candidate.is_empty() { "Unknown artist".to_string() } else { candidate };
            if !group.artist_candidates.contains(&candidate) {
                group.artist_candidates.push(candidate);
            }

            if !track.genre.trim().is_empty() {
                genres
                    .entry(track.genre.trim().to_string())
                    .or_default()
                    .push(track.id);
            }
            if let Some(year) = track.year {
                years.entry(year).or_default().push(track.id);
            }
        }

        // Resolve the artist shown for each album group. A single credited artist
        // wins; when the credits disagree the album is a collaboration — unless
        // the files had no album tag at all (the folder is the real grouping the
        // user made), in which case the folder names the artist.
        let mut album_list: Vec<Album> = groups
            .into_values()
            .map(|group| {
                let artist = match group.artist_candidates.len() {
                    1 => group.artist_candidates[0].clone(),
                    0 => "Unknown artist".to_string(),
                    _ if group.from_folder && !group.folder.is_empty() => group.folder.clone(),
                    _ => "Various Artists".to_string(),
                };
                Album {
                    key: group.key,
                    title: group.title,
                    artist,
                    year: group.year,
                    track_ids: group.track_ids,
                    art_track: group.art_track,
                    duration: group.duration,
                }
            })
            .collect();

        // Sort album tracks by disc/track number.
        let tracks = &self.tracks;
        for album in &mut album_list {
            album.track_ids.sort_by_key(|id| {
                tracks
                    .iter()
                    .find(|t| t.id == *id)
                    .map(|t| (t.disc_number.unwrap_or(1), t.track_number.unwrap_or(u16::MAX), t.title.clone()))
                    .unwrap_or((0, 0, String::new()))
            });
        }
        album_list.sort_by(|a, b| model::sort_key(&a.title).cmp(&model::sort_key(&b.title)));

        // The artist index follows the albums: browsing by artist shows the same
        // groups as browsing by album, instead of one entry per track credit.
        let mut artists: HashMap<String, Artist> = HashMap::new();
        for album in &album_list {
            let artist = artists.entry(album.artist.clone()).or_insert_with(|| Artist {
                name: album.artist.clone(),
                album_keys: Vec::new(),
                track_ids: Vec::new(),
                art_track: album.art_track,
            });
            artist.album_keys.push(album.key.clone());
            artist.track_ids.extend(album.track_ids.iter().copied());
        }
        let mut artist_list: Vec<Artist> = artists.into_values().collect();
        for artist in &mut artist_list {
            artist.album_keys.sort();
            artist.album_keys.dedup();
        }
        artist_list.sort_by(|a, b| model::sort_key(&a.name).cmp(&model::sort_key(&b.name)));

        let mut genre_list: Vec<Genre> = genres
            .into_iter()
            .map(|(name, track_ids)| Genre { name, track_ids })
            .collect();
        genre_list.sort_by(|a, b| model::sort_key(&a.name).cmp(&model::sort_key(&b.name)));

        let mut year_list: Vec<Year> = years
            .into_iter()
            .map(|(year, track_ids)| Year { year, track_ids })
            .collect();
        year_list.sort_by(|a, b| b.year.cmp(&a.year));

        let album_by_key = album_list
            .iter()
            .enumerate()
            .map(|(i, a)| (a.key.clone(), i))
            .collect();

        self.indexes = Indexes {
            albums: album_list,
            artists: artist_list,
            genres: genre_list,
            years: year_list,
            album_by_key,
        };
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.by_id.get(&id).map(|&i| &self.tracks[i])
    }

    /// Id of the track backed by `path`, if the library knows it.
    pub fn track_by_path(&self, path: &Path) -> Option<TrackId> {
        self.by_path.get(path).copied()
    }

    fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.by_id.get(&id).copied().map(|i| &mut self.tracks[i])
    }

    pub fn tracks_by_ids(&self, ids: &[TrackId]) -> Vec<&Track> {
        ids.iter().filter_map(|id| self.track(*id)).collect()
    }

    /// Total running time of the library in seconds.
    pub fn total_duration(&self) -> f64 {
        self.tracks.iter().map(|t| t.duration).sum()
    }

    pub fn toggle_loved(&mut self, id: TrackId) -> bool {
        let loved = self.track_mut(id).map(|track| {
            track.loved = !track.loved;
            track.loved
        });
        if loved.is_some() {
            self.version += 1;
        }
        loved.unwrap_or(false)
    }

    pub fn record_play(&mut self, id: TrackId) {
        if let Some(track) = self.track_mut(id) {
            track.play_count += 1;
            track.last_played = Some(unix_now());
        }
    }

    /// Tracks sorted with the given ordering. The comparator is applied to the
    /// tracks, with track number as the tie-breaker for album ordering.
    pub fn sorted_tracks<'a>(&'a self, ids: &[TrackId], sort: model::SortBy) -> Vec<&'a Track> {
        let mut tracks = self.tracks_by_ids(ids);
        match sort {
            model::SortBy::Title => tracks.sort_by(|a, b| {
                model::sort_key(&a.title).cmp(&model::sort_key(&b.title))
                    .then_with(|| model::sort_key(&a.artist).cmp(&model::sort_key(&b.artist)))
            }),
            model::SortBy::Artist => tracks.sort_by(|a, b| {
                model::sort_key(&a.album_artist_or()).cmp(&model::sort_key(&b.album_artist_or()))
                    .then_with(|| model::sort_key(&a.album).cmp(&model::sort_key(&b.album)))
                    .then_with(|| a.disc_number.cmp(&b.disc_number))
                    .then_with(|| a.track_number.cmp(&b.track_number))
            }),
            model::SortBy::Album => tracks.sort_by(|a, b| {
                model::sort_key(&a.album).cmp(&model::sort_key(&b.album))
                    .then_with(|| a.disc_number.cmp(&b.disc_number))
                    .then_with(|| a.track_number.cmp(&b.track_number))
            }),
            model::SortBy::Duration => tracks.sort_by(|a, b| a.duration.total_cmp(&b.duration)),
            model::SortBy::Year => tracks.sort_by(|a, b| a.year.cmp(&b.year)),
            model::SortBy::DateAdded => tracks.sort_by(|a, b| b.added.cmp(&a.added)),
            model::SortBy::Default => tracks.sort_by(|a, b| {
                model::sort_key(&a.album_artist_or()).cmp(&model::sort_key(&b.album_artist_or()))
                    .then_with(|| model::sort_key(&a.album).cmp(&model::sort_key(&b.album)))
                    .then_with(|| a.disc_number.cmp(&b.disc_number))
                    .then_with(|| a.track_number.cmp(&b.track_number))
            }),
        }
        tracks
    }

    /// All track ids in the library.
    pub fn all_track_ids(&self) -> Vec<TrackId> {
        self.tracks.iter().map(|t| t.id).collect()
    }

    /// Loved tracks, most recently played first.
    pub fn loved_ids(&self) -> Vec<TrackId> {
        self.tracks
            .iter()
            .filter(|t| t.loved)
            .map(|t| t.id)
            .collect()
    }

    /// Most recently added tracks.
    pub fn recently_added(&self, limit: usize) -> Vec<TrackId> {
        let mut ids = self.all_track_ids();
        ids.sort_by_key(|id| self.track(*id).map(|t| std::cmp::Reverse(t.added)).unwrap_or_default());
        ids.truncate(limit);
        ids
    }

    /// Most recently played tracks.
    pub fn recently_played(&self, limit: usize) -> Vec<TrackId> {
        let mut ids: Vec<TrackId> = self.tracks.iter().filter_map(|t| t.last_played.map(|_| t.id)).collect();
        ids.sort_by_key(|id| self.track(*id).and_then(|t| t.last_played).map(std::cmp::Reverse).unwrap_or_default());
        ids.truncate(limit);
        ids
    }

    /// Most frequently played tracks.
    pub fn most_played(&self, limit: usize) -> Vec<TrackId> {
        let mut ids: Vec<TrackId> = self
            .tracks
            .iter()
            .filter(|t| t.play_count > 0)
            .map(|t| t.id)
            .collect();
        ids.sort_by_key(|id| self.track(*id).map(|t| std::cmp::Reverse(t.play_count)).unwrap_or_default());
        ids.truncate(limit);
        ids
    }

    /// Recently added albums (by their newest track).
    pub fn recently_added_albums(&self, limit: usize) -> Vec<String> {
        let mut albums: Vec<(u64, &Album)> = self
            .indexes
            .albums
            .iter()
            .filter_map(|album| {
                let newest = album
                    .track_ids
                    .iter()
                    .filter_map(|id| self.track(*id))
                    .map(|t| t.added)
                    .max()?;
                Some((newest, album))
            })
            .collect();
        albums.sort_by_key(|(added, _)| std::cmp::Reverse(*added));
        albums.into_iter().take(limit).map(|(_, album)| album.key.clone()).collect()
    }

    /// Search titles, artists, albums and genres.
    pub fn search(&self, query: &str) -> SearchResults {
        let query = model::normalize(query);
        let mut results = SearchResults::default();
        if query.is_empty() {
            return results;
        }

        let terms: Vec<&str> = query.split_whitespace().collect();
        let matches = |text: &str| {
            let text = model::normalize(text);
            terms.iter().all(|term| text.contains(*term))
        };

        for track in &self.tracks {
            // Terms may be spread across fields ("beatles one").
            let mut haystack = format!("{} {} {}", track.title, track.album, track.genre);
            for artist in &track.artists {
                haystack.push(' ');
                haystack.push_str(artist);
            }
            haystack.push(' ');
            haystack.push_str(&track.artist);
            if !matches(&haystack) {
                continue;
            }
            results.tracks.push(track.id);
            if !results.albums.contains(&track.album) && matches(&track.album) {
                results.albums.push(track.album.clone());
            }
            if !results.artists.contains(&track.artist) && matches(&track.artist) {
                results.artists.push(track.artist.clone());
            }
        }

        for album in &self.indexes.albums {
            if matches(&album.title) && !results.albums.contains(&album.title) {
                results.albums.push(album.title.clone());
            }
        }
        for artist in &self.indexes.artists {
            if matches(&artist.name) && !results.artists.contains(&artist.name) {
                results.artists.push(artist.name.clone());
            }
        }

        results.albums.truncate(12);
        results.artists.truncate(12);
        results
    }

    // ---- Playlists -------------------------------------------------------------------

    pub fn playlist(&self, id: PlaylistId) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn create_playlist(&mut self, name: &str) -> PlaylistId {
        let id = self.next_playlist_id;
        self.next_playlist_id += 1;
        self.playlists.push(Playlist {
            id,
            name: self.unique_playlist_name(name),
            track_ids: Vec::new(),
            created: unix_now(),
        });
        self.version += 1;
        id
    }

    fn unique_playlist_name(&self, name: &str) -> String {
        let base = if name.trim().is_empty() { "New playlist" } else { name.trim() };
        let mut candidate = base.to_string();
        let mut n = 2;
        while self.playlists.iter().any(|p| p.name == candidate) {
            candidate = format!("{base} {n}");
            n += 1;
        }
        candidate
    }

    pub fn rename_playlist(&mut self, id: PlaylistId, name: &str) {
        if self.playlists.iter().any(|p| p.id == id) {
            let unique = self.unique_playlist_name(name);
            if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == id) {
                playlist.name = unique;
            }
            self.version += 1;
        }
    }

    pub fn delete_playlist(&mut self, id: PlaylistId) {
        self.playlists.retain(|p| p.id != id);
        self.version += 1;
    }

    /// Add tracks to the end of a playlist, skipping duplicates. Returns how many were added.
    pub fn add_to_playlist(&mut self, id: PlaylistId, track_ids: &[TrackId]) -> usize {
        let valid: Vec<TrackId> = track_ids
            .iter()
            .copied()
            .filter(|track| self.track(*track).is_some())
            .collect();
        let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == id) else {
            return 0;
        };
        let before = playlist.track_ids.len();
        for track in valid {
            if !playlist.track_ids.contains(&track) {
                playlist.track_ids.push(track);
            }
        }
        let added = playlist.track_ids.len() - before;
        if added > 0 {
            self.version += 1;
        }
        added
    }

    pub fn remove_from_playlist(&mut self, id: PlaylistId, track_id: TrackId) {
        if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == id) {
            playlist.track_ids.retain(|t| *t != track_id);
            self.version += 1;
        }
    }

    pub fn move_in_playlist(&mut self, id: PlaylistId, from: usize, to: usize) {
        if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == id) {
            if from < playlist.track_ids.len() && to < playlist.track_ids.len() {
                let item = playlist.track_ids.remove(from);
                playlist.track_ids.insert(to, item);
                self.version += 1;
            }
        }
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: TrackId, title: &str, artist: &str, album: &str, year: u16) -> Track {
        Track {
            id,
            path: PathBuf::from(format!("/{album}/{title}.mp3")),
            title: title.into(),
            artist: artist.into(),
            artists: vec![artist.into()],
            album: album.into(),
            album_artist: artist.into(),
            album_from_folder: false,
            genre: "Rock".into(),
            year: Some(year),
            track_number: Some(id as u16),
            disc_number: None,
            duration: 100.0 + f64::from(id),
            sample_rate: Some(44_100),
            bitrate: Some(320),
            modified: 0,
            size: 0,
            added: u64::from(id),
            play_count: 0,
            last_played: None,
            loved: false,
        }
    }

    fn library() -> Library {
        let mut lib = Library::new();
        lib.insert_track(track(1, "One", "The Beatles", "A", 1968));
        lib.insert_track(track(2, "Two", "The Beatles", "A", 1968));
        lib.insert_track(track(3, "Three", "Pink Floyd", "B", 1973));
        lib.insert_track(track(4, "Four", "The Beatles", "C", 1970));
        lib.rebuild_indexes();
        lib
    }

    #[test]
    fn indexes_group_tracks() {
        let lib = library();
        assert_eq!(lib.indexes.albums.len(), 3);
        assert_eq!(lib.indexes.artists.len(), 2);
        assert_eq!(lib.indexes.genres.len(), 1);
        assert_eq!(lib.indexes.genres[0].track_ids.len(), 4);
        assert_eq!(lib.indexes.years.len(), 3);
        assert!(lib.indexes.years[0].year > lib.indexes.years[1].year);
        let beatles = lib.indexes.artists.iter().find(|a| a.name == "The Beatles").unwrap();
        assert_eq!(beatles.track_ids.len(), 3);
        assert_eq!(beatles.album_keys.len(), 2);
        assert_eq!(lib.indexes.albums[0].title, "A");
    }

    #[test]
    fn search_matches_partial_words_across_fields() {
        let lib = library();
        let results = lib.search("floyd");
        assert_eq!(results.tracks, vec![3]);
        assert_eq!(results.artists, vec!["Pink Floyd".to_string()]);
        let results = lib.search("beatles one");
        assert_eq!(results.tracks, vec![1]);
        assert!(lib.search("").tracks.is_empty());
    }

    #[test]
    fn playlists_avoid_duplicates_and_unique_names() {
        let mut lib = library();
        let a = lib.create_playlist("Road trip");
        let b = lib.create_playlist("Road trip");
        assert_eq!(lib.playlist(b).unwrap().name, "Road trip 2");
        assert_eq!(lib.add_to_playlist(a, &[1, 2, 2, 99]), 2);
        assert_eq!(lib.add_to_playlist(a, &[2]), 0);
        lib.move_in_playlist(a, 1, 0);
        assert_eq!(lib.playlist(a).unwrap().track_ids, vec![2, 1]);
        lib.remove_from_playlist(a, 2);
        assert_eq!(lib.playlist(a).unwrap().track_ids, vec![1]);
        lib.delete_playlist(b);
        assert_eq!(lib.playlists.len(), 1);
    }

    #[test]
    fn recently_added_orders_by_added_time() {
        let lib = library();
        assert_eq!(lib.recently_added(2), vec![4, 3]);
        let keys = lib.recently_added_albums(3);
        let newest = lib.indexes.album_by_key.get(&keys[0]).map(|&i| &lib.indexes.albums[i]).unwrap();
        assert_eq!(newest.title, "C");
        assert_eq!(newest.artist, "The Beatles");
    }

    #[test]
    fn folder_with_messy_credits_is_one_album_and_artist() {
        // The user's real-world case: one folder of classical movements, each tagged
        // with a different performer and no album tag. The folder becomes a single
        // album by a single artist instead of sixty one-track fragments.
        let mut lib = Library::new();
        for (id, performer) in [(1, "Anne-Sophie Mutter"), (2, "Wiener Philharmoniker"), (3, "Herbert von Karajan")] {
            lib.insert_track(Track {
                id,
                path: PathBuf::from(format!("/music/Handel/{id}.mp3")),
                title: format!("Movement {id}"),
                artist: performer.into(),
                artists: vec![performer.into()],
                album: "Handel".into(), // folder fallback from `tag::read`
                album_artist: performer.into(), // per-track credits — disagree on purpose
                album_from_folder: true,
                genre: "Classical".into(),
                year: Some(1741),
                track_number: Some(id as u16),
                disc_number: None,
                duration: 120.0,
                sample_rate: Some(44_100),
                bitrate: Some(320),
                modified: 0,
                size: 0,
                added: u64::from(id),
                play_count: 0,
                last_played: None,
                loved: false,
            });
        }
        lib.rebuild_indexes();
        assert_eq!(lib.indexes.albums.len(), 1);
        let album = &lib.indexes.albums[0];
        assert_eq!(album.title, "Handel");
        assert_eq!(album.artist, "Handel");
        assert_eq!(album.track_ids.len(), 3);
        assert_eq!(lib.indexes.artists.len(), 1);
        assert_eq!(lib.indexes.artists[0].name, "Handel");
    }

    #[test]
    fn same_album_in_one_folder_with_many_artists_becomes_various_artists() {
        // Properly tagged compilation: one album title, several credited artists,
        // same folder — a single album shown as "Various Artists".
        let mut lib = Library::new();
        for (id, artist) in [(1, "Asha"), (2, "Bela")] {
            lib.insert_track(Track {
                id,
                path: PathBuf::from(format!("/music/Summer Mix/{id}.mp3")),
                title: format!("Song {id}"),
                artist: artist.into(),
                artists: vec![artist.into()],
                album: "Summer Mix".into(),
                album_artist: String::new(),
                album_from_folder: false,
                genre: "Pop".into(),
                year: Some(2024),
                track_number: Some(id as u16),
                disc_number: None,
                duration: 100.0,
                sample_rate: None,
                bitrate: None,
                modified: 0,
                size: 0,
                added: 1,
                play_count: 0,
                last_played: None,
                loved: false,
            });
        }
        lib.rebuild_indexes();
        assert_eq!(lib.indexes.albums.len(), 1);
        assert_eq!(lib.indexes.albums[0].artist, "Various Artists");
    }

    #[test]
    fn same_album_title_in_different_folders_stays_separate() {
        // Two "Greatest Hits" in two different folders are two different albums.
        let mut lib = Library::new();
        for (id, (artist, folder)) in [(1, ("A", "A")), (2, ("B", "B"))] {
            lib.insert_track(Track {
                id,
                path: PathBuf::from(format!("/music/{folder}/{id}.mp3")),
                title: "Hit".into(),
                artist: artist.into(),
                artists: vec![artist.into()],
                album: "Greatest Hits".into(),
                album_artist: artist.into(),
                album_from_folder: false,
                genre: "Rock".into(),
                year: None,
                track_number: None,
                disc_number: None,
                duration: 100.0,
                sample_rate: None,
                bitrate: None,
                modified: 0,
                size: 0,
                added: 1,
                play_count: 0,
                last_played: None,
                loved: false,
            });
        }
        lib.rebuild_indexes();
        assert_eq!(lib.indexes.albums.len(), 2);
    }

    #[test]
    fn persistence_round_trips() {
        let mut lib = library();
        let id = lib.create_playlist("Mix");
        lib.add_to_playlist(id, &[1, 3]);
        lib.toggle_loved(2);
        let path = std::env::temp_dir().join(format!("nava-lib-{}.json", std::process::id()));
        lib.save(&path).unwrap();
        let (loaded, existed) = Library::load(&path);
        assert!(existed);
        assert_eq!(loaded.len(), 4);
        assert!(loaded.track(2).unwrap().loved);
        assert_eq!(loaded.playlist(id).unwrap().track_ids, vec![1, 3]);
        assert_eq!(loaded.indexes.albums.len(), 3);
        std::fs::remove_file(path).unwrap();
    }
}
