use std::time::{Duration, Instant};

use data::dashboard::BufferAction;
use data::time::rfc2822_from_timestamp;
use data::user::ChannelUsers;
use data::{Config, Server, User, isupport, message, target};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Shell, mouse};
use iced::widget::text::LineHeight;
use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Alignment, Border, Color, Length, padding};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::context_menu::{self, Context, UrlContext, UserContext};
use crate::widget::user_display::UserDisplay;
use crate::widget::{
    Element, Renderer, decorate, double_pass, message_content,
};
use crate::{Theme, font, theme};

#[derive(Debug, Clone)]
pub enum Event {
    ContextMenu(context_menu::Event),
    OpenChannel(Server, target::Channel, BufferAction),
    OpenUrl(String),
    ToggleExpand,
    HoldStart,
    HoldCancel,
    DragHoldStart,
    DragHoldCancel,
    DragWindow,
    Collapse,
    Expand,
    CopyText(String),
    DisableTopic,
}

#[derive(Debug, Clone)]
pub enum Message {
    ContextMenu(context_menu::Message),
    Link(message::Link),
    ToggleExpand,
    HoldStart,
    HoldCancel,
    DragHoldStart,
    DragHoldCancel,
    DragWindow,
    Collapse,
    Expand,
    CopyText(String),
    DisableTopic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopicMenuEntry {
    Copy,
    Hide,
    Remove,
}

pub fn update(message: Message) -> Option<Event> {
    match message {
        Message::ContextMenu(message) => {
            context_menu::update(message).map(Event::ContextMenu)
        }
        Message::Link(message::Link::Channel(
            server,
            channel,
            buffer_action,
        )) => Some(Event::OpenChannel(server, channel, buffer_action?)),
        Message::Link(message::Link::Url(url)) => Some(Event::OpenUrl(url)),
        Message::Link(message::Link::User(_, user)) => {
            Some(Event::ContextMenu(context_menu::Event::InsertNickname(
                user.nickname().to_owned(),
            )))
        }
        Message::ToggleExpand => Some(Event::ToggleExpand),
        Message::HoldStart => Some(Event::HoldStart),
        Message::HoldCancel => Some(Event::HoldCancel),
        Message::DragHoldStart => Some(Event::DragHoldStart),
        Message::DragHoldCancel => Some(Event::DragHoldCancel),
        Message::DragWindow => Some(Event::DragWindow),
        Message::Collapse => Some(Event::Collapse),
        Message::Expand => Some(Event::Expand),
        Message::CopyText(text) => Some(Event::CopyText(text)),
        Message::DisableTopic => Some(Event::DisableTopic),
        Message::Link(message::Link::GoToMessage(..))
        | Message::Link(message::Link::ExpandMessage(..))
        | Message::Link(message::Link::ContractMessage(..)) => None,
    }
}

pub fn view<'a>(
    server: &'a Server,
    chantypes: &'a [char],
    casemapping: isupport::CaseMap,
    prefix: &'a [isupport::PrefixMap],
    channel: &'a target::Channel,
    content: &'a message::Content,
    who: Option<&'a User>,
    time: Option<&'a Timestamp>,
    expanded: bool,
    collapsed: bool,
    users: Option<&'a ChannelUsers>,
    our_user: Option<&'a User>,
    config: &'a Config,
    theme: &'a Theme,
    registry: &'a dyn data::metadata::Registry,
    previews: &'a data::preview::Collection,
    channels_context: &'a dyn context_menu::ChannelsContext,
) -> Element<'a, Message> {
    let base_font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let topic_font_size = (base_font_size - 3.0).max(8.0);

    if collapsed {
        let collapsed_btn = button(
            container(
                text("\u{1F440}")
                    .line_height(LineHeight::Relative(1.0))
                    .size(22),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .width(38)
        .height(38)
        .style(|theme: &Theme, status| {
            let hovered = matches!(
                status,
                button::Status::Hovered | button::Status::Pressed
            );
            button::Style {
                background: Some(Color::TRANSPARENT.into()),
                text_color: theme.styles().text.primary.color,
                border: Border {
                    radius: 19.0.into(),
                    width: 1.0,
                    color: if hovered {
                        Color::WHITE
                    } else {
                        Color::from_rgb8(0x2c, 0x33, 0x3f)
                    },
                },
                ..Default::default()
            }
        })
        .on_press(Message::Expand);

        let placeholder = container(
            text("")
                .size(topic_font_size)
                .font(font::PRIMARY.clone()),
        )
        .width(Length::Fill);

        let row = row![
            container(placeholder)
                .width(Length::Fill)
                .padding(padding::vertical(6)),
            container(collapsed_btn)
                .align_y(Alignment::End)
                .align_x(Alignment::End),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::End);

        return container(row)
            .width(Length::Fill)
            .padding(padding::left(12).right(6).vertical(4))
            .style(|_: &Theme| container::Style::default())
            .into();
    }

    let set_by = expanded.then(|| {
        who.map(|user| {
            let user_in_channel = users.and_then(|users| users.resolve(user));

            let user_display = UserDisplay::new(
                user,
                config.buffer.nickname.show_access_levels,
                config.buffer.nickname.show_bot_icon,
                false,
                registry,
                &config.display.nickname,
                None,
                config.display.truncation_character,
                None,
                true,
            );

            let content = context_menu::user(
                user_display.into_element(
                    user, false, false, None, None, false, false, false,
                    theme, config,
                ),
                server,
                prefix,
                Some(channel),
                registry,
                previews,
                user,
                user_in_channel,
                our_user,
                None,
                config,
                theme,
                &config.actions.buffer.click_username,
            );

            let mut content = row![
                text("set by ")
                    .size(topic_font_size)
                    .font(font::PRIMARY.clone())
                    .style(move |theme: &Theme| {
                        iced::widget::text::Style {
                            color: theme::selectable_text::topic(theme).color,
                        }
                    }),
                content,
            ];

            if let Some(rfc2822) = time.and_then(|time| {
                rfc2822_from_timestamp(*time, TimeZone::system()).ok()
            }) {
                content = content.push(
                    text(format!(" at {rfc2822}"))
                        .size(topic_font_size)
                        .font(font::PRIMARY.clone())
                        .style(move |theme: &Theme| {
                            iced::widget::text::Style {
                                color: theme::selectable_text::topic(theme).color,
                            }
                        }),
                );
            }

            Element::new(content).map(Message::ContextMenu)
        })
    });

    let rich_topic = message_content::with_context_non_selectable(
        content,
        &[],
        server,
        registry,
        chantypes,
        casemapping,
        theme,
        Message::Link,
        None,
        theme::selectable_text::topic,
        theme::font_style::topic,
        Option::<fn(Color) -> Color>::None,
        move |link| {
            context_menu::Entry::link_list(
                link,
                Some(|user| {
                    let user_in_channel =
                        users.and_then(|users| users.resolve(user));

                    context_menu::Entry::user_list(
                        true,
                        user_in_channel,
                        our_user,
                        config.file_transfer.enabled,
                        context_menu::has_user_metadata(user, registry, config),
                        None,
                        false,
                    )
                }),
                Some(|_| context_menu::Entry::url_list(None)),
                Some(|server, channel| {
                    channels_context.channel_entries(server, channel)
                }),
            )
        },
        move |link, entry, length| {
            let context = Context::link(
                link,
                None,
                Some(|user| {
                    let current_user =
                        users.and_then(|users| users.resolve(user));

                    UserContext {
                        server,
                        prefix,
                        channel: Some(channel),
                        registry,
                        avatar: context_menu::user_avatar(
                            user,
                            registry,
                            previews,
                            config.metadata.avatar_size(),
                        ),
                        user,
                        current_user,
                        relayed_by: None,
                        message: None,
                    }
                }),
                Some(|url| UrlContext { url, message: None }),
                Some(|server, channel| {
                    channels_context.channel_context(server, channel, None)
                }),
            );

            entry
                .view(context, length, config, theme, false)
                .map(Message::ContextMenu)
        },
        None,
        config,
        None,
    );

    let text_area: Element<'a, Message> = if expanded {
        column![rich_topic, set_by.flatten()]
            .spacing(4)
            .width(Length::Fill)
            .into()
    } else {
        double_pass(
            container(
                text("").size(topic_font_size).font(font::PRIMARY.clone()),
            )
            .width(Length::Fill),
            container(rich_topic).width(Length::Fill).clip(true),
        )
    };

    let eye_btn_visual = button(
        container(
            text("\u{1F440}")
                .line_height(LineHeight::Relative(1.0))
                .size(22),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .padding(0)
    .width(36)
    .height(36)
    .style(|theme: &Theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let yellow = iced::Color::from_rgb8(0xe7, 0xc5, 0x5d);
        button::Style {
            background: None,
            text_color: theme.styles().text.primary.color,
            border: iced::Border {
                radius: 8.0.into(),
                width: if hovered { 1.5 } else { 0.0 },
                color: if hovered {
                    yellow
                } else {
                    iced::Color::TRANSPARENT
                },
            },
            ..Default::default()
        }
    });

    let eye_btn = decorate(
        mouse_area(eye_btn_visual)
            .on_exit(Message::HoldCancel)
            .on_right_press(Message::Collapse),
    )
            .update(
                |pressed_at: &mut Option<Instant>,
                 inner: &mut Element<'a, Message>,
                 tree: &mut Tree,
                 event: &iced::Event,
                 layout: Layout,
                 cursor: mouse::Cursor,
                 renderer: &Renderer,
                 shell: &mut Shell<'_, Message>,
                 viewport: &iced::Rectangle| {
                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );

                    match event {
                        iced::Event::Mouse(mouse::Event::ButtonPressed {
                            button: mouse::Button::Left,
                            ..
                        }) => {
                            if cursor.is_over(layout.bounds()) {
                                *pressed_at = Some(Instant::now());
                                shell.publish(Message::HoldStart);
                            }
                        }
                        iced::Event::Mouse(mouse::Event::ButtonReleased(
                            mouse::Button::Left,
                        )) => {
                            if let Some(start) = pressed_at.take() {
                                shell.publish(Message::HoldCancel);
                                if cursor.is_over(layout.bounds())
                                    && start.elapsed() < Duration::from_millis(450)
                                {
                                    shell.publish(Message::ToggleExpand);
                                }
                            }
                        }
                        _ => {}
                    }
                },
            );
    let text_area: Element<'a, Message> = decorate(text_area)
        .update(
            |pressed_at: &mut Option<(Instant, iced::Point)>,
             inner: &mut Element<'a, Message>,
             tree: &mut Tree,
             event: &iced::Event,
             layout: Layout,
             cursor: mouse::Cursor,
             renderer: &Renderer,
             shell: &mut Shell<'_, Message>,
             viewport: &iced::Rectangle| {
                const HOLD_DURATION: Duration = Duration::from_millis(450);
                const DRAG_DISTANCE: f32 = 4.0;

                match event {
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Left,
                        ..
                    }) if cursor.is_over(layout.bounds()) => {
                        if let Some(position) = cursor.position() {
                            *pressed_at = Some((Instant::now(), position));
                            shell.publish(Message::DragHoldStart);
                        }
                    }
                    iced::Event::Mouse(mouse::Event::CursorMoved {
                        position,
                    }) => {
                        if let Some((_, start)) = *pressed_at {
                            let dx = position.x - start.x;
                            let dy = position.y - start.y;
                            if dx * dx + dy * dy
                                >= DRAG_DISTANCE * DRAG_DISTANCE
                            {
                                *pressed_at = None;
                                shell.publish(Message::DragHoldCancel);
                                shell.publish(Message::DragWindow);
                                shell.capture_event();
                                return;
                            }
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Left,
                    )) => {
                        if let Some((started, _)) = pressed_at.take() {
                            shell.publish(Message::DragHoldCancel);
                            if started.elapsed() >= HOLD_DURATION {
                                shell.capture_event();
                                return;
                            }
                        }
                    }
                    _ => {}
                }

                inner.as_widget_mut().update(
                    tree, event, layout, cursor, renderer, shell, viewport,
                );
            },
        )
        .mouse_interaction(
            |_state: &Option<(Instant, iced::Point)>,
             inner: &Element<'a, Message>,
             tree: &Tree,
             layout: Layout,
             cursor: mouse::Cursor,
             viewport: &iced::Rectangle,
             renderer: &Renderer| {
                if cursor.is_over(layout.bounds()) {
                    if inner.as_widget().mouse_interaction(
                        tree, layout, cursor, viewport, renderer,
                    ) == mouse::Interaction::Pointer
                    {
                        mouse::Interaction::Pointer
                    } else {
                        mouse::Interaction::AllScroll
                    }
                } else {
                    mouse::Interaction::None
                }
            },
        )
        .into();

    let topic_text = content.text().into_owned();
    let text_area_container: Element<'a, Message> = container(text_area)
        .width(Length::Fill)
        .padding(padding::vertical(6))
        .into();
    let text_area_with_menu: Element<'a, Message> =
        crate::widget::context_menu::context_menu(
            crate::widget::context_menu::MouseButton::Right,
            crate::widget::context_menu::Anchor::Cursor,
            crate::widget::context_menu::ToggleBehavior::KeepOpen,
            None,
            text_area_container,
            vec![
                TopicMenuEntry::Copy,
                TopicMenuEntry::Hide,
                TopicMenuEntry::Remove,
            ],
            move |entry, length| {
                let (label, message): (&'static str, Message) = match entry {
                    TopicMenuEntry::Copy => (
                        crate::screen::dashboard::tr("Copy", "Copiar"),
                        Message::CopyText(topic_text.clone()),
                    ),
                    TopicMenuEntry::Hide => (
                        crate::screen::dashboard::tr("Hide", "Ocultar"),
                        Message::Collapse,
                    ),
                    TopicMenuEntry::Remove => (
                        crate::screen::dashboard::tr("Remove", "Remover"),
                        Message::DisableTopic,
                    ),
                };
                button(text(label))
                    .width(length)
                    .padding(config.context_menu.padding.entry)
                    .style(|theme, status| {
                        theme::button::context_menu_entry(
                            theme, status, false,
                        )
                    })
                    .on_press(message)
                    .into()
            },
        )
        .into();

    let bubble_content = row![
        text_area_with_menu,
        container(eye_btn)
            .align_y(Alignment::End)
            .align_x(Alignment::End),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_y(Alignment::End);
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    container(bubble_content)
        .width(Length::Fill)
        .padding(padding::left(12).right(6).vertical(4))
        .style(move |theme: &Theme| {
            let mut st = theme::container::buffer_text_input(theme);
            if line_skin {
                st.background = None;
                st.border = Border {
                    radius: 10.0.into(),
                    width: 1.5,
                    color: theme.styles().buffer.background_text_input,
                };
            }
            st
        })
        .into()
}
