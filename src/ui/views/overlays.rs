//! Layers drawn above the main layout: context menus, dialogs, toasts and the
//! equalizer panel.

use iced::widget::{button, column, container, mouse_area, row, space, text_input};
use iced::{Alignment, Color, Element, Length, Point};

use crate::library::model::{SortBy, TrackId};

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, Colors, TEXT_BASE, TextWeight, pad_xy};
use super::super::widgets::{accent_button, ellipsize, label, label_medium, label_semibold, tonal_button};
use super::super::{App, ContextMenu, Message, Modal, Route, ToastKind};

/// All overlays, in z-order.
pub fn layers<'a>(app: &'a App) -> Vec<Element<'a, Message>> {
    let mut layers = Vec::new();
    if let Some((menu, position)) = &app.context_menu {
        layers.push(context_menu(app, menu, *position));
    }
    if let Some(modal) = &app.modal {
        layers.push(dialog(app, modal));
    }
    if !app.toasts.is_empty() {
        layers.push(toasts(app));
    }
    if app.eq_open {
        layers.push(eq_layer(app));
    }
    layers
}

fn menu_item(glyph: Icon, title: String, message: Message, c: Colors) -> Element<'static, Message> {
    menu_item_colored(glyph, title, c.text, message, c)
}

fn menu_item_colored(glyph: Icon, title: String, color: Color, message: Message, c: Colors) -> Element<'static, Message> {
    button(
        row![
            container(icon::<Message>(glyph, color, 15.0)).width(20),
            iced::widget::text(title)
                .font(super::super::theme::FONT_REGULAR)
                .size(13.0)
                .color(color),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .padding(pad_xy(12.0, 8.0))
    .width(Length::Fill)
    .style(theme::ghost_button(c))
    .on_press(message)
    .into()
}

fn separator(c: Colors) -> Element<'static, Message> {
    let line = container(space::horizontal().width(Length::Fill).height(1.0)).style(move |_| container::Style {
        text_color: None,
        background: Some(iced::Background::Color(c.border)),
        border: iced::Border::default(),
        shadow: iced::Shadow::default(),
        snap: false,
    });
    container(line).width(Length::Fill).padding([4.0, 0.0]).into()
}

/// Wrap menu items in a floating panel positioned at `position` (kept inside the
/// window). A click anywhere outside closes the menu.
fn menu_at(items: Vec<Element<'static, Message>>, position: Point, app: &App, c: Colors) -> Element<'static, Message> {
    let list = column(items).spacing(2).width(Length::Fixed(224.0));
    let panel = container(list).padding(6).style(move |_| theme::floating_panel(c));
    let x = position.x.min((app.viewport.width - 236.0).max(8.0));
    let y = position.y.min((app.viewport.height - 360.0).max(8.0));
    let menu = iced::widget::float(mouse_area(panel).on_press(Message::Noop))
        .translate(move |_bounds, _viewport| iced::Vector::new(x, y));
    iced::widget::stack![
        iced::widget::mouse_area(
            container(iced::widget::space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::CloseContextMenu),
        menu,
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn context_menu(app: &App, menu: &ContextMenu, position: Point) -> Element<'static, Message> {
    let c = app.colors;
    let items: Vec<Element<'static, Message>> = match menu {
        ContextMenu::Sort => {
            let entries = [
                (SortBy::Default, "Album order"),
                (SortBy::Title, "Title"),
                (SortBy::Artist, "Artist"),
                (SortBy::Album, "Album"),
                (SortBy::Year, "Year"),
                (SortBy::Duration, "Length"),
                (SortBy::DateAdded, "Date added"),
            ];
            entries
                .iter()
                .map(|(sort, name)| {
                    menu_item(
                        if app.sort == *sort { Icon::Check } else { Icon::Dot },
                        name.to_string(),
                        Message::SetSort(*sort),
                        c,
                    )
                })
                .collect()
        }
        ContextMenu::Track { id } => track_menu(app, *id, c),
        ContextMenu::Album { key } => {
            let Some(album) = app.library.indexes.albums.iter().find(|a| a.key == *key) else {
                return space::horizontal().into();
            };
            let ids = album.track_ids.clone();
            vec![
                menu_item(Icon::Play, "Play".to_string(), Message::ContextPlayAlbum(key.clone(), false), c),
                menu_item(Icon::Shuffle, "Shuffle".to_string(), Message::ContextPlayAlbum(key.clone(), true), c),
                menu_item(Icon::ListEnd, "Add to queue".to_string(), Message::Enqueue(ids), c),
                separator(c),
                menu_item(Icon::Albums, "Open album".to_string(), Message::Navigate(Route::Album(key.clone())), c),
                menu_item(
                    Icon::Artists,
                    format!("Go to {}", album.artist),
                    Message::Navigate(Route::Artist(album.artist.clone())),
                    c,
                ),
            ]
        }
        ContextMenu::Artist { name } => {
            let ids = app
                .library
                .indexes
                .artists
                .iter()
                .find(|a| a.name == *name)
                .map(|a| a.track_ids.clone())
                .unwrap_or_default();
            vec![
                menu_item(Icon::Play, "Play".to_string(), Message::ContextPlayArtist(name.clone(), false), c),
                menu_item(Icon::Shuffle, "Shuffle".to_string(), Message::ContextPlayArtist(name.clone(), true), c),
                menu_item(Icon::ListEnd, "Add to queue".to_string(), Message::Enqueue(ids), c),
                separator(c),
                menu_item(Icon::Artists, "Open artist".to_string(), Message::Navigate(Route::Artist(name.clone())), c),
            ]
        }
        ContextMenu::Playlist { id } => {
            let Some(playlist) = app.library.playlist(*id) else {
                return space::horizontal().into();
            };
            let ids = playlist.track_ids.clone();
            vec![
                menu_item(Icon::Play, "Play".to_string(), Message::PlayContext(ids.clone(), 0, false), c),
                menu_item(Icon::Shuffle, "Shuffle".to_string(), Message::PlayContext(ids.clone(), 0, true), c),
                menu_item(Icon::ListEnd, "Add to queue".to_string(), Message::Enqueue(ids), c),
                separator(c),
                menu_item(Icon::Pencil, "Rename".to_string(), Message::RenamePlaylist(*id), c),
                menu_item_colored(Icon::Trash, "Delete playlist".to_string(), c.danger, Message::DeletePlaylist(*id), c),
            ]
        }
        ContextMenu::QueueItem { index } => vec![
            menu_item(Icon::Play, "Play now".to_string(), Message::JumpTo(*index), c),
            menu_item(Icon::X, "Remove from queue".to_string(), Message::QueueRemove(*index), c),
        ],
    };
    menu_at(items, position, app, c)
}

fn track_menu(app: &App, id: TrackId, c: Colors) -> Vec<Element<'static, Message>> {
    let Some(track) = app.library.track(id) else {
        return Vec::new();
    };
    let album_key = track.album_key();
    let mut items = vec![
        menu_item(Icon::Play, "Play".to_string(), Message::PlaySingle(id), c),
        menu_item(Icon::ListEnd, "Play next".to_string(), Message::PlayNext(vec![id]), c),
        menu_item(Icon::Queue, "Add to queue".to_string(), Message::Enqueue(vec![id]), c),
        menu_item(
            Icon::ListPlus,
            "Add to playlist…".to_string(),
            Message::OpenModal(Modal::AddToPlaylist { tracks: vec![id] }),
            c,
        ),
    ];
    if app.library.indexes.album_by_key.contains_key(&album_key) {
        items.push(separator(c));
        items.push(menu_item(
            Icon::Albums,
            format!("Show album “{}”", track.album),
            Message::Navigate(Route::Album(album_key)),
            c,
        ));
        items.push(menu_item(
            Icon::Artists,
            format!("Show {artist}", artist = track.artist),
            Message::Navigate(Route::Artist(track.artist.clone())),
            c,
        ));
    }
    if let Route::Playlist(playlist) = &app.route {
        if let Some(playlist) = app.library.playlist(*playlist) {
            let index = playlist.track_ids.iter().position(|t| *t == id);
            if let Some(index) = index {
                if index > 0 {
                    items.push(menu_item(
                        Icon::ArrowUp,
                        "Move up".to_string(),
                        Message::MoveInPlaylist(playlist.id, index, index - 1),
                        c,
                    ));
                }
                if index + 1 < playlist.track_ids.len() {
                    items.push(menu_item(
                        Icon::ArrowDown,
                        "Move down".to_string(),
                        Message::MoveInPlaylist(playlist.id, index, index + 1),
                        c,
                    ));
                }
                items.push(menu_item(
                    Icon::X,
                    "Remove from this playlist".to_string(),
                    Message::RemoveFromPlaylist(playlist.id, id),
                    c,
                ));
                items.push(separator(c));
            }
        }
    }
    items.push(separator(c));
    items.push(menu_item(
        Icon::Heart,
        if track.loved { "Remove from favorites".to_string() } else { "Add to favorites".to_string() },
        Message::Track(super::super::TrackAction::Love(id)),
        c,
    ));
    items.push(menu_item(Icon::Folder, "Show in folder".to_string(), Message::ShowInFolder(track.path.clone()), c));
    items
}

/// Description of a dialog's buttons and behaviour.
struct DialogSpec {
    title: String,
    body: Element<'static, Message>,
    /// Text and message of the confirm button; `None` hides it.
    confirm: Option<(String, Message)>,
    /// Whether a text input is shown.
    input: bool,
    danger: bool,
}

fn dialog(app: &App, modal: &Modal) -> Element<'static, Message> {
    let c = app.colors;
    let spec = match modal {
        Modal::CreatePlaylist => DialogSpec {
            title: "New playlist".to_string(),
            body: label("Give your playlist a name.".to_string(), TEXT_BASE, TextWeight::Soft, c),
            confirm: Some(("Create".to_string(), Message::ModalSubmit)),
            input: true,
            danger: false,
        },
        Modal::RenamePlaylist { .. } => DialogSpec {
            title: "Rename playlist".to_string(),
            body: label("Choose a new name.".to_string(), TEXT_BASE, TextWeight::Soft, c),
            confirm: Some(("Rename".to_string(), Message::ModalSubmit)),
            input: true,
            danger: false,
        },
        Modal::AddToPlaylist { tracks } => {
            let mut list = column![].spacing(4);
            for playlist in &app.library.playlists {
                list = list.push(
                    button(
                        row![
                            container(icon::<Message>(Icon::Playlists, c.text_soft, 16.0)).width(22),
                            label_medium(playlist.name.clone(), 13.5, c.text),
                            iced::widget::space::horizontal(),
                            label(format!("{} songs", playlist.track_ids.len()), 12.0, TextWeight::Mute, c),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .width(Length::Fill),
                    )
                    .padding([8.0, 10.0])
                    .style(theme::ghost_button(c))
                    .on_press(Message::AddToPlaylist(playlist.id, tracks.clone())),
                );
            }
            list = list.push(separator(c)).push(
                button(
                    row![
                        container(icon::<Message>(Icon::Plus, c.accent, 16.0)).width(22),
                        label_medium("New playlist".to_string(), 13.5, c.accent),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([8.0, 10.0])
                .style(theme::ghost_button(c))
                .on_press(Message::NewPlaylist),
            );
            DialogSpec {
                title: "Add to playlist".to_string(),
                body: container(
                    iced::widget::scrollable(container(list).width(Length::Fill).padding([0.0, 4.0]))
                        .direction(iced::widget::scrollable::Direction::Vertical(
                            iced::widget::scrollable::Scrollbar::new().width(6.0),
                        ))
                        .style(theme::scroll_style(c)),
                )
                .max_height(240.0)
                .width(Length::Fixed(380.0))
                .into(),
                confirm: None,
                input: false,
                danger: false,
            }
        }
        Modal::ConfirmDeletePlaylist { id } => {
            let name = app.library.playlist(*id).map(|p| p.name.clone()).unwrap_or_default();
            DialogSpec {
                title: "Delete playlist?".to_string(),
                body: label(
                    format!("“{name}” will be removed. Your songs stay in the library."),
                    TEXT_BASE,
                    TextWeight::Soft,
                    c,
                ),
                confirm: Some(("Delete".to_string(), Message::ConfirmDeletePlaylist(*id))),
                input: false,
                danger: true,
            }
        }
        Modal::ConfirmRemoveFolder { index } => {
            let folder = app.settings.folders.get(*index).map(|p| p.display().to_string()).unwrap_or_default();
            DialogSpec {
                title: "Remove folder?".to_string(),
                body: label(
                    format!("Songs from {folder} will disappear from your library. Files on disk are not touched."),
                    TEXT_BASE,
                    TextWeight::Soft,
                    c,
                ),
                confirm: Some(("Remove".to_string(), Message::ConfirmRemoveFolder(*index))),
                input: false,
                danger: true,
            }
        }
    };

    let mut card = column![label_semibold(spec.title, 20.0, c.text)].spacing(16).width(Length::Fill);
    card = card.push(spec.body);
    if spec.input {
        card = card.push(
            text_input("Name", &app.modal_input)
                .id("modal-input")
                .on_input(Message::ModalInput)
                .on_submit(Message::ModalSubmit)
                .padding([10.0, 12.0])
                .size(14.0)
                .style(theme::plain_input(c)),
        );
        if let Some(error) = &app.modal_error {
            card = card.push(label(error.clone(), 12.5, TextWeight::Normal, c));
        }
    }
    let mut buttons = row![].spacing(10).align_y(Alignment::Center);
    buttons = buttons.push(tonal_button(None, "Cancel".to_string(), Message::CloseModal, c));
    if let Some((text, message)) = spec.confirm {
        buttons = buttons.push(accent_button(if spec.danger { Icon::Trash } else { Icon::Check }, text, message, c));
    }
    card = card.push(container(buttons).width(Length::Fill).align_x(iced::alignment::Horizontal::Right));

    let card = container(card).width(Length::Fixed(440.0)).padding(28).style(move |_| theme::floating_panel(c));
    let backdrop = container(card)
        .center_x(Length::Fill).center_y(Length::Fill)
        .style(move |_| container::Style {
            text_color: Some(c.text),
            background: Some(iced::Background::Color(c.overlay)),
            border: iced::Border::default(),
            shadow: iced::Shadow::default(),
            snap: false,
        });
    iced::widget::mouse_area(backdrop).on_press(Message::CloseModal).into()
}

fn toasts(app: &App) -> Element<'static, Message> {
    let c = app.colors;
    let mut list = column![].spacing(8);
    for toast in &app.toasts {
        let (glyph, color) = match toast.kind {
            ToastKind::Info => (Icon::Info, c.accent),
            ToastKind::Success => (Icon::Check, c.accent),
            ToastKind::Error => (Icon::Alert, c.danger),
        };
        let id = toast.id;
        list = list.push(
            container(
                row![
                    icon::<Message>(glyph, color, 16.0),
                    container(ellipsize(toast.text.clone(), 13.0, c.text)).max_width(360),
                    button(container(icon::<Message>(Icon::X, c.text_mute, 13.0)).center_x(Length::Fill).center_y(Length::Fill))
                        .width(24)
                        .height(24)
                        .padding(0)
                        .style(theme::ghost_button(c))
                        .on_press(Message::DismissToast(id)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(pad4(10.0, 10.0, 10.0, 14.0))
            .style(move |_| theme::floating_panel(c)),
        );
    }
    container(container(list).width(Length::Shrink))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(pad4(0.0, 20.0, 108.0, 20.0))
        .into()
}

fn eq_layer(app: &App) -> Element<'static, Message> {
    container(super::eq::panel(app))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(pad4(0.0, 20.0, 108.0, 20.0))
        .into()
}
