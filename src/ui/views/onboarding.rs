//! First-run experience: pick one or more music folders.

use iced::widget::{column, container, progress_bar, row};
use iced::{Alignment, Element, Length};

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, TEXT_MD, TextWeight};
use super::super::widgets::{accent_button, label, label_medium, label_semibold, logo_mark};
use super::super::{App, Message};

pub fn view(app: &App) -> Element<'static, Message> {
    let c = app.colors;
    let scanning = app.scanning;
    let folders = app.settings.folders.clone();

    let mut card = column![logo_mark::<Message>(64.0, c), label_semibold("Welcome to Nava".to_string(), 32.0, c.text)].spacing(12).align_x(Alignment::Center);

    match scanning {
        Some((done, total)) => {
            let progress = if total == 0 { 0.0 } else { done as f32 / total as f32 };
            card = card
                .push(label("Scanning your music…".to_string(), TEXT_MD, TextWeight::Soft, c))
                .push(container(progress_bar(0.0..=1.0, progress)).width(Length::Fixed(360.0)).padding([12.0, 0.0]));
        }
        None => {
            let mut list = column![].spacing(6);
            for folder in &folders {
                list = list.push(
                    container(label_medium(folder.display().to_string(), 13.0, c.text_soft))
                        .padding([8.0, 14.0])
                        .style(move |_| theme::card(c)),
                );
            }
            card = card
                .push(label("Choose one or more folders that contain your music.".to_string(), TEXT_MD, TextWeight::Soft, c))
                .push(container(list).padding([6.0, 0.0]));
            if folders.is_empty() {
                card = card.push(
                    container(accent_button(Icon::FolderPlus, "Choose folders".to_string(), Message::AddFolder, c)).padding(pad4(10.0, 0.0, 0.0, 0.0)),
                );
            } else {
                card = card.push(container(row![
                    accent_button(Icon::FolderSearch, "Add more".to_string(), Message::AddFolder, c),
                    accent_button(Icon::Play, "Continue".to_string(), Message::StartScan, c),
                ]
                .spacing(10))
                .padding(pad4(10.0, 0.0, 0.0, 0.0)));
            }
        }
    }

    let card = container(card)
        .width(Length::Fixed(560.0))
        .padding([48.0, 56.0])
        .align_x(Alignment::Center)
        .style(move |_| theme::card(c));

    let icon = icon::<Message>(Icon::Music, c.text_mute, 28.0);
    let _ = icon;
    container(card)
        .center_x(Length::Fill).center_y(Length::Fill)
        .into()
}
