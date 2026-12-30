//! Components shared between library views: track lists, album cards and page
//! headers.

use std::collections::{HashMap, HashSet};

use iced::widget::{button, column, container, mouse_area, row, sensor, space};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::library::model::{format_duration, Album, SortBy, Track, TrackId};
use crate::library::Library;

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, Colors, ROW_HEIGHT, TEXT_BASE, TEXT_MD, TEXT_SM, TextWeight, pad_xy};
use super::super::widgets::{clickable_row, ellipsize, label, label_medium, label_semibold};
pub use super::super::widgets::cover;
use super::super::{Message, Player, Route, TrackAction};

/// Number of rows per virtualised block.
pub const BLOCK_ROWS: usize = 40;

/// Data the views need to render. Built once per frame by the application.
pub struct Ctx<'a> {
    pub library: &'a Library,
    pub player: &'a Player,
    pub colors: Colors,
    pub thumbs: &'a HashMap<String, iced::widget::image::Handle>,
    pub thumbs_loading: &'a HashSet<String>,
    pub hovered: Option<TrackId>,
    pub visible: &'a HashSet<(u64, usize)>,
    pub width: f32,
    pub route: &'a Route,
    pub search: &'a str,
    pub sort: SortBy,
}

impl<'a> Ctx<'a> {
    pub fn thumb_for(&self, track: &Track) -> Option<iced::widget::image::Handle> {
        self.thumbs.get(&crate::library::art::art_key(&track.path)).cloned()
    }

    pub fn is_current(&self, id: TrackId) -> bool {
        self.player.current_track() == Some(id)
    }

    pub fn cover_for_album(&self, album: &Album) -> Option<iced::widget::image::Handle> {
        self.library.track(album.art_track).and_then(|t| self.thumb_for(t))
    }
}

/// Page header: title, subtitle and action buttons.
pub fn page_header<'a>(
    title: String,
    subtitle: Option<String>,
    actions: Vec<Element<'a, Message>>,
    c: Colors,
) -> Element<'a, Message> {
    let mut text_column = column![label_semibold(title, 32.0, c.text)].spacing(4);
    if let Some(subtitle) = subtitle {
        text_column = text_column.push(label(subtitle, TEXT_BASE, TextWeight::Soft, c));
    }
    let mut header = row![text_column].spacing(16).align_y(Alignment::Center).width(Length::Fill);
    if !actions.is_empty() {
        header = header.push(iced::widget::space::horizontal());
        for action in actions {
            header = header.push(action);
        }
    }
    container(header).width(Length::Fill).padding(pad4(0.0, 0.0, 24.0, 0.0)).into()
}

/// Album card for grids and shelves. A play button appears over the cover while
/// the card is hovered.
pub fn album_card(
    album: &Album,
    art: Option<iced::widget::image::Handle>,
    size: f32,
    hovered: bool,
    on_open: Message,
    on_play: Message,
    c: Colors,
) -> Element<'static, Message> {
    let key = album.key.clone();
    let key_exit = key.clone();
    let cover_area = mouse_area(container(cover::<Message>(art.as_ref(), size, theme::RADIUS_MD, c)))
        .on_enter(Message::HoverAlbum(Some(key)))
        .on_exit(Message::UnhoverAlbum(key_exit))
        .on_press(on_open)
        .interaction(iced::mouse::Interaction::Pointer);

    let mut layers: Vec<Element<Message>> = vec![cover_area.into()];
    if hovered {
        layers.push(
            container(
                button(container(icon::<Message>(Icon::Play, c.on_accent, 20.0)).center_x(Length::Fill).center_y(Length::Fill))
                    .width(44.0)
                    .height(44.0)
                    .padding(0)
                    .on_press(on_play)
                    .style(theme::accent_button(c)),
            )
            .width(size)
            .height(size)
            .padding(6)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .into(),
        );
    }

    column![
        iced::widget::stack(layers).width(size),
        container(label_semibold(album.title.clone(), 14.0, c.text))
            .padding(pad4(10.0, 2.0, 0.0, 2.0))
            .width(Length::Fill),
        container(ellipsize(album.artist.clone(), 12.5, c.text_soft))
            .padding(pad4(2.0, 2.0, 0.0, 2.0))
            .width(Length::Fill),
    ]
    .width(size)
    .spacing(2)
    .into()
}

/// Track list with virtualised rendering. `list_id` keeps block visibility per view.
#[allow(clippy::too_many_arguments)]
pub fn track_list<'a>(
    ctx: &Ctx<'a>,
    list_id: u64,
    tracks: &[&Track],
    show_cover: bool,
    removable: Option<std::rc::Rc<dyn Fn(TrackId) -> Message + 'a>>,
) -> Element<'a, Message> {
    let rows_per_block = BLOCK_ROWS;
    let blocks = tracks.len().div_ceil(rows_per_block);
    let mut list = column![].spacing(0);
    let _c = ctx.colors;

    for block in 0..blocks {
        let start = block * rows_per_block;
        let end = (start + rows_per_block).min(tracks.len());
        let count = end - start;
        let block_height = count as f32 * ROW_HEIGHT;
        let visible = ctx.visible.contains(&(list_id, block));

        let content: Element<Message> = if visible {
            let mut rows = column![].spacing(0);
            for track in &tracks[start..end] {
                rows = rows.push(track_row(ctx, track, show_cover, removable.clone()));
            }
            rows.into()
        } else {
            space().height(Length::Fixed(block_height)).into()
        };

        list = list.push(
            sensor(content)
                .key((list_id, block))
                .on_show(move |_| Message::BlockShown(list_id, block))
                .on_hide(Message::BlockHidden(list_id, block))
                .anticipate(900),
        );
    }

    list.width(Length::Fill).into()
}

/// A single track row.
pub fn track_row<'a>(ctx: &Ctx<'a>, track: &Track, show_cover: bool, removable: Option<std::rc::Rc<dyn Fn(TrackId) -> Message + 'a>>) -> Element<'a, Message> {
    let c = ctx.colors;
    let is_current = ctx.is_current(track.id);
    let hovered = ctx.hovered == Some(track.id);
    let id = track.id;

    let background = if is_current {
        c.accent_soft
    } else if hovered {
        c.surface_hover
    } else {
        Color::TRANSPARENT
    };

    // Leading cell: cover, playing indicator or track number.
    let lead: Element<Message> = if is_current {
        container(icon::<Message>(Icon::AudioLines, c.accent, 16.0))
            .width(28)
            .center_x(Length::Fill)
            .into()
    } else if show_cover {
        let art = ctx.thumb_for(track);
        container(cover::<Message>(art.as_ref(), 32.0, 6.0, c)).width(32).into()
    } else {
        container(label(track.track_number.unwrap_or(0).to_string(), TEXT_BASE, TextWeight::Mute, c))
            .width(28)
            .center_x(Length::Fill)
            .into()
    };

    let title_color = if is_current { c.accent } else { c.text };
    let title = label_medium(track.title.clone(), 14.0, title_color);
    let artist = ellipsize(track.artist.clone(), 12.5, if hovered { c.text_soft } else { c.text_mute });

    let show_album = ctx.width > 720.0;
    let mut album_cell: Element<Message> = iced::widget::space::horizontal().into();
    if show_album {
        album_cell = container(ellipsize(track.album.clone(), 13.0, c.text_soft))
            .width(Length::FillPortion(30))
            .padding(pad4(0.0, 12.0, 0.0, 0.0))
            .into();
    }

    let love_color = if track.loved { c.love } else { c.text_mute };
    let love = button(container(icon::<Message>(if track.loved { Icon::HeartSolid } else { Icon::Heart }, love_color, 16.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(30)
        .height(30)
        .padding(0)
        .on_press(Message::Track(TrackAction::Love(id)))
        .style(theme::ghost_button(c));

    let remove = removable.map(|make| {
        button(container(icon::<Message>(Icon::X, c.text_mute, 15.0)).center_x(Length::Fill).center_y(Length::Fill))
            .width(30)
            .height(30)
            .padding(0)
            .on_press(make(id))
            .style(theme::ghost_button(c))
    });

    let more = button(container(icon::<Message>(Icon::More, c.text_mute, 16.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(30)
        .height(30)
        .padding(0)
        .on_press(Message::Track(TrackAction::Menu(id)))
        .style(theme::ghost_button(c));

    let trailing: Element<Message> = if hovered {
        let mut trailing_row = row![love].spacing(2).align_y(Alignment::Center);
        if let Some(remove) = remove {
            trailing_row = trailing_row.push(remove);
        }
        trailing_row.push(more).into()
    } else if track.loved {
        row![container(icon::<Message>(Icon::HeartSolid, c.love, 14.0)).width(30)].into()
    } else {
        iced::widget::space::horizontal().width(Length::Fixed(0.0)).into()
    };

    let duration_width = if hovered { 128.0 } else { 92.0 };

    let row = row![
        container(lead).width(Length::Fixed(40.0)).center_x(Length::Fill),
        column![title, artist].spacing(1).width(Length::FillPortion(45)),
        album_cell,
        trailing,
        container(label(format_duration(track.duration), TEXT_SM, TextWeight::Soft, c)).width(Length::Fixed(duration_width)).align_x(iced::alignment::Horizontal::Right),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .padding(pad4(0.0, 8.0, 0.0, 4.0))
    .height(Length::Fixed(ROW_HEIGHT));

    clickable_row(
        container(row).width(Length::Fill).style(move |_| container_style(background, c)),
        Message::Track(TrackAction::Play(id)),
        Message::Track(TrackAction::Menu(id)),
        Message::Track(TrackAction::Hover(Some(id))),
        Message::Track(TrackAction::Unhover(id)),
    )
}

fn container_style(background: Color, _c: Colors) -> container::Style {
    container::Style {
        text_color: None,
        background: if background.a > 0.0 { Some(iced::Background::Color(background)) } else { None },
        border: iced::border::rounded(8.0),
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

/// Circular artist portrait.
pub fn artist_card<'a>(art: Option<iced::widget::image::Handle>, name: String, size: f32, on_open: Message, c: Colors) -> Element<'a, Message> {
    let portrait = container(cover::<Message>(art.as_ref(), size, size * 0.5, c));
    column![
        mouse_area(portrait).on_press(on_open).interaction(iced::mouse::Interaction::Pointer),
        container(label_semibold(name, 14.0, c.text)).padding(pad4(10.0, 2.0, 0.0, 2.0)).width(Length::Fill).center_x(Length::Fill),
    ]
    .width(size)
    .spacing(2)
    .align_x(Alignment::Center)
    .into()
}

/// Horizontal shelf of albums with its own scrolling.
pub fn album_shelf<'a>(albums: Vec<Element<'a, Message>>, _card_size: f32) -> Element<'a, Message> {
    let row = row(albums).spacing(18).padding(pad4(4.0, 0.0, 4.0, 0.0));
    iced::widget::scrollable(container(row).padding(pad4(0.0, 2.0, 0.0, 2.0)))
        .direction(iced::widget::scrollable::Direction::Horizontal(iced::widget::scrollable::Scrollbar::new()))
        .width(Length::Fill)
        .style(theme::scroll_style(Colors::dark(Color::WHITE)))
        .into()
}

/// Lay elements out in rows of `columns` items with `gap` spacing. Elements are
/// expected to have a fixed width; the last row is padded with spacers.
pub fn grid_rows<'a>(items: Vec<Element<'a, Message>>, columns: usize, gap: f32, item_width: f32) -> Element<'a, Message> {
    let columns = columns.max(1);
    let mut rows = column![].spacing(gap);
    let mut row = row![].spacing(gap);
    let mut count = 0;
    for item in items {
        row = row.push(item);
        count += 1;
        if count == columns {
            rows = rows.push(row);
            row = row![].spacing(gap);
            count = 0;
        }
    }
    if count > 0 {
        while count < columns {
            row = row.push(iced::widget::space::horizontal().width(item_width));
            count += 1;
        }
        rows = rows.push(row);
    }
    rows.width(Length::Fill).into()
}

/// Two-line text block (title + subtitle) used in header layouts.
pub fn text_block<'a>(title: String, subtitle: String, title_size: f32, c: Colors) -> Element<'a, Message> {
    column![label_semibold(title, title_size, c.text), label(subtitle, TEXT_MD, TextWeight::Soft, c)]
        .spacing(4)
        .into()
}

/// Statistic tile for the home view.
pub fn stat_tile<'a>(value: String, caption: String, c: Colors) -> Element<'a, Message> {
    container(column![label_semibold(value, 22.0, c.text), label(caption, 12.5, TextWeight::Soft, c)].spacing(2))
        .padding(pad_xy(18.0, 14.0))
        .style(move |_| theme::card(c))
        .into()
}

/// Sort menu entries shown as a pick list replacement: a simple popover list.
pub fn sort_menu<'a>(current: SortBy, c: Colors) -> Element<'a, Message> {
    let entries = [
        (SortBy::Default, "Album order"),
        (SortBy::Title, "Title"),
        (SortBy::Artist, "Artist"),
        (SortBy::Album, "Album"),
        (SortBy::Year, "Year"),
        (SortBy::Duration, "Length"),
        (SortBy::DateAdded, "Date added"),
    ];
    let mut list = column![].spacing(2);
    for (sort, name) in entries {
        let active = sort == current;
        let _color = if active { c.accent } else { c.text };
        list = list.push(
            button(row![
                container(icon::<Message>(Icon::Check, if active { c.accent } else { Color::TRANSPARENT }, 14.0)).width(18),
                label(name.to_string(), 13.0, if active { TextWeight::Accent } else { TextWeight::Normal }, c)
            ])
            .style(theme::ghost_button(c))
            .on_press(Message::SetSort(sort)),
        );
    }
    container(list).padding(6).style(move |_| theme::floating_panel(c)).into()
}

/// Quick action row used under page headers.
pub fn action_row<'a>(actions: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    row(actions).spacing(10).align_y(Alignment::Center).into()
}

pub fn padding() -> Padding {
    Padding::new(0.0)
}

/// Keep a vertical spacer of `height` pixels.
pub fn vspacer(height: f32) -> Element<'static, Message> {
    iced::widget::space::vertical().height(height).into()
}
