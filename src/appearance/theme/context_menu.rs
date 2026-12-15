use iced::Border;

use super::Theme;
use crate::widget::context_menu::{Catalog, Style, StyleFn};

impl Catalog for Theme {
    type Class<'a> = StyleFn<'a, Self>;

    fn default<'a>() -> Self::Class<'a> {
        Box::new(|theme: &Theme| {
            if crate::screen::dashboard::terminal_skin_enabled() {
                return Style {
                    background: Some(
                        crate::screen::dashboard::terminal_background().into(),
                    ),
                    text_color: Some(
                        crate::screen::dashboard::terminal_foreground(),
                    ),
                    border: Border {
                        radius: 0.0.into(),
                        width: 1.5,
                        color: crate::screen::dashboard::terminal_foreground(),
                    },
                    ..Default::default()
                };
            }
            let mut style = super::container::buffer_text_input(theme);
            style.background = Some(theme.styles().general.background.into());
            style.border = Border {
                radius: 10.0.into(),
                width: 1.5,
                color: theme.styles().buffer.background_text_input,
            };
            style
        })
    }

    fn style(&self, class: &Self::Class<'_>) -> Style {
        class(self)
    }
}
