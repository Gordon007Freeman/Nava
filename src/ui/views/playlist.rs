//! Playlists: index, detail view and the queue side panel.

use iced::widget::{button, column, container, mouse_area, row};
use iced::{Alignment, Element, Length};

use crate::library::model::{Playlist, PlaylistId, Track, TrackId, format_duration_long};

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, Colors, TEXT_BASE, TEXT_SM, TextWeight};
use super::super::widgets::{accent_button, ellipsize, empty_state, label, label_medium, label_semibold, tonal_button, count};
use super::super::{App, ContextMenu, Message, Route};
use super::shared::{self, Ctx, grid_rows, page_header, track_list};
use super::{sort_button, total_duration};

/// A grid cell for a playlist (cover mosaic or note icon).
fn playlist_card<'a>(app: &'a App, ctx: &Ctx<'a>, playlist: &Playlist, size: f32, c: Colors) -> Element<'a, Message> {
    let tracks: Vec<&Track> = playlist.track_ids.iter().filter_map(|id| app.library.track(*id)).collect();
    let total = tracks.iter().map(|t| t.duration).sum::<f64>();
    let art = tracks.first().and_then(|t| ctx.thumb_for(t));
    let key = playlist.id;
    let cover: Element<Message> = match art {
        Some(handle) => shared::cover::<Message>(Some(&handle), size, theme::RADIUS_MD, c),
        None => container(icon::<Message>(Icon::Playlists, c.text_mute, size * 0.3))
            .center_x(size).center_y(size)
            .style(move |_| theme::card(c))
            .into(),
    };
    column![
        mouse_area(cover)
            .on_enter(Message::HoverPlaylist(Some(key)))
            .on_exit(Message::HoverPlaylist(None))
            .on_press(Message::Navigate(Route::Playlist(playlist.id)))
            .on_right_press(Message::OpenContextMenu(ContextMenu::Playlist { id: playlist.id }))
            .interaction(iced::mouse::Interaction::Pointer),
        container(label_semibold(playlist.name.clone(), 14.0, c.text)).padding(pad4(10.0, 2.0, 0.0, 2.0)).width(Length::Fill),
        container(label(format!("{} songs · {}", tracks.len(), format_duration_long(total)), 12.5, TextWeight::Soft, c)).padding(pad4(2.0, 2.0, 0.0, 2.0)).width(Length::Fill),
    ]
    .width(size)
    .spacing(2)
    .into()
}

pub fn index<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let mut actions = vec![accent_button(Icon::Plus, "New playlist".to_string(), Message::NewPlaylist, c)];
    let header = page_header("Playlists".to_string(), Some(count(app.library.playlists.len(), "playlist")), std::mem::take(&mut actions), c);
    if app.library.playlists.is_empty() {
        return column![header, empty_state(Icon::Playlists, "No playlists yet".to_string(), "Create one and fill it with songs you love.".to_string(), Some(accent_button(Icon::Plus, "New playlist".to_string(), Message::NewPlaylist, c)), c)].into();
    }
    let card = 160.0;
    let gap = 20.0;
    let columns = (((ctx.width + gap) / (card + gap)).floor() as usize).clamp(2, 8);
    let items: Vec<Element<'_, Message>> = app
        .library
        .playlists
        .iter()
        .map(|playlist| playlist_card(app, ctx, playlist, card, c))
        .collect();
    let grid = grid_rows(items, columns, gap, card);
    column![header, grid].into()
}

pub fn detail<'a>(app: &'a App, ctx: &Ctx<'a>, id: PlaylistId) -> Element<'a, Message> {
    let c = ctx.colors;
    let Some(playlist) = app.library.playlist(id) else {
        return empty_state(Icon::Alert, "Playlist not found".to_string(), String::new(), None, c);
    };
    let playlist = playlist.clone();
    let tracks: Vec<&Track> = playlist.track_ids.iter().filter_map(|id| app.library.track(*id)).collect();
    let total = total_duration(&tracks);
    let art = tracks.first().and_then(|t| ctx.thumb_for(t));

    let ids = playlist.track_ids.clone();
    let mut actions = vec![
        accent_button(Icon::Play, "Play".to_string(), Message::PlayContext(ids.clone(), 0, false), c),
        tonal_button(Some(Icon::Shuffle), "Shuffle".to_string(), Message::PlayContext(ids.clone(), 0, true), c),
        tonal_button(Some(Icon::ListEnd), "Add to queue".to_string(), Message::Enqueue(ids.clone()), c),
        tonal_button(Some(Icon::Pencil), "Rename".to_string(), Message::RenamePlaylist(id), c),
    ];
    actions.push(sort_button(app.sort, c));

    let header = row![
        container(shared::cover::<Message>(art.as_ref(), 180.0, theme::RADIUS_LG, c)).width(180).height(180),
        column![
            label("Playlist".to_string(), TEXT_SM, TextWeight::Mute, c),
            label_semibold(playlist.name.clone(), 32.0, c.text),
            label(
                format!("{} songs · {}", tracks.len(), format_duration_long(total)),
                TEXT_BASE,
                TextWeight::Soft,
                c,
            ),
            container(row(actions).spacing(10)).padding(pad4(20.0, 0.0, 0.0, 0.0)),
        ]
        .spacing(6)
        .width(Length::Fill),
    ]
    .spacing(28)
    .align_y(Alignment::End);

    if tracks.is_empty() {
        return column![container(header).padding(pad4(0.0, 0.0, 28.0, 0.0)), empty_state(Icon::ListPlus, "This playlist is empty".to_string(), "Right-click any song and choose “Add to playlist”.".to_string(), None, c)].into();
    }

    let list_id = Route::Playlist(id).list_id();
    let mut sorted = tracks;
    if app.sort != crate::library::model::SortBy::Default {
        sorted = app.library.sorted_tracks(&ids, app.sort);
    }
    column![
        container(header).padding(pad4(0.0, 0.0, 28.0, 0.0)),
        track_list(
            ctx,
            list_id,
            &sorted,
            true,
            Some(std::rc::Rc::new(move |track: TrackId| Message::RemoveFromPlaylist(id, track))),
        ),
        container(label("Right-click a track to move it, remove it or add it to another playlist.".to_string(), TEXT_SM, TextWeight::Mute, c)).padding([12.0, 4.0]),
    ]
    .into()
}

/// Right-hand panel listing what plays next.
pub fn queue_panel(app: &App) -> Element<'static, Message> {
    let c = app.colors;
    let current = app.player.current.unwrap_or(0);
    let queue = app.player.queue.clone();
    let upcoming: Vec<(usize, TrackId)> = queue.iter().enumerate().skip(current + 1).map(|(i, t)| (i, *t)).collect();
    let now_playing = app.current_track().map(|t| (t.title.clone(), t.artist.clone()));

    let title_row = row![
        label_semibold("Up next".to_string(), 16.0, c.text),
        iced::widget::space::horizontal(),
        label(format!("{} tracks", upcoming.len()), 12.5, TextWeight::Soft, c),
        button(label("Clear".to_string(), 12.5, TextWeight::Soft, c))
            .padding([4.0, 8.0])
            .style(theme::ghost_button(c))
            .on_press(Message::ClearQueue),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut list = column![].spacing(2);
    if let Some((title, artist)) = now_playing {
        list = list.push(
            container(row![
                container(icon::<Message>(Icon::AudioLines, c.accent, 16.0)).width(28),
                column![
                    label_medium(title, 13.5, c.accent),
                    ellipsize(artist, 12.0, c.text_mute),
                ]
                .spacing(1)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([6.0, 8.0]))
            .style(move |_| container::Style {
                text_color: None,
                background: Some(iced::Background::Color(c.accent_soft)),
                border: iced::border::rounded(8.0),
                shadow: iced::Shadow::default(),
                snap: false,
            }),
        );
    }
    for &(index, id) in &upcoming {
        let Some(track) = app.library.track(id) else { continue };
        list = list.push(queue_row(index, track, c));
    }

    let body: Element<'static, Message> = if upcoming.is_empty() {
        empty_state(Icon::ListEnd, "Nothing queued".to_string(), "Right-click a song and choose “Add to queue”.".to_string(), None, c)
    } else {
        iced::widget::scrollable(container(list).width(Length::Fill)).style(theme::scroll_style(c)).into()
    };

    let panel = column![
        container(row![
            label_semibold("Queue".to_string(), 20.0, c.text),
            iced::widget::space::horizontal(),
            button(container(icon::<Message>(Icon::X, c.text_soft, 18.0)).center_x(Length::Fill).center_y(Length::Fill))
                .width(32)
                .height(32)
                .padding(0)
                .style(theme::ghost_button(c))
                .on_press(Message::ToggleQueuePanel),
        ])
        .padding(pad4(16.0, 16.0, 12.0, 20.0))
        .align_y(Alignment::Center),
        container(title_row).padding(pad4(0.0, 16.0, 10.0, 20.0)),
        container(body).height(Length::Fill).padding(pad4(0.0, 12.0, 12.0, 12.0)),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    container(panel)
        .width(Length::Fixed(340.0))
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

fn queue_row(index: usize, track: &Track, c: Colors) -> Element<'static, Message> {
    let id = track.id;
    let row = row![
        container(label_medium(track.title.clone(), 13.5, c.text)).width(Length::Fill).clip(true),
        container(label_medium(track.artist.clone(), 12.0, c.text_mute)).width(Length::Fixed(100.0)).clip(true),
        button(container(icon::<Message>(Icon::X, c.text_mute, 14.0)).center_x(Length::Fill).center_y(Length::Fill))
            .width(26)
            .height(26)
            .padding(0)
            .style(theme::ghost_button(c))
            .on_press(Message::QueueRemove(index)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding([5.0, 8.0]);

    mouse_area(container(row).width(Length::Fill))
        .on_press(Message::JumpTo(index))
        .on_right_press(Message::OpenContextMenu(ContextMenu::QueueItem { index }))
        .on_enter(Message::Track(super::super::TrackAction::Hover(Some(id))))
        .on_exit(Message::Track(super::super::TrackAction::Unhover(id)))
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}
