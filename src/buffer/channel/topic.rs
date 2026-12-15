use std::time::{Duration, Instant};

use data::dashboard::BufferAction;
use data::time::rfc2822_from_timestamp;
use data::user::ChannelUsers;
use data::{Config, Server, User, isupport, message, target};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Shell, mouse};
use iced::widget::text::LineHeight;
use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Alignment, Color, Length, padding};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::context_menu::{self, Context, UrlContext, UserContext};
use crate::widget::user_display::UserDisplay;
use crate::widget::{
    Element, Renderer, decorate, double_pass, message_content, selectable_text,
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
}

#[derive(Debug, Clone)]
pub enum Message {
    ContextMenu(context_menu::Message),
    Link(message::Link),
    ToggleExpand,
    HoldStart,
    HoldCancel,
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
    right_panel_hidden: bool,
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
                    user, false, false, None, None, false, true, false, theme,
                    config,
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
                selectable_text("set by ")
                    .size(topic_font_size)
                    .font(font::PRIMARY.clone())
                    .style(theme::selectable_text::topic),
                content,
            ];

            if let Some(rfc2822) = time.and_then(|time| {
                rfc2822_from_timestamp(*time, TimeZone::system()).ok()
            }) {
                content = content.push(
                    selectable_text(format!(" at {rfc2822}"))
                        .size(topic_font_size)
                        .font(font::PRIMARY.clone())
                        .style(theme::selectable_text::topic),
                );
            }

            Element::new(content).map(Message::ContextMenu)
        })
    });

    let rich_topic = message_content::with_context(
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

    let eye_btn =
        decorate(mouse_area(eye_btn_visual).on_exit(Message::HoldCancel))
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
                                    && start.elapsed() < Duration::from_secs(1)
                                {
                                    shell.publish(Message::ToggleExpand);
                                }
                            }
                        }
                        _ => {}
                    }
                },
            );
    let bubble_content = row![
        container(text_area)
            .width(Length::Fill)
            .padding(padding::vertical(6)),
        container(eye_btn)
            .align_y(Alignment::End)
            .align_x(Alignment::End),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_y(Alignment::End);
    let right_reserve = if right_panel_hidden {
        let panel_width = config
            .buffer
            .channel
            .nicklist
            .width
            .unwrap_or(228.0)
            .max(228.0);
        panel_width + 8.0
    } else {
        8.0
    };

    container(
        container(bubble_content)
            .width(Length::Fill)
            .padding(padding::left(12).right(6).vertical(4))
            .style(theme::container::buffer_text_input),
    )
    .width(Length::Fill)
    .padding(padding::top(8).bottom(4).left(8).right(right_reserve))
    .into()
}
