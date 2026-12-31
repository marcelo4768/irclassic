use data::buffer::{self, BuffersContext, RightAlignmentWidths};
use data::client::{self, ClientsContext};
use data::dashboard::BufferAction;
use data::history::{self, model, storage};
use data::target::Target;
use data::{Config, Image, Preview, User, message, preview};
use iced::advanced::text;
use iced::widget::{Space, column, container, row};
use iced::{Color, Length, Size, Task, padding};

use super::context_menu::{self, Context, UrlContext, UserContext};
use super::{input_view, scroll_view};
use crate::widget::user_display::UserDisplay;
use crate::widget::{Element, message_content, selectable_text};
use crate::{Theme, font, theme};

fn row_with_timestamp<'a>(
    timestamp: Option<Element<'a, scroll_view::Message>>,
    content: Element<'a, scroll_view::Message>,
) -> Element<'a, scroll_view::Message> {
    container(row![timestamp, selectable_text(" "), content]).into()
}

fn row_with_timestamp_and_nick<'a>(
    timestamp: Option<Element<'a, scroll_view::Message>>,
    nick: Element<'a, scroll_view::Message>,
    content: Element<'a, scroll_view::Message>,
) -> Element<'a, scroll_view::Message> {
    container(row![
        timestamp,
        selectable_text(" "),
        nick,
        selectable_text(" "),
        content
    ])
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
    WakeGraphicalInbox(Option<char>),
    GraphicalInboxHoverEnter,
    GraphicalInboxHoverExit,
    GraphicalInboxHideAfterDelay(u64),
}

pub enum Event {
    ContextMenu(context_menu::Event),
    OpenBuffers(data::server::Server, Vec<(Target, BufferAction)>),
    OpenInternalBuffer(buffer::Internal),
    SidebarAction(crate::screen::dashboard::sidebar::Message),
    ToggleSidebar,
    ToggleSidebarVisibility,
    PanelSetting(super::right_panel::PanelSetting),
    SaveAndReloadConfig,
    OpenServer(String),
    OpenServerStatus(data::server::Server),
    DisconnectServer(data::server::Server),
    OpenQuery(data::server::Server, data::target::Query),
    CloseQuery(data::server::Server, data::target::Query),
    CloseChannel(data::server::Server, data::target::Channel),
    Reconnect(data::server::Server),
    LeaveBuffers(Vec<Target>, Option<String>),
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
        server: data::server::Server,
        target: Option<Target>,
        file_paths: Vec<std::path::PathBuf>,
        upload_ids: Vec<u32>,
        abort_registrations: Vec<futures::future::AbortRegistration>,
    },
}

pub fn view<'a>(
    state: &'a Server,
    clients: &'a data::client::Map,
    models: &'a model::Manager,
    previews: &'a preview::Collection,
    config: &'a Config,
    theme: &'a Theme,
    _is_focused: bool,
    sidebar: &'a crate::screen::dashboard::sidebar::Sidebar,
    channels_context: &'a dyn context_menu::ChannelsContext,
    buffer_history: &'a std::collections::VecDeque<buffer::Upstream>,
    buttons_in_sidebar: bool,
) -> Element<'a, Message> {
    let chantypes = clients.get_server_chantypes_or_default(&state.server);
    let prefix = clients.get_server_prefix_or_default(&state.server);
    let casemapping = clients.get_server_casemapping_or_default(&state.server);
    let our_nick = clients.nickname(&state.server);
    let our_user = our_nick.cloned().map(User::from);
    let registry = clients.get_registry(&state.server);

    let layout = move |message: &'a data::MessageDisplay,
                       right_alignment_widths: Option<RightAlignmentWidths>,
                       _,
                       hide_nickname| {
        let link_entries = move |link: &message::Link| {
            context_menu::Entry::link_list(
                link,
                Some(|user| {
                    context_menu::Entry::user_list(
                        false,
                        None,
                        None,
                        config.file_transfer.enabled,
                        context_menu::has_user_metadata(user, registry, config),
                        None,
                        true,
                    )
                }),
                Some(|_| context_menu::Entry::url_list(None)),
                Some(|server, channel| {
                    channels_context.channel_entries(server, channel)
                }),
            )
        };

        let link_entry =
            move |link: &message::Link, entry: context_menu::Entry, length| {
                let context = Context::link(
                    link,
                    None,
                    Some(|user| UserContext {
                        server: &state.server,
                        prefix,
                        channel: None,
                        registry,
                        avatar: context_menu::user_avatar(
                            user,
                            registry,
                            previews,
                            config.metadata.avatar_size(),
                        ),
                        user,
                        current_user: None,
                        relayed_by: None,
                        message: Some(&message.inner),
                    }),
                    Some(|url| UrlContext {
                        url,
                        message: Some(&message.inner),
                    }),
                    Some(|server, channel| {
                        channels_context.channel_context(
                            server,
                            channel,
                            Some(message),
                        )
                    }),
                );

                entry
                    .view(context, length, config, theme, false)
                    .map(scroll_view::Message::ContextMenu)
            };

        let timestamp = config
            .buffer
            .format_timestamp(&message.inner.time.utc)
            .map(|timestamp| {
                context_menu::timestamp(
                    selectable_text(timestamp)
                        .font_maybe(
                            theme::font_style::timestamp(theme).map(font::get),
                        )
                        .style(theme::selectable_text::timestamp),
                    &message.inner.time.utc,
                    config,
                    theme,
                )
                .map(scroll_view::Message::ContextMenu)
            });

        match &message.inner.source {
            message::Source::Server(server) => {
                let text_content = message_content::with_context(
                    &message.inner.content,
                    &[],
                    &state.server,
                    registry,
                    chantypes,
                    casemapping,
                    theme,
                    scroll_view::Message::Link,
                    None,
                    move |theme| {
                        theme::selectable_text::server(theme, server.as_ref())
                    },
                    move |theme| {
                        theme::font_style::server(theme, server.as_ref())
                    },
                    Option::<fn(Color) -> Color>::None,
                    link_entries,
                    link_entry,
                    None,
                    config,
                    None,
                );

                Some(context_menu::message(
                    row_with_timestamp(timestamp, text_content),
                    message,
                    false,
                    false,
                    false,
                    config,
                    theme,
                ))
            }
            message::Source::Internal(message::source::Internal::Status(
                status,
            )) => {
                let content = message_content(
                    &message.inner.content,
                    &[],
                    &state.server,
                    registry,
                    chantypes,
                    casemapping,
                    theme,
                    scroll_view::Message::Link,
                    None,
                    move |theme| theme::selectable_text::status(theme, *status),
                    move |theme| theme::font_style::status(theme, *status),
                    Option::<fn(Color) -> Color>::None,
                    None,
                    config,
                );

                Some(row_with_timestamp(timestamp, content))
            }
            message::Source::User(user) => {
                let user_display = UserDisplay::new(
                    user,
                    config.buffer.nickname.show_access_levels,
                    config.buffer.nickname.show_bot_icon,
                    message.inner.is_rerouted(),
                    registry,
                    &config.display.nickname,
                    config.buffer.nickname.truncate,
                    config.display.truncation_character,
                    Some(&config.buffer.nickname.brackets),
                    true,
                );

                let nick: Element<_> = if hide_nickname {
                    let width = match config.buffer.nickname.alignment {
                        data::buffer::Alignment::Left
                        | data::buffer::Alignment::Top => {
                            user_display.width(config)
                        }
                        data::buffer::Alignment::Right => {
                            if let Some(right_alignment_widths) =
                                right_alignment_widths
                            {
                                right_alignment_widths.middle
                            } else {
                                user_display.width(config)
                            }
                        }
                    };

                    Space::new().width(width).into()
                } else {
                    let mut nick_text = user_display.into_element(
                        user, false, false, None, None, false, true, false,
                        theme, config,
                    );

                    if let Some(right_alignment_widths) = right_alignment_widths
                    {
                        nick_text = container(nick_text)
                            .width(right_alignment_widths.middle)
                            .align_x(text::Alignment::Right)
                            .into();
                    }

                    context_menu::user(
                        nick_text,
                        &state.server,
                        prefix,
                        None,
                        registry,
                        previews,
                        user,
                        None,
                        None,
                        message.inner.relayed_by.as_ref(),
                        config,
                        theme,
                        &config.actions.buffer.click_username,
                    )
                    .map(scroll_view::Message::ContextMenu)
                };

                let rerouted_message = message.inner.is_rerouted();

                let content = message_content(
                    &message.inner.content,
                    &[],
                    &state.server,
                    registry,
                    chantypes,
                    casemapping,
                    theme,
                    scroll_view::Message::Link,
                    None,
                    move |theme| {
                        if rerouted_message {
                            theme::selectable_text::tertiary(theme)
                        } else {
                            theme::selectable_text::default(theme)
                        }
                    },
                    theme::font_style::primary,
                    Option::<fn(Color) -> Color>::None,
                    None,
                    config,
                );

                Some(context_menu::message(
                    row_with_timestamp_and_nick(timestamp, nick, content),
                    message,
                    false,
                    false,
                    false,
                    config,
                    theme,
                ))
            }
            _ => None,
        }
    };

    let messages = container(
        scroll_view::view(
            &state.scroll_view,
            &None,
            history::KindRef::Server(&state.server),
            models,
            None,
            Option::<fn(&Preview, &message::Source) -> bool>::None,
            None,
            0.0,
            false,
            config,
            theme,
            layout,
            clients.get_registry(&state.server),
            channels_context,
        )
        .map(Message::ScrollView),
    )
    .height(Length::Fill)
    .padding(padding::left(8).right(8));

    let show_text_input = true;

    let filehost_url = clients.get_filehost(&state.server);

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
        column![
            input_view::view(
                input_view::InputBufferKind::Server,
                &state.input_view,
                our_user.as_ref(),
                None,
                false,
                state.right_panel.show_recents_bar,
                Some(state.server.network.as_ref().map_or_else(
                    || state.server.name.to_string(),
                    |n| n.name.to_string(),
                ),),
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
        ]
        .width(Length::Fill)
    });

    let panel = super::right_panel::view(
        &state.right_panel,
        false,
        buttons_in_sidebar,
        show_text_input,
        super::right_panel::ActiveContext::Server {
            server: &state.server,
        },
        state.input_view.recent_emojis(),
        clients,
        models,
        sidebar,
        config,
        theme,
    )
    .map(Message::RightPanel);

    let terminal = crate::screen::dashboard::terminal_skin_enabled();
    let _line_skin = crate::screen::dashboard::line_skin_enabled();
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
            crate::screen::dashboard::WallpaperMode::Image(path, chat_only)
                if !terminal =>
            {
                let inner: Element<'a, Message> = if chat_only {
                    let bg_img = iced::widget::image(
                        iced::widget::image::Handle::from_path(path),
                    )
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(24.0)
                    .width(Length::Fill)
                    .height(Length::Fill);
                    iced::widget::stack![bg_img, messages].into()
                } else {
                    messages.into()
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
            crate::screen::dashboard::WallpaperMode::Color(hex, chat_only)
                if !terminal =>
            {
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
                        container(messages)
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
                    container(messages)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            }
            _ if terminal && show_chat_line => container(messages)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    border: iced::Border {
                        radius: 0.0.into(),
                        width: 1.0,
                        color: crate::screen::dashboard::terminal_foreground(),
                    },
                    ..Default::default()
                })
                .into(),
            _ if !terminal && show_chat_line => container(
                container(messages)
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
            .into(),
            _ => container(messages)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        };

    let show_right_panel = !matches!(
        crate::screen::dashboard::load_graphical_panel_mode(),
        crate::screen::dashboard::ZoneMode
::Off
    ) && state.right_panel.mode
        != super::right_panel::Mode::Hidden;

    let buttons_overlay: Element<'a, Message> = super::right_panel::view(
        &state.right_panel,
        true,
        buttons_in_sidebar,
        show_text_input,
        super::right_panel::ActiveContext::Server {
            server: &state.server,
        },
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
    let base_main_area: Element<'a, Message> = match (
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

    let main_area: Element<'a, Message> = if buttons_in_sidebar {
        base_main_area
    } else {
        iced::widget::stack![base_main_area, buttons_overlay]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let scrollable = column![main_area, text_input].height(Length::Fill);

    let root = container(scrollable)
        .width(Length::Fill)
        .height(Length::Fill);

    let graphical_inbox_auto = false;

    if !graphical_inbox_auto {
        return root.into();
    }

    let inbox_currently_visible = state.graphical_inbox_visible;

    crate::widget::decorate(root)
        .update(
            move |last_inside: &mut Option<bool>,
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
                    let inside_inbox_y =
                        position.y >= bounds.y + bounds.height - 68.0;

                    if *last_inside != Some(inside_inbox_y) {
                        *last_inside = Some(inside_inbox_y);
                        if inside_inbox_y && !inbox_currently_visible {
                            shell.publish(Message::GraphicalInboxHoverEnter);
                        } else if !inside_inbox_y && inbox_currently_visible {
                            shell.publish(Message::GraphicalInboxHoverExit);
                        }
                    }
                }
            },
        )
        .into()
}

#[derive(Debug, Clone)]
pub struct Server {
    pub buffer: buffer::Upstream,
    pub server: data::server::Server,
    pub scroll_view: scroll_view::State,
    pub input_view: input_view::State,
    pub right_panel: super::right_panel::State,
    pub graphical_inbox_hovered: bool,
    pub graphical_inbox_visible: bool,
    pub graphical_inbox_gen: u64,
}

impl Server {
    pub fn new(
        server: data::server::Server,
        clients: &client::Map,
        storage: &mut storage::Manager,
        pane_size: Size,
        config: &Config,
    ) -> Self {
        let buffer = buffer::Upstream::Server(server.clone());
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
            scroll_view: scroll_view::State::new(
                pane_size, kind, storage, config,
            ),
            right_panel: super::right_panel::State::new(
                super::right_panel::Mode::BuffersList,
            ),
            graphical_inbox_hovered: false,
            graphical_inbox_visible: false,
            graphical_inbox_gen: 0,
        }
    }

    fn schedule_inbox_hide(&mut self) -> Task<Message> {
        if self.graphical_inbox_hovered {
            return Task::none();
        }
        self.graphical_inbox_gen = self.graphical_inbox_gen.wrapping_add(1);
        let generation = self.graphical_inbox_gen;
        Task::perform(
            tokio::time::sleep(std::time::Duration::from_secs(1)),
            move |()| Message::GraphicalInboxHideAfterDelay(generation),
        )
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
                        let server = data::Server::from(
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
                        self.right_panel.mode =
                            super::right_panel::Mode::Hidden;
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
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
                    self.right_panel.emoji_pinned =
                        !self.right_panel.emoji_pinned;
                    if !self.right_panel.emoji_pinned {
                        self.right_panel.restore_after_send();
                        if self.right_panel.mode
                            == super::right_panel::Mode::Hidden
                        {
                            self.right_panel.opened_by_wheel = false;
                        }
                    }
                    (Task::none(), None)
                }
                super::right_panel::Action::ClickedOutside => {
                    self.right_panel.emoji_pinned = false;
                    if self.right_panel.mode == super::right_panel::Mode::Emojis
                        && !self.right_panel.opened_by_wheel
                    {
                        self.right_panel.restore_after_send();
                    } else {
                        self.right_panel.mode =
                            super::right_panel::Mode::Hidden;
                        self.right_panel.opened_by_wheel = false;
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
                    &mut None,
                    false,
                    history::KindRef::Server(&self.server),
                    Some(&self.buffer),
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    previews,
                    config,
                );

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
                    scroll_view::Event::RequestOlderChathistory => None,
                    scroll_view::Event::PreviewChanged => None,
                    scroll_view::Event::HidePreview(..) => None,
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
                    scroll_view::Event::ExitFocus(_)
                    | scroll_view::Event::FocusAction(_)
                    | scroll_view::Event::FocusContextAction(_)
                    | scroll_view::Event::ToggleUserList
                    | scroll_view::Event::OpenEmojiReactionPicker => None,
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
                let (command, event) = self.input_view.update(
                    message,
                    false,
                    &self.buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
                let command = if keep_inbox_alive {
                    Task::batch([
                        command.map(Message::InputView),
                        self.schedule_inbox_hide(),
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
                        (
                            Task::batch(vec![
                                command,
                                self.scroll_view
                                    .scroll_to_end(
                                        history::KindRef::Server(&self.server),
                                        storage,
                                        config,
                                    )
                                    .map(Message::ScrollView),
                            ]),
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
                    Some(input_view::Event::ToggleUserList) => {
                        self.right_panel.toggle_target_mode(
                            super::right_panel::Mode::BuffersList,
                            false,
                        );
                        (Task::batch([command, self.focus()]), None)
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
                    Some(
                        input_view::Event::NavigateFocus(..)
                        | input_view::Event::ExitFocus
                        | input_view::Event::FocusAction(_),
                    )
                    | None => (command, None),
                    Some(input_view::Event::TogglePanelEmojis) => {
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::TogglePanelNicks) => {
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::TogglePanelConfig) => {
                        self.right_panel.mode = if self.right_panel.mode == super::right_panel::Mode::Config {
                            super::right_panel::Mode::Hidden
                        } else {
                            super::right_panel::Mode::Config
                        };
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::TogglePanelBuffers) => {
                        if self.right_panel.mode
                            == super::right_panel::Mode::BuffersList
                        {
                            self.right_panel.mode =
                                super::right_panel::Mode::Hidden;
                        } else {
                            self.right_panel.mode =
                                super::right_panel::Mode::BuffersList;
                        }
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::ToggleServerChannelList) => {
                        if self.right_panel.mode == super::right_panel::Mode::ChannelList {
                            self.right_panel.mode = super::right_panel::Mode::BuffersList;
                        } else {
                            let srv = self.server.clone();
                            if clients.get_channel_discovery_manager(&srv).is_none_or(data::channel_discovery::Manager::needs_fetch_or_refetch) {
                                let input = data::Input::from_command(buffer::Upstream::Server(srv.clone()), data::command::Irc::List(None, None));
                                if let Some(encoded) = input.encoded() { clients.send_from_buffer(&input.buffer, encoded, data::rate_limit::TokenPriority::User); }
                            }
                            self.right_panel.channel_list_server = Some(srv);
                            self.right_panel.mode = super::right_panel::Mode::ChannelList;
                        }
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::OpenAddServer) => {
                        if self.right_panel.mode
                            == super::right_panel::Mode::AddServer
                        {
                            let _ = self
                                .right_panel
                                .handle_add_server_action(
                                    super::right_panel::Action::AddServerCancel,
                                );
                        } else if self.right_panel.mode
                            == super::right_panel::Mode::BuffersList
                        {
                            self.right_panel.mode =
                                super::right_panel::Mode::AddServer;
                            self.right_panel.opened_by_wheel = false;
                            self.right_panel.search.clear();
                            self.right_panel.search_focused = false;
                        }
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::FocusPanelSearch) => {
                        self.right_panel.search_focused = true;
                        (Task::batch([command, iced::widget::operation::focus(self.right_panel.search_id.clone())]), None)
                    }
                    Some(input_view::Event::OpenSwissTransfer) => (command, None),
                    Some(input_view::Event::HidePanel) => {
                        self.right_panel.mode =
                            super::right_panel::Mode::Hidden;
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel.emoji_pinned = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::CyclePanelWheel(_forward)) => {
                        self.right_panel.mode =
                            super::right_panel::Mode::BuffersList;
                        self.right_panel.opened_by_wheel = false;
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::CyclePanelSwipe(_forward)) => {
                        if self.right_panel.mode
                            == super::right_panel::Mode::BuffersList
                        {
                            self.right_panel.mode =
                                super::right_panel::Mode::Hidden;
                            self.right_panel.opened_by_wheel = false;
                        } else {
                            self.right_panel.mode =
                                super::right_panel::Mode::BuffersList;
                            self.right_panel.opened_by_wheel = true;
                        }
                        self.right_panel.search.clear();
                        self.right_panel.search_focused = false;
                        (Task::batch([command, self.focus()]), None)
                    }
                    Some(input_view::Event::ChatSearchChanged(query)) => {
                        self.scroll_view.chat_search_query = query;
                        let kind_ref =
                            history::KindRef::Server(&self.server);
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
                    Some(input_view::Event::ToggleRoomTranslate(_)) => {
                        (command, None)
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
            Message::WakeGraphicalInbox(ch) => {
                self.graphical_inbox_visible = true;
                let wake_task = self
                    .input_view
                    .wake_and_focus(ch)
                    .map(Message::InputView);
                let hide_task = self.schedule_inbox_hide();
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
                (self.schedule_inbox_hide(), None)
            }
            Message::GraphicalInboxHideAfterDelay(generation) => {
                if self.graphical_inbox_gen == generation
                    && !self.graphical_inbox_hovered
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
}
