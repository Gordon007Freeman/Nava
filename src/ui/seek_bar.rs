//! A custom seek bar: thin track, accent fill, round handle, drag-to-seek.

use iced::mouse::Cursor;
use iced::widget::canvas::{self, Canvas, Path, Program};
use iced::{Element, Length, Point, Rectangle, Size};

use super::theme::Colors;
use super::Message;

#[derive(Default)]
struct SeekState {
    dragging: bool,
    hovered: bool,
    /// Reused across frames; the geometry only re-rasterises when it changed.
    cache: canvas::Cache,
}

struct SeekProgram {
    position: f64,
    duration: f64,
    colors: Colors,
}

/// Build the seek bar for the given position (seconds) and duration (seconds).
pub fn seek_bar(position: f64, duration: f64, colors: Colors) -> Element<'static, Message> {
    Canvas::new(SeekProgram { position, duration, colors })
        .width(Length::Fill)
        .height(Length::Fixed(22.0))
        .into()
}

impl Program<Message> for SeekProgram {
    type State = SeekState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<iced::widget::canvas::Action<Message>> {
        use iced::widget::canvas::Action;
        let position_at = |point: Point| -> Option<f64> {
            if self.duration <= 0.0 {
                return None;
            }
            let fraction = ((point.x - bounds.x) / bounds.width).clamp(0.0, 1.0);
            Some(f64::from(fraction) * self.duration)
        };

        match event {
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                let hovered = cursor.is_over(bounds);
                let changed = hovered != state.hovered;
                state.hovered = hovered;
                if state.dragging {
                    if let Some(position) = position_at(*position) {
                        return Some(Action::publish(Message::SeekPreview(Some(position))).and_capture());
                    }
                }
                changed.then(|| Action::publish(Message::Noop))
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
                if !cursor.is_over(bounds) {
                    return None;
                }
                state.dragging = true;
                let message = cursor.position().and_then(position_at).map(|p| Message::SeekPreview(Some(p)));
                Some(Action::publish(message.unwrap_or(Message::Noop)).and_capture())
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
                if !state.dragging {
                    return None;
                }
                state.dragging = false;
                let message = match cursor.position().and_then(position_at) {
                    Some(position) => Message::Seek(position),
                    None => Message::SeekPreview(None),
                };
                Some(Action::publish(message).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<canvas::Geometry> {
        let geometry = state.cache.draw(renderer, bounds.size(), |frame| {
            let colors = self.colors;
            let height = 4.0;
            let y = bounds.height / 2.0 - height / 2.0;
            let radius = height / 2.0;
            let track = Path::rounded_rectangle(Point::new(0.0, y), Size::new(bounds.width, height), radius.into());
            frame.fill(&track, colors.surface_active);

            let fraction = if self.duration > 0.0 { (self.position / self.duration).clamp(0.0, 1.0) } else { 0.0 };
            let fill_width = bounds.width * fraction as f32;
            if fill_width > 0.0 {
                let fill = Path::rounded_rectangle(Point::new(0.0, y), Size::new(fill_width.max(height), height), radius.into());
                frame.fill(&fill, colors.accent);
            }

            let handle_radius = if state.dragging || state.hovered { 7.0 } else { 5.0 };
            let cx = (bounds.width * fraction as f32).clamp(handle_radius, (bounds.width - handle_radius).max(handle_radius));
            let handle = Path::circle(Point::new(cx, bounds.height / 2.0), handle_radius);
            frame.fill(&handle, colors.text);
        });
        vec![geometry]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(bounds) {
            iced::mouse::Interaction::Pointer
        } else {
            iced::mouse::Interaction::None
        }
    }
}
