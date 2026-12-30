//! Application state, messages, update logic and the top-level view.

pub mod icons;
pub mod player;
pub mod seek_bar;
pub mod theme;
pub mod views;
pub mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::widget::{column, container, row, sensor, stack};
use iced::{Element, Length, Point, Size, Subscription, Task, Theme};

use crate::audio::{AudioEngine, EngineEvent};
use crate::config::{AppPaths, Repeat, Settings, ThemeMode};
use crate::library::model::{PlaylistId, SortBy, Track, TrackId};
use crate::library::{self, Library, ScanEvent, art::{ArtCache, art_key}};
use crate::platform::{self, MediaEvent, MediaInfo};
use player::{Player, Step};

/// Sleep timer presets, in minutes; the button cycles through them and then off.
pub const SLEEP_TIMER_STEPS: &[u64] = &[15, 30, 45, 60, 90];

/// A pending sleep timer.
#[derive(Clone, Copy, Debug)]
pub struct SleepTimer {
    pub minutes: u64,
    pub deadline: Instant,
}

impl std::fmt::Display for SleepTimer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.minutes)
    }
}

/// Action on a track row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackAction {
    Play(TrackId),
    Menu(TrackId),
    Hover(Option<TrackId>),
    /// The pointer left `TrackId`'s row. Carries the row's own id so that a
    /// downward-and-back-up wiggle cannot clear the hover of a *different* row:
    /// on an upward move iced delivers the upper row's `Hover` before the lower
    /// row's exit, so an anonymous "clear" would erase the fresh highlight.
    Unhover(TrackId),
    Love(TrackId),
}

/// Right-click menu targets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextMenu {
    Track { id: TrackId },
    Album { key: String },
    Artist { name: String },
    Playlist { id: PlaylistId },
    QueueItem { index: usize },
    Sort,
}

/// Centered dialogs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Modal {
    CreatePlaylist,
    AddToPlaylist { tracks: Vec<TrackId> },
    RenamePlaylist { id: PlaylistId },
    ConfirmDeletePlaylist { id: PlaylistId },
    ConfirmRemoveFolder { index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u32,
    pub text: String,
    pub kind: ToastKind,
    pub created: Instant,
}

/// Which part of the library is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Songs,
    Albums,
    Album(String),
    Artists,
    Artist(String),
    Genres,
    Genre(String),
    Years,
    Year(u16),
    Favorites,
    Recent,
    Playlists,
    Playlist(PlaylistId),
    Settings,
    /// Developer-only routes used by the screenshot tour.
    Queue,
    Eq,
    Light,
    Search,
    ContextMenu,
    Modal,
}

impl Route {
    /// Stable identifier used to key list virtualisation state per view.
    pub fn list_id(&self) -> u64 {
        fn hash(text: &str) -> u64 {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325;
            for b in text.bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
            h
        }
        match self {
            Route::Album(key) => hash(&format!("album:{key}")),
            Route::Artist(name) => hash(&format!("artist:{name}")),
            Route::Genre(name) => hash(&format!("genre:{name}")),
            Route::Year(year) => hash(&format!("year:{year}")),
            Route::Playlist(id) => hash(&format!("playlist:{id}")),
            Route::Songs => hash("songs"),
            Route::Favorites => hash("favorites"),
            Route::Recent => hash("recent"),
            Route::Home => hash("home"),
            _ => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Navigate(Route),
    Back,
    Viewport(Size),
    CursorMoved(Point),
    SearchChanged(String),
    SetSort(SortBy),
    Track(TrackAction),
    HoverAlbum(Option<String>),
    /// The pointer left the album card with this key (see `TrackAction::Unhover`
    /// for why the exit must be identified).
    UnhoverAlbum(String),
    HoverPlaylist(Option<PlaylistId>),
    PlayContext(Vec<TrackId>, usize, bool),
    PlaySingle(TrackId),
    PlayNext(Vec<TrackId>),
    Enqueue(Vec<TrackId>),
    QueueRemove(usize),
    ClearQueue,
    ToggleQueuePanel,
    TogglePlay,
    Next,
    Previous,
    Seek(f64),
    SeekPreview(Option<f64>),
    SetVolume(f32),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    JumpTo(usize),
    Engine(EngineEvent),
    Tick,
    Scan(ScanEvent),
    StartScan,
    AddFolder,
    FolderPicked(Vec<PathBuf>),
    AddFiles,
    FilesPicked(Vec<PathBuf>),
    ClearExtraFiles,
    RemoveFolder(usize),
    FilesDropped(Vec<PathBuf>),
    NewPlaylist,
    CreatePlaylist,
    RenamePlaylist(PlaylistId),
    DeletePlaylist(PlaylistId),
    ConfirmDeletePlaylist(PlaylistId),
    ConfirmRemoveFolder(usize),
    AddToPlaylist(PlaylistId, Vec<TrackId>),
    RemoveFromPlaylist(PlaylistId, TrackId),
    MoveInPlaylist(PlaylistId, usize, usize),
    OpenModal(Modal),
    CloseModal,
    ModalInput(String),
    ModalSubmit,
    OpenContextMenu(ContextMenu),
    CloseContextMenu,
    ContextPlayAlbum(String, bool),
    ContextPlayArtist(String, bool),
    ContextPlayGenre(String, bool),
    ContextPlayYear(u16, bool),
    ToggleEq,
    EqEnabled(bool),
    EqBand(usize, f32),
    EqPreset(usize),
    ToggleSleepTimer,
    SetTheme(ThemeMode),
    SetAccent(String),
    ToggleAdaptiveColor(bool),
    ToggleRestoreSession(bool),
    ToggleScanOnStartup(bool),
    ToggleRemaining(bool),
    ClearArtCache,
    ArtLoaded(String, Option<(iced::widget::image::Handle, Option<[u8; 3]>)>),
    ThumbLoaded(String, Option<iced::widget::image::Handle>),
    BlockShown(u64, usize),
    BlockHidden(u64, usize),
    Keyboard(iced::keyboard::Event),
    Window(iced::Event),
    /// Native handle of the main window, from the windowing system.
    WindowHandle(u64),
    ShowInFolder(PathBuf),
    DismissToast(u32),
    CloseRequested,
    Save,
    FocusSearch,
    // Developer screenshot tour (enabled with `NAVA_SCREENSHOT_DIR`).
    DevNextShot,
    DevCapture,
    DevShotTaken(iced::window::screenshot::Screenshot),
    Noop,
}

/// The whole application state.
pub struct App {
    pub engine: Option<AudioEngine>,
    pub engine_error: Option<String>,
    pub library: Library,
    pub settings: Settings,
    pub paths: AppPaths,
    pub art: Arc<ArtCache>,
    pub route: Route,
    pub history: Vec<Route>,
    pub player: Player,
    pub search: String,
    pub sort: SortBy,
    /// Tracks of the list currently on screen; a row's play button starts playback here.
    pub context_tracks: Vec<TrackId>,
    pub context_menu: Option<(ContextMenu, Point)>,
    pub modal: Option<Modal>,
    pub modal_input: String,
    pub modal_error: Option<String>,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u32,
    pub eq_open: bool,
    pub queue_open: bool,
    pub scanning: Option<(usize, usize)>,
    pub scan_in_progress: bool,
    pub thumbs: HashMap<String, iced::widget::image::Handle>,
    pub thumbs_loading: HashSet<String>,
    pub current_art: Option<iced::widget::image::Handle>,
    pub current_art_key: Option<String>,
    pub dominant: Option<[u8; 3]>,
    pub colors: theme::Colors,
    pub seek_preview: Option<f64>,
    pub visible: HashSet<(u64, usize)>,
    pub hovered: Option<TrackId>,
    pub hovered_album: Option<String>,
    pub cursor: Point,
    pub viewport: Size,
    pub sleep_timer: Option<SleepTimer>,
    /// Whether the OS media controls were registered for the main window.
    media_attached: bool,
    pub dirty_library: bool,
    pub dirty_settings: bool,
    pub last_save: Instant,
    pub dev_tour: Option<Vec<Route>>,
    pub dev_shot_dir: Option<PathBuf>,
    pub dev_shot_name: Option<&'static str>,
    /// Tasks produced while handling a message.
    tasks: Vec<Task<Message>>,
}

/// Construct the application and the tasks to run at startup.
pub fn boot() -> (App, Task<Message>) {
    let paths = AppPaths::resolve();
    if let Err(err) = paths.ensure() {
        log::error!("cannot create data directory {}: {err}", paths.display());
    }
    let settings = Settings::load(&paths.settings());
    let (library, _) = Library::load(&paths.library());
    let art = Arc::new(ArtCache::new(paths.art_dir()));

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    *ENGINE_RX.lock().unwrap_or_else(|e| e.into_inner()) = Some(rx);
    let (engine, engine_error) = match AudioEngine::new(tx) {
        Ok(engine) => (Some(engine), None),
        Err(err) => (None, Some(err.to_string())),
    };

    let dev_shot_dir = std::env::var_os("NAVA_SCREENSHOT_DIR").map(PathBuf::from);
    let colors = colors_for(&settings, None);

    let mut app = App {
        engine,
        engine_error,
        library,
        settings,
        paths,
        art,
        route: Route::Home,
        history: Vec::new(),
        player: Player::default(),
        search: String::new(),
        sort: SortBy::Default,
        context_tracks: Vec::new(),
        context_menu: None,
        modal: None,
        modal_input: String::new(),
        modal_error: None,
        toasts: Vec::new(),
        next_toast_id: 1,
        eq_open: false,
        queue_open: false,
        scanning: None,
        scan_in_progress: false,
        thumbs: HashMap::new(),
        thumbs_loading: HashSet::new(),
        current_art: None,
        current_art_key: None,
        dominant: None,
        colors,
        seek_preview: None,
        visible: HashSet::new(),
        hovered: None,
        hovered_album: None,
        cursor: Point::ORIGIN,
        viewport: Size::new(1180.0, 760.0),
        sleep_timer: None,
        media_attached: false,
        dirty_library: false,
        dirty_settings: false,
        last_save: Instant::now(),
        dev_tour: dev_shot_dir.as_ref().map(|_| views::dev_tour()),
        dev_shot_dir,
        dev_shot_name: None,
        tasks: Vec::new(),
    };

    if let Some(engine) = &app.engine {
        engine.set_volume(if app.settings.muted { 0.0 } else { app.settings.volume });
        engine.set_eq_enabled(app.settings.eq_enabled);
        engine.set_eq_gains(&app.settings.eq_gains());
    }

    // Resume the previous session (paused), so pressing play continues where the user left off.
    if let Some(session) = app.settings.session.clone().filter(|_| app.settings.restore_session) {
        if !session.queue.is_empty() && session.queue.iter().any(|id| app.library.track(*id).is_some()) {
            // A half-written or hand-edited settings file can hold a nonsensical
            // position; `Duration::from_secs_f64` panics on those.
            let position = crate::config::safe_position(session.position);
            app.player.queue = session.queue.clone();
            app.player.original = session.queue;
            app.player.current = app
                .player
                .queue
                .iter()
                .position(|id| *id == session.current)
                .or(Some(0));
            app.player.position = position;
            app.player.playing = false;
            if let (Some(engine), Some(index)) = (&app.engine, app.player.current) {
                if let Some(track) = app.library.track(app.player.queue[index]) {
                    let serial = app.player.allocate(index);
                    engine.load(serial, track.path.clone(), Duration::from_secs_f64(position));
                    engine.pause();
                }
            }
            app.refresh_current_art();
            app.sync_next();
        }
    }

    let mut tasks = Vec::new();
    if app.onboarding_needed() {
        app.settings.onboarding_done = false;
    } else if app.settings.scan_on_startup && (!app.settings.folders.is_empty() || !app.settings.extra_files.is_empty()) {
        tasks.push(Task::done(Message::StartScan));
    }
    if app.dev_tour.is_some() {
        tasks.push(Task::done(Message::DevNextShot));
    }
    // Tasks queued while restoring the session (e.g. loading the current cover).
    tasks.extend(app.tasks.drain(..));

    (app, Task::batch(tasks))
}

fn colors_for(settings: &Settings, dominant: Option<[u8; 3]>) -> theme::Colors {
    let rgb = settings.accent_rgb();
    let base = iced::Color::from_rgb8(rgb[0], rgb[1], rgb[2]);
    let accent = if settings.adaptive_color {
        theme::Colors::with_art_color(base, dominant, settings.theme == ThemeMode::Dark)
    } else {
        base
    };
    match settings.theme {
        ThemeMode::Dark => theme::Colors::dark(accent),
        ThemeMode::Light => theme::Colors::light(accent),
    }
}

/// Receivers of worker events. There is one application per process, so they
/// live in statics; the subscription builders below are plain functions.
pub static ENGINE_RX: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<EngineEvent>>> = Mutex::new(None);
pub static SCAN_RX: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<ScanEvent>>> = Mutex::new(None);

fn stream_from<T: Send + 'static>(
    slot: &'static Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<T>>>,
) -> impl iced::futures::Stream<Item = T> {
    iced::stream::channel(64, move |mut output: iced::futures::channel::mpsc::Sender<T>| async move {
        use iced::futures::SinkExt;
        let Some(mut rx) = slot.lock().ok().and_then(|mut guard| guard.take()) else {
            return;
        };
        while let Some(value) = rx.recv().await {
            if output.send(value).await.is_err() {
                break;
            }
        }
    })
}

fn engine_stream(
    _: &u8,
) -> std::pin::Pin<Box<dyn iced::futures::Stream<Item = EngineEvent> + Send>> {
    Box::pin(stream_from(&ENGINE_RX))
}

fn scan_stream(
    _: &u8,
) -> std::pin::Pin<Box<dyn iced::futures::Stream<Item = ScanEvent> + Send>> {
    Box::pin(stream_from(&SCAN_RX))
}

impl App {
    /// First-run experience until at least one folder has been scanned.
    pub fn onboarding_needed(&self) -> bool {
        !self.settings.onboarding_done && self.library.is_empty()
    }

    pub fn theme(&self) -> Theme {
        self.colors.theme()
    }

    pub fn title(&self) -> String {
        match self.current_track() {
            Some(track) => format!("{} — {} · Nava", track.title, track.artist),
            None => "Nava".to_string(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::time::every(Duration::from_millis(250)).map(|_| Message::Tick),
            iced::keyboard::listen().map(Message::Keyboard),
            iced::event::listen_with(window_event),
            Subscription::run_with(0u8, engine_stream).map(Message::Engine),
        ];
        if self.scan_in_progress {
            subs.push(Subscription::run_with(1u8, scan_stream).map(Message::Scan));
        }
        Subscription::batch(subs)
    }

    // ---- Helpers ---------------------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast { id, text: text.into(), kind, created: Instant::now() });
        while self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.player.current_track().and_then(|id| self.library.track(id))
    }

    /// Tracks listed by the current view, in display order. This mirrors what the
    /// views render and is the "context" a row click plays within: clicking row N
    /// of the Songs view plays the sorted songs list starting at N — not a
    /// queue built from somewhere else.
    pub fn current_list_tracks(&self) -> Vec<TrackId> {
        if !self.search.trim().is_empty() {
            return self.library.search(self.search.trim()).tracks.into_iter().take(80).collect();
        }
        let sorted = |ids: Vec<TrackId>| -> Vec<TrackId> {
            self.library.sorted_tracks(&ids, self.sort).iter().map(|t| t.id).collect()
        };
        match &self.route {
            Route::Songs => sorted(self.library.all_track_ids()),
            Route::Album(key) => self
                .library
                .indexes
                .album_by_key
                .get(key)
                .map(|&i| self.library.indexes.albums[i].track_ids.clone())
                .unwrap_or_default(),
            Route::Artist(name) => self
                .library
                .indexes
                .artists
                .iter()
                .find(|a| a.name == *name)
                .map(|a| a.track_ids.clone())
                .unwrap_or_default(),
            Route::Genre(name) => sorted(
                self.library
                    .indexes
                    .genres
                    .iter()
                    .find(|g| g.name == *name)
                    .map(|g| g.track_ids.clone())
                    .unwrap_or_default(),
            ),
            Route::Year(year) => sorted(
                self.library
                    .indexes
                    .years
                    .iter()
                    .find(|y| y.year == *year)
                    .map(|y| y.track_ids.clone())
                    .unwrap_or_default(),
            ),
            Route::Favorites => sorted(self.library.loved_ids()),
            Route::Recent => self.library.recently_played(200),
            Route::Playlist(id) => {
                let Some(playlist) = self.library.playlist(*id) else {
                    return Vec::new();
                };
                if self.sort == SortBy::Default {
                    playlist.track_ids.clone()
                } else {
                    sorted(playlist.track_ids.clone())
                }
            }
            _ => Vec::new(),
        }
    }

    /// Tell the engine which track comes next, for gapless playback.
    pub fn sync_next(&mut self) {
        let Some(engine) = &self.engine else { return };
        let next = if self.player.repeat == Repeat::One { None } else { self.player.upcoming_index() };
        match next {
            Some(index) if self.player.queued_next != Some(index) => {
                if let Some(track) = self.player.queue.get(index).and_then(|id| self.library.track(*id)) {
                    let serial = self.player.allocate(index);
                    engine.queue_next(serial, track.path.clone());
                    self.player.queued_next = Some(index);
                }
            }
            Some(_) => {}
            None => {
                engine.clear_queued();
                self.player.queued_next = None;
            }
        }
    }

    /// Load `track` into the engine and start playing it.
    fn start_track(&mut self, serial: u64, track_id: TrackId, position: f64) {
        let Some(engine) = &self.engine else {
            self.toast("No audio output device is available.", ToastKind::Error);
            return;
        };
        let Some(track) = self.library.track(track_id) else { return };
        let position = crate::config::safe_position(position);
        engine.load(serial, track.path.clone(), Duration::from_secs_f64(position));
        engine.play();
        self.player.position = position;
        self.player.queued_next = None;
        self.library.record_play(track_id);
        self.dirty_library = true;
        self.refresh_current_art();
        self.sync_next();
    }

    fn refresh_current_art(&mut self) {
        let Some(track) = self.current_track() else { return };
        let path = track.path.clone();
        let key = art_key(&path);
        if self.current_art_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.current_art = None;
        self.current_art_key = Some(key.clone());
        self.dominant = None;
        let art = Arc::clone(&self.art);
        self.tasks.push(Task::perform(
            async move {
                let image = tokio::task::spawn_blocking(move || art.load(&path)).await.ok().and_then(|r| r.ok()).flatten();
                let color = image.as_ref().and_then(crate::library::art::dominant_color);
                let handle = image.map(|img| iced::widget::image::Handle::from_rgba(img.width, img.height, img.rgba));
                (key, handle, color)
            },
            |(key, handle, color)| Message::ArtLoaded(key, handle.map(|h| (h, color))),
        ));
    }

    /// Request thumbnails for the given tracks (at most a handful per call).
    pub fn ensure_thumbs(&mut self, tracks: impl IntoIterator<Item = TrackId>) {
        let mut pending: Vec<(String, PathBuf)> = Vec::new();
        for id in tracks {
            let Some(track) = self.library.track(id) else { continue };
            let key = art_key(&track.path);
            if self.thumbs.contains_key(&key)
                || self.thumbs_loading.contains(&key)
                || self.art.is_checked(&track.path)
            {
                continue;
            }
            self.thumbs_loading.insert(key.clone());
            self.art.mark_checked(&track.path);
            pending.push((key, track.path.clone()));
            if pending.len() >= 16 {
                break;
            }
        }
        for (key, path) in pending {
            let art = Arc::clone(&self.art);
            self.tasks.push(Task::perform(
                async move {
                    let image = tokio::task::spawn_blocking(move || art.thumbnail(&path)).await.ok().flatten();
                    let handle = image.map(|img| iced::widget::image::Handle::from_rgba(img.width, img.height, img.rgba));
                    (key, handle)
                },
                |(key, handle)| Message::ThumbLoaded(key, handle),
            ));
        }
    }

    fn play_context(&mut self, tracks: Vec<TrackId>, start: usize, shuffle: bool) {
        self.player.set_shuffle(shuffle);
        if let Some((serial, track)) = self.player.play_all(tracks, start) {
            self.start_track(serial, track, 0.0);
        }
    }

    fn apply_theme(&mut self) {
        self.colors = colors_for(&self.settings, self.dominant);
    }

    fn navigate(&mut self, route: Route) {
        if self.route != route {
            self.history.push(self.route.clone());
            if self.history.len() > 50 {
                self.history.remove(0);
            }
        }
        self.route = route;
        self.context_menu = None;
        self.search.clear();
        self.visible.clear();
        self.eq_open = false;
        self.queue_open = false;
    }

    fn go_back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.route = previous;
            self.visible.clear();
            self.search.clear();
        }
    }

    pub fn save_all(&mut self) {
        self.settings.session = self.player.current.map(|index| crate::config::Session {
            queue: self.player.queue.clone(),
            current: self.player.queue.get(index).copied().unwrap_or_default(),
            position: self.player.position,
            was_playing: self.player.playing,
        });
        if let Err(err) = self.settings.save(&self.paths.settings()) {
            log::error!("cannot save settings: {err}");
        }
        self.dirty_settings = false;
        if self.dirty_library {
            match self.library.save(&self.paths.library()) {
                Ok(()) => self.dirty_library = false,
                Err(err) => log::error!("cannot save library: {err}"),
            }
        }
        self.last_save = Instant::now();
    }

    /// Request covers for whatever the current view is about to show.
    fn prefetch_thumbs(&mut self) {
        let mut ids: Vec<TrackId> = Vec::new();
        let lib = &self.library;
        match &self.route {
            Route::Album(key) => {
                if let Some(album) = lib.indexes.album_by_key.get(key).map(|&i| &lib.indexes.albums[i]) {
                    ids.extend(album.track_ids.iter().copied());
                }
            }
            Route::Artist(name) => {
                if let Some(artist) = lib.indexes.artists.iter().find(|a| a.name == *name) {
                    ids.push(artist.art_track);
                    for key in &artist.album_keys {
                        if let Some(album) = lib.indexes.album_by_key.get(key) {
                            ids.push(lib.indexes.albums[*album].art_track);
                        }
                    }
                }
            }
            Route::Playlist(id) => {
                if let Some(playlist) = lib.playlist(*id) {
                    ids.extend(playlist.track_ids.iter().copied());
                }
            }
            Route::Home => {
                for key in lib.recently_added_albums(16) {
                    if let Some(album) = lib.indexes.album_by_key.get(&key) {
                        ids.push(lib.indexes.albums[*album].art_track);
                    }
                }
                ids.extend(lib.recently_played(40));
                ids.extend(lib.most_played(5));
                ids.extend(lib.loved_ids());
            }
            Route::Albums => ids.extend(lib.indexes.albums.iter().map(|a| a.art_track)),
            Route::Artists => ids.extend(lib.indexes.artists.iter().map(|a| a.art_track)),
            Route::Playlists => ids.extend(lib.playlists.iter().filter_map(|p| p.track_ids.first().copied())),
            _ => ids.extend(lib.all_track_ids()),
        }
        self.ensure_thumbs(ids);
    }

    fn handle_engine_event(&mut self, event: EngineEvent) {
        match event {
            EngineEvent::SegmentStarted { serial } => {
                if let Some(index) = self.player.index_for_serial(serial) {
                    let changed = self.player.current != Some(index);
                    self.player.current = Some(index);
                    self.player.position = 0.0;
                    self.player.playing = true;
                    if changed {
                        if let Some(id) = self.player.queue.get(index).copied() {
                            self.library.record_play(id);
                            self.dirty_library = true;
                        }
                        self.refresh_current_art();
                        self.sync_next();
                    }
                }
            }
            EngineEvent::Finished => {
                if self.player.repeat == Repeat::One {
                    if let Some((serial, track)) = self.player.restart_current() {
                        self.start_track(serial, track, 0.0);
                    }
                } else {
                    match self.player.advance(false) {
                        Step::Started(serial) => {
                            if let Some(track) = self.player.current_track() {
                                self.start_track(serial, track, 0.0);
                            }
                        }
                        Step::Stopped => {
                            self.player.playing = false;
                            self.player.position = 0.0;
                        }
                    }
                }
            }
            EngineEvent::Seeked { .. } => self.sync_next(),
            EngineEvent::TrackFailed { path, message } => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.toast(format!("Skipped {name}: {message}"), ToastKind::Error);
            }
            EngineEvent::DeviceError { message } => log::error!("audio device error: {message}"),
        }
    }

    fn handle_scan(&mut self, event: ScanEvent) {
        match event {
            ScanEvent::Started { total } => self.scanning = Some((0, total)),
            ScanEvent::Progress { scanned, total } => self.scanning = Some((scanned, total)),
            ScanEvent::Finished(result) => {
                let added = result.added.len();
                let updated = result.updated.len();
                let removed = result.removed.len();
                let failed = result.failed.len();
                self.library.apply_scan(&result);
                self.dirty_library = true;
                self.scan_in_progress = false;
                self.scanning = None;
                self.visible.clear();
                self.thumbs.clear();
                self.thumbs_loading.clear();
                self.art.forget_checked();
                let was_onboarding = self.onboarding_needed();
                self.settings.onboarding_done = true;
                self.dirty_settings = true;
                let mut parts = Vec::new();
                if added > 0 {
                    parts.push(format!("{added} added"));
                }
                if updated > 0 {
                    parts.push(format!("{updated} updated"));
                }
                if removed > 0 {
                    parts.push(format!("{removed} removed"));
                }
                if failed > 0 {
                    parts.push(format!("{failed} unreadable"));
                }
                let text = if parts.is_empty() {
                    format!("Library is up to date · {} tracks", self.library.len())
                } else {
                    format!("Scan complete · {}", parts.join(", "))
                };
                self.toast(text, ToastKind::Success);
                if was_onboarding {
                    self.route = Route::Home;
                    self.history.clear();
                }
                self.save_all();
            }
        }
    }

    fn start_scan(&mut self) {
        if self.scan_in_progress || (self.settings.folders.is_empty() && self.settings.extra_files.is_empty()) {
            return;
        }
        self.scan_in_progress = true;
        self.scanning = Some((0, 0));
        let folders = self.settings.folders.clone();
        let extra = self.settings.extra_files.clone();
        let known = self.library.known_files();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<ScanEvent>();
        *SCAN_RX.lock().unwrap_or_else(|e| e.into_inner()) = Some(rx);
        std::thread::Builder::new()
            .name("nava-scanner".to_string())
            .spawn(move || {
                library::scanner::scan(&folders, &extra, &known, tx);
            })
            .ok();
    }

    fn handle_dropped_files(&mut self, paths: Vec<PathBuf>) {
        let folders: Vec<PathBuf> = paths.iter().filter(|p| p.is_dir()).cloned().collect();
        let singles: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.is_file() && library::tag::is_audio_file(p) && self.library.track_by_path(p).is_none())
            .cloned()
            .collect();
        let mut new_folder = false;
        for folder in folders {
            if !self.settings.folders.contains(&folder) {
                self.settings.folders.push(folder);
                new_folder = true;
            }
        }
        if new_folder {
            self.dirty_settings = true;
            self.start_scan();
            return;
        }
        // Dropped songs become part of the library as themselves — not by pulling
        // in the whole folder they happen to sit in.
        let mut new_file = false;
        for file in singles {
            let canonical = std::fs::canonicalize(&file).unwrap_or(file);
            if !self.settings.extra_files.contains(&canonical) {
                self.settings.extra_files.push(canonical);
                new_file = true;
            }
        }
        if new_file {
            self.dirty_settings = true;
            self.start_scan();
            return;
        }
        let files: Vec<TrackId> = paths
            .iter()
            .filter_map(|p| self.library.track_by_path(p))
            .collect();
        if !files.is_empty() {
            self.player.enqueue(&files);
            if self.player.current.is_none() {
                self.player.current = Some(0);
            }
            if !self.player.playing {
                if let Some(track) = self.player.current_track() {
                    let serial = self.player.allocate(self.player.current.unwrap_or(0));
                    self.start_track(serial, track, 0.0);
                }
            } else {
                self.sync_next();
            }
            let n = files.len();
            self.toast(format!("Added {n} {} to the queue", if n == 1 { "track" } else { "tracks" }), ToastKind::Info);
        }
    }

    fn toggle_play(&mut self) {
        let Some(engine) = &self.engine else {
            self.toast("No audio output device is available.", ToastKind::Error);
            return;
        };
        if engine.has_track() {
            if engine.is_paused() {
                engine.play();
                self.player.playing = true;
                self.sync_next();
            } else {
                engine.pause();
                self.player.playing = false;
            }
        } else if let Some(track) = self.player.current_track() {
            let serial = self.player.allocate(self.player.current.unwrap_or(0));
            self.start_track(serial, track, self.player.position);
        } else if !self.library.is_empty() {
            let ids = self.library.all_track_ids();
            self.play_context(ids, 0, self.settings.shuffle);
        }
    }

    /// Bring playback to `playing` without toggling (used by the OS media keys).
    fn set_playing(&mut self, playing: bool) {
        if playing {
            if self.engine.as_ref().is_some_and(|engine| engine.has_track()) {
                if self.engine.as_ref().is_some_and(|engine| engine.is_paused()) {
                    self.toggle_play();
                }
            } else {
                self.toggle_play();
            }
        } else if self.player.playing {
            self.toggle_play();
        }
    }

    /// Apply a command that came from the operating system's media controls.
    fn handle_media_event(&mut self, event: MediaEvent) -> Task<Message> {
        let seek_to = match event {
            MediaEvent::Play => {
                self.set_playing(true);
                None
            }
            MediaEvent::Pause => {
                self.set_playing(false);
                None
            }
            MediaEvent::Toggle => {
                self.toggle_play();
                None
            }
            MediaEvent::Next => {
                self.next(true);
                None
            }
            MediaEvent::Previous => {
                self.previous();
                None
            }
            MediaEvent::Stop => {
                self.set_playing(false);
                self.player.position = 0.0;
                None
            }
            MediaEvent::SeekTo(position) => Some(position.as_secs_f64()),
            MediaEvent::SeekBy { forward, amount } => {
                let delta = if forward { amount.as_secs_f64() } else { -amount.as_secs_f64() };
                Some(self.player.position + delta)
            }
        };
        match seek_to {
            Some(target) if self.current_track().is_some() => self.update(Message::Seek(target)),
            _ => Task::none(),
        }
    }

    /// Publish the current track and playback state to the operating system.
    fn push_media_info(&mut self) {
        let info = match self.current_track() {
            Some(track) => {
                let cover = self.paths.art_dir().join(format!("{}.png", art_key(&track.path)));
                MediaInfo {
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    album: track.album.clone(),
                    duration: track.duration,
                    position: self.player.position,
                    playing: self.player.playing,
                    cover_path: cover.exists().then_some(cover),
                }
            }
            None => MediaInfo::default(),
        };
        platform::update(info);
    }

    fn next(&mut self, user: bool) {
        if let Step::Started(serial) = self.player.advance(user) {
            if let Some(track) = self.player.current_track() {
                self.start_track(serial, track, 0.0);
            }
        }
    }

    fn previous(&mut self) {
        if let Step::Started(serial) = self.player.previous() {
            if let Some(track) = self.player.current_track() {
                self.start_track(serial, track, 0.0);
            }
        }
    }

    fn open_modal(&mut self, modal: Modal) {
        self.modal_input.clear();
        self.modal_error = None;
        self.context_menu = None;
        self.modal = Some(modal);
    }

    fn close_modal(&mut self) {
        self.modal = None;
        self.modal_input.clear();
        self.modal_error = None;
    }

    fn submit_modal(&mut self) {
        match self.modal.clone() {
            Some(Modal::CreatePlaylist) => {
                let name = self.modal_input.trim().to_string();
                if name.is_empty() {
                    self.modal_error = Some("Give the playlist a name.".to_string());
                    return;
                }
                let id = self.library.create_playlist(&name);
                self.dirty_library = true;
                self.close_modal();
                self.navigate(Route::Playlist(id));
            }
            Some(Modal::RenamePlaylist { id }) => {
                let name = self.modal_input.trim().to_string();
                if name.is_empty() {
                    self.modal_error = Some("Give the playlist a name.".to_string());
                    return;
                }
                self.library.rename_playlist(id, &name);
                self.dirty_library = true;
                self.close_modal();
            }
            Some(Modal::AddToPlaylist { tracks }) => {
                let name = self.modal_input.trim().to_string();
                if name.is_empty() {
                    return;
                }
                let id = self.library.create_playlist(&name);
                self.library.add_to_playlist(id, &tracks);
                self.dirty_library = true;
                self.close_modal();
                self.toast(format!("Created {name}"), ToastKind::Success);
            }
            _ => {}
        }
    }

    fn handle_key(&mut self, event: iced::keyboard::Event) {
        use iced::keyboard::{Event, Key, Modifiers, key::Named};
        let Event::KeyPressed { key, modifiers, .. } = event else {
            return;
        };
        if modifiers.command() || modifiers.control() {
            match key {
                Key::Character(c) if c == "f" || c == "F" => {
                    self.tasks.push(iced::widget::operation::focus("search"));
                }
                Key::Named(Named::ArrowRight) => self.next(true),
                Key::Named(Named::ArrowLeft) => self.previous(),
                _ => {}
            }
            return;
        }
        if modifiers != Modifiers::NONE {
            return;
        }
        match key {
            Key::Named(Named::Space) => self.toggle_play(),
            Key::Named(Named::ArrowRight) => self.nudge(5.0),
            Key::Named(Named::ArrowLeft) => self.nudge(-5.0),
            Key::Named(Named::ArrowUp) => self.change_volume(0.05),
            Key::Named(Named::ArrowDown) => self.change_volume(-0.05),
            Key::Named(Named::Escape) => {
                if self.context_menu.is_some() {
                    self.context_menu = None;
                } else if self.modal.is_some() {
                    self.close_modal();
                } else if self.queue_open || self.eq_open {
                    self.queue_open = false;
                    self.eq_open = false;
                }
            }
            Key::Character(c) => match c.as_str() {
                "l" | "L" => {
                    if let Some(id) = self.player.current_track() {
                        self.library.toggle_loved(id);
                        self.dirty_library = true;
                    }
                }
                "q" | "Q" => {
                    self.queue_open = !self.queue_open;
                    self.eq_open = false;
                }
                "e" | "E" => {
                    self.eq_open = !self.eq_open;
                    self.queue_open = false;
                }
                "/" => self.tasks.push(iced::widget::operation::focus("search")),
                _ => {}
            },
            _ => {}
        }
    }

    fn nudge(&mut self, delta: f64) {
        let Some(track) = self.current_track() else { return };
        // `clamp` panics when max < min, and a corrupt library entry can hold a
        // negative duration.
        let to = (self.player.position + delta).clamp(0.0, track.duration.max(0.0));
        if let Some(engine) = &self.engine {
            engine.seek(Duration::from_secs_f64(to));
        }
        self.player.position = to;
        self.player.queued_next = None;
    }

    fn change_volume(&mut self, delta: f32) {
        self.settings.volume = (self.settings.volume + delta).clamp(0.0, 1.0);
        self.settings.muted = false;
        if let Some(engine) = &self.engine {
            engine.set_volume(self.settings.volume);
        }
        self.dirty_settings = true;
    }

    // ---- Update ----------------------------------------------------------------------

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.tasks.clear();
        self.handle(message);
        Task::batch(self.tasks.drain(..))
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Noop => {}
            Message::Navigate(route) => {
                self.navigate(route);
                self.prefetch_thumbs();
            }
            Message::Back => self.go_back(),
            Message::Viewport(size) => self.viewport = size,
            Message::CursorMoved(position) => self.cursor = position,
            Message::SearchChanged(value) => self.search = value,
            Message::SetSort(sort) => {
                self.sort = sort;
                self.context_menu = None;
            }
            Message::HoverAlbum(key) => self.hovered_album = key,
            Message::UnhoverAlbum(key) => {
                if self.hovered_album.as_deref() == Some(key.as_str()) {
                    self.hovered_album = None;
                }
            }
            Message::HoverPlaylist(_) => {}
            Message::Track(action) => match action {
                TrackAction::Play(id) => {
                    // Play within whatever the current view lists (Songs, an album,
                    // search results, …) starting at the clicked row.
                    let tracks = self.current_list_tracks();
                    self.context_tracks = tracks.clone();
                    match tracks.iter().position(|t| *t == id) {
                        Some(index) => self.play_context(tracks, index, false),
                        None => {
                            let (serial, track) = self.player.play_single(id);
                            self.start_track(serial, track, 0.0);
                        }
                    }
                }
                TrackAction::Menu(id) => self.context_menu = Some((ContextMenu::Track { id }, self.cursor)),
                TrackAction::Hover(hover) => self.hovered = hover,
                TrackAction::Unhover(id) => {
                    // Only clear the hover when the row that exited is the one
                    // actually hovered (see the variant's doc comment).
                    if self.hovered == Some(id) {
                        self.hovered = None;
                    }
                }
                TrackAction::Love(id) => {
                    self.library.toggle_loved(id);
                    self.dirty_library = true;
                }
            },
            Message::PlayContext(tracks, start, shuffle) => self.play_context(tracks, start, shuffle),
            Message::PlaySingle(id) => {
                let (serial, track) = self.player.play_single(id);
                self.start_track(serial, track, 0.0);
            }
            Message::PlayNext(ids) => {
                let was_empty = self.player.is_empty();
                self.player.play_next(&ids);
                if was_empty {
                    if let Some(track) = self.player.current_track() {
                        let serial = self.player.allocate(self.player.current.unwrap_or(0));
                        self.start_track(serial, track, 0.0);
                    }
                }
                self.player.queued_next = None;
                self.sync_next();
                let n = ids.len();
                self.toast(
                    format!("{n} {} up next", if n == 1 { "track" } else { "tracks" }),
                    ToastKind::Info,
                );
            }
            Message::Enqueue(ids) => {
                let was_empty = self.player.is_empty();
                self.player.enqueue(&ids);
                if was_empty {
                    if let Some(track) = self.player.current_track() {
                        let serial = self.player.allocate(self.player.current.unwrap_or(0));
                        self.start_track(serial, track, 0.0);
                    }
                }
                self.sync_next();
                let n = ids.len();
                self.toast(
                    format!("Added {n} {} to the queue", if n == 1 { "track" } else { "tracks" }),
                    ToastKind::Info,
                );
            }
            Message::QueueRemove(index) => {
                let was_current = self.player.current == Some(index);
                self.player.remove(index);
                if was_current {
                    if let Some(engine) = &self.engine {
                        engine.stop();
                    }
                    self.player.playing = false;
                }
                self.sync_next();
            }
            Message::ClearQueue => {
                if let Some(engine) = &self.engine {
                    engine.clear_queued();
                }
                self.player.queued_next = None;
                if let Some(current) = self.player.current {
                    self.player.queue.truncate(current + 1);
                    self.player.original.clone_from(&self.player.queue);
                }
            }
            Message::ToggleQueuePanel => {
                self.queue_open = !self.queue_open;
                self.eq_open = false;
            }
            Message::TogglePlay => self.toggle_play(),
            Message::Next => self.next(true),
            Message::Previous => self.previous(),
            Message::Seek(position) => {
                let Some(track) = self.current_track() else { return };
                let position = position.clamp(0.0, track.duration.max(0.0));
                if let Some(engine) = &self.engine {
                    engine.seek(Duration::from_secs_f64(position));
                }
                self.player.position = position;
                self.seek_preview = None;
                self.player.queued_next = None;
            }
            Message::SeekPreview(value) => self.seek_preview = value,
            Message::SetVolume(volume) => {
                self.settings.volume = volume.clamp(0.0, 1.0);
                self.settings.muted = self.settings.volume < 0.001;
                if let Some(engine) = &self.engine {
                    engine.set_volume(self.settings.volume);
                }
                self.dirty_settings = true;
            }
            Message::ToggleMute => {
                self.settings.muted = !self.settings.muted;
                if let Some(engine) = &self.engine {
                    engine.set_volume(if self.settings.muted { 0.0 } else { self.settings.volume });
                }
                self.dirty_settings = true;
            }
            Message::ToggleShuffle => {
                self.player.set_shuffle(!self.player.shuffle);
                self.settings.shuffle = self.player.shuffle;
                self.sync_next();
                self.dirty_settings = true;
            }
            Message::CycleRepeat => {
                self.player.cycle_repeat();
                self.settings.repeat = self.player.repeat;
                self.sync_next();
                self.dirty_settings = true;
            }
            Message::JumpTo(index) => {
                if let Some((serial, track)) = self.player.jump(index) {
                    self.start_track(serial, track, 0.0);
                }
            }
            Message::Engine(event) => self.handle_engine_event(event),
            Message::Tick => {
                if !self.media_attached {
                    // The window exists by the first tick; ask the windowing system for
                    // its native handle so the OS media controls can target it.
                    self.tasks.push(
                        iced::window::latest()
                            .and_then(iced::window::raw_id::<Message>)
                            .map(Message::WindowHandle),
                    );
                }
                for event in platform::drain_events() {
                    let task = self.handle_media_event(event);
                    self.tasks.push(task);
                }
                if let Some(engine) = &self.engine {
                    if self.seek_preview.is_none() {
                        if let Some(position) = engine.position() {
                            self.player.position = position.as_secs_f64();
                        }
                    }
                    self.player.playing = engine.is_playing() && engine.has_track();
                }
                if self.sleep_timer.is_some_and(|timer| Instant::now() >= timer.deadline) {
                    if let Some(engine) = &self.engine {
                        engine.pause();
                    }
                    self.sleep_timer = None;
                    self.toast("Sleep timer: playback paused", ToastKind::Info);
                }
                self.toasts.retain(|toast| toast.created.elapsed() < Duration::from_secs(5));
                if (self.dirty_settings || self.dirty_library) && self.last_save.elapsed() > Duration::from_secs(3) {
                    self.save_all();
                }
                self.prefetch_thumbs();
                self.push_media_info();
            }
            Message::WindowHandle(handle) => {
                self.media_attached = true;
                platform::attach(handle);
                self.push_media_info();
            }
            Message::Scan(event) => self.handle_scan(event),
            Message::StartScan => self.start_scan(),
            Message::AddFolder => {
                self.tasks.push(Task::perform(pick_folders(), Message::FolderPicked));
            }
            Message::FolderPicked(folders) => {
                let mut added = false;
                for folder in folders {
                    if folder.is_dir() && !self.settings.folders.contains(&folder) {
                        self.settings.folders.push(folder);
                        added = true;
                    }
                }
                if added {
                    self.dirty_settings = true;
                    self.start_scan();
                }
            }
            Message::AddFiles => {
                self.tasks.push(Task::perform(pick_files(), Message::FilesPicked));
            }
            Message::FilesPicked(files) => {
                let mut added = false;
                for file in files {
                    if !file.is_file() || !library::tag::is_audio_file(&file) {
                        continue;
                    }
                    let canonical = std::fs::canonicalize(&file).unwrap_or(file);
                    if !self.settings.extra_files.contains(&canonical) {
                        self.settings.extra_files.push(canonical);
                        added = true;
                    }
                }
                if added {
                    self.dirty_settings = true;
                    self.start_scan();
                }
            }
            Message::ClearExtraFiles => {
                if !self.settings.extra_files.is_empty() {
                    self.settings.extra_files.clear();
                    self.dirty_settings = true;
                    self.start_scan();
                }
            }
            Message::RemoveFolder(index) => self.open_modal(Modal::ConfirmRemoveFolder { index }),
            Message::FilesDropped(paths) => self.handle_dropped_files(paths),
            Message::NewPlaylist => self.open_modal(Modal::CreatePlaylist),
            Message::CreatePlaylist => self.submit_modal(),
            Message::RenamePlaylist(id) => {
                self.modal_input = self.library.playlist(id).map(|p| p.name.clone()).unwrap_or_default();
                self.open_modal_keep_input(Modal::RenamePlaylist { id });
            }
            Message::DeletePlaylist(id) => self.open_modal(Modal::ConfirmDeletePlaylist { id }),
            Message::ConfirmDeletePlaylist(id) => {
                self.library.delete_playlist(id);
                self.dirty_library = true;
                if self.route == Route::Playlist(id) {
                    self.navigate(Route::Playlists);
                }
                self.close_modal();
            }
            Message::ConfirmRemoveFolder(index) => {
                if index < self.settings.folders.len() {
                    self.settings.folders.remove(index);
                    self.dirty_settings = true;
                    self.close_modal();
                    self.start_scan();
                }
            }
            Message::AddToPlaylist(playlist, tracks) => {
                let added = self.library.add_to_playlist(playlist, &tracks);
                self.dirty_library = true;
                let name = self.library.playlist(playlist).map(|p| p.name.clone()).unwrap_or_default();
                self.close_modal();
                self.toast(
                    format!("Added {added} {} to {name}", if added == 1 { "track" } else { "tracks" }),
                    ToastKind::Success,
                );
            }
            Message::RemoveFromPlaylist(playlist, track) => {
                self.library.remove_from_playlist(playlist, track);
                self.dirty_library = true;
            }
            Message::MoveInPlaylist(playlist, from, to) => {
                let before = self.library.playlist(playlist).map(|p| p.track_ids.clone());
                self.library.move_in_playlist(playlist, from, to);
                self.dirty_library = true;
                // Keep playback consistent when this playlist is the active queue.
                if let (Some(before), Some(after)) = (before, self.library.playlist(playlist).map(|p| p.track_ids.clone())) {
                    if self.player.queue == before {
                        let current = self.player.current_track();
                        self.player.queue = after;
                        self.player.original.clone_from(&self.player.queue);
                        self.player.current = current.and_then(|t| self.player.queue.iter().position(|q| *q == t));
                        self.player.queued_next = None;
                        self.sync_next();
                    }
                }
            }
            Message::OpenModal(modal) => self.open_modal(modal),
            Message::CloseModal => self.close_modal(),
            Message::ModalInput(value) => self.modal_input = value,
            Message::ModalSubmit => self.submit_modal(),
            Message::OpenContextMenu(menu) => self.context_menu = Some((menu, self.cursor)),
            Message::CloseContextMenu => self.context_menu = None,
            Message::ContextPlayAlbum(key, shuffle) => {
                if let Some(album) = self.library.indexes.albums.iter().find(|a| a.key == key) {
                    let ids = album.track_ids.clone();
                    self.play_context(ids, 0, shuffle);
                }
            }
            Message::ContextPlayArtist(name, shuffle) => {
                if let Some(artist) = self.library.indexes.artists.iter().find(|a| a.name == name) {
                    let ids = artist.track_ids.clone();
                    self.play_context(ids, 0, shuffle);
                }
            }
            Message::ContextPlayGenre(name, shuffle) => {
                if let Some(genre) = self.library.indexes.genres.iter().find(|g| g.name == name) {
                    let ids = genre.track_ids.clone();
                    self.play_context(ids, 0, shuffle);
                }
            }
            Message::ContextPlayYear(year, shuffle) => {
                if let Some(group) = self.library.indexes.years.iter().find(|y| y.year == year) {
                    let ids = group.track_ids.clone();
                    self.play_context(ids, 0, shuffle);
                }
            }
            Message::ToggleEq => {
                self.eq_open = !self.eq_open;
                self.queue_open = false;
            }
            Message::EqEnabled(enabled) => {
                self.settings.eq_enabled = enabled;
                if let Some(engine) = &self.engine {
                    engine.set_eq_enabled(enabled);
                }
                self.dirty_settings = true;
            }
            Message::EqBand(band, gain) => {
                if let Some(slot) = self.settings.eq_gains.get_mut(band) {
                    *slot = gain.clamp(-crate::audio::MAX_GAIN_DB, crate::audio::MAX_GAIN_DB);
                }
                if let Some(engine) = &self.engine {
                    engine.set_eq_gains(&self.settings.eq_gains());
                }
                self.dirty_settings = true;
            }
            Message::EqPreset(index) => {
                if let Some(preset) = views::eq::EQ_PRESETS.get(index) {
                    self.settings.eq_gains = preset.1.to_vec();
                    self.settings.eq_enabled = true;
                    if let Some(engine) = &self.engine {
                        engine.set_eq_enabled(true);
                        engine.set_eq_gains(&self.settings.eq_gains());
                    }
                    self.dirty_settings = true;
                }
            }
            Message::ToggleSleepTimer => {
                // Cycle through the presets; the step after the longest one switches it off.
                let next = self
                    .sleep_timer
                    .as_ref()
                    .and_then(|timer| SLEEP_TIMER_STEPS.iter().position(|&m| m == timer.minutes))
                    .and_then(|index| SLEEP_TIMER_STEPS.get(index + 1).copied());
                self.sleep_timer = next.map(|minutes| SleepTimer {
                    minutes,
                    deadline: Instant::now() + Duration::from_secs(minutes * 60),
                });
                match self.sleep_timer {
                    Some(timer) => self.toast(format!("Sleep timer: {timer} minutes"), ToastKind::Info),
                    None => self.toast("Sleep timer off", ToastKind::Info),
                }
            }
            Message::SetTheme(mode) => {
                self.settings.theme = mode;
                self.apply_theme();
                self.dirty_settings = true;
            }
            Message::SetAccent(accent) => {
                if let Some(rgb) = crate::config::parse_hex_color(&accent) {
                    self.settings.accent = crate::config::hex_color(rgb);
                    self.apply_theme();
                    self.dirty_settings = true;
                }
            }
            Message::ToggleAdaptiveColor(value) => {
                self.settings.adaptive_color = value;
                self.apply_theme();
                self.dirty_settings = true;
            }
            Message::ToggleRestoreSession(value) => {
                self.settings.restore_session = value;
                self.dirty_settings = true;
            }
            Message::ToggleScanOnStartup(value) => {
                self.settings.scan_on_startup = value;
                self.dirty_settings = true;
            }
            Message::ToggleRemaining(value) => {
                self.settings.show_remaining_time = value;
                self.dirty_settings = true;
            }
            Message::ClearArtCache => {
                let art = Arc::clone(&self.art);
                self.thumbs.clear();
                self.thumbs_loading.clear();
                self.tasks.push(Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || art.clear()).await;
                    },
                    |_| Message::Noop,
                ));
                self.toast("Cover cache cleared", ToastKind::Success);
            }
            Message::ArtLoaded(key, result) => {
                if self.current_art_key.as_deref() == Some(key.as_str()) {
                    match result {
                        Some((handle, color)) => {
                            self.current_art = Some(handle);
                            self.dominant = color;
                        }
                        None => {
                            self.current_art = None;
                            self.dominant = None;
                        }
                    }
                    self.apply_theme();
                }
            }
            Message::ThumbLoaded(key, handle) => {
                self.thumbs_loading.remove(&key);
                if let Some(handle) = handle {
                    self.thumbs.insert(key, handle);
                }
            }
            Message::BlockShown(list, block) => {
                self.visible.insert((list, block));
            }
            Message::BlockHidden(list, block) => {
                self.visible.remove(&(list, block));
            }
            Message::Keyboard(event) => self.handle_key(event),
            Message::Window(event) => {
                if matches!(event, iced::Event::Window(iced::window::Event::CloseRequested)) {
                    self.handle(Message::CloseRequested);
                }
            }
            Message::ShowInFolder(path) => reveal_in_file_manager(&path),
            Message::DismissToast(id) => self.toasts.retain(|t| t.id != id),
            Message::CloseRequested => {
                self.save_all();
                self.tasks.push(iced::window::latest().and_then(iced::window::close));
            }
            Message::Save => self.save_all(),
            Message::FocusSearch => self.tasks.push(iced::widget::operation::focus("search")),
            Message::DevNextShot => self.dev_next_shot(),
            Message::DevCapture => {
                self.tasks.push(iced::window::latest().and_then(iced::window::screenshot).map(Message::DevShotTaken));
            }
            Message::DevShotTaken(shot) => self.dev_save_shot(shot),
        }
    }

    fn open_modal_keep_input(&mut self, modal: Modal) {
        self.modal_error = None;
        self.context_menu = None;
        self.modal = Some(modal);
    }

    fn dev_next_shot(&mut self) {
        let Some(tour) = self.dev_tour.as_mut() else { return };
        if tour.is_empty() {
            self.save_all();
            self.tasks.push(iced::window::latest().and_then(iced::window::close));
            return;
        }
        if self.scan_in_progress || (self.library.is_empty() && !self.settings.folders.is_empty()) {
            // Wait for the library before taking pictures.
            self.tasks.push(Task::perform(
                async {
                    let _ = tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(400))).await;
                },
                |_| Message::DevNextShot,
            ));
            return;
        }
        let mut route = tour.remove(0);
        self.dev_shot_name = Some(match &route {
            Route::Home => "01-home",
            Route::Albums => "02-albums",
            Route::Album(_) => "03-album",
            Route::Artists => "04-artists",
            Route::Artist(_) => "05-artist",
            Route::Songs => "06-songs",
            Route::Genres => "07-genres",
            Route::Playlist(_) => "08-playlist",
            Route::Queue => "11-queue",
            Route::Search => "17-search",
            Route::ContextMenu => "18-menu",
            Route::Modal => "19-modal",
            Route::Eq => "12-eq",
            Route::Settings => "09-settings",
            Route::Light => "13-light",
            Route::Years => "14-years",
            Route::Favorites => "10-favorites",
            Route::Genre(_) => "15-genre",
            _ => "16-other",
        });
        // Fill in developer placeholders with real library entries.
        match &mut route {
            Route::Album(key) if key.is_empty() => {
                if let Some(album) = self.library.indexes.albums.first() {
                    *key = album.key.clone();
                }
            }
            Route::Artist(name) if name.is_empty() => {
                if let Some(artist) = self.library.indexes.artists.first() {
                    *name = artist.name.clone();
                }
            }
            Route::Playlist(id) => {
                if self.library.playlists.is_empty() {
                    let demo = self.library.recently_added(6);
                    *id = self.library.create_playlist("Evening mix");
                    self.library.add_to_playlist(*id, &demo);
                } else {
                    *id = self.library.playlists[0].id;
                }
            }
            _ => {}
        }
        self.route = route;
        self.history.clear();
        self.visible.clear();
        self.search.clear();
        self.eq_open = false;
        self.queue_open = false;
        self.modal = None;
        self.context_menu = None;
        self.hovered = None;
        self.hovered_album = None;
        // Play a track (paused mid-way) so the player bar and highlights are populated.
        if self.player.current.is_none() && !self.library.is_empty() {
            let ids = self.library.all_track_ids();
            self.play_context(ids, 5, false);
            if let Some(id) = self.player.current_track() {
                self.library.record_play(id);
            }
        }
        if let Some(engine) = &self.engine {
            if engine.has_track() {
                engine.pause();
                engine.seek(Duration::from_secs(83));
                self.player.position = 83.0;
            }
        }
        self.prefetch_thumbs();
        if matches!(self.route, Route::Queue) {
            self.queue_open = true;
        }
        if matches!(self.route, Route::Eq) {
            self.eq_open = true;
        }
        if matches!(self.route, Route::Search) {
            self.route = Route::Songs;
            self.search = "night".to_string();
        }
        let demo_ids = self.library.all_track_ids();
        if matches!(self.route, Route::ContextMenu) {
            self.route = Route::Albums;
            if let Some(&id) = demo_ids.get(10) {
                self.context_menu = Some((ContextMenu::Track { id }, Point::new(420.0, 260.0)));
            }
        }
        if matches!(self.route, Route::Modal) {
            self.route = Route::Albums;
            let tracks: Vec<TrackId> = demo_ids.iter().take(3).copied().collect();
            if !tracks.is_empty() {
                self.modal = Some(Modal::AddToPlaylist { tracks });
            }
        }
        if matches!(self.route, Route::Light) {
            self.settings.theme = ThemeMode::Light;
            self.apply_theme();
            self.route = Route::Albums;
        } else {
            self.settings.theme = ThemeMode::Dark;
            self.apply_theme();
        }
        // Give the new view (and its images) a moment to render before capturing.
        self.tasks.push(Task::perform(
            async {
                let _ = tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(2500))).await;
            },
            |_| Message::DevCapture,
        ));
    }

    fn dev_save_shot(&mut self, shot: iced::window::screenshot::Screenshot) {
        let Some(dir) = self.dev_shot_dir.clone() else { return };
        let name = self.dev_shot_name.unwrap_or("other");
        let path = dir.join(format!("{name}.png"));
        self.tasks.push(Task::perform(
            async move {
                let _ = tokio::task::spawn_blocking(move || {
                    let rgba = image::RgbaImage::from_raw(shot.size.width, shot.size.height, shot.rgba.to_vec())?;
                    image::DynamicImage::ImageRgba8(rgba).save(&path).ok()
                })
                .await;
            },
            |_| Message::DevNextShot,
        ));
    }

    // ---- View ------------------------------------------------------------------------

    pub fn view(&self) -> Element<'_, Message> {
        iced::widget::responsive(|size| self.view_in(size)).into()
    }

    fn view_in<'a>(&'a self, size: Size) -> Element<'a, Message> {
        let _ = size;
        let c = self.colors;
        let content: Element<'a, Message> = if self.onboarding_needed() {
            views::onboarding::view(self)
        } else {
            self.main_view(c)
        };
        sensor(content).on_resize(Message::Viewport).into()
    }

    fn main_view<'a>(&'a self, c: theme::Colors) -> Element<'a, Message> {
        let sidebar = views::sidebar::view(self);
        let content = views::content(self);
        let body = row![sidebar, content].width(Length::Fill).height(Length::Fill);
        let with_player = column![body, views::player_bar::view(self)].width(Length::Fill).height(Length::Fill);
        let base: Element<'a, Message> = container(with_player)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                text_color: Some(c.text),
                background: Some(iced::Background::Color(c.bg)),
                border: iced::Border::default(),
                shadow: iced::Shadow::default(),
                snap: false,
            })
            .into();
        let mut layers: Vec<Element<'a, Message>> = vec![base.into()];
        layers.extend(views::overlays::layers(self));
        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

fn window_event(event: iced::Event, _status: iced::event::Status, _window: iced::window::Id) -> Option<Message> {
    match event {
        iced::Event::Window(iced::window::Event::FileDropped(path)) => Some(Message::FilesDropped(vec![path])),
        iced::Event::Window(iced::window::Event::CloseRequested) => Some(Message::CloseRequested),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Message::CursorMoved(position)),
        _ => None,
    }
}

fn pick_folders() -> impl std::future::Future<Output = Vec<PathBuf>> {
    async {
        rfd::AsyncFileDialog::new()
            .set_title("Choose music folders")
            .pick_folders()
            .await
            .map(|handles| handles.into_iter().map(|h| h.path().to_path_buf()).collect())
            .unwrap_or_default()
    }
}

/// Multi-file picker: the user browses a folder and ticks individual songs.
fn pick_files() -> impl std::future::Future<Output = Vec<PathBuf>> {
    async {
        rfd::AsyncFileDialog::new()
            .set_title("Choose songs")
            .add_filter("Audio", crate::library::tag::AUDIO_EXTENSIONS)
            .pick_files()
            .await
            .map(|handles| handles.into_iter().map(|h| h.path().to_path_buf()).collect())
            .unwrap_or_default()
    }
}

fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe").arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(["-R", &path.display().to_string()]).spawn();
        }
    }
}
