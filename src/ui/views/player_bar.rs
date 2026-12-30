//! The bottom bar: current track, transport controls, seek bar and volume.

use iced::widget::{button, column, container, mouse_area, row, slider};
use iced::{Alignment, Element, Length};

use crate::config::Repeat;
use crate::library::model::format_duration;

use super::super::icons::{Icon, icon};
use super::super::seek_bar::seek_bar;
use super::super::theme::{pad4, self, Colors, PLAYER_HEIGHT, TEXT_SM, TextWeight};
use super::super::widgets::{cover, ellipsize, label, label_semibold, toggle_button};
use super::super::{App, Message, TrackAction};

pub fn view(app: &App) -> Element<'static, Message> {
    let c = app.colors;
    let track = app.current_track();

    let (title, artist, loved, id) = match track {
        Some(track) => (track.title.clone(), track.artist.clone(), track.loved, Some(track.id)),
        None => ("Nothing playing".to_string(), "Choose a track to start listening".to_string(), false, None),
    };

    let title_color = if track.is_some() { c.text } else { c.text_mute };
    let info = column![
        container(label_semibold(title, 14.0, title_color)).width(Length::Fill).clip(true),
        container(ellipsize(artist, 12.5, c.text_soft)).width(Length::Fill).clip(true),
    ]
    .spacing(2)
    .width(Length::Fill);

    let left = row![
        container(mouse_area(cover::<Message>(app.current_art.as_ref(), 56.0, theme::RADIUS_MD, c)).on_press(Message::ToggleQueuePanel))
            .width(56)
            .height(56),
        container(info).width(Length::Fixed(190.0)),
    ]
    .spacing(14)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(30));

    let repeat_button = match app.player.repeat {
        Repeat::All => toggle_button(Icon::Repeat, true, "Repeat: all", Message::CycleRepeat, c),
        Repeat::One => toggle_button(Icon::RepeatOne, true, "Repeat: one", Message::CycleRepeat, c),
        Repeat::Off => toggle_button(Icon::Repeat, false, "Repeat: off", Message::CycleRepeat, c),
    };

    let controls = row![
        toggle_button(Icon::Shuffle, app.player.shuffle, "Shuffle", Message::ToggleShuffle, c),
        icon_button(Icon::Previous, "Previous", Message::Previous, c),
        play_button(app.player.playing, c),
        icon_button(Icon::Next, "Next", Message::Next, c),
        repeat_button,
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let duration = track.map(|t| t.duration).unwrap_or(0.0);
    let shown = app.seek_preview.unwrap_or(app.player.position);
    let elapsed = format_duration(shown);
    let total = if app.settings.show_remaining_time {
        format!("-{}", format_duration((duration - shown).max(0.0)))
    } else {
        format_duration(duration)
    };

    // Fixed, symmetric label boxes keep the seek bar itself dead-centre under the
    // transport controls (the elapsed and total labels would otherwise skew it).
    let seek_row = row![
        container(label(elapsed, TEXT_SM, TextWeight::Mute, c))
            .width(Length::Fixed(48.0))
            .align_x(iced::alignment::Horizontal::Right),
        seek_bar(shown, duration, c),
        container(label(total, TEXT_SM, TextWeight::Mute, c)).width(Length::Fixed(48.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    // Two layers over the same centre column: the transport controls sit exactly
    // on the bar's vertical centre — the same axis as the cover on the left and
    // the volume cluster on the right — while the progress strip runs along the
    // bottom edge of the window. Both share the column's horizontal centre axis.
    let controls_layer = container(controls)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    let seek_layer = container(seek_row)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(iced::alignment::Vertical::Bottom);
    let center = container(iced::widget::stack![controls_layer, seek_layer])
        .width(Length::FillPortion(40))
        .max_width(640)
        .height(Length::Fill);

    let volume_icon = if app.settings.muted || app.settings.volume < 0.001 {
        Icon::VolumeMute
    } else if app.settings.volume < 0.5 {
        Icon::VolumeLow
    } else {
        Icon::VolumeHigh
    };
    let volume = slider(0.0..=1.0, app.settings.volume, Message::SetVolume)
        .step(0.01_f32)
        .width(Length::Fixed(92.0))
        .style(theme::slider_style(c));

    let love: Element<Message> = match id {
        Some(id) if loved => icon_button_colored(Icon::HeartSolid, c.love, "Remove from favorites", Message::Track(TrackAction::Love(id)), c),
        Some(id) => icon_button_colored(Icon::Heart, c.text, "Add to favorites", Message::Track(TrackAction::Love(id)), c),
        None => container(iced::widget::space::horizontal()).width(36).height(36).into(),
    };

    let right = row![
        toggle_button(Icon::Queue, app.queue_open, "Queue", Message::ToggleQueuePanel, c),
        toggle_button(Icon::Sliders, app.eq_open, "Equalizer", Message::ToggleEq, c),
        toggle_button(Icon::Moon, app.sleep_timer.is_some(), "Sleep timer", Message::ToggleSleepTimer, c),
        icon_button(volume_icon, "Mute", Message::ToggleMute, c),
        volume,
        love,
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .width(Length::FillPortion(30))
    .padding(pad4(0.0, 16.0, 0.0, 0.0));

    let bar = row![left, center, right]
        .align_y(Alignment::Center)
        .height(Length::Fixed(PLAYER_HEIGHT))
        // Symmetric side padding keeps the centre column — and therefore the
        // transport controls and the seek bar — on the window's centre axis.
        .padding(pad4(0.0, 20.0, 0.0, 20.0));

    let c_style = c;
    container(bar)
        .width(Length::Fill)
        .center_y(PLAYER_HEIGHT)
        .style(move |_| container::Style {
            text_color: Some(c_style.text),
            background: Some(iced::Background::Color(c_style.surface)),
            border: iced::Border::default(),
            shadow: iced::Shadow::default(),
            snap: false,
        })
        .into()
}

fn play_button(playing: bool, c: Colors) -> Element<'static, Message> {
    let glyph = if playing { Icon::Pause } else { Icon::Play };
    button(container(icon::<Message>(glyph, c.on_accent, 20.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(40.0)
        .height(40.0)
        .padding(0)
        .style(theme::accent_button(c))
        .on_press(Message::TogglePlay)
        .into()
}

fn icon_button(glyph: Icon, tip: &'static str, on_press: Message, c: Colors) -> Element<'static, Message> {
    icon_button_colored(glyph, c.text, tip, on_press, c)
}

fn icon_button_colored(glyph: Icon, color: iced::Color, _tip: &'static str, on_press: Message, c: Colors) -> Element<'static, Message> {
    button(container(icon::<Message>(glyph, color, 18.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(36.0)
        .height(36.0)
        .padding(0)
        .style(theme::ghost_button(c))
        .on_press(on_press)
        .into()
}
