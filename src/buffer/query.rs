use data::buffer::{self, BuffersContext};
use data::client::{self, ClientsContext};
use data::dashboard::BufferAction;
use data::history::filter::FilterChain;
use data::history::{self, model, storage};
use data::preview::{self, Previews};
use data::target::{self, Target};
use data::user::Nick;
use data::{Config, Image, Preview, Server, User, message};
use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{Alignment, Length, Size, Task, padding};

use super::message_view::{ChannelQueryLayout, TargetInfo};
use super::{context_menu, input_view, message_focus, scroll_view, typing};
use crate::Theme;
use crate::widget::{Element, decorate};
use crate::{font, theme};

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

#[derive(Debug, Clone)]
pub enum Message {
    ScrollView(scroll_view::Message),
    InputView(input_view::Message),
    RightPanel(super::right_panel::Action),
    FilehostUploadDone { id: u32, url: Option<String> },
    FilesDropped(Vec<std::path::PathBuf>),
    FocusRightPanelSearch,
    RightPanelSearchTab,
    NickListHoverEnter,
    NickListHoverExit,
    NickListHideAfterDelay(u64),
    AcceptPrivateMessage,
    RejectPrivateMessage,
    IgnorePrivateMessage,
    ToggleTerminalRightPanel,
    TerminalZoneEnter(u8),
    TerminalZoneExit(u8),
    TerminalZoneHideDelay(u8, u64),
    WakeGraphicalInbox(Option<char>),
    GraphicalInboxHoverEnter,
    GraphicalInboxHoverExit,
    GraphicalInboxHideAfterDelay(u64),
}

pub enum Event {
    ContextMenu(context_menu::Event),
    OpenBuffers(Server, Vec<(Target, BufferAction)>),
    OpenInternalBuffer(buffer::Internal),
    SidebarAction(crate::screen::dashboard::sidebar::Message),
    ToggleSidebar,
    ToggleSidebarVisibility,
    PanelSetting(super::right_panel::PanelSetting),
    SaveAndReloadConfig,
    OpenServer(String),
    OpenServerStatus(Server),
    DisconnectServer(Server),
    OpenQuery(Server, target::Query),
    CloseQuery(Server, target::Query),
    IgnorePrivateMessage(Server, target::Query),
    CloseChannel(Server, target::Channel),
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
    state: &'a Query,
    typing_animation: Option<&'a typing::Animation>,
    clients: &'a data::client::Map,
    models: &'a model::Manager,
    previews: &'a preview::Collection,
    filter_chain: FilterChain,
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
    let query = &state.target;
    let confirm_message_delivery = clients.get_server_supports_echoes(server)
        && clients
            .get_server_config(server)
            .is_some_and(|server_config| {
                server_config
                    .confirm_message_delivery
                    .is_target_query_included(query, server, casemapping)
            });
    let our_nick = clients.nickname(server);
    let our_user = our_nick.cloned().map(User::from);
    let show_typing = clients.get_server_show_typing(server);
    let typing_style = config.buffer.typing.style;
    let typing_text = state.typing_text(clients, filter_chain);
    let has_typing_text = typing_text.is_some();

    let chathistory_state =
        clients.get_chathistory_state(server, &query.to_target());

    let previews = Previews::new(
        previews,
        query.as_targetref(),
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
        target: TargetInfo::Query { query },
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
        (state.right_panel_hovered || state.right_panel_pinned)
            && state.right_panel.mode != super::right_panel::Mode::Hidden
    } else {
        state.right_panel.mode != super::right_panel::Mode::Hidden
    };

    let needs_pm_approval =
        matches!(
            crate::screen::dashboard::load_allow_messages_mode(),
            crate::screen::dashboard::AllowMessagesMode::On
        ) && !crate::screen::dashboard::is_pm_accepted(server, query.as_str());

    let messages: Element<'a, Message> = if needs_pm_approval {
        let font_size =
            config.font.size.map_or(crate::theme::TEXT_SIZE, f32::from);
        let yellow = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);

        let action_btn = |label: &'static str, msg: Message| {
            iced::widget::button(
                container(
                    iced::widget::text(label)
                        .size(font_size)
                        .font(crate::font::PRIMARY.clone())
                        .style(crate::theme::text::primary),
                )
                .padding([6, 16])
                .align_x(iced::Alignment::Center)
                .align_y(iced::Alignment::Center),
            )
            .padding(0)
            .style(move |theme: &Theme, status| {
                let hovered =
                    matches!(status, iced::widget::button::Status::Hovered);
                iced::widget::button::Style {
                    background: Some(theme.styles().general.background.into()),
                    text_color: theme.styles().text.primary.color,
                    border: iced::Border {
                        radius: 8.0.into(),
                        width: 1.5,
                        color: if hovered {
                            yellow
                        } else {
                            iced::Color::from_rgba(1.0, 1.0, 1.0, 0.2)
                        },
                    },
                    ..Default::default()
                }
            })
            .on_press(msg)
        };

        let prompt_card = container(
            column![
                iced::widget::text(format!(
                    "Mensaje privado de {}",
                    query.as_str()
                ))
                .size(font_size)
                .font(crate::font::PRIMARY.clone())
                .style(crate::theme::text::primary),
                iced::widget::text("¿Deseas aceptar este mensaje privado?")
                    .size(font_size - 1.0)
                    .font(crate::font::PRIMARY.clone())
                    .style(crate::theme::text::secondary),
                row![
                    action_btn("Aceptar", Message::AcceptPrivateMessage),
                    action_btn("Rechazar", Message::RejectPrivateMessage),
                    action_btn("Ignorar", Message::IgnorePrivateMessage),
                ]
                .spacing(12)
                .align_y(iced::Alignment::Center),
            ]
            .spacing(12)
            .align_x(iced::Alignment::Center),
        )
        .padding(padding::vertical(18).horizontal(24))
        .style(crate::theme::container::buffer_text_input);

        container(iced::widget::center(prompt_card))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        container(
            scroll_view::view(
                &state.scroll_view,
                state.message_focus.focused(),
                history::KindRef::Query(server, query),
                models,
                Some(previews),
                Option::<fn(&Preview, &message::Source) -> bool>::None,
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
                clients.get_registry(server),
                channels_context,
            )
            .map(Message::ScrollView),
        )
        .height(Length::Fill)
        .into()
    };

    let typing = typing::view(typing_text, typing_animation, config, theme);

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

    let filehost_url = clients.get_filehost(server);

    let mut available_channels = Vec::new();
    if state.right_panel.show_recents_bar && state.input_view.is_empty() {
        for srv in clients.servers() {
            for ch in clients.get_channels(srv) {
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

    let text_input = show_text_input.then(|| {
        input_view::view(
            input_view::InputBufferKind::Query,
            &state.input_view,
            our_user.as_ref(),
            None,
            false,
            state.right_panel.show_recents_bar,
            Some(query.to_string()),
            vec![],
            available_channels,
            &state.server,
            registry,
            config,
            theme,
            filehost_url,
            sidebar.effective_right_panel_width(config),
            false,
        )
        .map(Message::InputView)
    });

    let panel = super::right_panel::view(
        &state.right_panel,
        false,
        buttons_in_sidebar,
        show_text_input,
        super::right_panel::ActiveContext::Query { server, query },
        state.input_view.recent_emojis(),
        clients,
        models,
        sidebar,
        config,
        theme,
    )
    .map(Message::RightPanel);

    if terminal {
        use crate::screen::dashboard::{
            ZoneMode
, load_graphical_buttons_mode
,
            load_graphical_inbox_mode
, load_graphical_panel_mode
,
        };

        let buttons_mode = load_graphical_buttons_mode
();
        let panel_mode = load_graphical_panel_mode
();
        let inbox_mode = load_graphical_inbox_mode
();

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

        // En privado nunca hay barra de topic arriba a la izquierda:
        // solo el recuadro de botones arriba a la derecha con su borde izq e inf.
        let middle_area: Element<'a, Message> =
            match (panel_visible, buttons_visible) {
                (true, true) => row![
                    chat_widget,
                    terminal_vertical_rule(),
                    column![
                        make_controls_area(),
                        terminal_horizontal_rule(),
                        container(panel)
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

                (true, false) => row![
                    chat_widget,
                    terminal_vertical_rule(),
                    column![
                        make_controls_area(),
                        container(panel)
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

                (false, true) => row![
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

                (false, false) => stack![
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

        let mut root_col = column![middle_area];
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
                        for idx in 1..4 {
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
        messages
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

    let buttons_overlay: Element<'a, Message> = super::right_panel::view(
        &state.right_panel,
        true,
        buttons_in_sidebar,
        show_text_input,
        super::right_panel::ActiveContext::Query { server, query },
        state.input_view.recent_emojis(),
        clients,
        models,
        sidebar,
        config,
        theme,
    )
    .map(Message::RightPanel);

    let panel_side = crate::screen::dashboard::load_panel_side();
    let buttons_visible = !matches!(
        crate::screen::dashboard::load_graphical_buttons_mode(),
        crate::screen::dashboard::ZoneMode::Off
    );
    let reserve_chat_header = !buttons_in_sidebar && buttons_visible;
    let chat_area: Element<'a, Message> = if reserve_chat_header {
        container(chat_area)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding::top(
                crate::buffer::right_panel::window_controls_overlay_height(
                    config,
                ),
            ))
            .into()
    } else {
        chat_area
    };
    let subview_pw = sidebar.effective_right_panel_width(config);
    let base_content: Element<'a, Message> = match (
        show_right_panel,
        panel_side,
    ) {
        (true, crate::screen::dashboard::ButtonsSide::Left) => {
            row![panel, chat_area]
                .spacing(4)
                .padding(padding::left(8).right(8))
                .height(Length::Fill)
                .into()
        }
        (true, crate::screen::dashboard::ButtonsSide::Right) => {
            row![chat_area, panel]
                .spacing(4)
                .padding(padding::left(8).right(8))
                .height(Length::Fill)
                .into()
        }
        _ if crate::screen::dashboard::is_right_subview_open() => {
            row![chat_area, Space::new().width(Length::Fixed(subview_pw))]
                .spacing(4)
                .padding(padding::left(8).right(8))
                .height(Length::Fill)
                .into()
        }
        _ => row![chat_area]
            .height(Length::Fill)
            .padding(padding::left(8).right(8))
            .into(),
    };

    let content: Element<'a, Message> = if buttons_in_sidebar {
        base_content
    } else {
        stack![base_content, buttons_overlay]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let body: Element<'a, Message> =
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

    let panel_width = sidebar.effective_right_panel_width(config);
    let currently_hovered = state.right_panel_hovered;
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
                        let inside_panel_x = match panel_side {
                            crate::screen::dashboard::ButtonsSide::Left => {
                                position.x <= bounds.x + 8.0 + panel_width
                            }
                            crate::screen::dashboard::ButtonsSide::Right => {
                                position.x
                                    >= bounds.x + bounds.width
                                        - 8.0
                                        - panel_width
                            }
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

#[derive(Debug, Clone)]
pub struct Query {
    pub buffer: buffer::Upstream,
    pub server: Server,
    pub target: target::Query,
    pub scroll_view: scroll_view::State,
    pub input_view: input_view::State,
    pub message_focus: message_focus::Manager,
    pub right_panel: super::right_panel::State,
    pub right_panel_hovered: bool,
    pub right_panel_hover_gen: u64,
    pub right_panel_pinned: bool,
    pub term_zone_visible: [bool; 4],
    pub term_zone_gen: [u64; 4],
    pub graphical_inbox_hovered: bool,
    pub graphical_inbox_visible: bool,
    pub graphical_inbox_gen: u64,
}

impl Query {
    pub fn new(
        server: Server,
        target: target::Query,
        clients: &data::client::Map,
        storage: &mut storage::Manager,
        pane_size: Size,
        config: &Config,
    ) -> Self {
        let buffer = buffer::Upstream::Query(server.clone(), target.clone());
        let kind = history::Kind::from_upstream_buffer(buffer.clone());

        Self {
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
            right_panel: super::right_panel::State::new(
                super::right_panel::Mode::Hidden,
            ),
            right_panel_hovered: false,
            right_panel_hover_gen: 0,
            right_panel_pinned: false,
            term_zone_visible: [false; 4],
            term_zone_gen: [0; 4],
            graphical_inbox_hovered: false,
            graphical_inbox_visible: false,
            graphical_inbox_gen: 0,
        }
    }

    pub fn reset_panel_auto_hide(&mut self) {
        self.right_panel_hovered = false;
        self.right_panel_pinned = false;
        self.right_panel.search.clear();
        self.right_panel.search_focused = false;
        self.right_panel_hover_gen = self.right_panel_hover_gen.wrapping_add(1);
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
                super::right_panel::Action::UserListViewportResized(_) => {
                    (Task::none(), None)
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
                super::right_panel::Action::SearchChanged(q) => {
                    self.right_panel.search = q;
                    self.right_panel.search_focused = true;
                    (Task::none(), None)
                }
                super::right_panel::Action::FocusSearch => {
                    self.right_panel.search_focused = true;
                    (
                        iced::widget::operation::focus(
                            self.right_panel.search_id.clone(),
                        ),
                        None,
                    )
                }
                super::right_panel::Action::BlurSearch => {
                    self.right_panel.search_focused = false;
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
                      self.right_panel_pinned = false;
                      self.right_panel_hovered = false;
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
                super::right_panel::Action::OpenChannelList(_) => {
                    self.right_panel.mode =
                        super::right_panel::Mode::BuffersList;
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
                        self.right_panel_pinned = true;
                    } else {
                        self.right_panel.restore_after_send();
                        if self.right_panel.mode
                            == super::right_panel::Mode::Hidden
                        {
                            self.right_panel.opened_by_wheel = false;
                            self.right_panel_pinned = false;
                            self.right_panel_hovered = false;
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
                            self.right_panel_pinned = false;
                            self.right_panel_hovered = false;
                        }
                    } else {
                        self.right_panel.mode = super::right_panel::Mode::Hidden;
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel_pinned = false;
                        self.right_panel_hovered = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                    }
                    (self.focus(), None)
                }

                super::right_panel::Action::DragWindow => {
                    (Task::none(), Some(Event::DragWindow))
                }
                super::right_panel::Action::ResizeRightPanel(width) => {
                    (Task::none(), Some(Event::ResizeRightPanel(width)))
                }
                super::right_panel::Action::ContextMenu(_)
                | super::right_panel::Action::MenuSaveAndReloadConfig => {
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
                    history::KindRef::Query(&self.server, &self.target),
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
                            history::KindRef::Query(&self.server, &self.target),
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
                    scroll_view::Event::GoToMessage(..) => None,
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
                        self.right_panel_pinned = true;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        None
                    }
                    scroll_view::Event::ExitFocus(_)
                    | scroll_view::Event::FocusAction(_)
                    | scroll_view::Event::FocusContextAction(_)
                    | scroll_view::Event::ToggleUserList => None,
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
                        crate::screen::dashboard::mark_pm_accepted(
                            &self.server,
                            self.target.as_str(),
                        );
                        self.right_panel.emoji_pinned = false;
                        self.right_panel.restore_after_send();
                        let command = Task::batch(vec![
                            command,
                            self.scroll_view
                                .scroll_to_end(
                                    history::KindRef::Query(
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
                                history::KindRef::Query(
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
                    Some(input_view::Event::OpenQuery(srv, q)) => {
                        (command, Some(Event::OpenQuery(srv, q)))
                    }
                    Some(input_view::Event::CloseQuery(srv, q)) => {
                        (command, Some(Event::CloseQuery(srv, q)))
                    }
                    Some(input_view::Event::ToggleUserList) => {
                        let target = super::right_panel::Mode::BuffersList;
                        if self.right_panel.mode == target
                            && (self.right_panel_pinned
                                || self.right_panel_hovered)
                        {
                            self.right_panel.mode =
                                super::right_panel::Mode::Hidden;
                            self.right_panel_pinned = false;
                            self.right_panel_hovered = false;
                        } else {
                            self.right_panel.mode = target;
                            self.right_panel_pinned = true;
                        }
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    None => (command, None),
                  Some(input_view::Event::TogglePanelEmojis) => {
                      self.scroll_view.cancel_pending_reaction();
                      let was_visible = self.right_panel.mode

                          == super::right_panel::Mode::Emojis
                          && (self.right_panel_pinned || self.right_panel_hovered);
                      self.right_panel.toggle_target_mode(
                          super::right_panel::Mode::Emojis,
                          false,
                      );
                      if self.right_panel.mode == super::right_panel::Mode::Emojis
                          && !was_visible
                      {
                          self.right_panel_pinned = true;
                      } else {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.right_panel_pinned = false;
                          self.right_panel_hovered = false;
                      }
                      (Task::batch([command, self.focus()]), None)
                  }
                  Some(input_view::Event::TogglePanelNicks) => {
                      (Task::batch([command, self.focus()]), None)
                  }
                  Some(input_view::Event::TogglePanelConfig) => {
                      let target = super::right_panel::Mode::Config;
                      let shown = self.right_panel.mode == target && (self.right_panel_pinned || self.right_panel_hovered);
                      if shown {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.right_panel_pinned = false;
                          self.right_panel_hovered = false;
                      } else {
                          self.right_panel.mode = target;
                          self.right_panel_pinned = true;
                      }
                      self.right_panel.search.clear();
                      self.right_panel.search_focused = false;
                      (Task::batch([command, self.focus()]), None)
                  }
                  Some(input_view::Event::TogglePanelBuffers) => {
                      let target = super::right_panel::Mode::BuffersList;
                      let is_currently_shown = self.right_panel.mode == target
                          && (self.right_panel_pinned || self.right_panel_hovered);

                      if is_currently_shown && self.right_panel_pinned {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                          self.right_panel_pinned = false;
                          self.right_panel_hovered = false;
                      } else if self.right_panel.mode == target
                          && !self.right_panel_pinned
                          && !self.right_panel_hovered
                      {
                          self.right_panel.mode = super::right_panel::Mode::Hidden;
                      } else {
                          self.right_panel.mode = target;
                          self.right_panel_pinned = true;
                      }
                      self.right_panel.search.clear();
                      self.right_panel.search_focused = false;
                      (Task::batch([command, self.focus()]), None)
                  }
                 Some(input_view::Event::FocusPanelSearch) => {
                     if self.right_panel.mode == super::right_panel::Mode::Hidden { self.right_panel.mode = super::right_panel::Mode::BuffersList; }
                     self.right_panel_pinned = true;
                     self.right_panel.search_focused = true;
                     (Task::batch([command, iced::widget::operation::focus(self.right_panel.search_id.clone())]), None)
                 }
                 Some(input_view::Event::ToggleServerChannelList) | Some(input_view::Event::OpenAddServer) | Some(input_view::Event::OpenSwissTransfer) => (command, None),
                 Some(input_view::Event::HidePanel) => {
                     self.scroll_view.cancel_pending_reaction();
                     self.right_panel.mode = super::right_panel::Mode::Hidden;
                     self.right_panel.opened_by_wheel = false;
                     self.right_panel.emoji_pinned = false;
                     self.right_panel_pinned = false;
                     self.right_panel_hovered = false;
                     self.right_panel.search.clear();
                     self.right_panel.search_focused = false;
                     (Task::batch([command, self.focus()]), None)
                 }
                 Some(input_view::Event::CyclePanelWheel(_forward)) => {
                     let is_buffers_shown = self.right_panel.mode
                         == super::right_panel::Mode::BuffersList
                         && (self.right_panel_pinned
                             || self.right_panel_hovered);
                     if is_buffers_shown {
                         self.right_panel.mode =
                             super::right_panel::Mode::Hidden;
                         self.right_panel.emoji_pinned = false;
                         self.right_panel_pinned = false;
                         self.right_panel_hovered = false;
                     } else {
                         self.right_panel.mode =
                             super::right_panel::Mode::BuffersList;
                         self.right_panel_pinned = true;
                     }
                     self.right_panel.opened_by_wheel = false;
                     self.right_panel.search.clear();
                     self.right_panel.search_focused = false;
                     (Task::batch([command, self.focus()]), None)
                 }
                 Some(input_view::Event::CyclePanelSwipe(forward)) => {
                     let was_hidden = self.right_panel.mode
                         == super::right_panel::Mode::Hidden
                         || (!self.right_panel_pinned
                             && !self.right_panel_hovered);
                     if was_hidden {
                         self.right_panel.mode =
                             super::right_panel::Mode::Hidden;
                     }
                     self.right_panel.cycle_wheel(forward, false, true);
                     self.right_panel_pinned = false;
                     self.right_panel_hovered = true;
                     self.right_panel.search.clear();
                     self.right_panel.search_focused = false;
                     (Task::batch([command, self.focus()]), None)
                 }
                 Some(input_view::Event::ChatSearchChanged(query)) => {
                     self.scroll_view.chat_search_query = query;
                     let kind_ref =
                         history::KindRef::Query(&self.server, &self.target);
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
                     let kind_ref =
                         history::KindRef::Query(&self.server, &self.target);
                     let task = self
                         .scroll_view
                         .set_room_translate_active(
                             active, kind_ref, models, config,
                         )
                         .map(Message::ScrollView);
                     (Task::batch([command, task]), None)
                 }

                }
            }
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
            Message::FocusRightPanelSearch => {
                self.right_panel.search_focused = true;
                (
                    iced::widget::operation::focus(
                        self.right_panel.search_id.clone(),
                    ),
                    None,
                )
            }
            Message::RightPanelSearchTab => {
                if self.right_panel.search.is_empty() {
                    self.right_panel.search_focused = false;
                    (self.focus(), None)
                } else {
                    (Task::none(), None)
                }
            }
            Message::NickListHoverEnter => {
                self.right_panel_hover_gen =
                    self.right_panel_hover_gen.wrapping_add(1);
                self.right_panel_hovered = true;
                if self.right_panel.mode == super::right_panel::Mode::Hidden {
                    self.right_panel.mode = super::right_panel::Mode::BuffersList;
                }
                (Task::none(), None)
            }
            Message::NickListHoverExit => {
                if self.right_panel_pinned {
                    return (Task::none(), None);
                }
                self.right_panel_hover_gen =
                    self.right_panel_hover_gen.wrapping_add(1);
                let generation = self.right_panel_hover_gen;
                (
                    Task::perform(
                        tokio::time::sleep(std::time::Duration::from_secs(1)),
                        move |()| Message::NickListHideAfterDelay(generation),
                    ),
                    None,
                )
            }
            Message::NickListHideAfterDelay(generation) => {
                if self.right_panel_hover_gen == generation {
                    self.right_panel_hovered = false;
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                    return (self.focus(), None);
                }
                (Task::none(), None)
            }
            Message::AcceptPrivateMessage => {
                crate::screen::dashboard::mark_pm_accepted(
                    &self.server,
                    self.target.as_str(),
                );
                let kind = history::Kind::Query(
                    self.server.clone(),
                    self.target.clone(),
                );
                storage.set_model_limit(
                    kind,
                    data::message::Limit::Bottom(100),
                );
                let scroll_task = self
                    .scroll_view
                    .scroll_to_end(
                        history::KindRef::Query(&self.server, &self.target),
                        storage,
                        config,
                    )
                    .map(Message::ScrollView);
                (Task::batch([self.focus(), scroll_task]), None)
            }
            Message::RejectPrivateMessage => {
                let kind = history::Kind::Query(
                    self.server.clone(),
                    self.target.clone(),
                );
                storage.clear_model(kind.clone());
                storage.show_in_sidebar(kind, false);
                (
                    Task::none(),
                    Some(Event::CloseQuery(
                        self.server.clone(),
                        self.target.clone(),
                    )),
                )
            }
            Message::IgnorePrivateMessage => {
                let kind = history::Kind::Query(self.server.clone(), self.target.clone());
                storage.clear_model(kind.clone());
                storage.show_in_sidebar(kind, false);
                (Task::none(), Some(Event::IgnorePrivateMessage(self.server.clone(), self.target.clone())))
            }
            Message::ToggleTerminalRightPanel => {
                // En privado el panel alterna entre Servers/Salas y Emojis (nunca NickList)
                self.right_panel.mode =
                    if self.right_panel.mode == super::right_panel::Mode::Emojis
                    {
                        super::right_panel::Mode::BuffersList
                    } else {
                        super::right_panel::Mode::Emojis
                    };
                self.right_panel_pinned = true;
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
            && clients.has_query_typing_users(&self.server, &self.target)
    }

    fn typing_text(
        &self,
        clients: &data::client::Map,
        filter_chain: FilterChain,
    ) -> Option<String> {
        let server = &self.server;
        let query = &self.target;
        let casemapping = clients.get_server_casemapping_or_default(server);

        typing::typing_text(
            clients.get_server_show_typing(server),
            clients.get_server_supports_typing(server),
            clients.nickname(server).map(Nick::as_str),
            &typing::visible_nicks(
                &clients.get_query_typing_users(server, query),
                None,
                server,
                filter_chain,
                casemapping,
            ),
            casemapping,
        )
    }
}
