//! Colours, typography and reusable style functions.
//!
//! Nava has one visual language: near-black surfaces, hairline borders, a single
//! accent colour (fixed or derived from the current album art) and Inter for text.

use iced::border::{self, Border};
use iced::widget::{button, container, scrollable, slider, text_input, toggler};
use iced::{Background, Color, Shadow, Theme, theme::Palette};

/// Font families bundled with the application.
/// Name of the bundled typeface; its weights are faces of this single family.
pub const FONT_FAMILY: &str = "Inter";
pub const FONT_REGULAR: iced::Font = iced::Font::with_name(FONT_FAMILY);
pub const FONT_MEDIUM: iced::Font = iced::Font { weight: iced::font::Weight::Medium, ..FONT_REGULAR };
pub const FONT_SEMIBOLD: iced::Font = iced::Font { weight: iced::font::Weight::Semibold, ..FONT_REGULAR };
pub const FONT_BOLD: iced::Font = iced::Font { weight: iced::font::Weight::Bold, ..FONT_REGULAR };

/// Type scale in logical pixels.
pub const TEXT_XS: f32 = 11.0;
pub const TEXT_SM: f32 = 12.5;
pub const TEXT_BASE: f32 = 14.0;
pub const TEXT_MD: f32 = 15.0;
pub const TEXT_LG: f32 = 18.0;
pub const TEXT_XL: f32 = 24.0;
pub const TEXT_2XL: f32 = 32.0;

/// Layout metrics.
pub const RADIUS_SM: f32 = 8.0;
pub const RADIUS_MD: f32 = 12.0;
pub const RADIUS_LG: f32 = 16.0;
pub const SIDEBAR_WIDTH: f32 = 232.0;
pub const PLAYER_HEIGHT: f32 = 92.0;
pub const ROW_HEIGHT: f32 = 46.0;

/// Every colour the UI uses, resolved for the active theme.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub is_dark: bool,
    /// Window background.
    pub bg: Color,
    /// Cards and elevated surfaces.
    pub surface: Color,
    /// Hovered rows and subtle controls.
    pub surface_hover: Color,
    /// Pressed/selected states.
    pub surface_active: Color,
    /// Hairline borders.
    pub border: Color,
    /// Slightly stronger border for focused inputs.
    pub border_strong: Color,
    pub text: Color,
    pub text_soft: Color,
    pub text_mute: Color,
    pub accent: Color,
    /// Text drawn on top of the accent colour.
    pub on_accent: Color,
    pub accent_soft: Color,
    pub danger: Color,
    pub love: Color,
    /// Backdrop behind modals and context menus.
    pub overlay: Color,
    pub shadow: Color,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Relative luminance (sRGB) of a colour, approximated with gamma-decoded averages.
fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// Adjust an accent so it stays readable on the given background.
fn tune_accent(accent: Color, dark: bool) -> Color {
    let l = luminance(accent);
    let mut c = accent;
    if dark {
        if l < 0.42 {
            c = mix(c, Color::WHITE, (0.42 - l) * 1.4);
        } else if l > 0.88 {
            c = mix(c, Color::BLACK, (l - 0.88) * 1.5);
        }
    } else if l > 0.62 {
        c = mix(c, Color::BLACK, (l - 0.62) * 1.6);
    } else if l < 0.18 {
        c = mix(c, Color::WHITE, (0.18 - l) * 1.5);
    }
    c
}

impl Colors {
    pub fn dark(accent: Color) -> Self {
        let accent = tune_accent(accent, true);
        Self {
            is_dark: true,
            bg: Color::from_rgb(0.055, 0.055, 0.067),
            surface: Color::from_rgb(0.094, 0.094, 0.110),
            surface_hover: Color::from_rgb(0.135, 0.135, 0.155),
            surface_active: Color::from_rgb(0.170, 0.170, 0.195),
            border: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
            border_strong: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
            text: Color::from_rgb(0.93, 0.93, 0.94),
            text_soft: Color::from_rgb(0.66, 0.66, 0.70),
            text_mute: Color::from_rgb(0.46, 0.46, 0.51),
            accent,
            on_accent: if luminance(accent) > 0.72 { Color::from_rgb(0.08, 0.08, 0.1) } else { Color::WHITE },
            accent_soft: with_alpha(accent, 0.16),
            danger: Color::from_rgb(0.96, 0.42, 0.42),
            love: Color::from_rgb(0.98, 0.37, 0.50),
            overlay: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            shadow: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
        }
    }

    pub fn light(accent: Color) -> Self {
        let accent = tune_accent(accent, false);
        Self {
            is_dark: false,
            bg: Color::from_rgb(0.965, 0.962, 0.972),
            surface: Color::from_rgb(1.0, 1.0, 1.0),
            surface_hover: Color::from_rgb(0.93, 0.93, 0.95),
            surface_active: Color::from_rgb(0.89, 0.89, 0.92),
            border: Color::from_rgba(0.0, 0.0, 0.0, 0.07),
            border_strong: Color::from_rgba(0.0, 0.0, 0.0, 0.16),
            text: Color::from_rgb(0.09, 0.09, 0.11),
            text_soft: Color::from_rgb(0.36, 0.36, 0.40),
            text_mute: Color::from_rgb(0.56, 0.56, 0.60),
            accent,
            on_accent: if luminance(accent) > 0.72 { Color::from_rgb(0.08, 0.08, 0.1) } else { Color::WHITE },
            accent_soft: with_alpha(accent, 0.14),
            danger: Color::from_rgb(0.80, 0.25, 0.28),
            love: Color::from_rgb(0.86, 0.22, 0.38),
            overlay: Color::from_rgba(0.1, 0.1, 0.12, 0.45),
            shadow: Color::from_rgba(0.1, 0.1, 0.15, 0.18),
        }
    }

    /// Derive the accent from a cover's dominant colour.
    pub fn with_art_color(base: Color, dominant: Option<[u8; 3]>, dark: bool) -> Color {
        let Some(rgb) = dominant else { return tune_accent(base, dark) };
        let art = Color::from_rgb8(rgb[0], rgb[1], rgb[2]);
        let saturation = {
            let max = art.r.max(art.g).max(art.b);
            let min = art.r.min(art.g).min(art.b);
            if max > 0.0 { (max - min) / max } else { 0.0 }
        };
        if saturation < 0.18 {
            return tune_accent(base, dark);
        }
        let blended = mix(art, base, 0.35);
        tune_accent(blended, dark)
    }

    /// The iced theme used by built-in widgets.
    pub fn theme(&self) -> Theme {
        Theme::custom(
            "nava",
            Palette {
                background: self.bg,
                text: self.text,
                primary: self.accent,
                success: self.accent,
                warning: Color::from_rgb(0.95, 0.72, 0.30),
                danger: self.danger,
            },
        )
    }

    pub fn text_color_for(&self, weight: TextWeight) -> Color {
        match weight {
            TextWeight::Normal => self.text,
            TextWeight::Soft => self.text_soft,
            TextWeight::Mute => self.text_mute,
            TextWeight::Accent => self.accent,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWeight {
    Normal,
    Soft,
    Mute,
    Accent,
}

// ---- Shared style functions ---------------------------------------------------------

pub fn hairline(c: &Colors) -> Border {
    Border {
        color: c.border,
        width: 1.0,
        radius: RADIUS_MD.into(),
    }
}

pub fn rounded(radius: f32) -> Border {
    border::rounded(radius)
}

/// Invisible button that lights up on hover (icon buttons, nav entries).
pub fn ghost_button(c: Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Active => None,
            button::Status::Hovered => Some(Background::Color(c.surface_hover)),
            button::Status::Pressed => Some(Background::Color(c.surface_active)),
            button::Status::Disabled => None,
        };
        button::Style {
            background,
            text_color: c.text,
            border: border::rounded(RADIUS_SM),
            shadow: Shadow::default(),
            snap: false,
        }
    }
}

/// Pill-shaped accent button (primary actions).
pub fn accent_button(c: Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let base = match status {
            button::Status::Active => c.accent,
            button::Status::Hovered => mix(c.accent, Color::WHITE, 0.08),
            button::Status::Pressed => mix(c.accent, Color::BLACK, 0.12),
            button::Status::Disabled => c.surface_active,
        };
        button::Style {
            background: Some(Background::Color(base)),
            text_color: c.on_accent,
            border: border::rounded(999.0),
            shadow: Shadow::default(),
            snap: false,
        }
    }
}

/// Neutral outlined/tonal button.
pub fn tonal_button(c: Colors) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Active => Some(Background::Color(c.surface_hover)),
            button::Status::Hovered => Some(Background::Color(c.surface_active)),
            button::Status::Pressed => Some(Background::Color(c.surface_active)),
            button::Status::Disabled => Some(Background::Color(c.surface)),
        };
        button::Style {
            background,
            text_color: c.text,
            border: border::rounded(999.0),
            shadow: Shadow::default(),
            snap: false,
        }
    }
}

/// Rounded square card surface.
pub fn card(c: Colors) -> container::Style {
    container::Style {
        text_color: None,
        background: Some(Background::Color(c.surface)),
        border: border::rounded(RADIUS_LG),
        shadow: Shadow::default(),
        snap: false,
    }
}

/// Floating panel (context menus, popovers).
pub fn floating_panel(c: Colors) -> container::Style {
    container::Style {
        text_color: Some(c.text),
        background: Some(Background::Color(if c.is_dark { Color::from_rgb(0.13, 0.13, 0.15) } else { Color::WHITE })),
        border: Border {
            color: c.border_strong,
            width: 1.0,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow {
            color: c.shadow,
            offset: iced::Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        snap: false,
    }
}

pub fn search_input(c: Colors) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(c.surface),
            border: Border {
                color: if focused { c.border_strong } else { c.border },
                width: 1.0,
                radius: 999.0.into(),
            },
            icon: c.text_mute,
            placeholder: c.text_mute,
            value: c.text,
            selection: c.accent_soft,
        }
    }
}

pub fn plain_input(c: Colors) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(c.surface),
            border: Border {
                color: if focused { c.accent } else { c.border_strong },
                width: 1.0,
                radius: RADIUS_SM.into(),
            },
            icon: c.text_mute,
            placeholder: c.text_mute,
            value: c.text,
            selection: c.accent_soft,
        }
    }
}

/// Seek bar and volume slider: a thin track with a round handle.
pub fn slider_style(c: Colors) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let hovered = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
        slider::Style {
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: if hovered { 7.0 } else { 5.5 } },
                background: Background::Color(c.text),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
            rail: slider::Rail {
                backgrounds: (Background::Color(c.accent), Background::Color(c.surface_active)),
                width: 4.0,
                border: Border::default(),
            },
        }
    }
}

pub fn scroll_style(c: Colors) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_, _| {
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(c.surface_active),
                border: Border::default(),
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: Background::Color(c.surface_hover),
                border: Border::default(),
                shadow: Shadow::default(),
                icon: c.text,
            },
        }
    }
}

pub fn toggle_style(c: Colors) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_, status| {
        let on = match status {
            toggler::Status::Active { is_toggled }
            | toggler::Status::Hovered { is_toggled }
            | toggler::Status::Disabled { is_toggled } => is_toggled,
        };
        toggler::Style {
            background: Background::Color(if on { c.accent } else { c.surface_active }),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: Background::Color(if on { c.on_accent } else { c.text_soft }),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: None,
            border_radius: Some(border::Radius::from(999.0)),
            padding_ratio: 0.1,
        }
    }
}

pub fn slider_track_color(c: &Colors) -> Color {
    c.surface_active
}

/// Convenience to build an `iced::Padding` with the same value on every side.
pub fn pad(v: f32) -> iced::Padding {
    iced::Padding::new(v)
}

/// Padding with separate horizontal and vertical values.
pub fn pad_xy(x: f32, y: f32) -> iced::Padding {
    iced::Padding { top: y, right: x, bottom: y, left: x }
}

/// Padding in CSS order: top, right, bottom, left.
pub fn pad4(top: f32, right: f32, bottom: f32, left: f32) -> iced::Padding {
    iced::Padding { top, right, bottom, left }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_is_tuned_for_contrast_on_dark() {
        let dark = Colors::dark(Color::BLACK);
        assert!(luminance(dark.accent) >= 0.4);
        let light = Colors::light(Color::WHITE);
        assert!(luminance(light.accent) <= 0.65);
    }

    #[test]
    fn art_color_ignores_grey_covers() {
        let base = Color::from_rgb(0.49, 0.42, 1.0);
        assert_eq!(Colors::with_art_color(base, Some([128, 128, 128]), true), tune_accent(base, true));
        let vivid = Colors::with_art_color(base, Some([220, 40, 60]), true);
        assert_ne!(vivid, tune_accent(base, true));
    }
}
