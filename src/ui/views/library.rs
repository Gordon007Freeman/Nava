//! Library browsing: home, songs, albums, artists, genres, years, favorites and
//! search.

use iced::widget::{button, column, container, mouse_area, row};
use iced::{Alignment, Element, Length};

use crate::library::model::{Album, Artist, SortBy, Track, TrackId};

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, Colors, TEXT_BASE, TEXT_MD, TEXT_SM, TextWeight, pad_xy};
use super::super::widgets::{count, ellipsize, empty_state, label, label_medium, label_semibold, thousands, tonal_button};
use super::super::{App, ContextMenu, Message, Route};
use super::shared::{self, Ctx, album_card, album_shelf, artist_card, grid_rows, page_header, stat_tile, track_list};
use super::{play_buttons, sort_button, total_duration};

fn greeting() -> &'static str {
    let hour = chrono_hour();
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

fn chrono_hour() -> u32 {
    use chrono::Timelike;
    chrono::Local::now().hour()
}

/// Albums of a set of tracks, in order of first appearance.
fn albums_for_tracks<'a>(app: &'a App, ids: &[TrackId]) -> Vec<&'a Album> {
    let mut keys: Vec<String> = Vec::new();
    for id in ids {
        if let Some(track) = app.library.track(*id) {
            let key = track.album_key();
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys.iter().filter_map(|k| app.library.indexes.album_by_key.get(k).map(|&i| &app.library.indexes.albums[i])).collect()
}

fn shelf<'a>(app: &'a App, ctx: &Ctx<'a>, title: String, albums: Vec<&Album>, list_id: u64) -> Element<'a, Message> {
    let cards: Vec<Element<'_, Message>> = albums
        .iter()
        .map(|album| {
            let art = ctx.cover_for_album(album);
            album_card(
                album,
                art,
                168.0,
                app.hovered_album.as_deref() == Some(album.key.as_str()),
                Message::Navigate(Route::Album(album.key.clone())),
                Message::ContextPlayAlbum(album.key.clone(), false),
                ctx.colors,
            )
        })
        .collect();
    let _ = list_id;
    column![
        container(row![
            label_semibold(title, 20.0, ctx.colors.text),
            iced::widget::space::horizontal(),
        ])
        .padding(pad4(0.0, 0.0, 14.0, 0.0)),
        album_shelf(cards, 168.0),
    ]
    .spacing(0)
    .into()
}

fn album_grid<'a>(app: &'a App, ctx: &Ctx<'a>, albums: &[&'a Album], width: f32) -> Element<'a, Message> {
    let card = 160.0;
    let gap = 20.0;
    let columns = (((width + gap) / (card + gap)).floor() as usize).clamp(2, 8);
    let items: Vec<Element<'a, Message>> = albums
        .iter()
        .map(|album| {
            let art = ctx.cover_for_album(album);
            album_card(
                album,
                art,
                card,
                app.hovered_album.as_deref() == Some(album.key.as_str()),
                Message::Navigate(Route::Album(album.key.clone())),
                Message::ContextPlayAlbum(album.key.clone(), false),
                ctx.colors,
            )
        })
        .collect();
    grid_rows(items, columns, gap, card)
}

pub fn home<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    if app.library.is_empty() {
        return empty_state(
            Icon::Disc,
            "Your library is empty".to_string(),
            "Add a folder with music in Settings to get started.".to_string(),
            Some(tonal_button(Some(Icon::FolderPlus), "Add folder".to_string(), Message::Navigate(Route::Settings), c)),
            c,
        );
    }

    let hours = app.library.total_duration() / 3600.0;
    let stats = row![
        stat_tile(thousands(app.library.len()), "tracks".to_string(), c),
        stat_tile(thousands(app.library.indexes.albums.len()), "albums".to_string(), c),
        stat_tile(thousands(app.library.indexes.artists.len()), "artists".to_string(), c),
        stat_tile(if hours >= 1.0 { format!("{hours:.0} h") } else { format!("{:.0} min", hours * 60.0) }, "of music".to_string(), c),
    ]
    .spacing(12);

    let recent_albums = albums_for_tracks(app, &app.library.recently_played(40));
    let recent_albums: Vec<&Album> = recent_albums.into_iter().take(12).collect();
    let added: Vec<&Album> = app
        .library
        .recently_added_albums(16)
        .into_iter()
        .filter_map(|key| app.library.indexes.album_by_key.get(&key).map(|&i| &app.library.indexes.albums[i]))
        .collect();

    let loved = app.library.loved_ids();
    let loved_tracks: Vec<&Track> = app.library.sorted_tracks(&loved, SortBy::DateAdded);
    let loved_tracks: Vec<&Track> = loved_tracks.into_iter().take(5).collect();
    let most: Vec<&Track> = app
        .library
        .most_played(5)
        .iter()
        .filter_map(|id| app.library.track(*id))
        .collect();

    let mut content = column![].spacing(32);
    content = content.push(container(row![
        column![
            label_semibold(greeting().to_string(), 32.0, c.text),
            label(
                format!("{} tracks · {} of music", thousands(app.library.len()), if hours >= 1.0 { format!("{hours:.0} hours") } else { format!("{:.0} minutes", hours * 60.0) }),
                TEXT_BASE,
                TextWeight::Soft,
                c,
            ),
        ]
        .spacing(4),
        iced::widget::space::horizontal(),
    ])
    .padding(pad4(0.0, 0.0, 8.0, 0.0)));

    if !recent_albums.is_empty() {
        content = content.push(shelf(app, ctx, "Jump back in".to_string(), recent_albums, 1));
    }
    if !added.is_empty() {
        content = content.push(shelf(app, ctx, "Recently added".to_string(), added, 2));
    }

    let two = row![].spacing(28).width(Length::Fill);
    let mut two = two;
    if !loved_tracks.is_empty() {
        let ids: Vec<TrackId> = loved_tracks.iter().map(|t| t.id).collect();
        two = two.push(
            container(column![
                container(row![
                    label_semibold("Your favorites".to_string(), 20.0, c.text),
                    iced::widget::space::horizontal(),
                    button(label("See all".to_string(), 12.5, TextWeight::Soft, c))
                        .padding([4.0, 8.0])
                        .style(theme::ghost_button(c))
                        .on_press(Message::Navigate(Route::Favorites)),
                ])
                .padding(pad4(0.0, 0.0, 10.0, 0.0)),
                mini_list(ctx, &loved_tracks, &ids),
            ])
            .width(Length::FillPortion(50))
            .padding(pad_xy(18.0, 16.0))
            .style(move |_| theme::card(c)),
        );
    }
    if !most.is_empty() {
        let ids: Vec<TrackId> = most.iter().map(|t| t.id).collect();
        two = two.push(
            container(column![
                container(row![
                    label_semibold("Most played".to_string(), 20.0, c.text),
                    iced::widget::space::horizontal(),
                    button(label("Recent".to_string(), 12.5, TextWeight::Soft, c))
                        .padding([4.0, 8.0])
                        .style(theme::ghost_button(c))
                        .on_press(Message::Navigate(Route::Recent)),
                ])
                .padding(pad4(0.0, 0.0, 10.0, 0.0)),
                mini_list(ctx, &most, &ids),
            ])
            .width(Length::FillPortion(50))
            .padding(pad_xy(18.0, 16.0))
            .style(move |_| theme::card(c)),
        );
    }
    if loved_tracks.is_empty() && most.is_empty() {
        content = content.push(stats);
    } else {
        content = content.push(two).push(stats);
    }

    content.width(Length::Fill).into()
}

/// Compact five-row list used on the home page.
fn mini_list<'a>(ctx: &Ctx<'a>, tracks: &[&'a Track], order: &[TrackId]) -> Element<'a, Message> {
    let c = ctx.colors;
    let mut list = column![].spacing(2);
    for (index, track) in tracks.iter().enumerate() {
        let is_current = ctx.is_current(track.id);
        let art = ctx.thumb_for(track);
        let row = row![
            container(shared::cover::<Message>(art.as_ref(), 36.0, 6.0, c)).width(36),
            column![
                label_medium(track.title.clone(), 13.5, if is_current { c.accent } else { c.text }),
                ellipsize(track.artist.clone(), 12.0, c.text_mute),
            ]
            .spacing(1)
            .width(Length::Fill),
            label(crate::library::model::format_duration(track.duration), 12.0, TextWeight::Mute, c),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([5.0, 6.0]);

        let id = track.id;
        list = list.push(
            mouse_area(container(row).width(Length::Fill).style(move |_| hover_style(is_current, c)))
                .on_press(Message::PlayContext(order.to_vec(), index, false))
                .on_right_press(Message::OpenContextMenu(ContextMenu::Track { id }))
                .on_enter(Message::Track(super::super::TrackAction::Hover(Some(id))))
                .on_exit(Message::Track(super::super::TrackAction::Unhover(id)))
                .interaction(iced::mouse::Interaction::Pointer),
        );
    }
    list.into()
}

fn hover_style(is_current: bool, c: Colors) -> container::Style {
    container::Style {
        text_color: None,
        background: if is_current { Some(iced::Background::Color(c.accent_soft)) } else { None },
        border: iced::border::rounded(8.0),
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

pub fn songs<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    if app.library.is_empty() {
        return empty_state(Icon::Songs, "No songs yet".to_string(), "Add a music folder to fill your library.".to_string(), None, c);
    }
    let ids = app.library.all_track_ids();
    let tracks = app.library.sorted_tracks(&ids, app.sort);
    let count = tracks.len();
    let total = total_duration(&tracks);
    let list_id = Route::Songs.list_id();

    let mut actions = play_buttons(ids.clone(), c);
    actions.push(sort_button(app.sort, c));

    column![
        page_header(
            "Songs".to_string(),
            Some(format!("{count} songs · {}", crate::library::model::format_duration_long(total))),
            actions,
            c,
        ),
        track_list(ctx, list_id, &tracks, true, None),
    ]
    .into()
}

pub fn albums<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let list: Vec<&Album> = app.library.indexes.albums.iter().collect();
    if list.is_empty() {
        return empty_state(Icon::Albums, "No albums yet".to_string(), "Albums appear once your library has music.".to_string(), None, c);
    }
    column![
        page_header("Albums".to_string(), Some(count(list.len(), "album")), vec![], c),
        album_grid(app, ctx, &list, ctx.width),
    ]
    .into()
}

fn album_action_row(album: &Album, c: Colors) -> Vec<Element<'static, Message>> {
    let ids = album.track_ids.clone();
    let mut actions = play_buttons(ids.clone(), c);
    actions.push(tonal_button(Some(Icon::ListEnd), "Add to queue".to_string(), Message::Enqueue(ids), c));
    actions
}

pub fn album_detail<'a>(app: &'a App, ctx: &Ctx<'a>, key: &str) -> Element<'a, Message> {
    let c = ctx.colors;
    let Some(index) = app.library.indexes.album_by_key.get(key) else {
        return empty_state(Icon::Alert, "Album not found".to_string(), "It may have been removed from your library.".to_string(), None, c);
    };
    let album = &app.library.indexes.albums[*index];
    let tracks: Vec<&Track> = album.track_ids.iter().filter_map(|id| app.library.track(*id)).collect();
    let art = ctx.cover_for_album(album);
    let total = total_duration(&tracks);
    let artist_name = album.artist.clone();
    let artist_key = artist_name.clone();

    let meta = row![
        label(album.year.map(|y| y.to_string()).unwrap_or_else(|| "—".to_string()), TEXT_BASE, TextWeight::Soft, c),
        label("·".to_string(), TEXT_BASE, TextWeight::Mute, c),
        label(format!("{} songs", tracks.len()), TEXT_BASE, TextWeight::Soft, c),
        label("·".to_string(), TEXT_BASE, TextWeight::Mute, c),
        label(format!("{} minutes", (total / 60.0).round() as u32), TEXT_BASE, TextWeight::Soft, c),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let artist_link = button(label_medium(artist_name, TEXT_MD, c.text_soft))
        .padding(0)
        .style(theme::ghost_button(c))
        .on_press(Message::Navigate(Route::Artist(artist_key)));

    let header = row![
        container(shared::cover::<Message>(art.as_ref(), 200.0, theme::RADIUS_LG, c)).width(200).height(200),
        column![
            label_semibold(album.title.clone(), 32.0, c.text),
            container(artist_link).padding(pad4(4.0, 0.0, 10.0, 0.0)),
            meta,
            container(row(album_action_row(album, c)).spacing(10)).padding(pad4(20.0, 0.0, 0.0, 0.0)),
        ]
        .spacing(6)
        .width(Length::Fill),
    ]
    .spacing(28)
    .align_y(Alignment::End);

    let list_id = Route::Album(key.to_string()).list_id();
    column![container(header).padding(pad4(0.0, 0.0, 28.0, 0.0)), track_list(ctx, list_id, &tracks, false, None)].into()
}

pub fn artists<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let artists: Vec<&Artist> = app.library.indexes.artists.iter().collect();
    if artists.is_empty() {
        return empty_state(Icon::Artists, "No artists yet".to_string(), "Artists appear once your library has music.".to_string(), None, c);
    }
    let card = 140.0;
    let gap = 20.0;
    let columns = (((ctx.width + gap) / (card + gap)).floor() as usize).clamp(3, 8);
    let items: Vec<Element<'_, Message>> = artists
        .iter()
        .map(|artist| {
            let art = app.library.track(artist.art_track).and_then(|t| ctx.thumb_for(t));
            artist_card(
                art,
                artist.name.clone(),
                card,
                Message::Navigate(Route::Artist(artist.name.clone())),
                c,
            )
        })
        .collect();
    let grid = grid_rows(items, columns, gap, card);
    column![page_header("Artists".to_string(), Some(count(artists.len(), "artist")), vec![], c), grid].into()
}

pub fn artist_detail<'a>(app: &'a App, ctx: &Ctx<'a>, name: &str) -> Element<'a, Message> {
    let c = ctx.colors;
    let Some(artist) = app.library.indexes.artists.iter().find(|a| a.name == name) else {
        return empty_state(Icon::Alert, "Artist not found".to_string(), String::new(), None, c);
    };
    let albums: Vec<&Album> = artist
        .album_keys
        .iter()
        .filter_map(|k| app.library.indexes.album_by_key.get(k).map(|&i| &app.library.indexes.albums[i]))
        .collect();
    let tracks: Vec<&Track> = artist.track_ids.iter().filter_map(|id| app.library.track(*id)).collect();
    let mut sorted = tracks.clone();
    sorted.sort_by_key(|t| std::cmp::Reverse(t.play_count));
    let popular: Vec<&Track> = sorted.iter().take(5).cloned().collect();
    let art = app.library.track(artist.art_track).and_then(|t| ctx.thumb_for(t));
    let total = total_duration(&tracks);
    let ids = artist.track_ids.clone();

    let mut actions = play_buttons(ids.clone(), c);
    actions.push(tonal_button(Some(Icon::ListEnd), "Add to queue".to_string(), Message::Enqueue(ids), c));

    let header = row![
        container(shared::cover::<Message>(art.as_ref(), 180.0, 90.0, c)).width(180).height(180),
        column![
            label("Artist".to_string(), TEXT_SM, TextWeight::Mute, c),
            label_semibold(artist.name.clone(), 36.0, c.text),
            label(
                format!(
                    "{} · {} · {}",
                    count(albums.len(), "album"),
                    count(tracks.len(), "song"),
                    crate::library::model::format_duration_long(total)
                ),
                TEXT_BASE,
                TextWeight::Soft,
                c,
            ),
            container(row(actions).spacing(10)).padding(pad4(18.0, 0.0, 0.0, 0.0)),
        ]
        .spacing(6)
        .width(Length::Fill),
    ]
    .spacing(28)
    .align_y(Alignment::End);

    let mut content = column![container(header).padding(pad4(0.0, 0.0, 28.0, 0.0))].spacing(28);
    if !popular.is_empty() {
        let pop_ids: Vec<TrackId> = popular.iter().map(|t| t.id).collect();
        content = content.push(label_semibold("Popular".to_string(), 20.0, c.text)).push(mini_list(ctx, &popular, &pop_ids));
    }
    if !albums.is_empty() {
        content = content.push(shelf(app, ctx, "Albums".to_string(), albums, 3));
    }
    let list_id = Route::Artist(name.to_string()).list_id();
    content
        .push(label_semibold("All songs".to_string(), 20.0, c.text))
        .push(track_list(ctx, list_id, &tracks, true, None))
        .into()
}

fn group_grid<'a, Item>(
    items: &'a [Item],
    label_of: impl Fn(&Item) -> String,
    count_of: impl Fn(&Item) -> usize,
    on_open: impl Fn(&Item) -> Message + Copy,
    c: Colors,
) -> Element<'a, Message> {
    let cells: Vec<Element<'a, Message>> = items
        .iter()
        .map(|item| {
            let name = label_of(item);
            let count = count_of(item);
            let content = row![
                container(icon::<Message>(Icon::Music, c.text_mute, 18.0))
                    .width(40.0)
                    .height(40.0)
                    .center_x(40.0)
                    .center_y(40.0)
                    .style(move |_| tile_style(c)),
                column![label_medium(name, 14.5, c.text), label(format!("{count} songs"), 12.5, TextWeight::Soft, c)]
                    .spacing(2)
                    .width(Length::Fill),
                icon::<Message>(Icon::ChevronRight, c.text_mute, 16.0),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding([10.0, 12.0]);
            button(content)
                .width(Length::Fill)
                .style(theme::ghost_button(c))
                .on_press(on_open(item))
                .into()
        })
        .collect();
    // Two columns; each cell takes half of the width.
    let gap = 10.0;
    let mut rows = column![].spacing(6);
    let mut cells = cells.into_iter();
    loop {
        let Some(first) = cells.next() else { break };
        let second = cells.next();
        let mut row = row![].spacing(gap);
        row = row.push(container(first).width(Length::FillPortion(1)));
        row = match second {
            Some(cell) => row.push(container(cell).width(Length::FillPortion(1))),
            None => row.push(iced::widget::space::horizontal().width(Length::FillPortion(1))),
        };
        rows = rows.push(row);
    }
    rows.width(Length::Fill).into()
}

fn tile_style(c: Colors) -> container::Style {
    container::Style {
        text_color: None,
        background: Some(iced::Background::Color(c.surface_hover)),
        border: iced::border::rounded(10.0),
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

pub fn genres<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let genres = &app.library.indexes.genres;
    if genres.is_empty() {
        return empty_state(Icon::Genres, "No genres yet".to_string(), "Genres come from your files' tags.".to_string(), None, c);
    }
    let total: usize = genres.iter().map(|g| g.track_ids.len()).sum();
    column![
        page_header("Genres".to_string(), Some(format!("{} · {}", count(genres.len(), "genre"), count(total, "song"))), vec![], c),
        group_grid(
            genres,
            |g| g.name.clone(),
            |g| g.track_ids.len(),
            |g: &crate::library::model::Genre| Message::Navigate(Route::Genre(g.name.clone())),
            c,
        ),
    ]
    .into()
}

pub fn genre_detail<'a>(app: &'a App, ctx: &Ctx<'a>, name: &str) -> Element<'a, Message> {
    let c = ctx.colors;
    let Some(genre) = app.library.indexes.genres.iter().find(|g| g.name == name) else {
        return empty_state(Icon::Alert, "Genre not found".to_string(), String::new(), None, c);
    };
    let ids = genre.track_ids.clone();
    let tracks = app.library.sorted_tracks(&ids, app.sort);
    let total = total_duration(&tracks);
    let mut actions = play_buttons(ids, c);
    actions.push(sort_button(app.sort, c));
    column![
        page_header(genre.name.clone(), Some(format!("{} songs · {}", tracks.len(), crate::library::model::format_duration_long(total))), actions, c),
        track_list(ctx, Route::Genre(name.to_string()).list_id(), &tracks, true, None),
    ]
    .into()
}

pub fn years<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let years = &app.library.indexes.years;
    if years.is_empty() {
        return empty_state(Icon::Years, "No years yet".to_string(), "Release years come from your files' tags.".to_string(), None, c);
    }
    column![
        page_header("Years".to_string(), Some(count(years.len(), "year")), vec![], c),
        group_grid(
            years,
            |y| y.year.to_string(),
            |y| y.track_ids.len(),
            |y: &crate::library::model::Year| Message::Navigate(Route::Year(y.year)),
            c,
        ),
    ]
    .into()
}

pub fn year_detail<'a>(app: &'a App, ctx: &Ctx<'a>, year: u16) -> Element<'a, Message> {
    let c = ctx.colors;
    let Some(group) = app.library.indexes.years.iter().find(|y| y.year == year) else {
        return empty_state(Icon::Alert, "Nothing from that year".to_string(), String::new(), None, c);
    };
    let ids = group.track_ids.clone();
    let tracks = app.library.sorted_tracks(&ids, app.sort);
    let total = total_duration(&tracks);
    let mut actions = play_buttons(ids, c);
    actions.push(sort_button(app.sort, c));
    column![
        page_header(year.to_string(), Some(format!("{} songs · {}", tracks.len(), crate::library::model::format_duration_long(total))), actions, c),
        track_list(ctx, Route::Year(year).list_id(), &tracks, true, None),
    ]
    .into()
}

pub fn favorites<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let ids = app.library.loved_ids();
    if ids.is_empty() {
        return empty_state(
            Icon::Heart,
            "Nothing here yet".to_string(),
            "Tap the heart on any song to keep it close.".to_string(),
            None,
            c,
        );
    }
    let tracks = app.library.sorted_tracks(&ids, app.sort);
    let total = total_duration(&tracks);
    let mut actions = play_buttons(ids, c);
    actions.push(sort_button(app.sort, c));
    column![
        page_header("Favorites".to_string(), Some(format!("{} songs · {}", tracks.len(), crate::library::model::format_duration_long(total))), actions, c),
        track_list(ctx, Route::Favorites.list_id(), &tracks, true, None),
    ]
    .into()
}

pub fn recent<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let ids = app.library.recently_played(200);
    if ids.is_empty() {
        return empty_state(
            Icon::History,
            "No listening history".to_string(),
            "Songs you play will show up here.".to_string(),
            None,
            c,
        );
    }
    let tracks: Vec<&Track> = ids.iter().filter_map(|id| app.library.track(*id)).collect();
    let total = total_duration(&tracks);
    let actions = play_buttons(ids.clone(), c);
    column![
        page_header("Recently played".to_string(), Some(format!("{} songs · {}", tracks.len(), crate::library::model::format_duration_long(total))), actions, c),
        track_list(ctx, Route::Recent.list_id(), &tracks, true, None),
    ]
    .into()
}

pub fn search_results<'a>(app: &'a App, ctx: &Ctx<'a>) -> Element<'a, Message> {
    let c = ctx.colors;
    let query = app.search.trim();
    let results = app.library.search(query);
    if results.tracks.is_empty() && results.albums.is_empty() && results.artists.is_empty() {
        return empty_state(
            Icon::Search,
            format!("No results for “{query}”"),
            "Try a song, album, artist or genre.".to_string(),
            None,
            c,
        );
    }

    let tracks: Vec<&Track> = results
        .tracks
        .iter()
        .filter_map(|id| app.library.track(*id))
        .take(80)
        .collect();
    let album_refs: Vec<&Album> = results
        .albums
        .iter()
        .filter_map(|title| app.library.indexes.albums.iter().find(|a| a.title == *title))
        .collect();
    let artist_refs: Vec<&Artist> = results
        .artists
        .iter()
        .filter_map(|name| app.library.indexes.artists.iter().find(|a| a.name == *name))
        .collect();

    let mut content = column![].spacing(28);
    if !artist_refs.is_empty() {
        let cards: Vec<Element<'_, Message>> = artist_refs
            .iter()
            .map(|artist| {
                let art = app.library.track(artist.art_track).and_then(|t| ctx.thumb_for(t));
                artist_card(art, artist.name.clone(), 120.0, Message::Navigate(Route::Artist(artist.name.clone())), c)
            })
            .collect();
        content = content
            .push(label_semibold("Artists".to_string(), 20.0, c.text))
            .push(album_shelf(cards, 120.0));
    }
    if !album_refs.is_empty() {
        content = content.push(shelf(app, ctx, "Albums".to_string(), album_refs, 4));
    }
    if !tracks.is_empty() {
        content = content.push(label_semibold("Songs".to_string(), 20.0, c.text)).push(track_list(ctx, 77, &tracks, true, None));
    }
    content.width(Length::Fill).into()
}
