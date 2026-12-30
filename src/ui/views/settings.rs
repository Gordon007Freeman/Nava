//! Settings: folders, appearance, playback, storage and about.

use iced::widget::{button, column, container, row, toggler};
use iced::{Alignment, Element, Length};

use crate::config::{ACCENT_PRESETS, ThemeMode};

use super::super::icons::{Icon, icon};
use super::super::theme::{pad4, self, Colors, TextWeight};
use super::super::widgets::{human_bytes, label, label_medium, label_semibold, thousands};
use super::super::{App, Message};

fn section(title: &'static str, description: &'static str, body: Element<'static, Message>, c: Colors) -> Element<'static, Message> {
    let text = column![label_semibold(title.to_string(), 16.0, c.text), label(description.to_string(), 13.0, TextWeight::Soft, c)].spacing(4).width(Length::Fixed(300.0));
    container(row![text, body].spacing(32).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([20.0, 24.0])
        .style(move |_| theme::card(c))
        .into()
}

fn setting_row(title: &'static str, description: String, control: Element<'static, Message>, c: Colors) -> Element<'static, Message> {
    row![
        column![label_medium(title.to_string(), 14.0, c.text), label(description, 12.5, TextWeight::Soft, c)].spacing(2).width(Length::Fill),
        control,
    ]
    .spacing(24)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn toggle(value: bool, message: impl Fn(bool) -> Message + 'static, _c: Colors) -> Element<'static, Message> {
    let message = std::sync::Arc::new(message);
    toggler(value)
        .on_toggle(move |value| message(value))
        .size(24)
        .into()
}

pub fn view(app: &App) -> Element<'static, Message> {
    let c = app.colors;
    let mut content = column![].spacing(16);

    // Folders
    let mut folders = column![].spacing(6);
    for (index, folder) in app.settings.folders.iter().enumerate() {
        let folder = folder.display().to_string();
        folders = folders.push(
            row![
                container(icon::<Message>(Icon::Folder, c.text_soft, 16.0)).width(24),
                container(label_medium(folder, 13.5, c.text)).width(Length::Fill).clip(true),
                button(container(icon::<Message>(Icon::Trash, c.text_mute, 15.0)).center_x(Length::Fill).center_y(Length::Fill))
                    .width(30)
                    .height(30)
                    .padding(0)
                    .style(theme::ghost_button(c))
                    .on_press(Message::RemoveFolder(index)),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([6.0, 8.0]),
        );
    }
    if app.settings.folders.is_empty() {
        folders = folders.push(label("No folders yet.".to_string().into(), 13.0, TextWeight::Soft, c));
    }
    if !app.settings.extra_files.is_empty() {
        let count = app.settings.extra_files.len();
        folders = folders.push(
            row![
                container(icon::<Message>(Icon::Music, c.text_soft, 16.0)).width(24),
                container(label_medium(format!("{count} songs added individually"), 13.5, c.text)).width(Length::Fill).clip(true),
                button(container(icon::<Message>(Icon::Trash, c.text_mute, 15.0)).center_x(Length::Fill).center_y(Length::Fill))
                    .width(30)
                    .height(30)
                    .padding(0)
                    .style(theme::ghost_button(c))
                    .on_press(Message::ClearExtraFiles),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([6.0, 8.0]),
        );
    }
    let folder_actions = row![
        super::super::widgets::accent_button(Icon::FolderPlus, "Add folder".to_string(), Message::AddFolder, c),
        super::super::widgets::accent_button(Icon::Music, "Add songs".to_string(), Message::AddFiles, c),
        super::super::widgets::tonal_button(Some(Icon::Refresh), "Rescan".to_string(), Message::StartScan, c),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let scan_info = match app.scanning {
        Some((done, total)) => format!("Scanning… {done} / {total}"),
        None if app.scan_in_progress => "Scanning…".to_string(),
        None => format!(
            "{} tracks · {} folders · {} individual songs",
            thousands(app.library.len()),
            app.settings.folders.len(),
            app.settings.extra_files.len()
        ),
    };

    let folders_body: Element<'static, Message> = column![
        container(folders).width(Length::Fill).padding(pad4(4.0, 0.0, 12.0, 0.0)),
        row![folder_actions, iced::widget::space::horizontal(), label(scan_info, 12.5, TextWeight::Soft, c)]
            .spacing(12)
            .align_y(Alignment::Center),
    ]
    .width(Length::Fill)
    .into();

    content = content.push(section(
        "Music folders",
        "Nava scans these folders for audio files, plus any individual songs you add with “Add songs”. Changes are picked up automatically on startup or when you rescan.",
        folders_body,
        c,
    ));

    // Appearance
    let mut swatches = row![].spacing(8);
    for (name, rgb) in ACCENT_PRESETS {
        let color = iced::Color::from_rgb8(rgb[0], rgb[1], rgb[2]);
        let hex = crate::config::hex_color(*rgb);
        let selected = app.settings.accent.eq_ignore_ascii_case(&hex);
        let border = if selected { c.text } else { iced::Color::TRANSPARENT };
        swatches = swatches.push(
            button(container(super::super::widgets::logo_mark::<Message>(26.0, theme::Colors::dark(color))).style(move |_| {
                container::Style {
                    text_color: None,
                    background: Some(iced::Background::Color(color)),
                    border: iced::Border { color: border, width: 2.0, radius: 15.0.into() },
                    shadow: iced::Shadow::default(),
                    snap: false,
                }
            }))
            .width(30)
            .height(30)
            .padding(0)
            .style(theme::ghost_button(c))
            .on_press(Message::SetAccent(hex)),
        );
        let _ = name;
    }
    let theme_buttons = row![
        pill("Dark", app.settings.theme == ThemeMode::Dark, Message::SetTheme(ThemeMode::Dark), c),
        pill("Light", app.settings.theme == ThemeMode::Light, Message::SetTheme(ThemeMode::Light), c),
    ]
    .spacing(8);

    let appearance_body = column![
        setting_row("Theme", "Dark or light surfaces.".to_string(), theme_buttons.into(), c),
        spacer(14.0),
        setting_row("Accent colour", "Used for highlights and controls.".to_string(), swatches.into(), c),
        spacer(14.0),
        setting_row(
            "Adaptive colour",
            "Tint the accent with the current album's cover.".to_string(),
            toggle(app.settings.adaptive_color, |v| Message::ToggleAdaptiveColor(v), c),
            c,
        ),
    ]
    .spacing(0);

    content = content.push(section("Appearance", "Make Nava yours.", appearance_body.into(), c));

    // Playback
    let playback_body = column![
        setting_row(
            "Equalizer",
            "Ten bands with presets. Press E to open.".to_string(),
            toggle(app.settings.eq_enabled, |v| Message::EqEnabled(v), c),
            c,
        ),
        spacer(14.0),
        setting_row(
            "Restore last session",
            "Reopen the queue and track from your previous session.".to_string(),
            toggle(app.settings.restore_session, |v| Message::ToggleRestoreSession(v), c),
            c,
        ),
        spacer(14.0),
        setting_row(
            "Scan on startup",
            "Check for new files every time Nava starts.".to_string(),
            toggle(app.settings.scan_on_startup, |v| Message::ToggleScanOnStartup(v), c),
            c,
        ),
        spacer(14.0),
        setting_row(
            "Remaining time",
            "Show time left instead of total length.".to_string(),
            toggle(app.settings.show_remaining_time, |v| Message::ToggleRemaining(v), c),
            c,
        ),
    ]
    .spacing(0);
    content = content.push(section("Playback", "Listening behaviour.", playback_body.into(), c));

    // Storage & about
    let cache_size = app.art.disk_usage();
    let storage_body = column![
        setting_row(
            "Cover cache",
            format!("{} of extracted artwork.", human_bytes(cache_size)),
            super::super::widgets::tonal_button(Some(Icon::Trash), "Clear cache".to_string(), Message::ClearArtCache, c),
            c,
        ),
        spacer(14.0),
        setting_row(
            "Data location",
            app.paths.display(),
            super::super::widgets::tonal_button(Some(Icon::Folder), "Open".to_string(), Message::ShowInFolder(app.paths.root.clone()), c),
            c,
        ),
        spacer(14.0),
        setting_row(
            "Audio output",
            app.engine.as_ref().map(|e| e.device_name().to_string()).unwrap_or_else(|| app.engine_error.clone().unwrap_or_default()),
            label(
                app.engine
                    .as_ref()
                    .map(|e| {
                        let (rate, channels) = e.output_format();
                        format!("{} kHz · {channels} ch", rate / 1000)
                    })
                    .unwrap_or_else(|| "—".to_string()),
                12.5,
                TextWeight::Soft,
                c,
            ),
            c,
        ),
    ]
    .spacing(0);
    content = content.push(section("Storage & audio", "Where things live.", storage_body.into(), c));

    let about = container(
        row![
            super::super::widgets::logo_mark::<Message>(40.0, c),
            column![
                label_semibold("Nava".to_string().into(), 18.0, c.text),
                label(format!("Version {} · A minimalist music player", env!("CARGO_PKG_VERSION")), 12.5, TextWeight::Soft, c),
            ]
            .spacing(2),
            iced::widget::space::horizontal(),
            label("Built with Rust".to_string().into(), 12.0, TextWeight::Mute, c),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .padding([16.0, 24.0]);
    content = content.push(about);

    if let Some(error) = &app.engine_error {
        content = content.push(
            container(row![icon::<Message>(Icon::Alert, c.danger, 16.0), label(error.clone(), 13.0, TextWeight::Normal, c)]
                .spacing(10)
                .align_y(Alignment::Center))
            .padding([12.0, 16.0])
            .style(move |_| theme::card(c)),
        );
    }

    column![container(content.max_width(980.0)).width(Length::Fill)].into()
}

fn pill(title: &'static str, active: bool, message: Message, c: Colors) -> Element<'static, Message> {
    let style_c = c;
    button(label_medium(title.to_string(), 13.0, if active { c.text } else { c.text_soft }))
        .padding([7.0, 14.0])
        .style(move |_, status| {
            let mut style = (theme::tonal_button(style_c))(&iced::Theme::Dark, status);
            if active {
                style.background = Some(iced::Background::Color(style_c.surface_active));
            }
            style
        })
        .on_press(message)
        .into()
}

fn spacer(height: f32) -> Element<'static, Message> {
    iced::widget::space::vertical().height(height).into()
}
