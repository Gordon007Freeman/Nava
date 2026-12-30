//! Icon glyphs rendered from bundled Lucide SVGs and tinted on demand.
//!
//! Each `(icon, colour)` pair is turned into an SVG handle once and cached for the
//! lifetime of the process.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::widget::{svg, tooltip};
use iced::{Color, Element, Length};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Home,
    Songs,
    Albums,
    Artists,
    Genres,
    Years,
    Heart,
    HeartSolid,
    History,
    Playlists,
    Queue,
    Search,
    Settings,
    Play,
    Pause,
    Previous,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    VolumeHigh,
    VolumeLow,
    VolumeMute,
    Sliders,
    Plus,
    Trash,
    Folder,
    FolderPlus,
    FolderSearch,
    X,
    ChevronRight,
    ChevronLeft,
    ChevronDown,
    More,
    Check,
    Pencil,
    Clock,
    Music,
    Disc,
    Sparkles,
    Info,
    Refresh,
    Alert,
    ListPlus,
    ListEnd,
    Sun,
    Moon,
    Timer,
    ArrowRight,
    Dot,
    AudioLines,
    ArrowUp,
    ArrowDown,
}

impl Icon {
    fn source(self) -> &'static str {
        match self {
            Icon::Home => include_str!("../../assets/icons/house.svg"),
            Icon::Songs => include_str!("../../assets/icons/music.svg"),
            Icon::Albums => include_str!("../../assets/icons/disc-3.svg"),
            Icon::Artists => include_str!("../../assets/icons/users.svg"),
            Icon::Genres => include_str!("../../assets/icons/guitar.svg"),
            Icon::Years => include_str!("../../assets/icons/calendar.svg"),
            Icon::Heart => include_str!("../../assets/icons/heart.svg"),
            Icon::HeartSolid => include_str!("../../assets/icons/heart-solid.svg"),
            Icon::History => include_str!("../../assets/icons/history.svg"),
            Icon::Playlists => include_str!("../../assets/icons/list-music.svg"),
            Icon::Queue => include_str!("../../assets/icons/list-end.svg"),
            Icon::Search => include_str!("../../assets/icons/search.svg"),
            Icon::Settings => include_str!("../../assets/icons/settings-2.svg"),
            Icon::Play => include_str!("../../assets/icons/play-solid.svg"),
            Icon::Pause => include_str!("../../assets/icons/pause-solid.svg"),
            Icon::Previous => include_str!("../../assets/icons/skip-back.svg"),
            Icon::Next => include_str!("../../assets/icons/skip-forward.svg"),
            Icon::Shuffle => include_str!("../../assets/icons/shuffle.svg"),
            Icon::Repeat => include_str!("../../assets/icons/repeat.svg"),
            Icon::RepeatOne => include_str!("../../assets/icons/repeat-1.svg"),
            Icon::VolumeHigh => include_str!("../../assets/icons/volume-2.svg"),
            Icon::VolumeLow => include_str!("../../assets/icons/volume-1.svg"),
            Icon::VolumeMute => include_str!("../../assets/icons/volume-x.svg"),
            Icon::Sliders => include_str!("../../assets/icons/sliders-horizontal.svg"),
            Icon::Plus => include_str!("../../assets/icons/plus.svg"),
            Icon::Trash => include_str!("../../assets/icons/trash.svg"),
            Icon::Folder => include_str!("../../assets/icons/folder.svg"),
            Icon::FolderPlus => include_str!("../../assets/icons/folder-plus.svg"),
            Icon::FolderSearch => include_str!("../../assets/icons/folder-search.svg"),
            Icon::X => include_str!("../../assets/icons/x.svg"),
            Icon::ChevronRight => include_str!("../../assets/icons/chevron-right.svg"),
            Icon::ChevronLeft => include_str!("../../assets/icons/chevron-left.svg"),
            Icon::ChevronDown => include_str!("../../assets/icons/chevron-down.svg"),
            Icon::More => include_str!("../../assets/icons/ellipsis.svg"),
            Icon::Check => include_str!("../../assets/icons/check.svg"),
            Icon::Pencil => include_str!("../../assets/icons/pencil.svg"),
            Icon::Clock => include_str!("../../assets/icons/clock.svg"),
            Icon::Music => include_str!("../../assets/icons/music-2.svg"),
            Icon::Disc => include_str!("../../assets/icons/disc.svg"),
            Icon::Sparkles => include_str!("../../assets/icons/sparkles.svg"),
            Icon::Info => include_str!("../../assets/icons/info.svg"),
            Icon::Refresh => include_str!("../../assets/icons/refresh-cw.svg"),
            Icon::Alert => include_str!("../../assets/icons/circle-alert.svg"),
            Icon::ListPlus => include_str!("../../assets/icons/list-plus.svg"),
            Icon::ListEnd => include_str!("../../assets/icons/list-video.svg"),
            Icon::Sun => include_str!("../../assets/icons/sun.svg"),
            Icon::Moon => include_str!("../../assets/icons/moon.svg"),
            Icon::Timer => include_str!("../../assets/icons/timer.svg"),
            Icon::ArrowRight => include_str!("../../assets/icons/arrow-right.svg"),
            Icon::Dot => include_str!("../../assets/icons/dot.svg"),
            Icon::AudioLines => include_str!("../../assets/icons/audio-lines.svg"),
            Icon::ArrowUp => include_str!("../../assets/icons/arrow-up.svg"),
            Icon::ArrowDown => include_str!("../../assets/icons/arrow-down.svg"),
        }
    }
}

fn cache() -> &'static Mutex<HashMap<(Icon, [u8; 3]), svg::Handle>> {
    static CACHE: OnceLock<Mutex<HashMap<(Icon, [u8; 3]), svg::Handle>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn handle(icon: Icon, color: Color) -> svg::Handle {
    let key = [ (color.r * 255.0) as u8, (color.g * 255.0) as u8, (color.b * 255.0) as u8 ];
    if let Ok(map) = cache().lock() {
        if let Some(handle) = map.get(&(icon, key)) {
            return handle.clone();
        }
    }
    let hex = format!("#{:02x}{:02x}{:02x}", key[0], key[1], key[2]);
    let svg_text = icon.source().replace("currentColor", &hex);
    let handle = svg::Handle::from_memory(svg_text.into_bytes());
    if let Ok(mut map) = cache().lock() {
        map.insert((icon, key), handle.clone());
    }
    handle
}

/// Render `icon` at `size` logical pixels in `color`.
pub fn icon<Message: Clone + 'static>(icon: Icon, color: Color, size: f32) -> Element<'static, Message> {
    svg(handle(icon, color))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

/// Icon wrapped in a tooltip.
pub fn with_tooltip<'a, Message: Clone + 'static>(
    content: impl Into<Element<'a, Message>>,
    tip: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    tooltip(content, tip, tooltip::Position::FollowCursor).gap(8).into()
}
