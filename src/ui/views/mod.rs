//! Application views.

pub mod eq;
pub mod library;
pub mod onboarding;
pub mod overlays;
pub mod player_bar;
pub mod playlist;
pub mod settings;
pub mod shared;
pub mod sidebar;

use iced::widget::{button, column, container, row, scrollable, text_input};
use iced::{Alignment, Element, Length};

use super::theme::{self, TextWeight, pad4};
use super::widgets::{icon_button, label, label_semibold};
use super::{App, Message, Route};

use shared::Ctx;

/// Route sequence captured by the developer screenshot tour.
pub fn dev_tour() -> Vec<Route> {
    use Route::*;
    vec![
        Home,
        Albums,
        Album(String::new()),
        Artists,
        Artist(String::new()),
        Songs,
        Genres,
        Years,
        Playlist(0),
        Queue,
        Eq,
        Settings,
        Light,
        Search,
        ContextMenu,
        Modal,
    ]
}

/// Everything right of the sidebar: a search header and the current view.
pub fn content<'a>(app: &'a App) -> Element<'a, Message> {
    let c = app.colors;
    let ctx = Ctx {
        library: &app.library,
        player: &app.player,
        colors: c,
        thumbs: &app.thumbs,
        thumbs_loading: &app.thumbs_loading,
        hovered: app.hovered,
        visible: &app.visible,
        width: (app.viewport.width - theme::SIDEBAR_WIDTH - 56.0).max(300.0),
        route: &app.route,
        search: &app.search,
        sort: app.sort,
    };

    let is_search = !app.search.trim().is_empty();
    let (title, body): (String, Element<'a, Message>) = if is_search {
        ("Search".to_string(), library::search_results(app, &ctx))
    } else {
        match &app.route {
            Route::Home => (String::new(), library::home(app, &ctx)),
            Route::Songs => ("Songs".to_string(), library::songs(app, &ctx)),
            Route::Albums => ("Albums".to_string(), library::albums(app, &ctx)),
            Route::Album(key) => (String::new(), library::album_detail(app, &ctx, key)),
            Route::Artists => ("Artists".to_string(), library::artists(app, &ctx)),
            Route::Artist(name) => (String::new(), library::artist_detail(app, &ctx, name)),
            Route::Genres => ("Genres".to_string(), library::genres(app, &ctx)),
            Route::Genre(name) => (String::new(), library::genre_detail(app, &ctx, name)),
            Route::Years => ("Years".to_string(), library::years(app, &ctx)),
            Route::Year(year) => (String::new(), library::year_detail(app, &ctx, *year)),
            Route::Favorites => ("Favorites".to_string(), library::favorites(app, &ctx)),
            Route::Recent => ("Recently played".to_string(), library::recent(app, &ctx)),
            Route::Playlists => ("Playlists".to_string(), playlist::index(app, &ctx)),
            Route::Playlist(id) => (String::new(), playlist::detail(app, &ctx, *id)),
            Route::Settings => ("Settings".to_string(), settings::view(app)),
            _other => (String::new(), library::home(app, &ctx)),
        }
    };

    let back = if app.history.is_empty() {
        iced::widget::space::horizontal().width(Length::Fixed(0.0)).into()
    } else {
        icon_button(super::icons::Icon::ChevronLeft, c.text_soft, "Back", Some(Message::Back), c)
    };

    let search = text_input("Search your music", &app.search)
        .id("search")
        .on_input(Message::SearchChanged)
        .on_submit(Message::FocusSearch)
        .padding([8.0, 14.0])
        .size(13.5)
        .style(theme::search_input(c))
        .width(Length::Fixed(260.0));

    let search = container(
        row![
            super::icons::icon(super::icons::Icon::Search, c.text_mute, 15.0),
            container(search).width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(pad4(2.0, 6.0, 2.0, 12.0))
    .width(280)
    .style(move |_| {
        container::Style {
            text_color: None,
            background: Some(iced::Background::Color(c.surface)),
            border: iced::border::rounded(999.0),
            shadow: iced::Shadow::default(),
            snap: false,
        }
    });

    let title_element: Element<'_, Message> = if title.is_empty() {
        iced::widget::space::horizontal().width(Length::Fixed(0.0)).into()
    } else {
        label_semibold(title, 20.0, c.text)
    };
    let header = row![back, title_element, iced::widget::space::horizontal(), search]
        .spacing(12)
        .align_y(Alignment::Center)
        .height(Length::Fixed(40.0));

    let page = column![container(header).padding(pad4(0.0, 0.0, 20.0, 0.0)).width(Length::Fill), body]
        .width(Length::Fill)
        .spacing(0);

    let scroller = scrollable(container(page).width(Length::Fill).padding(pad4(20.0, 28.0, 24.0, 28.0)))
        .height(Length::Fill)
        .width(Length::Fill)
        .style(theme::scroll_style(c))
        .id("content");

    let base: Element<'a, Message> = container(scroller)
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

    if app.queue_open {
        row![base, playlist::queue_panel(app)].width(Length::Fill).height(Length::Fill).into()
    } else {
        base
    }
}

/// Standard "play all"/"shuffle" header actions for a list of tracks.
pub fn play_buttons(tracks: Vec<crate::library::model::TrackId>, c: theme::Colors) -> Vec<Element<'static, Message>> {
    let n = tracks.len();
    if n == 0 {
        return Vec::new();
    }
    let shuffle = tracks.clone();
    vec![
        super::widgets::accent_button(super::icons::Icon::Play, "Play".to_string(), Message::PlayContext(tracks, 0, false), c),
        super::widgets::tonal_button(Some(super::icons::Icon::Shuffle), "Shuffle".to_string(), Message::PlayContext(shuffle, 0, true), c),
    ]
}

/// Sort control shown in list headers.
pub fn sort_button(current: crate::library::model::SortBy, c: theme::Colors) -> Element<'static, Message> {
    let name = match current {
        crate::library::model::SortBy::Title => "Title",
        crate::library::model::SortBy::Artist => "Artist",
        crate::library::model::SortBy::Album => "Album",
        crate::library::model::SortBy::Duration => "Length",
        crate::library::model::SortBy::Year => "Year",
        crate::library::model::SortBy::DateAdded => "Date added",
        crate::library::model::SortBy::Default => "Album order",
    };
    button(
        row![
            label("Sorted by".to_string(), 12.5, TextWeight::Soft, c),
            label_semibold(name.to_string(), 12.5, c.text),
            super::icons::icon(super::icons::Icon::ChevronDown, c.text_mute, 14.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([7.0, 12.0])
    .style(theme::tonal_button(c))
    .on_press(Message::OpenContextMenu(super::ContextMenu::Sort))
    .into()
}

/// Sum of track durations in seconds.
pub fn total_duration(tracks: &[&crate::library::model::Track]) -> f64 {
    tracks.iter().map(|t| t.duration).sum()
}
