use super::message_view::{ChannelQueryLayout, TargetInfo};
use super::{context_menu, input_view, message_focus, scroll_view, typing};
use crate::Theme;
use crate::widget::{Element, decorate};
use data::buffer::{self, BuffersContext};
use data::client::{self, ClientsContext};
use data::dashboard::BufferAction;
use data::history::filter::FilterChain;
use data::history::{self, model, storage};
use data::preview::{self, Previews};
use data::server::Server;
use data::target::{self, Target};
use data::user::{ChannelUsers, Nick};
use data::{Config, Image, Preview, User, message};
use iced::advanced::widget as advanced_widget;
use iced::advanced::widget::operation::focusable;
use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{Alignment, Length, Size, Task, padding};

use crate::{font, theme};
mod topic;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RightPanelMode {
    #[default]
    NickList,
    Emojis,
    BuffersList,
    Hidden,
}
impl RightPanelMode {
    pub fn next(self) -> Self {
        match self {
            Self::NickList => Self::Emojis,
            Self::Emojis => Self::BuffersList,
            Self::BuffersList => Self::Hidden,
            Self::Hidden => Self::NickList,
        }
    }
}
#[derive(Debug, Clone)]
pub enum Message {
    RightPanel(super::right_panel::Action),
    ScrollView(scroll_view::Message),
    InputView(input_view::Message),
    ContextMenu(context_menu::Message),
    Topic(topic::Message),
    FilehostUploadDone { id: u32, url: Option<String> },
    FilesDropped(Vec<std::path::PathBuf>),
    ToggleUserList,
    OpenSidebarBuffer(buffer::Upstream),
    CloseSidebarBuffer(buffer::Upstream),
    SelectEmojiCategory(crate::emoji::Category),
    InsertPanelEmoji(String),
    SelectNick(Nick),
    SelectNickOnly(Nick),
    SelectAndOpenContextMenu(Nick, context_menu::Message),
    NickListMove(i32),
    NickListJumpChar(char),
    NickListOpenSelected,
    ClearNickSelection,
    NickListScrolled(iced::widget::scrollable::Scroll),
    ToggleNicklistAutoHide,
    NickListHoverEnter,
    NickListHoverExit,
    NickListHideAfterDelay(u64),
    NickListSearchChanged(String),
    FocusNickListSearch,
    BlurNickListSearch,
    NickListSearchTab,
    TopicHoldTick(u64),
    TopicDragHoldTick(u64),
    TopicScroll(f32),
    ToggleTerminalRightPanel,
    TerminalZoneEnter(u8),
    TerminalZoneExit(u8),
    TerminalZoneHideDelay(u8, u64),
    WakeGraphicalInbox(Option<char>),
    GraphicalInboxHoverEnter,
    GraphicalInboxHoverExit,
    GraphicalInboxHideAfterDelay(u64),
}
fn terminal_text_style() -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(crate::screen::dashboard::terminal_foreground()),
    }
}

fn terminal_control<'a>(
    label: &'static str,
    action: super::right_panel::Action,
) -> Element<'a, Message> {
    button(
        text(label)
            .font(font::PRIMARY.clone())
            .size(14)
            .style(|_| terminal_text_style()),
    )
    .padding([2, 6])
    .style(theme::button::bare)
    .on_press(Message::RightPanel(action))
    .into()
}

fn terminal_horizontal_rule<'a>() -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(|_| container::Style {
            background: Some(crate::screen::dashboard::terminal_rule().into()),
            ..Default::default()
        })
        .into()
}

fn terminal_vertical_rule<'a>() -> Element<'a, Message> {
    container(Space::new().width(Length::Fixed(1.0)).height(Length::Fill))
        .width(Length::Fixed(1.0))
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(crate::screen::dashboard::terminal_rule().into()),
            ..Default::default()
        })
        .into()
}

fn terminal_topic_box<'a>(
    topic: String,
    scroll_id: iced::widget::Id,
) -> Element<'a, Message> {
    let topic_scroll: Element<'a, Message> = iced::widget::Scrollable::new(
        container(
            text(topic)
                .font(font::PRIMARY.clone())
                .size(12)
                .line_height(iced::widget::text::LineHeight::Relative(1.18))
                .style(|_| terminal_text_style()),
        )
        .width(Length::Fill)
        .padding(0),
    )
    .id(scroll_id)
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::default()
            .width(0)
            .scroller_width(0),
    ))
    .style(theme::scrollable::hidden)
    .into();

    let interactive_topic = decorate(topic_scroll).update(
        |scroll_offset: &mut f32,
         inner: &mut Element<'a, Message>,
         tree: &mut iced::advanced::widget::Tree,
         event: &iced::Event,
         layout: iced::advanced::Layout,
         cursor: iced::mouse::Cursor,
         renderer: &crate::widget::Renderer,
         shell: &mut iced::advanced::Shell<'_, Message>,
         viewport: &iced::Rectangle| {
            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);

            if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key,
                ..
            }) = event
                && cursor.is_over(layout.bounds())
            {
                let delta = match key {
                    iced::keyboard::Key::Named(
                        iced::keyboard::key::Named::ArrowUp,
                    ) => Some(-20.0),
                    iced::keyboard::Key::Named(
                        iced::keyboard::key::Named::ArrowDown,
                    ) => Some(20.0),
                    _ => None,
                };

                if let Some(d) = delta {
                    *scroll_offset = (*scroll_offset + d).max(0.0);
                    shell.publish(Message::TopicScroll(*scroll_offset));
                }
            }
        },
    );

    container(interactive_topic)
        .width(Length::Fill)
        .height(Length::Fixed(59.0))
        .padding(8)
        .align_y(Alignment::Center)
        .into()
}

fn terminal_window_controls_box<'a>(is_fullscreen: bool) -> Element<'a, Message> {
    let drag_area = iced::widget::mouse_area(
        Space::new().width(Length::Fill).height(Length::Fixed(59.0)),
    )
    .on_press(Message::RightPanel(super::right_panel::Action::DragWindow));

    let max_btn: Element<'a, Message> = if is_fullscreen {
        terminal_control("❐", super::right_panel::Action::MaximizeWindow)
    } else {
        iced::widget::mouse_area(terminal_control(
            "□",
            super::right_panel::Action::MaximizeWindow,
        ))
        .on_right_press(Message::RightPanel(
            super::right_panel::Action::ToggleFullscreenWindow,
        ))
        .into()
    };

    container(
        row![
            drag_area,
            terminal_control("─", super::right_panel::Action::MinimizeWindow),
            max_btn,
            terminal_control("✕", super::right_panel::Action::CloseWindow),
        ]
        .spacing(12)
        .padding(padding::right(14))
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(59.0))
    .align_y(Alignment::Center)
    .into()
}

fn terminal_send_corner_box<'a>() -> Element<'a, Message> {
    if crate::screen::dashboard::load_send_button_mode()
        == crate::screen::dashboard::SendButtonMode::Off
    {
        return iced::widget::Space::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }
    let send_btn = button(
        container(
            text("Send")
                .font(font::PRIMARY.clone())
                .size(15)
                .style(|_| terminal_text_style()),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(0)
    .style(theme::button::bare)
    .on_press(Message::InputView(input_view::Message::Send));

    let send_area = iced::widget::mouse_area(send_btn)
        .interaction(iced::mouse::Interaction::Pointer)
        .on_exit(Message::InputView(input_view::Message::SmileyPressCancel))
        .on_middle_press(Message::InputView(
            input_view::Message::TogglePanelEmojis,
        ));

    let interactive = decorate(send_area).update(
        |pressed_at: &mut Option<std::time::Instant>,
         inner: &mut Element<'a, Message>,
         tree: &mut iced::advanced::widget::Tree,
         event: &iced::Event,
         layout: iced::advanced::Layout,
         cursor: iced::mouse::Cursor,
         renderer: &crate::widget::Renderer,
         shell: &mut iced::advanced::Shell<'_, Message>,
         viewport: &iced::Rectangle| {
            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);

            match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed {
                    button: iced::mouse::Button::Right,
                    ..
                }) => {
                    if cursor.is_over(layout.bounds()) {
                        *pressed_at = Some(std::time::Instant::now());
                        shell.publish(Message::InputView(
                            input_view::Message::SmileyPressStart,
                        ));
                    }
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Right,
                )) => {
                    if let Some(start) = pressed_at.take() {
                        shell.publish(Message::InputView(
                            input_view::Message::SmileyPressCancel,
                        ));
                        if cursor.is_over(layout.bounds())
                            && start.elapsed()
                                < std::time::Duration::from_secs(1)
                        {
                            shell.publish(Message::ToggleTerminalRightPanel);
                        }
                    }
                }
                _ => {}
            }
        },
    );

    container(interactive)
        .width(Length::Fill)
        .height(Length::Fixed(59.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

pub enum Event {
    DisconnectServer(Server),
    DisableTopicBar,
    PanelSetting(super::right_panel::PanelSetting),
    SaveAndReloadConfig,
    ContextMenu(context_menu::Event),
    OpenBuffers(Server, Vec<(Target, BufferAction)>),
    OpenInternalBuffer(buffer::Internal),
    SidebarAction(crate::screen::dashboard::sidebar::Message),
    ToggleSidebar,
    ToggleSidebarVisibility,
    ToggleUserList,
    OpenServer(String),
    OpenServerStatus(Server),
    Reconnect(Server),
    LeaveBuffers(Vec<Target>, Option<String>),
    RequestOlderChathistory,
    PreviewChanged,
    HidePreview(history::Kind, history::Id, message::Time, url::Url),
    MarkAsRead(history::Kind),
    OpenUrl(String),
    ImagePreview(Image),
    ExpandMessage(message::Time, history::Id),
    ContractMessage(message::Time, history::Id),
    GoToMessage(buffer::Upstream, message::MessageLink, BufferAction),
    OpenQuery(Server, target::Query),
    CloseQuery(Server, target::Query),
    CloseChannel(Server, target::Channel),
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    ResizeRightPanel(f32),
    InputSent {
        open_buffers: Vec<(Target, BufferAction)>,
        was_join_command: bool,
    },
    FilehostUpload {
        server: Server,
        target: Option<Target>,
        file_paths: Vec<std::path::PathBuf>,
        upload_ids: Vec<u32>,
        abort_registrations: Vec<futures::future::AbortRegistration>,
    },
}

pub fn view<'a>(
    state: &'a Channel,
    typing_animation: Option<&'a typing::Animation>,
    clients: &'a data::client::Map,
    models: &'a model::Manager,
    previews: &'a preview::Collection,
    filter_chain: FilterChain,
    settings: Option<&'a buffer::Settings>,
    config: &'a Config,
    theme: &'a Theme,
    is_focused: bool,
    sidebar: &'a crate::screen::dashboard::sidebar::Sidebar,
    channels_context: &'a dyn context_menu::ChannelsContext,
    nicklist_auto_hide: bool,
    buffer_history: &'a std::collections::VecDeque<buffer::Upstream>,
    buttons_in_sidebar: bool,
) -> Element<'a, Message> {
    let server = &state.server;
    let connected = matches!(clients.status(server), client::Status::Connected);
    let can_send_reactions = clients.get_server_can_send_reactions(server);
    let can_send_unreactions = clients.get_server_can_send_unreactions(server);
    let can_redact = clients.get_server_can_redact(server);
    let can_send_replies = clients.get_server_can_send_replies(server);
    let chantypes = clients.get_server_chantypes_or_default(server);
    let casemapping = clients.get_server_casemapping_or_default(server);
    let prefix = clients.get_server_prefix_or_default(server);
    let registry = clients.get_registry(server);
    let channel = &state.target;
    let confirm_message_delivery = clients.get_server_supports_echoes(server)
        && clients
            .get_server_config(server)
            .is_some_and(|server_config| {
                server_config
                    .confirm_message_delivery
                    .is_target_channel_included(channel, server, casemapping)
            });
    let our_nick = clients.nickname(&state.server);

    let our_user = our_nick.cloned().map(User::from).and_then(|user| {
        clients.resolve_user_attributes(&state.server, channel, &user)
    });
    let show_typing = clients.get_server_show_typing(server);
    let typing_style = config.buffer.typing.style;
    let typing_text = state.typing_text(clients, filter_chain);
    let has_typing_text = typing_text.is_some();

    let users = clients.get_channel_users(&state.server, channel);

    let chathistory_state =
        clients.get_chathistory_state(server, &channel.to_target());

    let previews = Previews::new(
        previews,
        channel.as_targetref(),
        server,
        &config.preview,
        casemapping,
    );

    let message_formatter = ChannelQueryLayout {
        config,
        chantypes,
        casemapping,
        prefix,
        registry,
        confirm_message_delivery,
        can_send_reactions,
        can_send_unreactions,
        can_redact,
        can_send_replies,
        our_nick,
        connected,
        server,
        theme,
        previews,
        target: TargetInfo::Channel {
            users,
            channel,
            our_user,
        },
    };

    let terminal = crate::screen::dashboard::terminal_skin_enabled();
    let _line_skin = crate::screen::dashboard::line_skin_enabled();

    let graphical_panel_mode =
        crate::screen::dashboard::load_graphical_panel_mode();
    let effective_panel_auto_hide = if terminal {
        nicklist_auto_hide
    } else {
        matches!(
            graphical_panel_mode,
            crate::screen::dashboard::ZoneMode
::Auto
        )
    };

    let show_right_panel = if !terminal
        && matches!(
            graphical_panel_mode,
            crate::screen::dashboard::ZoneMode
::Off
        ) {
        false
    } else if effective_panel_auto_hide {
        (state.nicklist_hovered || state.nicklist_pinned)
            && state.right_panel.mode != super::right_panel::Mode::Hidden
    } else {
        state.right_panel.mode != super::right_panel::Mode::Hidden
    };

    let messages = container(
        scroll_view::view(
            &state.scroll_view,
            state.message_focus.focused(),
            history::KindRef::Channel(&state.server, channel),
            models,
            Some(previews),
            Some(|preview: &Preview, source: &message::Source| {
                preview.visible_for_source(
                    source,
                    Some(channel),
                    Some(server),
                    casemapping,
                    previews.cards_visibility(),
                    previews.images_visibility(),
                    &config.preview,
                )
            }),
            chathistory_state,
            typing::reserved_bottom_padding(
                has_typing_text,
                typing_style,
                config,
            ),
            !show_right_panel,
            config,
            theme,
            message_formatter,
            clients.get_registry(&state.server),
            channels_context,
        )
        .map(Message::ScrollView),
    )
    .width(Length::FillPortion(2))
    .height(Length::Fill);

    let show_graphical_topic = if terminal {
        true
    } else {
        matches!(
            crate::screen::dashboard::load_graphical_topic_mode(),
            crate::screen::dashboard::TopicMode::On
        )
    };

    let maybe_topic = show_graphical_topic
        .then(|| {
            topic(
                state,
                clients,
                users,
                our_user,
                settings,
                config,
                theme,
                previews.collection(),
                channels_context,
            )
        })
        .flatten();

    let graphical_inbox_mode =
        crate::screen::dashboard::load_graphical_inbox_mode();

    let show_text_input = if terminal {
        true
    } else {
        let base_visible = match config.buffer.text_input.visibility {
            data::config::buffer::text_input::Visibility::Focused => is_focused,
            data::config::buffer::text_input::Visibility::Always => true,
        };
        match graphical_inbox_mode {
            crate::screen::dashboard::InboxMode::Always => base_visible,
            crate::screen::dashboard::InboxMode::Auto => {
                state.graphical_inbox_visible || !state.input_view.is_empty()
            }
        }
    };

    let typing = typing::view(typing_text, typing_animation, config, theme);

    let filehost_url = clients.get_filehost(server);

    let panel_widget: Element<'a, Message> = super::right_panel::view(
        &state.right_panel,
        !show_right_panel,
        buttons_in_sidebar,
        show_text_input,
        super::right_panel::ActiveContext::Channel {
            server,
            channel,
            prefix,
            registry: clients.get_registry(server),
            previews: previews.collection(),
            users,
            our_user,
            selected_nick: state.selected_nick.as_ref(),
        },
        state.input_view.recent_emojis(),
        clients,
        models,
        sidebar,
        config,
        theme,
    )
    .map(Message::RightPanel);

    let mut open_pms = Vec::new();
    if sidebar.hidden {
        for srv in clients.servers() {
            for query in models.visible_server_queries(srv) {
                let kind = history::Kind::Query(srv.clone(), query.clone());
                let has_unread = models.has_unread(&kind)
                    || sidebar.unread_buffers.contains(&kind)
                    || sidebar.highlight_buffers.contains(&kind);

                open_pms.push(input_view::PmPill {
                    server: srv.clone(),
                    query: query.clone(),
                    has_unread,
                });
            }
        }
    }

    let mut available_channels = Vec::new();
    if state.right_panel.show_recents_bar && state.input_view.is_empty() {
        for srv in clients.servers() {
            for ch in clients.get_channels(srv) {
                if srv == server && ch == channel {
                    continue;
                }
                let kind = history::Kind::Channel(srv.clone(), ch.clone());
                let has_unread = models.has_unread(&kind)
                    || sidebar.unread_buffers.contains(&kind);
                let has_highlight = models.has_highlight(&kind)
                    || sidebar.highlight_buffers.contains(&kind);

                available_channels.push(input_view::ChannelPill {
                    server: srv.clone(),
                    channel: ch.clone(),
                    has_unread,
                    has_highlight,
                });
            }
        }

        available_channels.sort_by_key(|pill| {
            buffer_history
                .iter()
                .position(|b| {
                    matches!(
                        b,
                        buffer::Upstream::Channel(s, c)
                            if s == &pill.server && c == &pill.channel
                    )
                })
                .unwrap_or(usize::MAX)
        });
    }

    let focused_channel_placeholder = Some(channel.to_string());

    let text_input = show_text_input.then(move || {
        input_view::view(
            input_view::InputBufferKind::Channel,
            &state.input_view,
            our_user,
            users,
            false,
            state.right_panel.show_recents_bar,
            focused_channel_placeholder,
            open_pms,
            available_channels,
            &state.server,
            registry,
            config,
            theme,
            filehost_url,
            sidebar.effective_right_panel_width(config),
            state.selected_nick.is_some()
                && state.right_panel.mode == super::right_panel::Mode::NickList,
        )
        .map(Message::InputView)
    });

    if terminal {
        use crate::screen::dashboard::{
            ZoneMode
, load_graphical_buttons_mode
,
            load_graphical_inbox_mode
, load_graphical_panel_mode
,
            load_graphical_topic_mode
,
        };

        let topic_mode = load_graphical_topic_mode
();
        let buttons_mode = load_graphical_buttons_mode
();
        let panel_mode = load_graphical_panel_mode
();
        let inbox_mode = load_graphical_inbox_mode
();

        let topic_visible = matches!(
            topic_mode,
            crate::screen::dashboard::TopicMode::On
        );
        let buttons_visible = match buttons_mode {
            ZoneMode
::On => true,
            ZoneMode
::Auto => state.term_zone_visible[1],
            ZoneMode
::Off => false,
        };
        let panel_visible = match panel_mode {
            ZoneMode
::On => {
                state.right_panel.mode != super::right_panel::Mode::Hidden
            }
            ZoneMode
::Auto => {
                state.term_zone_visible[2]
                    && state.right_panel.mode
                        != super::right_panel::Mode::Hidden
            }
            ZoneMode
::Off => false,
        };
        let inbox_visible = match inbox_mode {
            crate::screen::dashboard::InboxMode::Always => true,
            crate::screen::dashboard::InboxMode::Auto => {
                state.term_zone_visible[3]
            }
        };

        let topic_text = clients
            .get_channel_topic(server, channel)
            .and_then(|topic| topic.raw.clone())
            .filter(|topic| !topic.trim().is_empty())
            .unwrap_or_else(|| channel.to_string());

        let panel_w = sidebar.effective_right_panel_width(config);

        let drag_box = || -> Element<'a, Message> {
            iced::widget::mouse_area(
                container(
                    Space::new()
                        .width(Length::Fill)
                        .height(Length::Fixed(59.0)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(59.0)),
            )
            .on_press(Message::RightPanel(
                super::right_panel::Action::DragWindow,
            ))
            .into()
        };

        let make_controls_area = || -> Element<'a, Message> {
            if buttons_visible {
                stack![
                    drag_box(),
                    terminal_window_controls_box(
                        sidebar.is_fullscreen || sidebar.is_maximized,
                    )
                ]
                    .width(Length::Fill)
                    .height(Length::Fixed(59.0))
                    .into()
            } else {
                drag_box()
            }
        };

        let controls_corner_widget = || -> Element<'a, Message> {
            row![
                terminal_vertical_rule(),
                column![make_controls_area(), terminal_horizontal_rule()]
                    .width(Length::Fixed(panel_w))
                    .spacing(0),
            ]
            .height(Length::Fixed(60.0))
            .spacing(0)
            .into()
        };

        let top_bar_row: Option<Element<'a, Message>> = if topic_visible {
            let mut top_row = row![terminal_topic_box(
                topic_text,
                state.topic_scroll_id.clone(),
            )]
            .width(Length::Fill)
            .height(Length::Fixed(59.0))
            .spacing(0);

            if buttons_visible {
                top_row = top_row.push(terminal_vertical_rule()).push(
                    container(make_controls_area())
                        .width(Length::Fixed(panel_w)),
                );
            } else {
                top_row = top_row
                    .push(container(drag_box()).width(Length::Fixed(panel_w)));
            }

            Some(
                column![top_row, terminal_horizontal_rule()]
                    .width(Length::Fill)
                    .spacing(0)
                    .into(),
            )
        } else {
            None
        };

        let term_line_on = matches!(
            crate::screen::dashboard::load_wallpaper_mode(),
            crate::screen::dashboard::WallpaperMode::Line
        );
        let chat_box = container(messages)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                border: iced::Border {
                    radius: 0.0.into(),
                    width: if term_line_on { 1.0 } else { 0.0 },
                    color: if term_line_on {
                        crate::screen::dashboard::terminal_foreground()
                    } else {
                        iced::Color::TRANSPARENT
                    },
                },
                ..Default::default()
            });

        // Si Inbox está en Off, clic derecho sostenido 1s en zona libre del chat abre Quick Settings
        let chat_widget: Element<'a, Message> = if false {
            decorate(chat_box)
                .update(
                    |pressed_at: &mut Option<std::time::Instant>,
                     inner: &mut Element<'a, Message>,
                     tree: &mut iced::advanced::widget::Tree,
                     event: &iced::Event,
                     layout: iced::advanced::Layout,
                     cursor: iced::mouse::Cursor,
                     renderer: &crate::widget::Renderer,
                     shell: &mut iced::advanced::Shell<'_, Message>,
                     viewport: &iced::Rectangle| {
                        inner.as_widget_mut().update(
                            tree, event, layout, cursor, renderer, shell,
                            viewport,
                        );

                        match event {
                            iced::Event::Mouse(
                                iced::mouse::Event::ButtonPressed {
                                    button: iced::mouse::Button::Right,
                                    ..
                                },
                            ) => {
                                if !shell.is_event_captured()
                                    && cursor.is_over(layout.bounds())
                                {
                                    *pressed_at =
                                        Some(std::time::Instant::now());
                                    shell.publish(Message::InputView(
                                        input_view::Message::SmileyPressStart,
                                    ));
                                }
                            }
                            iced::Event::Mouse(
                                iced::mouse::Event::ButtonReleased(
                                    iced::mouse::Button::Right,
                                ),
                            ) => {
                                if pressed_at.take().is_some() {
                                    shell.publish(Message::InputView(
                                        input_view::Message::SmileyPressCancel,
                                    ));
                                }
                            }
                            _ => {}
                        }
                    },
                )
                .into()
        } else {
            chat_box.into()
        };

        let middle_area: Element<'a, Message> =
            match (top_bar_row.is_some(), panel_visible, buttons_visible) {
                // Caso A: Topic visible + Panel visible
                (true, true, _) => row![
                    chat_widget,
                    terminal_vertical_rule(),
                    container(panel_widget)
                        .width(Length::Fixed(panel_w))
                        .height(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .spacing(0)
                .into(),

                // Caso B: Topic visible + Panel oculto
                (true, false, _) => row![chat_widget]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .spacing(0)
                    .into(),

                // Caso C: Topic oculto + Panel visible
                (false, true, true) => row![
                    chat_widget,
                    terminal_vertical_rule(),
                    column![
                        make_controls_area(),
                        terminal_horizontal_rule(),
                        container(panel_widget)
                            .width(Length::Fill)
                            .height(Length::Fill),
                    ]
                    .width(Length::Fixed(panel_w))
                    .height(Length::Fill)
                    .spacing(0),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .spacing(0)
                .into(),

                (false, true, false) => row![
                    chat_widget,
                    terminal_vertical_rule(),
                    column![
                        make_controls_area(),
                        container(panel_widget)
                            .width(Length::Fill)
                            .height(Length::Fill),
                    ]
                    .width(Length::Fixed(panel_w))
                    .height(Length::Fill)
                    .spacing(0),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .spacing(0)
                .into(),

                // Caso D: Topic oculto + Panel oculto + Buttons visible
                (false, false, true) => row![
                    chat_widget,
                    column![
                        controls_corner_widget(),
                        Space::new().width(Length::Fill).height(Length::Fill),
                    ]
                    .width(Length::Fixed(panel_w + 1.0))
                    .height(Length::Fill)
                    .spacing(0),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .spacing(0)
                .into(),

                // Caso E: Topic oculto + Panel oculto + Buttons oculto (solo área de arrastre arriba a la derecha)
                (false, false, false) => stack![
                    chat_widget,
                    container(
                        container(drag_box()).width(Length::Fixed(panel_w))
                    )
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Top),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            };

        let bottom_bar_row: Option<Element<'a, Message>> = if inbox_visible {
            Some(
                column![
                    terminal_horizontal_rule(),
                    row![
                        container(text_input.unwrap_or_else(|| row![].into()))
                            .width(Length::Fill)
                            .height(Length::Fixed(59.0))
                            .align_y(Alignment::Center),
                        terminal_vertical_rule(),
                        container(terminal_send_corner_box())
                            .width(Length::Fixed(panel_w)),
                    ]
                    .width(Length::Fill)
                    .height(Length::Fixed(59.0))
                    .spacing(0),
                ]
                .width(Length::Fill)
                .spacing(0)
                .into(),
            )
        } else {
            None
        };
        let mut root_col = column![];
        if let Some(top_bar) = top_bar_row {
            root_col = root_col.push(top_bar);
        }
        root_col = root_col.push(middle_area);
        if let Some(bottom_bar) = bottom_bar_row {
            root_col = root_col.push(bottom_bar);
        }
        let combined: Element<'a, Message> = root_col
            .width(Length::Fill)
            .height(Length::Fill)
            .spacing(0)
            .into();
        let z1_vis = state.term_zone_visible[1];
        let z2_vis = state.term_zone_visible[2];
        let z3_vis = state.term_zone_visible[3];
        return decorate(combined)
            .update(
                move |last_inside: &mut [bool; 4],
                      inner: &mut Element<'a, Message>,
                      tree: &mut iced::advanced::widget::Tree,
                      event: &iced::Event,
                      layout: iced::advanced::Layout,
                      cursor: iced::mouse::Cursor,
                      renderer: &crate::widget::Renderer,
                      shell: &mut iced::advanced::Shell<'_, Message>,
                      viewport: &iced::Rectangle| {
                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );
                    if let iced::Event::Mouse(
                        iced::mouse::Event::CursorMoved { position },
                    ) = event
                    {
                        let b = layout.bounds();
                        let in_right_col =
                            position.x >= b.x + b.width - panel_w;
                        let in_top_h = position.y <= b.y + 60.0;
                        let in_bot_h = position.y >= b.y + b.height - 60.0;
                        let cur = [
                            false,
                            // 1: Buttons (esquina superior derecha)
                            buttons_mode == ZoneMode
::Auto
                                && in_top_h
                                && in_right_col,
                            // 2: Panel (columna derecha)
                            panel_mode == ZoneMode
::Auto
                                && in_right_col,
                            // 3: Inbox (franja inferior completa)
                            inbox_mode
                                == crate::screen::dashboard::InboxMode::Auto
                                && in_bot_h,
                        ];
                        let vis = [false, z1_vis, z2_vis, z3_vis];
                        for idx in 0..4 {
                            if cur[idx] != last_inside[idx] {
                                last_inside[idx] = cur[idx];
                                if cur[idx] && !vis[idx] {
                                    shell.publish(Message::TerminalZoneEnter(
                                        idx as u8,
                                    ));
                                } else if !cur[idx] && vis[idx] {
                                    shell.publish(Message::TerminalZoneExit(
                                        idx as u8,
                                    ));
                                }
                            }
                        }
                    }
                },
            )
            .into();
    }

    let active_right_panel: Option<Element<'a, Message>> = Some(panel_widget);

    let messages_area_graphical: Element<'a, Message> = if false {
        decorate(messages)
            .update(
                |pressed_at: &mut Option<std::time::Instant>,
                 inner: &mut Element<'a, Message>,
                 tree: &mut iced::advanced::widget::Tree,
                 event: &iced::Event,
                 layout: iced::advanced::Layout,
                 cursor: iced::mouse::Cursor,
                 renderer: &crate::widget::Renderer,
                 shell: &mut iced::advanced::Shell<'_, Message>,
                 viewport: &iced::Rectangle| {
                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );

                    match event {
                        iced::Event::Mouse(
                            iced::mouse::Event::ButtonPressed {
                                button: iced::mouse::Button::Right,
                                ..
                            },
                        ) => {
                            if !shell.is_event_captured()
                                && cursor.is_over(layout.bounds())
                            {
                                *pressed_at = Some(std::time::Instant::now());
                                shell.publish(Message::InputView(
                                    input_view::Message::SmileyPressStart,
                                ));
                            }
                        }
                        iced::Event::Mouse(
                            iced::mouse::Event::ButtonReleased(
                                iced::mouse::Button::Right,
                            ),
                        ) => {
                            if pressed_at.take().is_some() {
                                shell.publish(Message::InputView(
                                    input_view::Message::SmileyPressCancel,
                                ));
                            }
                        }
                        _ => {}
                    }
                },
            )
            .into()
    } else {
        messages.into()
    };

    let show_chat_line = crate::screen::dashboard::load_chat_border_line()
        || matches!(
            crate::screen::dashboard::load_wallpaper_mode(),
            crate::screen::dashboard::WallpaperMode::Line
        );
    let chat_border = move |theme: &Theme| iced::Border {
        radius: 24.0.into(),
        width: if show_chat_line { 1.5 } else { 0.0 },
        color: if show_chat_line {
            theme.styles().buffer.background_text_input
        } else {
            iced::Color::TRANSPARENT
        },
    };

    let chat_area: Element<'a, Message> =
        match crate::screen::dashboard::load_wallpaper_mode() {
            crate::screen::dashboard::WallpaperMode::Image(path, chat_only) => {
                let inner: Element<'a, Message> = if chat_only {
                    let bg_img = iced::widget::image(
                        iced::widget::image::Handle::from_path(path),
                    )
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(24.0)
                    .width(Length::Fill)
                    .height(Length::Fill);
                    stack![bg_img, messages_area_graphical].into()
                } else {
                    messages_area_graphical
                };

                container(
                    container(inner)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .clip(true)
                        .style(move |theme: &Theme| container::Style {
                            border: chat_border(theme),
                            ..Default::default()
                        }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(padding::top(8).bottom(0))
                .into()
            }
            crate::screen::dashboard::WallpaperMode::Color(hex, chat_only) => {
                let clean = hex.trim().trim_start_matches('#');
                let parsed = (clean.len() == 6)
                    .then(|| u32::from_str_radix(clean, 16).ok())
                    .flatten()
                    .map(|v| {
                        iced::Color::from_rgb8(
                            ((v >> 16) & 0xff) as u8,
                            ((v >> 8) & 0xff) as u8,
                            (v & 0xff) as u8,
                        )
                    });

                if chat_only || show_chat_line {
                    container(
                        container(messages_area_graphical)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .clip(true)
                            .style(move |theme: &Theme| container::Style {
                                background: chat_only.then(|| {
                                    parsed
                                        .unwrap_or(
                                            theme.styles().general.background,
                                        )
                                        .into()
                                }),
                                border: chat_border(theme),
                                ..Default::default()
                            }),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(padding::top(8).bottom(0))
                    .into()
                } else {
                    container(messages_area_graphical)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            }
            crate::screen::dashboard::WallpaperMode::Line
            | crate::screen::dashboard::WallpaperMode::None => {
                if show_chat_line {
                    container(
                        container(messages_area_graphical)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .clip(true)
                            .style(move |theme: &Theme| container::Style {
                                border: chat_border(theme),
                                ..Default::default()
                            }),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(padding::top(8).bottom(0))
                    .into()
                } else {
                    container(messages_area_graphical)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            }
        };

    let panel_side = crate::screen::dashboard::load_panel_side();
    let buttons_side = crate::screen::dashboard::load_buttons_side();
    let graphical_buttons_mode =
        crate::screen::dashboard::load_graphical_buttons_mode();
    let buttons_off = matches!(
        graphical_buttons_mode,
        crate::screen::dashboard::ZoneMode::Off
    );
    let panel_width = sidebar.effective_right_panel_width(config);
    let controls_height =
        super::right_panel::window_controls_bubble_height(config);
    let controls_on_panel_side =
        !buttons_in_sidebar && !buttons_off && buttons_side == panel_side;
    let controls_opposite_side =
        !buttons_in_sidebar && !buttons_off && buttons_side != panel_side;

    let side_panel: Element<'a, Message> = if show_right_panel {
        active_right_panel
            .unwrap_or_else(|| Space::new().width(Length::Fill).height(Length::Fill).into())
    } else {
        Space::new().width(Length::Fill).height(Length::Fill).into()
    };
    let side_panel_base = container(side_panel)
        .width(Length::Fill)
        .height(Length::Fill);

    let panel_side_column: Element<'a, Message> = if controls_on_panel_side {
        let bubble =
            super::right_panel::window_controls_bubble(sidebar, config, false)
                .map(Message::RightPanel);
        let controls_layer = container(
            container(bubble)
                .width(Length::Fill)
                .height(Length::Fixed(controls_height)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding::top(8))
        .align_y(iced::Alignment::Start);
        stack![side_panel_base, controls_layer]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        side_panel_base.into()
    };
    let panel_side_column = container(panel_side_column)
        .width(Length::Fixed(panel_width))
        .height(Length::Fill);

    let topic_padding = match (panel_side, controls_opposite_side, buttons_side) {
        (
            crate::screen::dashboard::ButtonsSide::Right,
            true,
            crate::screen::dashboard::ButtonsSide::Left,
        ) => padding::top(8).left(panel_width + 8.0).right(4),
        (
            crate::screen::dashboard::ButtonsSide::Left,
            true,
            crate::screen::dashboard::ButtonsSide::Right,
        ) => padding::top(8).right(panel_width + 8.0).left(4),
        (
            crate::screen::dashboard::ButtonsSide::Right,
            false,
            _,
        ) => padding::top(8).right(4),
        (
            crate::screen::dashboard::ButtonsSide::Left,
            false,
            _,
        ) => padding::top(8).left(4),
        _ => padding::top(8),
    };

    let central_column: Element<'a, Message> = if let Some(topic_bar) = maybe_topic
    {
        if state.topic_collapsed {
            let topic_overlay = container(
                container(topic_bar)
                    .width(Length::Fill)
                    .padding(topic_padding),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(iced::Alignment::Start);
            stack![
                container(chat_area)
                    .width(Length::Fill)
                    .height(Length::Fill),
                topic_overlay,
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            column![
                container(topic_bar)
                    .width(Length::Fill)
                    .padding(topic_padding),
                container(chat_area)
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
    } else {
        container(chat_area)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let upper_base: Element<'a, Message> = match panel_side {
        crate::screen::dashboard::ButtonsSide::Left => {
            row![panel_side_column, central_column]
        }
        crate::screen::dashboard::ButtonsSide::Right => {
            row![central_column, panel_side_column]
        }
    }
    .spacing(4)
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(padding::left(8).right(8))
    .into();

    let content: Element<'a, Message> = if controls_opposite_side {
        let bubble =
            super::right_panel::window_controls_bubble(sidebar, config, false)
                .map(Message::RightPanel);
        let controls_layer = container(
            container(bubble)
                .width(Length::Fixed(panel_width))
                .height(Length::Fixed(controls_height)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding::top(8).left(8).right(8))
        .align_x(match buttons_side {
            crate::screen::dashboard::ButtonsSide::Left => {
                iced::Alignment::Start
            }
            crate::screen::dashboard::ButtonsSide::Right => {
                iced::Alignment::End
            }
        })
        .align_y(iced::Alignment::Start);
        stack![upper_base, controls_layer]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        upper_base
    };

    let body: Element<Message> =
        if typing::show_row(show_typing, typing_style, has_typing_text) {
            let typing_overlay: Element<'a, Message> = container(typing)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(padding::left(2))
                .align_y(iced::alignment::Vertical::Bottom)
                .into();

            column![
                stack![content, typing_overlay].height(Length::Fill),
                text_input
            ]
            .height(Length::Fill)
            .into()
        } else {
            column![stack![content].height(Length::Fill), text_input]
                .height(Length::Fill)
                .into()
        };

    let is_left_panel = matches!(
        panel_side,
        crate::screen::dashboard::ButtonsSide::Left
    );
    let currently_hovered = state.nicklist_hovered;
    let graphical_inbox_auto = matches!(
        graphical_inbox_mode,
        crate::screen::dashboard::InboxMode::Auto
    );
    let inbox_currently_visible = state.graphical_inbox_visible;

    let root = container(body).width(Length::Fill).height(Length::Fill);

    if !effective_panel_auto_hide && !graphical_inbox_auto {
        return root.into();
    }

    decorate(root)
        .update(
            move |last_state: &mut (Option<bool>, Option<bool>),
                  inner: &mut Element<'a, Message>,
                  tree: &mut iced::advanced::widget::Tree,
                  event: &iced::Event,
                  layout: iced::advanced::Layout,
                  cursor: iced::mouse::Cursor,
                  renderer: &crate::widget::Renderer,
                  shell: &mut iced::advanced::Shell<'_, Message>,
                  viewport: &iced::Rectangle| {
                inner.as_widget_mut().update(
                    tree, event, layout, cursor, renderer, shell, viewport,
                );

                if let iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                    position,
                }) = event
                {
                    let bounds = layout.bounds();

                    if effective_panel_auto_hide {
                        let inside_panel_x = if is_left_panel {
                            position.x <= bounds.x + 8.0 + panel_width
                        } else {
                            position.x
                                >= bounds.x + bounds.width - 8.0 - panel_width
                        };

                        if last_state.0 != Some(inside_panel_x) {
                            last_state.0 = Some(inside_panel_x);
                            if inside_panel_x && !currently_hovered {
                                shell.publish(Message::NickListHoverEnter);
                            } else if !inside_panel_x && currently_hovered {
                                shell.publish(Message::NickListHoverExit);
                            }
                        }
                    }

                    if graphical_inbox_auto {
                        let inside_inbox_y =
                            position.y >= bounds.y + bounds.height - 68.0;

                        if last_state.1 != Some(inside_inbox_y) {
                            last_state.1 = Some(inside_inbox_y);
                            if inside_inbox_y && !inbox_currently_visible {
                                shell
                                    .publish(Message::GraphicalInboxHoverEnter);
                            } else if !inside_inbox_y && inbox_currently_visible
                            {
                                shell.publish(Message::GraphicalInboxHoverExit);
                            }
                        }
                    }
                }
            },
        )
        .into()
}

fn visible_channel_nicks(
    server: &Server,
    target: &target::Channel,
    query_lower: &str,
    clients: &client::Map,
) -> Vec<Nick> {
    clients
        .get_channel_users(server, target)
        .into_iter()
        .flatten()
        .filter(|u| {
            query_lower.is_empty()
                || u.nickname()
                    .as_str()
                    .to_ascii_lowercase()
                    .contains(query_lower)
        })
        .map(|u| u.nickname().clone())
        .collect()
}

fn nicklist_scroll_task(
    right_panel: &mut super::right_panel::State,
    index: usize,
    total: usize,
    config: &Config,
    pane_height: f32,
) -> Task<Message> {
    let estimated_row_height = super::right_panel::user_row_height(config);
    let estimated_stride = super::right_panel::user_list_item_stride(config);
    let fallback_content_height = total as f32 * estimated_stride;

    let live_row_height = (total > 0
        && right_panel.viewport_known
        && right_panel.content_height > 0.0)
        .then(|| right_panel.content_height / total as f32);
    let use_live_content = live_row_height.is_some_and(|height| {
        (height - estimated_row_height).abs() <= 1.0
    });

    let row_height = if use_live_content {
        live_row_height.unwrap_or(estimated_row_height)
    } else {
        estimated_row_height
    };
    let item_stride = if use_live_content {
        row_height
    } else {
        estimated_stride
    };
    let content_height = if use_live_content {
        right_panel.content_height
    } else {
        fallback_content_height
    };

    let viewport_height = if right_panel.viewport_known
        && right_panel.viewport_height > 0.0
    {
        right_panel.viewport_height
    } else {
        super::right_panel::fallback_user_list_viewport_height(
            pane_height,
            config,
        )
    }
    .max(row_height);

    let selected_center_y =
        index as f32 * item_stride + row_height / 2.0;
    let max_scroll_y = (content_height - viewport_height).max(0.0);
    let target_y = (selected_center_y - viewport_height / 2.0)
        .clamp(0.0, max_scroll_y);

    right_panel.scroll_offset_y = target_y;

    iced::widget::operation::scroll_to(
        right_panel.scroll_id.clone(),
        iced::widget::scrollable::AbsoluteOffset {
            x: Some(0.0),
            y: Some(target_y),
        },
        iced::widget::operation::Animation::Instant,
    )
}

#[derive(Debug, Clone)]
pub struct Channel {
    pub right_panel: super::right_panel::State,
    pub buffer: buffer::Upstream,
    pub server: Server,
    pub target: target::Channel,
    pub scroll_view: scroll_view::State,
    pub input_view: input_view::State,
    pub message_focus: message_focus::Manager,
    pub selected_nick: Option<Nick>,
    pub nicklist_scroll_id: iced::widget::Id,
    pub nicklist_viewport_height: f32,
    pub nicklist_hovered: bool,
    pub nicklist_hover_gen: u64,
    pub nicklist_pinned: bool,
    pub nicklist_search: String,
    pub nicklist_search_id: iced::widget::Id,
    pub nicklist_search_focused: bool,
    pub right_panel_mode: RightPanelMode,
    pub prev_right_panel_mode: RightPanelMode,
    pub emoji_category: crate::emoji::Category,
    pub topic_expanded: bool,
    pub topic_collapsed: bool,
    pub topic_hold_gen: u64,
    pub topic_drag_gen: u64,
    pub topic_scroll_id: iced::widget::Id,
    pub term_zone_visible: [bool; 4],
    pub term_zone_gen: [u64; 4],
    pub graphical_inbox_hovered: bool,
    pub graphical_inbox_visible: bool,
    pub graphical_inbox_gen: u64,
}

impl Channel {
    pub fn new(
        server: Server,
        target: target::Channel,
        clients: &data::client::Map,
        storage: &mut storage::Manager,
        pane_size: Size,
        config: &Config,
    ) -> Self {
        let buffer = buffer::Upstream::Channel(server.clone(), target.clone());
        let kind = history::Kind::from_upstream_buffer(buffer.clone());

        Self {
            right_panel: super::right_panel::State::new(
                super::right_panel::Mode::NickList,
            ),

            input_view: input_view::State::new(
                storage.input(&buffer),
                &buffer,
                clients,
                storage,
                config,
            ),
            buffer,
            server,
            target,
            scroll_view: scroll_view::State::new(
                pane_size, kind, storage, config,
            ),
            message_focus: message_focus::Manager::new(),
            selected_nick: None,
            nicklist_scroll_id: iced::widget::Id::unique(),
            nicklist_viewport_height: 300.0,
            nicklist_hovered: false,
            nicklist_hover_gen: 0,
            nicklist_pinned: false,
            nicklist_search: String::new(),
            nicklist_search_id: iced::widget::Id::unique(),
            nicklist_search_focused: false,
            right_panel_mode: RightPanelMode::default(),
            prev_right_panel_mode: RightPanelMode::default(),
            emoji_category: crate::emoji::Category::Recent,
            topic_expanded: false,
            topic_collapsed: false,
            topic_hold_gen: 0,
            topic_drag_gen: 0,
            topic_scroll_id: iced::widget::Id::unique(),
            term_zone_visible: [false; 4],
            term_zone_gen: [0; 4],
            graphical_inbox_hovered: false,
            graphical_inbox_visible: false,
            graphical_inbox_gen: 0,
        }
    }

    pub fn reset_nicklist_auto_hide(&mut self) {
        self.nicklist_hovered = false;
        self.nicklist_pinned = false;
        self.nicklist_search.clear();
        self.nicklist_search_focused = false;
        self.nicklist_hover_gen = self.nicklist_hover_gen.wrapping_add(1);
    }

    pub fn update(
        &mut self,
        message: Message,
        clients: &mut data::client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        models: &model::Manager,
        storage: &mut storage::Manager,
        previews: &preview::Collection,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        match message {
            Message::RightPanel(action) => {
                let pending_name = self
                    .right_panel
                    .add_server_form
                    .name
                    .trim()
                    .to_string();
                if let Some(saved) =
                    self.right_panel.handle_add_server_action(action.clone())
                {
                    if saved && !pending_name.is_empty() {
                        let server = Server::from(
                            std::sync::Arc::<str>::from(pending_name),
                        );
                        return (
                            Task::none(),
                            Some(Event::OpenServerStatus(server)),
                        );
                    }
                    return if saved {
                        (Task::none(), Some(Event::SaveAndReloadConfig))
                    } else {
                        (Task::none(), None)
                    };
                }
                if let Some(task) =
                    self.right_panel.handle_minimize_hold_action(&action)
                {
                    return (task.map(Message::RightPanel), None);
                }
                match action {
                super::right_panel::Action::ToggleFullscreenWindow => {
                    (Task::none(), Some(Event::ToggleFullscreenWindow))
                }
                super::right_panel::Action::ConnectServer(srv) => (
                    Task::none(),
                    Some(Event::SidebarAction(
                        crate::screen::dashboard::sidebar::Message::Connect(srv),
                    )),
                ),
                super::right_panel::Action::EditServer(srv) => {
                    self.right_panel.open_edit_server(&srv);
                    (Task::none(), None)
                }
                super::right_panel::Action::DisconnectServer(srv) => {
                    (Task::none(), Some(Event::DisconnectServer(srv)))
                }
                super::right_panel::Action::RemoveServerFromPanel(srv) => (
                    Task::none(),
                    Some(Event::SidebarAction(
                        crate::screen::dashboard::sidebar::Message::RemoveServer(srv),
                    )),
                ),
                super::right_panel::Action::MinimizeWindow => {
                    (Task::none(), Some(Event::MinimizeWindow))
                }
                super::right_panel::Action::MinimizeHoldStart
                | super::right_panel::Action::MinimizeHoldCancel
                | super::right_panel::Action::MinimizeHoldTick(_)
                | super::right_panel::Action::WindowControlsHovered(_) => {
                    (Task::none(), None)
                }
                super::right_panel::Action::MaximizeWindow => {
                    (Task::none(), Some(Event::MaximizeWindow))
                }
                super::right_panel::Action::CloseWindow => {
                    (Task::none(), Some(Event::CloseWindow))
                }
                super::right_panel::Action::DragWindow => {
                    (Task::none(), Some(Event::DragWindow))
                }
                super::right_panel::Action::ResizeRightPanel(width) => {
                    (Task::none(), Some(Event::ResizeRightPanel(width)))
                }
                super::right_panel::Action::ContextMenu(msg) => self.update(
                    Message::ContextMenu(msg),
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    previews,
                    config,
                ),
                super::right_panel::Action::Scrolled(scroll) => {
                    self.right_panel.viewport_height =
                        scroll.viewport.bounds.height;
                    self.right_panel.content_height =
                        scroll.viewport.content.height;
                    self.right_panel.scroll_offset_y =
                        scroll.viewport.absolute_offset().y;
                    self.right_panel.viewport_known =
                        self.right_panel.mode
                            == super::right_panel::Mode::NickList;
                    if self.right_panel.mode == super::right_panel::Mode::Config
                    {
                        self.right_panel.config_scroll_offset =
                            scroll.viewport.absolute_offset();
                    }
                    (Task::none(), None)
                }
                super::right_panel::Action::UserListViewportResized(height) => {
                    if self.right_panel.mode
                        == super::right_panel::Mode::NickList
                        && height > 0.0
                    {
                        self.right_panel.viewport_height = height;
                        self.right_panel.viewport_known = true;
                    }
                    (Task::none(), None)
                }
                super::right_panel::Action::SearchChanged(q) => {
                    self.right_panel.search = q;
                    self.right_panel.search_focused = true;
                    self.right_panel.user_list_focused = false;
                    self.right_panel.content_height = 0.0;
                    (Task::none(), None)
                }
                super::right_panel::Action::FocusSearch => {
                    self.right_panel.search_focused = true;
                    self.right_panel.user_list_focused = false;
                    (
                        iced::widget::operation::focus(
                            self.right_panel.search_id.clone(),
                        ),
                        None,
                    )
                }
                super::right_panel::Action::BlurSearch => {
                    self.right_panel.search_focused = false;
                    self.right_panel.user_list_focused = false;
                    (self.focus(), None)
                }
                super::right_panel::Action::SelectEmojiCategory(cat) => {
                    self.right_panel.emoji_category = cat;
                    self.right_panel.search.clear();
                    (Task::none(), None)
                }
             super::right_panel::Action::InsertEmoji(emoji) => {
                 if !self.right_panel.emoji_pinned {
                     self.right_panel.restore_after_send();
                     if self.right_panel.mode
                         == super::right_panel::Mode::Hidden
                     {
                         self.right_panel.opened_by_wheel = false;
                         self.nicklist_pinned = false;
                         self.nicklist_hovered = false;
                     }
                     self.right_panel.search.clear();
                     self.right_panel.search_focused = false;
                 }
                 if self.scroll_view.apply_selected_emoji(
                     &emoji,
                     clients,
                     Some(&self.buffer),
                     buffers_context,
                     focused_window,
                     storage,
                     config,
                 ) {
                     return (self.focus(), None);
                 }
                 let (task, _) = self.input_view.update(
                     input_view::Message::InsertEmoji(emoji),
                     false,
                     &self.buffer,
                     clients,
                     buffers_context,
                     focused_window,
                     models,
                     storage,
                     config,
                 );
                 (task.map(Message::InputView), None)
             }

                super::right_panel::Action::OpenBuffer(upstream) => {
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                    let event = match upstream {
                        buffer::Upstream::Channel(srv, ch) => {
                            Event::OpenBuffers(
                                srv,
                                vec![(
                                    Target::Channel(ch),
                                    BufferAction::ReplacePane,
                                )],
                            )
                        }
                        buffer::Upstream::Query(srv, q) => {
                            Event::OpenQuery(srv, q)
                        }
                        buffer::Upstream::Server(srv) => {
                            Event::OpenServerStatus(srv)
                        }
                    };
                    (self.focus(), Some(event))
                }
                super::right_panel::Action::CloseOrDisconnectBuffer(
                    upstream,
                ) => {
                    let event = match upstream {
                        buffer::Upstream::Channel(srv, ch) => {
                            Some(Event::CloseChannel(srv, ch))
                        }
                        buffer::Upstream::Query(srv, q) => {
                            Some(Event::CloseQuery(srv, q))
                        }
                        buffer::Upstream::Server(srv) => {
                            Some(Event::DisconnectServer(srv))
                        }
                    };
                    (Task::none(), event)
                }
                super::right_panel::Action::ClearBuffer(upstream) => {
                    storage.clear_model(history::Kind::from(upstream));
                    (Task::none(), None)
                }
                super::right_panel::Action::OpenChannelList(srv) => {
                    let is_needed = clients
                        .get_channel_discovery_manager(&srv)
                        .is_none_or(
                            data::channel_discovery::Manager::needs_fetch_or_refetch,
                        );

                    if is_needed {
                        let cmd = data::command::Irc::List(None, None);
                        let input = data::Input::from_command(
                            buffer::Upstream::Server(srv.clone()),
                            cmd,
                        );
                        if let Some(encoded) = input.encoded() {
                            clients.send_from_buffer(
                                &input.buffer,
                                encoded,
                                data::rate_limit::TokenPriority::User,
                            );
                        }
                    }
                    self.right_panel.channel_list_server = Some(srv);
                    self.right_panel.mode =
                        super::right_panel::Mode::ChannelList;
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                    (Task::none(), None)
                }
                super::right_panel::Action::IgnoreQuery(srv, q) => {
                    storage.clear_model(history::Kind::Query(
                        srv.clone(),
                        q.clone(),
                    ));
                    (Task::none(), Some(Event::CloseQuery(srv, q)))
                }
             super::right_panel::Action::PinEmojiPicker => {
                 self.right_panel.emoji_pinned = !self.right_panel.emoji_pinned;
                 if self.right_panel.emoji_pinned {
                     self.nicklist_pinned = true;
                 } else {
                     self.right_panel.restore_after_send();
                     if self.right_panel.mode
                         == super::right_panel::Mode::Hidden
                     {
                         self.right_panel.opened_by_wheel = false;
                         self.nicklist_pinned = false;
                         self.nicklist_hovered = false;
                     }
                 }
                 (Task::none(), None)
             }
             super::right_panel::Action::ClickedOutside => {
                 self.scroll_view.cancel_pending_reaction();
                 self.right_panel.emoji_pinned = false;
                 if self.right_panel.mode == super::right_panel::Mode::Emojis
                     && !self.right_panel.opened_by_wheel
                 {
                     self.right_panel.restore_after_send();
                     if self.right_panel.mode
                         == super::right_panel::Mode::Hidden
                     {
                         self.nicklist_pinned = false;
                         self.nicklist_hovered = false;
                     }
                 } else {
                     self.right_panel.mode = super::right_panel::Mode::Hidden;
                     self.right_panel.opened_by_wheel = false;
                     self.nicklist_pinned = false;
                     self.nicklist_hovered = false;
                     self.right_panel.search.clear();
                     self.right_panel.search_focused = false;
                 }
                 (self.focus(), None)
             }


                super::right_panel::Action::RemoveRecentEmoji(emoji) => {
                    let (task, _) = self.input_view.update(
                        input_view::Message::RemoveRecentEmoji(emoji),
                        false,
                        &self.buffer,
                        clients,
                        buffers_context,
                        focused_window,
                        models,
                        storage,
                        config,
                    );
                    (task.map(Message::InputView), None)
                }
                super::right_panel::Action::MenuSaveAndReloadConfig => {
                    (Task::none(), None)
                }
                super::right_panel::Action::AddServerMsg(_)
                | super::right_panel::Action::SelectPresetServer(_)
                | super::right_panel::Action::TogglePresets
                | super::right_panel::Action::AddServerCancel => {
                    (Task::none(), None)
                }
                super::right_panel::Action::PanelSetting(ps) => {
                    (Task::none(), Some(Event::PanelSetting(ps)))
                }
                super::right_panel::Action::ToggleAppLang => {
                    crate::screen::dashboard::toggle_app_lang();
                    (Task::none(), None)
                }
                action @ (super::right_panel::Action::AiEntryChanged { .. }
                | super::right_panel::Action::AiEntryFocused { .. }
                | super::right_panel::Action::AiEntryAddAfter(_)
                | super::right_panel::Action::AiEntryRemove(_)
                | super::right_panel::Action::AiEntrySelectAll { .. }
                | super::right_panel::Action::AiEntryPaste { .. }
                | super::right_panel::Action::AiEntryPasted { .. }
                | super::right_panel::Action::AiEntryCopy { .. }) => {
                    if let Some(task) = self.right_panel.handle_ai_action(&action) {
                        (task.map(Message::RightPanel), None)
                    } else {
                        (Task::none(), None)
                    }
                }
                }
            }
            Message::ScrollView(message) => {
                let (command, event) = self.scroll_view.update(
                    message,
                    self.message_focus.focused_mut(),
                    config.buffer.chathistory.infinite_scroll,
                    history::KindRef::Channel(&self.server, &self.target),
                    Some(&self.buffer),
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    previews,
                    config,
                );

                if let Some(scroll_view::Event::ContextMenu(
                    context_menu::Event::Reply {
                        msgid,
                        time,
                        to_nick,
                    },
                )) = event
                {
                    let (reply_task, _) = self.input_view.update(
                        input_view::Message::SetDraftReply {
                            msgid: msgid.clone(),
                            time,
                            to_nick: to_nick.clone(),
                        },
                        self.message_focus.is_focused(),
                        &self.buffer,
                        clients,
                        buffers_context,
                        focused_window,
                        models,
                        storage,
                        config,
                    );

                    return (
                        Task::batch([
                            command.map(Message::ScrollView),
                            reply_task.map(Message::InputView),
                        ]),
                        Some(Event::ContextMenu(context_menu::Event::Reply {
                            msgid,
                            time,
                            to_nick,
                        })),
                    );
                }

                if let Some(event) = &event
                    && let Some((scroll_task, input_task, context_menu_event)) =
                        self.message_focus.handle_scroll_event(
                            event,
                            &mut self.scroll_view,
                            &mut self.input_view,
                            &self.buffer,
                            history::KindRef::Channel(
                                &self.server,
                                &self.target,
                            ),
                            clients,
                            buffers_context,
                            focused_window,
                            models,
                            storage,
                            previews,
                            config,
                        )
                {
                    return (
                        Task::batch([
                            command.map(Message::ScrollView),
                            scroll_task.map(Message::ScrollView),
                            input_task.map(Message::InputView),
                        ]),
                        context_menu_event.map(Event::ContextMenu),
                    );
                }

                let event = event.and_then(|event| match event {
                    scroll_view::Event::ContextMenu(event) => {
                        Some(Event::ContextMenu(event))
                    }
                    scroll_view::Event::OpenBuffer(
                        server,
                        target,
                        buffer_action,
                    ) => Some(Event::OpenBuffers(
                        server,
                        vec![(target, buffer_action)],
                    )),
                    scroll_view::Event::GoToMessage(
                        buffer,
                        history_id,
                        buffer_action,
                    ) => Some(Event::GoToMessage(
                        buffer,
                        history_id,
                        buffer_action,
                    )),
                    scroll_view::Event::RequestOlderChathistory => {
                        Some(Event::RequestOlderChathistory)
                    }
                    scroll_view::Event::PreviewChanged => {
                        Some(Event::PreviewChanged)
                    }
                    scroll_view::Event::HidePreview(
                        kind,
                        history_id,
                        time,
                        url,
                    ) => Some(Event::HidePreview(kind, history_id, time, url)),
                    scroll_view::Event::MarkAsRead => {
                        history::Kind::from_buffer(data::Buffer::Upstream(
                            self.buffer.clone(),
                        ))
                        .map(Event::MarkAsRead)
                    }
                    scroll_view::Event::OpenUrl(url) => {
                        Some(Event::OpenUrl(url))
                    }
                    scroll_view::Event::ImagePreview(image) => {
                        Some(Event::ImagePreview(image))
                    }
                    scroll_view::Event::ExpandMessage(time, history_id) => {
                        Some(Event::ExpandMessage(time, history_id))
                    }
                    scroll_view::Event::ContractMessage(time, history_id) => {
                        Some(Event::ContractMessage(time, history_id))
                    }
                scroll_view::Event::OpenEmojiReactionPicker => {
                    self.right_panel.mode =
                        super::right_panel::Mode::Emojis;
                    self.nicklist_pinned = true;
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                    None
                }
                scroll_view::Event::ToggleUserList => {
                    Some(Event::ToggleUserList)
                }
                scroll_view::Event::ExitFocus(_)
                | scroll_view::Event::FocusAction(_)
                | scroll_view::Event::FocusContextAction(_) => None,
            });

                (command.map(Message::ScrollView), event)
            }
            Message::InputView(message) => {
                let keep_inbox_alive = matches!(
                    crate::screen::dashboard::load_graphical_inbox_mode(),
                    crate::screen::dashboard::InboxMode::Auto
                ) && !matches!(
                    message,
                    input_view::Message::UploadAnimTick
                        | input_view::Message::SpinnerHovered(_)
                        | input_view::Message::SmileyHoldTick(_)
                        | input_view::Message::LeftHoldTick(_)
                        | input_view::Message::SendHoldTick(_)
                );
                if keep_inbox_alive {
                    self.graphical_inbox_visible = true;
                }
                if matches!(
                    message,
                    input_view::Message::Action(
                        iced::widget::text_editor::Action::Click(..)
                            | iced::widget::text_editor::Action::Edit(_)
                    )
                ) {
                    self.right_panel.search_focused = false;
                }
                if matches!(
                    message,
                    input_view::Message::Action(
                        iced::widget::text_editor::Action::Click(..)
                            | iced::widget::text_editor::Action::Edit(_)
                    ) | input_view::Message::InputChanged(_)
                        | input_view::Message::SubmitInput
                        | input_view::Message::Send
                        | input_view::Message::SendMe
                        | input_view::Message::Paste
                        | input_view::Message::MiddlePaste
                        | input_view::Message::FocusInput
                        | input_view::Message::StartEditNick
                ) {
                    self.right_panel.user_list_focused = false;
                }

                if matches!(
                    message,
                        | input_view::Message::UploadFile
                ) {
                    self.nicklist_hovered = false;
                }
                let was_focused = self.message_focus.is_focused();

                let (command, event) = self.input_view.update(
                    message,
                    was_focused,
                    &self.buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
                let command = if keep_inbox_alive && !self.graphical_inbox_hovered {
                    self.graphical_inbox_gen =
                        self.graphical_inbox_gen.wrapping_add(1);
                    let generation = self.graphical_inbox_gen;
                    Task::batch([
                        command.map(Message::InputView),
                        Task::perform(
                            tokio::time::sleep(std::time::Duration::from_secs(1)),
                            move |()| {
                                Message::GraphicalInboxHideAfterDelay(generation)
                            },
                        ),
                    ])
                } else {
                    command.map(Message::InputView)
                };

                match event {
                    Some(input_view::Event::InputSent {
                        open_buffers,
                        was_join_command,
                    }) => {
                        self.right_panel.emoji_pinned = false;
                        self.right_panel.restore_after_send();

                        let command = Task::batch(vec![
                            command,
                            self.scroll_view
                                .scroll_to_end(
                                    history::KindRef::Channel(
                                        &self.server,
                                        &self.target,
                                    ),
                                    storage,
                                    config,
                                )
                                .map(Message::ScrollView),
                        ]);

                        (
                            command,
                            Some(Event::InputSent {
                                open_buffers,
                                was_join_command,
                            }),
                        )
                    }
                    Some(input_view::Event::OpenBuffers {
                        server,
                        targets,
                    }) => (command, Some(Event::OpenBuffers(server, targets))),
                    Some(input_view::Event::LeaveBuffers {
                        targets,
                        reason,
                    }) => (command, Some(Event::LeaveBuffers(targets, reason))),
                    Some(input_view::Event::OpenInternalBuffer(buffer)) => {
                        (command, Some(Event::OpenInternalBuffer(buffer)))
                    }
                    Some(input_view::Event::ToggleSidebar) => {
                        (command, Some(Event::ToggleSidebar))
                    }
                    Some(input_view::Event::ToggleSidebarVisibility) => {
                        (command, Some(Event::ToggleSidebarVisibility))
                    }
                    Some(input_view::Event::ToggleUserList) => {
                        self.right_panel.mode = if self.right_panel.mode
                            == super::right_panel::Mode::NickList
                        {
                            super::right_panel::Mode::BuffersList
                        } else {
                            super::right_panel::Mode::NickList
                        };
                        self.nicklist_pinned = true;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        self.nicklist_search.clear();
                        self.nicklist_search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::OpenQuery(srv, query)) => {
                        (command, Some(Event::OpenQuery(srv, query)))
                    }
                    Some(input_view::Event::CloseQuery(srv, query)) => {
                        (command, Some(Event::CloseQuery(srv, query)))
                    }
                    Some(input_view::Event::OpenChannel(srv, ch)) => (
                        command,
                        Some(Event::OpenBuffers(
                            srv,
                            vec![(
                                Target::Channel(ch),
                                BufferAction::ReplacePane,
                            )],
                        )),
                    ),
                    Some(input_view::Event::CloseChannel(srv, ch)) => {
                        (command, Some(Event::CloseChannel(srv, ch)))
                    }
                    Some(input_view::Event::OpenServer(server)) => {
                        (command, Some(Event::OpenServer(server)))
                    }
                    Some(input_view::Event::Reconnect(server)) => {
                        (command, Some(Event::Reconnect(server)))
                    }
                    Some(input_view::Event::FilehostUpload {
                        server,
                        target,
                        file_paths,
                        upload_ids,
                        abort_registrations,
                    }) => (
                        command,
                        Some(Event::FilehostUpload {
                            server,
                            target,
                            file_paths,
                            upload_ids,
                            abort_registrations,
                        }),
                    ),
              Some(input_view::Event::TogglePanelEmojis) => {
                  self.scroll_view.cancel_pending_reaction();
                  let was_visible = self.right_panel.mode

                          == super::right_panel::Mode::Emojis
                          && (self.nicklist_pinned || self.nicklist_hovered);
                      self.right_panel.toggle_target_mode(
                          super::right_panel::Mode::Emojis,
                          true,
                      );
                      if self.right_panel.mode == super::right_panel::Mode::Emojis
                          && !was_visible
                      {
                          self.nicklist_pinned = true;
                      } else {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.nicklist_pinned = false;
                          self.nicklist_hovered = false;
                      }
                      self.nicklist_search.clear();
                      self.nicklist_search_focused = false;
                      (Task::batch([command, self.focus()]), None)
                  }
                  Some(input_view::Event::TogglePanelNicks) => {
                      let target = super::right_panel::Mode::NickList;
                      let is_currently_shown = self.right_panel.mode == target
                          && (self.nicklist_pinned || self.nicklist_hovered);

                      if is_currently_shown && self.nicklist_pinned {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.nicklist_pinned = false;
                          self.nicklist_hovered = false;
                      } else if self.right_panel.mode == target
                          && !self.nicklist_pinned
                          && !self.nicklist_hovered
                      {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                      } else {
                          self.right_panel.mode = target;
                          self.nicklist_pinned = true;
                      }
                      self.right_panel.search.clear();
                      self.right_panel.search_focused = false;
                      self.nicklist_search.clear();
                      self.nicklist_search_focused = false;
                      (Task::batch([command, self.focus()]), None)
                  }
                  Some(input_view::Event::TogglePanelConfig) => {
                      let target = super::right_panel::Mode::Config;
                      let shown = self.right_panel.mode == target && (self.nicklist_pinned || self.nicklist_hovered);
                      if shown {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.nicklist_pinned = false;
                          self.nicklist_hovered = false;
                      } else {
                          self.right_panel.mode = target;
                          self.nicklist_pinned = true;
                      }
                      self.right_panel.search.clear();
                      self.right_panel.search_focused = false;
                      (Task::batch([command, self.focus()]), None)
                  }
                  Some(input_view::Event::TogglePanelBuffers) => {
                      let target = super::right_panel::Mode::BuffersList;
                      let is_currently_shown = self.right_panel.mode == target
                          && (self.nicklist_pinned || self.nicklist_hovered);

                      if is_currently_shown && self.nicklist_pinned {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.nicklist_pinned = false;
                          self.nicklist_hovered = false;
                      } else if self.right_panel.mode == target
                          && !self.nicklist_pinned
                          && !self.nicklist_hovered
                      {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                      } else {
                          self.right_panel.mode = target;
                          self.nicklist_pinned = true;
                      }
                      self.right_panel.search.clear();
                      self.right_panel.search_focused = false;
                      self.nicklist_search.clear();
                      self.nicklist_search_focused = false;
                      (Task::batch([command, self.focus()]), None)
                  }

                    Some(input_view::Event::FocusPanelSearch) => {
                        if self.right_panel.mode == super::right_panel::Mode::Hidden { self.right_panel.mode = super::right_panel::Mode::NickList; }
                        self.nicklist_pinned = true;
                        self.right_panel.search_focused = true;
                        (Task::batch([command, iced::widget::operation::focus(self.right_panel.search_id.clone())]), None)
                    }
                    Some(input_view::Event::ToggleServerChannelList) | Some(input_view::Event::OpenAddServer) | Some(input_view::Event::OpenSwissTransfer) => (command, None),
                    Some(input_view::Event::HidePanel) => {
                        self.scroll_view.cancel_pending_reaction();
                        self.right_panel.mode =
                            super::right_panel::Mode::Hidden;
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel.emoji_pinned = false;
                        self.nicklist_pinned = false;
                        self.nicklist_hovered = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        self.nicklist_search.clear();
                        self.nicklist_search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::CyclePanelWheel(_forward)) => {
                        let is_shown = self.right_panel.mode
                            != super::right_panel::Mode::Hidden
                            && (self.nicklist_pinned || self.nicklist_hovered);
                        let next_mode = if !is_shown {
                            super::right_panel::Mode::NickList
                        } else {
                            match self.right_panel.mode {
                                super::right_panel::Mode::NickList => {
                                    super::right_panel::Mode::BuffersList
                                }
                                _ => super::right_panel::Mode::Hidden,
                            }
                        };
                        self.right_panel.mode = next_mode;
                        self.right_panel.opened_by_wheel = false;
                        if next_mode == super::right_panel::Mode::Hidden {
                            self.right_panel.emoji_pinned = false;
                            self.nicklist_pinned = false;
                            self.nicklist_hovered = false;
                        } else {
                            self.nicklist_pinned = true;
                        }
                        self.nicklist_search.clear();
                        self.nicklist_search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::CyclePanelSwipe(forward)) => {
                        let was_hidden = self.right_panel.mode
                            == super::right_panel::Mode::Hidden
                            || (!self.nicklist_pinned && !self.nicklist_hovered);
                        if was_hidden {
                            self.right_panel.mode =
                                super::right_panel::Mode::Hidden;
                        }
                        self.right_panel.cycle_wheel(forward, true, true);
                        self.nicklist_pinned = false;
                        self.nicklist_hovered = true;
                        self.nicklist_search.clear();
                        self.nicklist_search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }

                    Some(input_view::Event::ChatSearchChanged(query)) => {
                        self.scroll_view.chat_search_query = query;
                        let kind_ref = history::KindRef::Channel(
                            &self.server,
                            &self.target,
                        );
                        if self.scroll_view.chat_search_query.is_some() {
                            storage.set_model_limit(
                                kind_ref.into(),
                                data::message::Limit::Bottom(3000),
                            );
                            (command, None)
                        } else {
                            let reset_scroll = self
                                .scroll_view
                                .scroll_to_end(kind_ref, storage, config)
                                .map(Message::ScrollView);
                            (Task::batch([command, reset_scroll]), None)
                        }
                    }
                    Some(input_view::Event::ToggleRoomTranslate(active)) => {
                        let kind_ref = history::KindRef::Channel(
                            &self.server,
                            &self.target,
                        );
                        let task = self
                            .scroll_view
                            .set_room_translate_active(
                                active, kind_ref, models, config,
                            )
                            .map(Message::ScrollView);
                        (Task::batch([command, task]), None)
                    }
                    Some(
                        event @ (input_view::Event::NavigateFocus(..)
                        | input_view::Event::ExitFocus
                        | input_view::Event::FocusAction(_)),
                    ) => {
                        let (scroll_task, input_task, context_menu_event) =
                            self.message_focus.handle_input_event(
                                event,
                                &mut self.scroll_view,
                                &mut self.input_view,
                                &self.buffer,
                                history::KindRef::Channel(
                                    &self.server,
                                    &self.target,
                                ),
                                clients,
                                buffers_context,
                                focused_window,
                                models,
                                storage,
                                previews,
                                config,
                            );
                        (
                            Task::batch([
                                command,
                                scroll_task.map(Message::ScrollView),
                                input_task.map(Message::InputView),
                            ]),
                            context_menu_event.map(Event::ContextMenu),
                        )
                    }
                    None => (command, None),
                }
            }
            Message::ContextMenu(message) => match message {
                context_menu::Message::SelectNick(nick) => {
                    if self.selected_nick.as_ref() == Some(&nick) {
                        self.selected_nick = None;
                        self.right_panel.user_list_focused = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        let query = target::Query::from(nick);
                        (
                            self.focus(),
                            Some(Event::OpenBuffers(
                                self.server.clone(),
                                vec![(
                                    Target::Query(query),
                                    config.actions.buffer.message_user,
                                )],
                            )),
                        )
                    } else {
                        self.selected_nick = Some(nick);
                        self.right_panel.user_list_focused = true;
                        (
                            advanced_widget::operate(focusable::unfocus()),
                            None,
                        )
                    }
                }
                context_menu::Message::SelectNickOnly(nick) => {
                    self.selected_nick = Some(nick);
                    self.right_panel.user_list_focused = true;
                    (advanced_widget::operate(focusable::unfocus()), None)
                }
                context_menu::Message::SelectAndMentionNick(nick) => {
                    self.selected_nick = Some(nick.clone());
                    self.input_view.insert_user(
                        nick,
                        self.buffer.clone(),
                        storage,
                        &config.buffer.text_input.autocomplete,
                    );
                    (self.focus(), None)
                }
                context_menu::Message::PrependNickname(nick) => {
                    self.input_view.insert_user(
                        nick,
                        self.buffer.clone(),
                        storage,
                        &config.buffer.text_input.autocomplete,
                    );
                    (self.focus(), None)
                }

                other => (
                    Task::none(),
                    context_menu::update(other).map(Event::ContextMenu),
                ),
            },
            Message::FilehostUploadDone { id, url } => {
                let (task, _) = self.input_view.update(
                    input_view::Message::FilehostUploadDone { id, url },
                    false,
                    &self.buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
                (task.map(Message::InputView), None)
            }
            Message::FilesDropped(paths) => {
                let (task, event) = self.input_view.update(
                    input_view::Message::FilesDropped(paths),
                    false,
                    &self.buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
                (
                    task.map(Message::InputView),
                    event.and_then(|e| match e {
                        input_view::Event::InputSent {
                            open_buffers,
                            was_join_command,
                        } => Some(Event::InputSent {
                            open_buffers,
                            was_join_command,
                        }),
                        input_view::Event::FilehostUpload {
                            server,
                            target,
                            file_paths,
                            upload_ids,
                            abort_registrations,
                        } => Some(Event::FilehostUpload {
                            server,
                            target,
                            file_paths,
                            upload_ids,
                            abort_registrations,
                        }),
                        _ => None,
                    }),
                )
            }
            Message::Topic(message) => match topic::update(message) {
                Some(topic::Event::ToggleExpand) => {
                    self.topic_expanded = !self.topic_expanded;
                    (Task::none(), None)
                }
                Some(topic::Event::HoldStart) => {
                    self.topic_hold_gen =
                        self.topic_hold_gen.wrapping_add(1);
                    let generation = self.topic_hold_gen;
                    (
                        Task::perform(
                            tokio::time::sleep(
                                std::time::Duration::from_millis(450),
                            ),
                            move |()| Message::TopicHoldTick(generation),
                        ),
                        None,
                    )
                }
                Some(topic::Event::HoldCancel) => {
                    self.topic_hold_gen =
                        self.topic_hold_gen.wrapping_add(1);
                    (Task::none(), None)
                }
                Some(topic::Event::DragHoldStart) => {
                    self.topic_drag_gen =
                        self.topic_drag_gen.wrapping_add(1);
                    let generation = self.topic_drag_gen;
                    (
                        Task::perform(
                            tokio::time::sleep(
                                std::time::Duration::from_millis(450),
                            ),
                            move |()| {
                                Message::TopicDragHoldTick(generation)
                            },
                        ),
                        None,
                    )
                }
                Some(topic::Event::DragHoldCancel) => {
                    self.topic_drag_gen =
                        self.topic_drag_gen.wrapping_add(1);
                    (Task::none(), None)
                }
                Some(topic::Event::DragWindow) => {
                    (Task::none(), Some(Event::DragWindow))
                }
                Some(topic::Event::Collapse) => {
                    self.topic_collapsed = true;
                    self.topic_expanded = false;
                    (Task::none(), None)
                }
                Some(topic::Event::Expand) => {
                    self.topic_collapsed = false;
                    (Task::none(), None)
                }
                Some(topic::Event::CopyText(text)) => {
                    (iced::clipboard::write(text).discard(), None)
                }
                Some(topic::Event::DisableTopic) => {
                    (Task::none(), Some(Event::DisableTopicBar))
                }
                Some(topic::Event::ContextMenu(event)) => {
                    (Task::none(), Some(Event::ContextMenu(event)))
                }
                Some(topic::Event::OpenChannel(
                    server,
                    channel,
                    buffer_action,
                )) => (
                    Task::none(),
                    Some(Event::OpenBuffers(
                        server,
                        vec![(Target::Channel(channel), buffer_action)],
                    )),
                ),
                Some(topic::Event::OpenUrl(url)) => {
                    (Task::none(), Some(Event::OpenUrl(url)))
                }
                None => (Task::none(), None),
            },
            Message::TopicHoldTick(generation) => {
                if self.topic_hold_gen == generation {
                    self.topic_hold_gen =
                        self.topic_hold_gen.wrapping_add(1);
                    return (Task::none(), Some(Event::DisableTopicBar));
                }
                (Task::none(), None)
            }
            Message::TopicDragHoldTick(generation) => {
                if self.topic_drag_gen == generation {
                    self.topic_drag_gen =
                        self.topic_drag_gen.wrapping_add(1);
                    return (Task::none(), Some(Event::DragWindow));
                }
                (Task::none(), None)
            }
            Message::TopicScroll(y) => (
                iced::widget::operation::scroll_to(
                    self.topic_scroll_id.clone(),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(y),
                    },
                    iced::widget::operation::Animation::default(),
                ),
                None,
            ),
            Message::ToggleTerminalRightPanel => {
                self.right_panel.mode =
                    if self.right_panel.mode == super::right_panel::Mode::NickList
                    {
                        super::right_panel::Mode::BuffersList
                    } else {
                        super::right_panel::Mode::NickList
                    };
                self.nicklist_pinned = true;
                self.right_panel.search.clear();
                self.right_panel.search_focused = false;
                (self.focus(), None)
            }
            Message::TerminalZoneEnter(idx) => {
                let i = (idx as usize).min(3);
                self.term_zone_gen[i] = self.term_zone_gen[i].wrapping_add(1);
                self.term_zone_visible[i] = true;
                if i == 3 {
                    return (self.focus(), None);
                }
                (Task::none(), None)
            }
            Message::TerminalZoneExit(idx) => {
                let i = (idx as usize).min(3);
                self.term_zone_gen[i] = self.term_zone_gen[i].wrapping_add(1);
                let generation = self.term_zone_gen[i];
                (
                    Task::perform(
                        tokio::time::sleep(std::time::Duration::from_secs(1)),
                        move |()| Message::TerminalZoneHideDelay(idx, generation),
                    ),
                    None,
                )
            }
            Message::TerminalZoneHideDelay(idx, generation) => {
                let i = (idx as usize).min(3);
                if self.term_zone_gen[i] == generation {
                    self.term_zone_visible[i] = false;
                }
                (Task::none(), None)
            }
            Message::WakeGraphicalInbox(ch) => {
                if self.right_panel.is_any_input_focused()
                    || self.input_view.is_editing_nick()
                {
                    return (Task::none(), None);
                }
                self.graphical_inbox_visible = true;
                let wake_task =
                    self.input_view.wake_and_focus(ch).map(Message::InputView);
                let hide_task = if self.graphical_inbox_hovered {
                    Task::none()
                } else {
                    self.graphical_inbox_gen =
                        self.graphical_inbox_gen.wrapping_add(1);
                    let generation = self.graphical_inbox_gen;
                    Task::perform(
                        tokio::time::sleep(std::time::Duration::from_secs(1)),
                        move |()| {
                            Message::GraphicalInboxHideAfterDelay(generation)
                        },
                    )
                };
                (Task::batch([wake_task, hide_task]), None)
            }
            Message::GraphicalInboxHoverEnter => {
                self.graphical_inbox_hovered = true;
                self.graphical_inbox_gen =
                    self.graphical_inbox_gen.wrapping_add(1);
                self.graphical_inbox_visible = true;
                (self.focus(), None)
            }
            Message::GraphicalInboxHoverExit => {
                self.graphical_inbox_hovered = false;
                self.graphical_inbox_gen =
                    self.graphical_inbox_gen.wrapping_add(1);
                let generation = self.graphical_inbox_gen;
                (
                    Task::perform(
                        tokio::time::sleep(std::time::Duration::from_secs(1)),
                        move |()| {
                            Message::GraphicalInboxHideAfterDelay(generation)
                        },
                    ),
                    None,
                )
            }
            Message::GraphicalInboxHideAfterDelay(generation) => {
                if self.graphical_inbox_gen == generation
                    && !self.graphical_inbox_hovered
                    && self.input_view.is_empty()
                {
                    self.graphical_inbox_visible = false;
                }
                (Task::none(), None)
            }
            Message::ToggleUserList => {
                self.right_panel_mode = self.right_panel_mode.next();
                self.nicklist_search.clear();
                self.nicklist_search_focused = false;
                (self.focus(), None)
            }
            Message::OpenSidebarBuffer(upstream) => {
                self.nicklist_search.clear();
                self.nicklist_search_focused = false;
                let event = match upstream {
                    buffer::Upstream::Channel(srv, ch) => Event::OpenBuffers(
                        srv,
                        vec![(Target::Channel(ch), BufferAction::ReplacePane)],
                    ),
                    buffer::Upstream::Query(srv, query) => {
                        Event::OpenQuery(srv, query)
                    }
                    buffer::Upstream::Server(srv) => {
                        Event::OpenServerStatus(srv)
                    }
                };
                (self.focus(), Some(event))
            }
            Message::CloseSidebarBuffer(upstream) => {
                let event = match upstream {
                    buffer::Upstream::Channel(srv, ch) => {
                        Some(Event::CloseChannel(srv, ch))
                    }
                    buffer::Upstream::Query(srv, query) => {
                        Some(Event::CloseQuery(srv, query))
                    }
                    buffer::Upstream::Server(_) => None,
                };
                (Task::none(), event)
            }

            Message::SelectNickOnly(nick) => {
                self.selected_nick = Some(nick);
                self.right_panel.user_list_focused = true;
                return (
                    advanced_widget::operate(focusable::unfocus()),
                    None,
                );
            }
            Message::SelectNick(nick) => {
                if self.selected_nick.as_ref() == Some(&nick) {
                    self.selected_nick = None;
                    self.right_panel.user_list_focused = false;
                    self.nicklist_search.clear();
                    self.nicklist_search_focused = false;
                    let query = target::Query::from(nick);
                    return (
                        self.focus(),
                        Some(Event::OpenBuffers(
                            self.server.clone(),
                            vec![(
                                Target::Query(query),
                                config.actions.buffer.message_user,
                            )],
                        )),
                    );
                } else {
                    self.selected_nick = Some(nick);
                    self.right_panel.user_list_focused = true;
                    return (
                        advanced_widget::operate(focusable::unfocus()),
                        None,
                    );
                }
            }
            Message::SelectAndOpenContextMenu(nick, ctx_msg) => {
                self.selected_nick = Some(nick);
                self.right_panel.user_list_focused = true;
                return (
                    Task::none(),
                    context_menu::update(ctx_msg).map(Event::ContextMenu),
                );
            }
            Message::NickListMove(delta) => {
                let query_lower =
                    self.right_panel.search.trim().to_ascii_lowercase();
                let nicks = visible_channel_nicks(
                    &self.server,
                    &self.target,
                    &query_lower,
                    clients,
                );
                if nicks.is_empty() {
                    return (Task::none(), None);
                }

                let next = match self
                    .selected_nick
                    .as_ref()
                    .and_then(|selected| nicks.iter().position(|n| n == selected))
                {
                    Some(pos) => {
                        let len = nicks.len() as i32;
                        (pos as i32 + delta).rem_euclid(len) as usize
                    }
                    None if delta >= 0 => 0,
                    None => nicks.len() - 1,
                };
                self.selected_nick = Some(nicks[next].clone());

                let pane_height = self.scroll_view.pane_height();
                let task = nicklist_scroll_task(
                    &mut self.right_panel,
                    next,
                    nicks.len(),
                    config,
                    pane_height,
                );
                return (task, None);
            }
            Message::NickListJumpChar(ch) => {
                let Some(selected) = &self.selected_nick else {
                    return (Task::none(), None);
                };
                let target_ch = ch.to_ascii_lowercase();
                let query_lower =
                    self.right_panel.search.trim().to_ascii_lowercase();
                let nicks = visible_channel_nicks(
                    &self.server,
                    &self.target,
                    &query_lower,
                    clients,
                );
                if nicks.is_empty() {
                    return (Task::none(), None);
                }

                let matches_char = |n: &Nick| -> bool {
                    n.as_str()
                        .trim_start_matches(|c: char| !c.is_alphanumeric())
                        .chars()
                        .next()
                        .is_some_and(|c| c.to_ascii_lowercase() == target_ch)
                };

                let start_idx = nicks
                    .iter()
                    .position(|n| n == selected)
                    .map_or(0, |i| i + 1);

                let found = (0..nicks.len())
                    .map(|offset| (start_idx + offset) % nicks.len())
                    .find(|&idx| matches_char(&nicks[idx]));

                if let Some(idx) = found {
                    self.selected_nick = Some(nicks[idx].clone());

                    let pane_height = self.scroll_view.pane_height();
                    let task = nicklist_scroll_task(
                        &mut self.right_panel,
                        idx,
                        nicks.len(),
                        config,
                        pane_height,
                    );
                    return (task, None);
                }
                return (Task::none(), None);
            }
            Message::NickListOpenSelected => {
                self.right_panel.user_list_focused = false;
                if let Some(nick) = self.selected_nick.take() {
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                    let query = target::Query::from(nick);
                    return (
                        self.focus(),
                        Some(Event::OpenBuffers(
                            self.server.clone(),
                            vec![(
                                Target::Query(query),
                                config.actions.buffer.message_user,
                            )],
                        )),
                    );
                }
                return (self.focus(), None);
            }

            Message::ClearNickSelection => {
                self.selected_nick = None;
                self.right_panel.user_list_focused = false;
                return (self.focus(), None);
            }
            Message::NickListScrolled(scroll) => {
                self.nicklist_viewport_height = scroll.viewport.bounds.height;
                return (Task::none(), None);
            }
            Message::ToggleNicklistAutoHide => {
                self.reset_nicklist_auto_hide();
                return (self.focus(), None);
            }
          Message::NickListHoverEnter => {
              self.nicklist_hover_gen =
                  self.nicklist_hover_gen.wrapping_add(1);
              self.nicklist_hovered = true;
              if self.right_panel.mode == super::right_panel::Mode::Hidden {
                  self.right_panel.mode = super::right_panel::Mode::NickList;
              }
              return (Task::none(), None);
          }

            Message::NickListHoverExit => {
                if self.nicklist_pinned {
                    return (Task::none(), None);
                }
                self.nicklist_hover_gen =
                    self.nicklist_hover_gen.wrapping_add(1);
                let generation = self.nicklist_hover_gen;
                return (
                    Task::perform(
                        tokio::time::sleep(std::time::Duration::from_secs(1)),
                        move |()| Message::NickListHideAfterDelay(generation),
                    ),
                    None,
                );
            }
            Message::NickListHideAfterDelay(generation) => {
                if self.nicklist_hover_gen == generation {
                    self.nicklist_hovered = false;
                    self.selected_nick = None;
                    self.right_panel.user_list_focused = false;
                    self.nicklist_search.clear();
                    self.nicklist_search_focused = false;
                    return (self.focus(), None);
                }
                return (Task::none(), None);
            }
            Message::NickListSearchChanged(query) => {
                self.nicklist_search = query;
                self.nicklist_search_focused = true;
                return (Task::none(), None);
            }
         Message::FocusNickListSearch => {
             self.right_panel.search_focused = true;
             return (
                 iced::widget::operation::focus(
                     self.right_panel.search_id.clone(),
                 ),
                 None,
             );
         }
         Message::BlurNickListSearch => {
             self.right_panel.search_focused = false;
             return (Task::none(), None);
         }
         Message::NickListSearchTab => {
             if self.right_panel.search.is_empty() {
                 self.right_panel.search_focused = false;
                 return (self.focus(), None);
             }
             return (Task::none(), None);
         }
            Message::SelectEmojiCategory(cat) => {
                self.emoji_category = cat;
                self.nicklist_search.clear();
                (Task::none(), None)
            }
            Message::InsertPanelEmoji(emoji) => {
                let (task, _) = self.input_view.update(
                    input_view::Message::InsertEmoji(emoji),
                    false,
                    &self.buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
                (task.map(Message::InputView), None)
            }
        }
    }

    pub fn focus(&self) -> Task<Message> {
        if let Some(id) = self.right_panel.focused_input_id() {
            iced::widget::operation::focus(id)
        } else {
            self.input_view.focus().map(Message::InputView)
        }
    }

    pub fn reset(&mut self) {
        self.input_view.reset();
    }

    pub fn has_typing_activity(&self, clients: &data::client::Map) -> bool {
        clients.get_server_show_typing(&self.server)
            && clients.get_server_supports_typing(&self.server)
            && clients.has_channel_typing_users(&self.server, &self.target)
    }

    fn typing_text(
        &self,
        clients: &data::client::Map,
        filter_chain: FilterChain,
    ) -> Option<String> {
        let server = &self.server;
        let channel = &self.target;
        let casemapping = clients.get_server_casemapping_or_default(server);

        typing::typing_text(
            clients.get_server_show_typing(server),
            clients.get_server_supports_typing(server),
            clients.nickname(server).map(Nick::as_str),
            &typing::visible_nicks(
                &clients.get_channel_typing_users(server, channel),
                Some(channel),
                server,
                filter_chain,
                casemapping,
            ),
            casemapping,
        )
    }
}

fn topic<'a>(
    state: &'a Channel,
    clients: &'a data::client::Map,
    users: Option<&'a ChannelUsers>,
    our_user: Option<&'a User>,
    settings: Option<&'a buffer::Settings>,
    config: &'a Config,
    theme: &'a Theme,
    previews: &'a preview::Collection,
    channels_context: &'a dyn context_menu::ChannelsContext,
) -> Option<Element<'a, Message>> {
    let topic_enabled = settings
        .map_or(config.buffer.channel.topic_banner.enabled, |settings| {
            settings.channel.topic_banner.enabled
        });

    if !topic_enabled {
        return None;
    }

    let chantypes = clients.get_server_chantypes_or_default(&state.server);
    let casemapping = clients.get_server_casemapping_or_default(&state.server);
    let prefix = clients.get_server_prefix_or_default(&state.server);

    let topic = clients.get_channel_topic(&state.server, &state.target)?;

    Some(
        topic::view(
            &state.server,
            chantypes,
            casemapping,
            prefix,
            &state.target,
            topic.content.as_ref()?,
            topic.who.as_ref(),
            topic.time.as_ref(),
            state.topic_expanded,
            state.topic_collapsed,
            users,
            our_user,
            config,
            theme,
            clients.get_registry(&state.server),
            previews,
            channels_context,
        )
        .map(Message::Topic),
    )
}
