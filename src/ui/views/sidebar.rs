//! Left navigation rail.

use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};

use crate::config::ThemeMode;
use crate::library::model::PlaylistId;

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, Colors, SIDEBAR_WIDTH, TextWeight, pad_xy};
use super::super::widgets::{icon_button, label, label_semibold};
use super::super::{Message, Route};

fn nav_entry(glyph: Icon, title: &'static str, active: bool, route: Route, c: Colors) -> Element<'static, Message> {
    let color = if active { c.text } else { c.text_soft };
    let glyph_color = if active { c.accent } else { c.text_soft };
    let c_style = c;
    let content = row![
        container(icon::<Message>(glyph, glyph_color, 18.0)).width(22),
        label_semibold(title.to_string(), 13.5, color),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    button(content)
        .padding(pad_xy(12.0, 9.0))
        .width(Length::Fill)
        .style(move |_, status| {
            let mut style = (theme::ghost_button(c_style))(&iced::Theme::Dark, status);
            if active && matches!(status, iced::widget::button::Status::Active) {
                style.background = Some(iced::Background::Color(c_style.surface_hover));
            }
            style
        })
        .on_press(Message::Navigate(route))
        .into()
}

fn section_title(title: &'static str, action: Option<Element<'static, Message>>, c: Colors) -> Element<'static, Message> {
    let mut r = row![label(title.to_string(), 11.0, TextWeight::Mute, c)].spacing(6).align_y(Alignment::Center);
    if let Some(action) = action {
        r = r.push(iced::widget::space::horizontal()).push(action);
    }
    container(r).padding(pad4(14.0, 12.0, 6.0, 12.0)).width(Length::Fill).into()
}

fn playlist_entry(id: PlaylistId, name: String, active: bool, c: Colors) -> Element<'static, Message> {
    let color = if active { c.text } else { c.text_soft };
    let content = container(label_semibold(name, 13.0, color))
        .padding(pad_xy(12.0, 8.0))
        .width(Length::Fill)
        .clip(true);
    button(content)
        .width(Length::Fill)
        .padding(0)
        .style(move |_, status| {
            let mut style = (theme::ghost_button(c))(&iced::Theme::Dark, status);
            if active && matches!(status, iced::widget::button::Status::Active) {
                style.background = Some(iced::Background::Color(c.surface_hover));
            }
            style
        })
        .on_press(Message::Navigate(Route::Playlist(id)))
        .into()
}

pub fn view(app: &super::App) -> Element<'static, Message> {
    let c = app.colors;
    let route = app.route.clone();

    let browse = column![
        nav_entry(Icon::Home, "Home", route == Route::Home, Route::Home, c),
        nav_entry(Icon::Songs, "Songs", route == Route::Songs, Route::Songs, c),
        nav_entry(Icon::Albums, "Albums", route == Route::Albums, Route::Albums, c),
        nav_entry(Icon::Artists, "Artists", route == Route::Artists, Route::Artists, c),
        nav_entry(Icon::Genres, "Genres", route == Route::Genres, Route::Genres, c),
        nav_entry(Icon::Years, "Years", route == Route::Years, Route::Years, c),
    ]
    .spacing(2);

    let library = column![
        nav_entry(Icon::Heart, "Favorites", route == Route::Favorites, Route::Favorites, c),
        nav_entry(Icon::History, "Recent", route == Route::Recent, Route::Recent, c),
    ]
    .spacing(2);

    let add = button(container(icon::<Message>(Icon::Plus, c.text_soft, 15.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(24)
        .height(24)
        .padding(0)
        .style(theme::ghost_button(c))
        .on_press(Message::NewPlaylist);

    let mut playlists = column![].spacing(2);
    for playlist in &app.library.playlists {
        playlists = playlists.push(playlist_entry(playlist.id, playlist.name.clone(), route == Route::Playlist(playlist.id), c));
    }

    let top = column![
        container(
            row![
                super::super::widgets::logo_mark::<Message>(28.0, c),
                text("Nava").font(theme::FONT_SEMIBOLD).size(19.0).color(c.text),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding(pad4(18.0, 12.0, 14.0, 14.0)),
        browse,
        section_title("Library", None, c),
        library,
        section_title("Playlists", Some(add.into()), c),
        playlists,
    ]
    .width(Length::Fill);

    let theme_icon = if app.settings.theme == ThemeMode::Dark { Icon::Sun } else { Icon::Moon };
    let bottom = row![
        icon_button(Icon::Settings, c.text_soft, "Settings", Some(Message::Navigate(Route::Settings)), c),
        icon_button(theme_icon, c.text_soft, "Toggle theme", Some(Message::SetTheme(if app.settings.theme == ThemeMode::Dark { ThemeMode::Light } else { ThemeMode::Dark })), c),
        iced::widget::space::horizontal(),
        container(label(format!("{} tracks", app.library.len()), 11.5, TextWeight::Mute, c)).padding(pad4(0.0, 14.0, 0.0, 0.0)),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .padding([10.0, 12.0]);

    let scroll = scrollable(top)
        .height(Length::Fill)
        .width(Length::Fill)
        .style(theme::scroll_style(c))
        .id("sidebar");

    let column = column![scroll, bottom].height(Length::Fill).width(Length::Fill);

    container(column)
        .width(Length::Fixed(SIDEBAR_WIDTH))
        .height(Length::Fill)
        .style(move |_| container::Style {
            text_color: Some(c.text),
            background: Some(iced::Background::Color(c.surface)),
            border: iced::Border::default(),
            shadow: iced::Shadow::default(),
            snap: false,
        })
        .into()
}
