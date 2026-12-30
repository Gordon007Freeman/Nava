//! Ten-band equalizer panel shown above the player bar.

use iced::widget::{button, column, container, row};
use iced::{Alignment, Element, Length};

use crate::audio::{self, BAND_COUNT};

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, TextWeight, pad_xy};
use super::super::widgets::{label, label_semibold};
use super::super::{App, Message};

/// Named gain presets: `(name, gains in dB per band)`.
pub const EQ_PRESETS: &[(&str, [f32; BAND_COUNT])] = &[
    ("Flat", [0.0; BAND_COUNT]),
    ("Bass boost", [6.0, 5.0, 4.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0, 6.0]),
    ("Vocal", [-2.0, -1.0, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    ("Rock", [4.0, 3.0, 1.0, 0.0, -1.0, 0.0, 2.0, 3.0, 4.0, 5.0]),
    ("Pop", [-1.0, 1.0, 3.0, 4.0, 3.0, 1.0, -1.0, -1.0, 0.0, 1.0]),
    ("Electronic", [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0]),
    ("Classical", [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0]),
    ("Jazz", [3.0, 2.0, 1.0, 2.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Acoustic", [3.0, 2.0, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 3.0, 3.0]),
];

/// Position the panel above the equalizer button on the right side of the bar.
pub fn panel(app: &App) -> Element<'static, Message> {
    let c = app.colors;
    let gains = app.settings.eq_gains();
    let enabled = app.settings.eq_enabled;

    let mut bands = row![].spacing(10).align_y(Alignment::End);
    for band in 0..BAND_COUNT {
        bands = bands.push(
            column![
                container(
                    iced::widget::vertical_slider(-audio::MAX_GAIN_DB..=audio::MAX_GAIN_DB, gains[band], move |gain| Message::EqBand(band, gain))
                        .step(0.5_f32)
                        .width(28.0)
                        .height(120.0)
                        .style(theme::slider_style(c)),
                )
                .height(120.0),
                label(audio::band_label(band), 10.5, TextWeight::Mute, c),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        );
    }

    let mut presets = row![].spacing(6);
    for (index, (name, _)) in EQ_PRESETS.iter().enumerate() {
        presets = presets.push(
            button(label((*name).to_string(), 12.0, TextWeight::Soft, c))
                .padding([5.0, 10.0])
                .style(theme::tonal_button(c))
                .on_press(Message::EqPreset(index)),
        );
    }
    let presets = presets.wrap();

    let content = column![
        row![
            label_semibold("Equalizer".to_string(), 16.0, c.text),
            iced::widget::space::horizontal(),
            button(label(if enabled { "On".to_string() } else { "Off".to_string() }, 12.5, if enabled { TextWeight::Accent } else { TextWeight::Soft }, c))
                .padding([5.0, 10.0])
                .style(theme::tonal_button(c))
                .on_press(Message::EqEnabled(!enabled)),
            button(container(icon::<Message>(Icon::X, c.text_soft, 16.0)).center_x(Length::Fill).center_y(Length::Fill))
                .width(28)
                .height(28)
                .padding(0)
                .style(theme::ghost_button(c))
                .on_press(Message::ToggleEq),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        container(bands).padding(pad4(10.0, 0.0, 4.0, 0.0)),
        presets,
    ]
    .spacing(14)
    .width(Length::Fixed(600.0));

    container(content)
        .padding(pad_xy(20.0, 18.0))
        .style(move |_| theme::floating_panel(c))
        .into()
}
