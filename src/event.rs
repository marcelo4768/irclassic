use data::shortcut::KeyBind;
use iced::{Subscription, event, keyboard, mouse, window};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Copy,
    Escape,
    LeftClick,
    ResetFocus,
    UpdatePrimaryClipboard,
    Key(KeyBind, bool),
    Char(char),
}

pub fn events() -> Subscription<(window::Id, Event)> {
    event::listen_with(filtered_events)
}

fn is_modifier_only(key: &keyboard::Key) -> bool {
    matches!(
        key,
        keyboard::Key::Named(
            keyboard::key::Named::Alt
                | keyboard::key::Named::AltGraph
                | keyboard::key::Named::CapsLock
                | keyboard::key::Named::Control
                | keyboard::key::Named::Fn
                | keyboard::key::Named::FnLock
                | keyboard::key::Named::NumLock
                | keyboard::key::Named::ScrollLock
                | keyboard::key::Named::Shift
                | keyboard::key::Named::Symbol
                | keyboard::key::Named::SymbolLock
                | keyboard::key::Named::Meta
                | keyboard::key::Named::Hyper
                | keyboard::key::Named::Super
        )
    )
}

fn printable_char(
    key: &keyboard::Key,
    modified_key: &keyboard::Key,
    text: Option<&str>,
) -> Option<char> {
    let single = |value: &str| {
        let mut chars = value.chars();
        let ch = chars.next()?;
        (chars.next().is_none() && !ch.is_control()).then_some(ch)
    };

    text.and_then(single)
        .or_else(|| match modified_key {
            keyboard::Key::Character(c) => single(c),
            _ => None,
        })
        .or_else(|| match key {
            keyboard::Key::Character(c) => single(c),
            _ => None,
        })
}

fn filtered_events(
    event: iced::Event,
    status: iced::event::Status,
    window: window::Id,
) -> Option<(window::Id, Event)> {
    let ignored = |status| matches!(status, iced::event::Status::Ignored);

    let recognized = match &event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        }) => Some(Event::Escape),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(c),
            modifiers,
            ..
        }) if c.as_str() == "c" && modifiers.command() => Some(Event::Copy),
        // Enter consumed by a focused text input (for example the inbox
        // `on_submit`) must never leak into global keyboard handlers such as
        // the right-panel user list or sidebar navigation.
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Enter),
            ..
        }) if !ignored(status) => None,
        iced::Event::Mouse(mouse::Event::ButtonPressed {
            button: mouse::Button::Left,
            ..
        }) if ignored(status) => Some(Event::LeftClick),
        iced::Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        )) if cfg!(target_os = "linux") && ignored(status) => {
            Some(Event::UpdatePrimaryClipboard)
        }
        // Any other mouse press (a captured left click, or a right click)
        // exits message focus
        iced::Event::Mouse(mouse::Event::ButtonPressed {
            button: mouse::Button::Left | mouse::Button::Right,
            ..
        }) => Some(Event::ResetFocus),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            modifiers,
            text,
            repeat,
            ..
        }) => {
            if ignored(status)
                && !modifiers.command()
                && !modifiers.control()
                && !modifiers.alt()
                && !modifiers.logo()
                && let Some(ch) =
                    printable_char(key, modified_key, text.as_deref())
            {
                return Some((window, Event::Char(ch)));
            }

            if is_modifier_only(key) {
                None
            } else {
                Some(Event::Key(
                    KeyBind::from((key.clone(), *modifiers)),
                    *repeat,
                ))
            }
        }

        _ => None,
    };

    recognized.map(|event| (window, event))
}
