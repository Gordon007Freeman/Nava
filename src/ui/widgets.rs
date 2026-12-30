//! Reusable UI building blocks shared by several views.

use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Alignment, Color, Element, Length, Padding};

use super::icons::{Icon, icon};
use super::theme::{self, Colors, FONT_MEDIUM, FONT_REGULAR, FONT_SEMIBOLD, TextWeight, pad_xy, pad4};

/// Text with the application font and a weight-based colour.
pub fn label<'a, Message: Clone + 'static>(content: String, size: f32, weight: TextWeight, c: Colors) -> Element<'a, Message> {
    let font = match weight {
        TextWeight::Normal => FONT_REGULAR,
        TextWeight::Soft => FONT_REGULAR,
        TextWeight::Mute => FONT_REGULAR,
        TextWeight::Accent => FONT_MEDIUM,
    };
    text(content)
        .font(font)
        .size(size)
        .color(c.text_color_for(weight))
        .into()
}

pub fn label_medium<'a, Message: Clone + 'static>(content: String, size: f32, color: Color) -> Element<'a, Message> {
    text(content).font(FONT_MEDIUM).size(size).color(color).into()
}

pub fn label_semibold<'a, Message: Clone + 'static>(content: String, size: f32, color: Color) -> Element<'a, Message> {
    text(content).font(FONT_SEMIBOLD).size(size).color(color).into()
}

/// Text that shrinks with an ellipsis instead of wrapping.
pub fn ellipsize<'a, Message: Clone + 'static>(content: String, size: f32, color: Color) -> Element<'a, Message> {
    text(content).font(FONT_REGULAR).size(size).color(color).wrapping(iced::widget::text::Wrapping::None).into()
}

/// A hoverable, clickable icon button with a tooltip.
pub fn icon_button<'a, Message: Clone + 'static>(
    glyph: Icon,
    color: Color,
    _tip: &'static str,
    on_press: Option<Message>,
    c: Colors,
) -> Element<'a, Message> {
    let content = container(icon::<Message>(glyph, color, 18.0)).center_x(Length::Fill).center_y(Length::Fill);
    let button = button(content)
        .width(36)
        .height(36)
        .style(theme::ghost_button(c))
        .padding(0);
    match on_press {
        Some(message) => button.on_press(message),
        None => button,
    }
    .into()
}

/// Ghost icon button that lights up in the accent colour when active.
pub fn toggle_button<'a, Message: Clone + 'static>(
    glyph: Icon,
    active: bool,
    _tip: &'static str,
    on_press: Message,
    c: Colors,
) -> Element<'a, Message> {
    let color = if active { c.accent } else { c.text_soft };
    let c_style = c;
    let button = button(container(icon::<Message>(glyph, color, 18.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(36)
        .height(36)
        .padding(0)
        .on_press(on_press)
        .style(move |t, status| {
            let mut style = (theme::ghost_button(c_style))(t, status);
            if active && matches!(status, button::Status::Active) {
                style.background = Some(iced::Background::Color(c_style.accent_soft));
            }
            style
        });
    button.into()
}

/// Pill-shaped accent button with an icon and a label.
pub fn accent_button<'a, Message: 'static + Clone>(glyph: Icon, title: String, on_press: Message, c: Colors) -> Element<'a, Message> {
    button(
        row![icon::<Message>(glyph, c.on_accent, 16.0), label_medium(title, 14.0, c.on_accent)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding(pad_xy(18.0, 10.0))
    .style(theme::accent_button(c))
    .on_press(on_press)
    .into()
}

/// Secondary pill button.
pub fn tonal_button<'a, Message: 'static + Clone>(glyph: Option<Icon>, title: String, on_press: Message, c: Colors) -> Element<'a, Message> {
    let mut content = row![].spacing(8).align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        content = content.push(icon::<Message>(glyph, c.text, 16.0));
    }
    content = content.push(label_medium(title, 14.0, c.text));
    button(content)
        .padding(pad_xy(16.0, 10.0))
        .style(theme::tonal_button(c))
        .on_press(on_press)
        .into()
}

/// Section heading with an optional action on the right.
pub fn section<'a, Message: Clone + 'static>(title: String, action: Option<Element<'a, Message>>, c: Colors) -> Element<'a, Message> {
    let mut header = row![label_semibold(title, 18.0, c.text)].spacing(12).align_y(Alignment::Center);
    if let Some(action) = action {
        header = header.push(iced::widget::space::horizontal()).push(action);
    }
    container(header).width(Length::Fill).padding(pad4(0.0, 0.0, 12.0, 0.0)).into()
}

/// Cover art: an image, or a placeholder with a note when none exists.
pub fn cover<'a, Message: Clone + 'static>(
    art: Option<&iced::widget::image::Handle>,
    size: f32,
    radius: f32,
    c: Colors,
) -> Element<'a, Message> {
    let content: Element<Message> = match art {
        Some(handle) => iced::widget::image(handle.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced::ContentFit::Cover)
            .into(),
        None => container(icon::<Message>(Icon::Music, c.text_mute, size * 0.32))
            .center_x(Length::Fill).center_y(Length::Fill)
            .style(move |_| container_rounded(c.surface_hover, radius))
            .into(),
    };
    container(content)
        .width(size)
        .height(size)
        .clip(true)
        .style(move |_| container_rounded(c.surface, radius))
        .into()
}

fn container_rounded(background: Color, radius: f32) -> iced::widget::container::Style {
    iced::widget::container::Style {
        text_color: None,
        background: Some(iced::Background::Color(background)),
        border: iced::border::rounded(radius),
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

/// A rounded container with a custom background colour.
pub fn rounded_box<'a, Message: Clone + 'static>(
    content: impl Into<Element<'a, Message>>,
    background: Color,
    radius: f32,
    padding: impl Into<Padding>,
) -> Element<'a, Message> {
    container(content.into())
        .padding(padding)
        .style(move |_| container_rounded(background, radius))
        .into()
}

/// Empty state shown when a view has nothing to list.
pub fn empty_state<'a, Message: Clone + 'static>(glyph: Icon, title: String, hint: String, action: Option<Element<'a, Message>>, c: Colors) -> Element<'a, Message> {
    let icon_container = container(icon::<Message>(glyph, c.text_mute, 36.0))
        .center_x(88.0).center_y(88.0)
        .style(move |_| container_rounded(c.surface_hover, 28.0));
    let mut content = column![icon_container, label_semibold(title, 18.0, c.text), label(hint, 14.0, TextWeight::Soft, c)]
        .spacing(10)
        .align_x(Alignment::Center);
    if let Some(action) = action {
        content = content.push(iced::widget::space::vertical().height(6)).push(action);
    }
    container(content)
        .width(Length::Fill)
        .padding(pad4(48.0, 24.0, 48.0, 24.0))
        .center_x(Length::Fill)
        .into()
}

/// Row that highlights on hover and reports enter/exit for hover tracking.
pub fn hoverable<'a, Message: Clone + 'static>(
    content: impl Into<Element<'a, Message>>,
    on_enter: Message,
    on_exit: Message,
) -> Element<'a, Message> {
    mouse_area(container(content.into()).width(Length::Fill))
        .on_enter(on_enter)
        .on_exit(on_exit)
        .into()
}

/// Clickable row: plays on a single click, opens the context menu on right
/// click, tracks hover, and shows the pointer cursor so it is obviously
/// clickable. Buttons inside the row (love, more, …) consume their own clicks.
pub fn clickable_row<'a, Message: Clone + 'static>(
    content: impl Into<Element<'a, Message>>,
    on_click: Message,
    on_right_click: Message,
    on_enter: Message,
    on_exit: Message,
) -> Element<'a, Message> {
    mouse_area(container(content.into()).width(Length::Fill))
        .on_press(on_click)
        .on_right_press(on_right_click)
        .on_enter(on_enter)
        .on_exit(on_exit)
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}

/// "1 album", "3 albums": singular or plural with the count.
pub fn count(n: usize, singular: &'static str) -> String {
    if n == 1 {
        format!("{n} {singular}")
    } else {
        format!("{n} {singular}s")
    }
}

/// Format a number with thousands separators.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Human readable byte size.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Placeholder cover with an accent gradient — used in the onboarding screen.
pub fn logo_mark<'a, Message: Clone + 'static>(size: f32, c: Colors) -> Element<'a, Message> {
    container(icon::<Message>(Icon::Music, c.on_accent, size * 0.5))
        .center_x(size).center_y(size)
        .style(move |_| container_rounded(c.accent, size * 0.32))
        .into()
}
