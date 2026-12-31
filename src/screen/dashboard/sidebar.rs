use std::{convert, iter};

use data::buffer::{Buffer, BufferRef};
use data::client::{self, ClientsContext};
use data::config::server::SidebarVisibility;
use data::config::sidebar::{InternalBuffer, PrimaryIcon};
use data::config::{self, Config, sidebar};
use data::dashboard::{BufferAction, BufferFocusedAction};
use data::history::{self, model};
use data::{
    Image, Version, buffer, file_transfer, isupport, server, server_icon,
    target,
};
use iced::widget::text::{Ellipsis, LineHeight, Wrapping};
use iced::widget::{
    Column, Row, Scrollable, Space, button, column, container, mouse_area,
    pane_grid, row, rule, scrollable, space, stack,
};
use iced::{
    Alignment, Border, ContentFit, Length, Padding, Task, mouse, padding,
};
use itertools::Either;

use super::{Focus, Panes, Server, tr};
use crate::buffer::typing;
use crate::widget::text_color_svg::TextColorSvg;
use crate::widget::{Element, TextExt, context_menu, image, text};
use crate::{Theme, font, icon, platform_specific, theme, window};

mod collapse;

#[derive(Debug, Clone)]
pub enum Message {
    New(data::Buffer),
    Popout(data::Buffer),
    Focus(window::Id, pane_grid::Pane),
    Replace(data::Buffer),
    Close(window::Id, pane_grid::Pane),
    Swap(window::Id, pane_grid::Pane),
    Detach(buffer::Upstream),
    Leave(buffer::Upstream),
    CloseAllQueries(Server, Vec<target::Query>),
    ToggleCommandBar,
    ReloadConfigFile,
    OpenAbout {
        version: String,
        commit: String,
        system_information: Option<iced::system::Information>,
    },
    OpenDocumentation,
    ClearBuffer(buffer::Upstream),
    OpenChannelDiscovery(Server),
    OpenServerStatus(Server),
    JoinChannel(Server, target::Channel),
    PartChannel(Server, target::Channel),
    ToggleChannelList(Server),
    QuitApplication,
    Connect(Server),
    DisableAutoconnect(Server),
    Remove(Server),
    SystemInformation(iced::system::Information),
    SetServerVisibility(Server, SidebarVisibility),
    PaneClearBuffer,
    PaneToggleUserList,
    PaneToggleNicklistAutoHide,
    PaneSaveConfig,
    CycleSidebarPosition,
    CycleMessageStyle,
    UploadFile,
    SendTranslatedEnglish,
    OpenFontPicker,
    RemoveServer(Server),
    OpenEmptyBuffer,
    CloseFocusedBuffer,
    ToggleSystemNotifications,
    OpenAddServer,
    HideSidebar,
    ToggleInputNick,
    ToggleFooterBtn0Alt,
    ToggleFooterBtn1Alt,
    ToggleFooterBtn2Alt,
    ResizeSidebar(f32),
}

#[derive(Debug, Clone)]
pub enum Event {
    New(data::Buffer),
    Popout(data::Buffer),
    Focus(window::Id, pane_grid::Pane),
    Replace(data::Buffer),
    Close(window::Id, pane_grid::Pane),
    Swap(window::Id, pane_grid::Pane),
    Detach(buffer::Upstream),
    Leave(buffer::Upstream),
    CloseAllQueries(Server, Vec<target::Query>),
    ToggleCommandBar,
    OpenAbout {
        version: String,
        commit: String,
        system_information: Option<iced::system::Information>,
    },
    OpenDocumentation,
    ClearBuffer(buffer::Upstream),
    OpenChannelDiscovery(Server),
    OpenServerStatus(Server),
    JoinChannel(Server, target::Channel),
    PartChannel(Server, target::Channel),
    RequestChannelList(Server),
    QuitApplication,
    Connect(Server),
    DisableAutoconnect(Server),
    Remove(Server),
    ReloadConfigFile,
    PaneClearBuffer,
    PaneToggleUserList,
    PaneToggleNicklistAutoHide,
    PaneSaveConfig,
    CycleSidebarPosition,
    CycleMessageStyle,
    UploadFile,
    SendTranslatedEnglish,
    OpenFontPicker,
    RemoveServer(Server),
    OpenEmptyBuffer,
    CloseFocusedBuffer,
    ToggleSystemNotifications,
    OpenAddServer,
    HideSidebar,
    ToggleInputNick,
}

#[derive(Clone)]
pub struct Sidebar {
    pub hidden: bool,
    pub is_fullscreen: bool,
    pub is_maximized: bool,
    pub has_unread_pm: bool,
    pub unread_buffers: hashbrown::HashSet<history::Kind>,
    pub highlight_buffers: hashbrown::HashSet<history::Kind>,
    pub show_server_tabs: hashbrown::HashSet<Server>,
    pub footer_btn0_alt: bool,
    pub footer_btn1_alt: bool,
    pub footer_btn2_alt: bool,
    channel_list_server: Option<Server>,
    session_sidebar_width: Option<f32>,
    session_right_panel_width: Option<f32>,
    collapse: collapse::State,
    system_information: Option<iced::system::Information>,
}

impl Sidebar {
    pub fn new(hidden: bool) -> (Self, Task<Message>) {
        (
            Self {
                hidden,
                is_fullscreen: false,
                is_maximized: false,
                has_unread_pm: false,
                unread_buffers: hashbrown::HashSet::new(),
                highlight_buffers: hashbrown::HashSet::new(),
                show_server_tabs: hashbrown::HashSet::new(),
                footer_btn0_alt: false,
                footer_btn1_alt: false,
                footer_btn2_alt: false,
                channel_list_server: None,
                session_sidebar_width: None,
                session_right_panel_width: None,
                collapse: collapse::State::default(),
                system_information: None,
            },
            iced::system::information().map(Message::SystemInformation),
        )
    }

    pub fn visible_buffers(
        &self,
        servers: &server::Map,
        clients: &data::client::Map,
        models: &model::Manager,
        panes: &Panes,
        config: &Config,
        show_muted_buffers: bool,
        include_collapsed_buffers: bool,
    ) -> Vec<Buffer> {
        self.sidebar_buffer_groups(
            servers,
            clients,
            models,
            panes,
            config,
            show_muted_buffers,
            include_collapsed_buffers,
        )
        .into_iter()
        .flat_map(|sidebar_buffer_group| match sidebar_buffer_group {
            SidebarBufferGroup::Upstream {
                visible_buffers, ..
            } => visible_buffers
                .into_iter()
                .map(|buffer_data| Buffer::Upstream(buffer_data.buffer))
                .collect::<Vec<Buffer>>(),
            SidebarBufferGroup::Internal { visible_buffers } => visible_buffers
                .into_iter()
                .map(|buffer_data| Buffer::Internal(buffer_data.buffer))
                .collect::<Vec<Buffer>>(),
        })
        .collect()
    }

    pub fn visible_buffers_with_has_unread(
        &self,
        servers: &server::Map,
        clients: &data::client::Map,
        models: &model::Manager,
        panes: &Panes,
        config: &Config,
        show_muted_buffers: bool,
        include_collapsed_buffers: bool,
    ) -> Vec<(Buffer, bool)> {
        self.sidebar_buffer_groups(
            servers,
            clients,
            models,
            panes,
            config,
            show_muted_buffers,
            include_collapsed_buffers,
        )
        .into_iter()
        .flat_map(|sidebar_buffer_group| match sidebar_buffer_group {
            SidebarBufferGroup::Upstream {
                visible_buffers, ..
            } => visible_buffers
                .into_iter()
                .map(|buffer_data| {
                    (
                        Buffer::Upstream(buffer_data.buffer),
                        buffer_data.has_unread,
                    )
                })
                .collect::<Vec<(Buffer, bool)>>(),
            SidebarBufferGroup::Internal { visible_buffers } => visible_buffers
                .into_iter()
                .map(|buffer_data| {
                    (
                        Buffer::Internal(buffer_data.buffer),
                        buffer_data.has_unread,
                    )
                })
                .collect::<Vec<(Buffer, bool)>>(),
        })
        .collect()
    }

    fn sidebar_buffer_groups(
        &self,
        servers: &server::Map,
        clients: &data::client::Map,
        models: &model::Manager,
        panes: &Panes,
        config: &Config,
        show_muted_buffers: bool,
        include_collapsed_buffers: bool,
    ) -> Vec<SidebarBufferGroup> {
        let upstream_buffer_data =
            |buffer: buffer::Upstream,
             kind: history::Kind,
             muted: bool,
             casemapping: isupport::CaseMap|
             -> Option<UpstreamBufferSidebarData> {
                UpstreamBufferSidebarData::from_upstream_buffer(
                    buffer,
                    kind,
                    muted,
                    casemapping,
                    show_muted_buffers,
                    models,
                    panes,
                    config,
                )
            };

        let upstream_buffer_group = |server: &Server,
                                     state: &client::State|
         -> Option<SidebarBufferGroup> {
            let casemapping = clients.get_server_casemapping_or_default(server);
            let server_config = servers.get(server);
            let server_icon_enabled = server_config
                .as_ref()
                .is_some_and(|config| config.icon.enabled);
            let server_sidebar_visibility = server_config
                .as_ref()
                .map_or_else(SidebarVisibility::default, |config| {
                    config.sidebar_visibility
                });

            let is_collapsed =
                !self.collapse.is_expanded(server, server_sidebar_visibility);

            match state {
                data::client::State::Disconnected {
                    autoconnect,
                    connecting,
                } => {
                    // Hide channels & queries for disconnected servers
                    upstream_buffer_data(
                        buffer::Upstream::Server(server.clone()),
                        history::Kind::Server(server.clone()),
                        false,
                        casemapping,
                    )
                    .map(|buffer_data| {
                        SidebarBufferGroup::Upstream {
                            server: server.clone(),
                            visible_buffers: vec![buffer_data],
                            connection_status: ConnectionStatus::Disconnected {
                                autoconnect: *autoconnect,
                                connecting: *connecting,
                            },
                            has_collapsible_buffers: false,
                            casemapping,
                            server_icon_enabled,
                            server_sidebar_visibility,
                        }
                    })
                }
                data::client::State::Ready(connection) => {
                    // Connected server.
                    upstream_buffer_data(
                        buffer::Upstream::Server(server.clone()),
                        history::Kind::Server(server.clone()),
                        false,
                        casemapping,
                    )
                    .map(|mut buffer_data| {
                        let mut collapsible_buffers = vec![];

                        // TODO: Sort buffers in model::Manager so that models
                        // can be used for channels like how they're used for
                        // queries.

                        // Channels from the connected server.
                        for (channel, muted) in connection.channels_with_muted()
                        {
                            if let Some(buffer_data) = upstream_buffer_data(
                                buffer::Upstream::Channel(
                                    server.clone(),
                                    channel.clone(),
                                ),
                                history::Kind::Channel(
                                    server.clone(),
                                    channel.clone(),
                                ),
                                muted,
                                casemapping,
                            ) {
                                collapsible_buffers.push(buffer_data);
                            }
                        }

                        // Queries from the connected server.
                        for query in models.visible_server_queries(server) {
                            let (resolved_query, muted) = connection
                                .resolve_query_with_muted(
                                    query,
                                    show_muted_buffers,
                                );
                            let query = resolved_query.unwrap_or(query);

                            if let Some(buffer_data) = upstream_buffer_data(
                                buffer::Upstream::Query(
                                    server.clone(),
                                    query.clone(),
                                ),
                                history::Kind::Query(
                                    server.clone(),
                                    query.clone(),
                                ),
                                muted,
                                casemapping,
                            ) {
                                collapsible_buffers.push(buffer_data);
                            }
                        }

                        let has_collapsible_buffers =
                            !collapsible_buffers.is_empty();

                        let show_server_tab = collapsible_buffers.is_empty()
                            || self.show_server_tabs.contains(server)
                            || buffer_data.is_visible_pane;

                        let server_iter = if show_server_tab {
                            if is_collapsed {
                                buffer_data
                                    .collapse_indicators(&collapsible_buffers);
                            }
                            Some(buffer_data).into_iter()
                        } else {
                            None.into_iter()
                        };

                        let visible_buffers = if is_collapsed {
                            server_iter
                                .chain(collapsible_buffers.into_iter().filter(
                                    |buffer_data| {
                                        buffer_data.is_visible_pane
                                            || include_collapsed_buffers
                                    },
                                ))
                                .collect()
                        } else {
                            server_iter.chain(collapsible_buffers).collect()
                        };

                        SidebarBufferGroup::Upstream {
                            server: server.clone(),
                            visible_buffers,
                            connection_status: ConnectionStatus::Connected {
                                registration_complete: connection
                                    .registration_complete(),
                            },
                            has_collapsible_buffers,
                            casemapping,
                            server_icon_enabled,
                            server_sidebar_visibility,
                        }
                    })
                }
            }
        };

        let upstream_buffers: Vec<SidebarBufferGroup> = servers
            .keys()
            .filter_map(|server| {
                clients
                    .state(server)
                    .and_then(|state| upstream_buffer_group(server, state))
            })
            .collect();

        let internal_buffer_data =
            |buffer: &InternalBuffer| -> Option<InternalBufferSidebarData> {
                let muted =
                    config.sidebar.internal_buffers.mute.contains(buffer);

                InternalBufferSidebarData::from_internal_buffer(
                    buffer.into(),
                    muted,
                    show_muted_buffers,
                    models,
                    panes,
                    config,
                )
            };

        let internal_buffers: Vec<InternalBufferSidebarData> = config
            .sidebar
            .internal_buffers
            .buffers
            .iter()
            .filter_map(internal_buffer_data)
            .collect();

        let internal_buffer_group = if internal_buffers.is_empty() {
            None
        } else {
            Some(SidebarBufferGroup::Internal {
                visible_buffers: internal_buffers,
            })
        };

        if config.sidebar.internal_buffers.is_before_servers() {
            internal_buffer_group
                .into_iter()
                .chain(upstream_buffers)
                .collect()
        } else {
            upstream_buffers
                .into_iter()
                .chain(internal_buffer_group)
                .collect()
        }
    }

    pub fn toggle_visibility(&mut self) {
        self.hidden = !self.hidden;
        if !self.hidden {
            self.has_unread_pm = false;
        }
    }

    pub fn effective_sidebar_width(&self, config: &Config) -> f32 {
        let base = crate::buffer::right_panel::base_panel_width(config);
        self.session_sidebar_width
            .unwrap_or(base)
            .clamp(base, base * 1.5)
    }

    pub fn effective_right_panel_width(&self, config: &Config) -> f32 {
        let base = crate::buffer::right_panel::base_panel_width(config);
        self.session_right_panel_width
            .unwrap_or(base)
            .clamp(base, base * 1.5)
    }

    pub fn set_right_panel_width(&mut self, width: f32) {
        self.session_right_panel_width = Some(width);
    }

    pub fn update(
        &mut self,
        message: Message,
    ) -> (Task<Message>, Option<Event>) {
        match message {
            Message::ResizeSidebar(width) => {
                self.session_sidebar_width = Some(width);
                (Task::none(), None)
            }
            Message::OpenFontPicker => {
                (Task::none(), Some(Event::OpenFontPicker))
            }
            Message::RemoveServer(srv) => {
                (Task::none(), Some(Event::RemoveServer(srv)))
            }
            Message::OpenEmptyBuffer => {
                (Task::none(), Some(Event::OpenEmptyBuffer))
            }
            Message::SystemInformation(information) => {
                self.system_information = Some(information);
                (Task::none(), None)
            }
            Message::CloseAllQueries(server, queries) => {
                (Task::none(), Some(Event::CloseAllQueries(server, queries)))
            }
            Message::QuitApplication => {
                (Task::none(), Some(Event::QuitApplication))
            }
            Message::New(source) => (Task::none(), Some(Event::New(source))),
            Message::Popout(source) => {
                (Task::none(), Some(Event::Popout(source)))
            }
            Message::Focus(window, pane) => {
                (Task::none(), Some(Event::Focus(window, pane)))
            }
            Message::Replace(source) => {
                (Task::none(), Some(Event::Replace(source)))
            }
            Message::Close(window, pane) => {
                (Task::none(), Some(Event::Close(window, pane)))
            }
            Message::Swap(window, pane) => {
                (Task::none(), Some(Event::Swap(window, pane)))
            }
            Message::Detach(buffer) => {
                (Task::none(), Some(Event::Detach(buffer)))
            }
            Message::Leave(buffer) => {
                (Task::none(), Some(Event::Leave(buffer)))
            }
            Message::JoinChannel(server, channel) => {
                self.channel_list_server = None;
                (
                    Task::none(),
                    Some(Event::JoinChannel(server, channel)),
                )
            }
            Message::PartChannel(server, channel) => (
                Task::none(),
                Some(Event::PartChannel(server, channel)),
            ),
            Message::ToggleChannelList(server) => {
                if self.channel_list_server.as_ref() == Some(&server) {
                    self.channel_list_server = None;
                    (Task::none(), None)
                } else {
                    self.channel_list_server = Some(server.clone());
                    (
                        Task::none(),
                        Some(Event::RequestChannelList(server)),
                    )
                }
            }
            Message::ToggleCommandBar => {
                (Task::none(), Some(Event::ToggleCommandBar))
            }
            Message::ReloadConfigFile => (Task::none(), None),
            Message::OpenDocumentation => {
                (Task::none(), Some(Event::OpenDocumentation))
            }
            Message::ClearBuffer(buffer) => {
                (Task::none(), Some(Event::ClearBuffer(buffer)))
            }
            Message::OpenChannelDiscovery(server) => {
                (Task::none(), Some(Event::OpenChannelDiscovery(server)))
            }
            Message::OpenServerStatus(server) => {
                self.show_server_tabs.insert(server.clone());
                (Task::none(), Some(Event::OpenServerStatus(server)))
            }
            Message::Connect(server) => {
                (Task::none(), Some(Event::Connect(server)))
            }
            Message::DisableAutoconnect(server) => {
                (Task::none(), Some(Event::DisableAutoconnect(server)))
            }
            Message::Remove(server) => {
                (Task::none(), Some(Event::Remove(server)))
            }
            Message::OpenAbout {
                version,
                commit,
                system_information,
            } => (
                Task::none(),
                Some(Event::OpenAbout {
                    version,
                    commit,
                    system_information,
                }),
            ),
            Message::SetServerVisibility(server, visibility) => {
                self.collapse.set(server, visibility);
                (context_menu::close(convert::identity).discard(), None)
            }
            Message::PaneClearBuffer => {
                (Task::none(), Some(Event::PaneClearBuffer))
            }
            Message::PaneToggleUserList => {
                (Task::none(), Some(Event::PaneToggleUserList))
            }
            Message::PaneToggleNicklistAutoHide => {
                (Task::none(), Some(Event::PaneToggleNicklistAutoHide))
            }
            Message::PaneSaveConfig => {
                (Task::none(), Some(Event::PaneSaveConfig))
            }
            Message::CycleSidebarPosition => {
                (Task::none(), Some(Event::CycleSidebarPosition))
            }
            Message::CycleMessageStyle => {
                (Task::none(), Some(Event::CycleMessageStyle))
            }
            Message::UploadFile => (Task::none(), Some(Event::UploadFile)),
            Message::SendTranslatedEnglish => {
                (Task::none(), Some(Event::SendTranslatedEnglish))
            }
            Message::CloseFocusedBuffer => {
                (Task::none(), Some(Event::CloseFocusedBuffer))
            }
            Message::ToggleSystemNotifications => {
                (Task::none(), Some(Event::ToggleSystemNotifications))
            }
            Message::OpenAddServer => {
                (Task::none(), Some(Event::OpenAddServer))
            }
            Message::HideSidebar => {
                (Task::none(), Some(Event::HideSidebar))
            }
            Message::ToggleInputNick => {
                (Task::none(), Some(Event::ToggleInputNick))
            }
            Message::ToggleFooterBtn0Alt => {
                self.footer_btn0_alt = !self.footer_btn0_alt;
                if !self.footer_btn0_alt {
                    self.channel_list_server = None;
                }
                (Task::none(), None)
            }
            Message::ToggleFooterBtn1Alt => {
                self.footer_btn1_alt = !self.footer_btn1_alt;
                (Task::none(), None)
            }
            Message::ToggleFooterBtn2Alt => {
                self.footer_btn2_alt = !self.footer_btn2_alt;
                (Task::none(), None)
            }
        }
    }

    fn footer_action_bar<'a>(
        &self,
        config: &'a Config,
        _models: &'a model::Manager,
        _file_transfers: &'a file_transfer::Manager,
        _version: &'a Version,
        _theme: &'a Theme,
        _show_muted_buffers: bool,
        is_horizontal: bool,
        selected_server: Option<&Server>,
    ) -> Element<'a, Message> {
        let terminal = super::terminal_skin_enabled();
        let line_skin = super::line_skin_enabled();
        let notif_on = super::load_dm_toast_enabled()
            || super::load_highlight_toast_enabled();
        let bubble_style_on = matches!(
            config.buffer.nickname.alignment,
            data::buffer::Alignment::Top
        );
        let nick_btn_on = super::load_graphical_nick_button();

        let input_font_size =
            config.font.size.map_or(theme::TEXT_SIZE, f32::from);
        // El trío inferior Horizontal debe compartir exactamente el ancho,
        // alto y espaciado del trío superior del panel derecho, que escala
        // con el borde inteligente entre 1.0x y 1.5x.
        let right_panel_width = self.effective_right_panel_width(config);
        let tri_w = ((right_panel_width - 8.0) / 3.0).max(1.0);
        let bar_h = (input_font_size * 1.2 + 21.0).round();

        let icon_sz = if is_horizontal {
            input_font_size + 3.0
        } else {
            16.0
        };

        let server_channel_list = self.footer_btn0_alt
            && selected_server.is_some();
        let btn0_icon: Element<'a, Message> = if server_channel_list {
            text("#")
                .size(icon_sz)
                .line_height(LineHeight::Relative(1.0))
                .font(font::PRIMARY.clone())
                .style(theme::text::secondary)
                .into()
        } else if self.footer_btn0_alt {
            icon::show()
                .width(icon_sz)
                .height(icon_sz)
                .style(theme::text::secondary)
                .into()
        } else {
            icon::plus()
                .size(icon_sz)
                .style(theme::text::secondary)
                .into()
        };
        let btn0_msg = if self.footer_btn0_alt {
            if let Some(server) = selected_server {
                Message::ToggleChannelList(server.clone())
            } else {
                Message::HideSidebar
            }
        } else {
            Message::OpenAddServer
        };

        let btn1_icon: Element<'a, Message> = if self.footer_btn1_alt {
            text("\u{1F4AC}\u{FE0E}")
                .size(icon_sz)
                .line_height(LineHeight::Relative(1.0))
                .font(font::PRIMARY.clone())
                .style(theme::text::secondary)
                .into()
        } else {
            icon::highlights()
                .width(icon_sz)
                .height(icon_sz)
                .style(theme::text::secondary)
                .into()
        };
        let btn1_msg = if self.footer_btn1_alt {
            Message::CycleMessageStyle
        } else {
            Message::ToggleSystemNotifications
        };
        let btn1_active = if self.footer_btn1_alt {
            !bubble_style_on
        } else {
            notif_on
        };

        let btn2_icon: Element<'a, Message> = if self.footer_btn2_alt {
            icon::people()
                .size(icon_sz)
                .style(theme::text::secondary)
                .into()
        } else {
            icon::quit()
                .width(icon_sz)
                .height(icon_sz)
                .style(theme::text::secondary)
                .into()
        };
        let btn2_msg = if self.footer_btn2_alt {
            Message::ToggleInputNick
        } else {
            Message::CloseFocusedBuffer
        };
        let btn2_active = self.footer_btn2_alt && nick_btn_on;

        if is_horizontal {
            let tri_btn = |icon_el: Element<'a, Message>,
                           left_msg: Message,
                           right_msg: Message,
                           is_on: bool|
             -> Element<'a, Message> {
                let b = button(
                    container(icon_el)
                        .width(Length::Fill)
                        .height(Length::Fixed(bar_h))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(Length::Fixed(tri_w))
                .height(Length::Shrink)
                .padding(0)
                .style(move |theme: &Theme, status| {
                    let base = theme::container::buffer_text_input(theme);
                    let hovered = matches!(
                        status,
                        button::Status::Hovered | button::Status::Pressed
                    );
                    let bubble_color =
                        theme.styles().buffer.background_text_input;
                    let show_white = is_on || hovered;
                    button::Style {
                        background: if terminal {
                            Some(super::terminal_background().into())
                        } else if line_skin {
                            Some(theme.styles().general.background.into())
                        } else {
                            base.background
                        },
                        text_color: theme.styles().text.primary.color,
                        border: Border {
                            radius: if terminal {
                                0.0.into()
                            } else {
                                10.0.into()
                            },
                            width: if show_white || line_skin || terminal {
                                1.5
                            } else {
                                0.0
                            },
                            color: if show_white {
                                iced::Color::WHITE
                            } else if terminal {
                                super::terminal_rule()
                            } else if line_skin {
                                bubble_color
                            } else {
                                iced::Color::TRANSPARENT
                            },
                        },
                        shadow: iced::Shadow::default(),
                        ..Default::default()
                    }
                })
                .on_press(left_msg);

                mouse_area(b)
                    .interaction(mouse::Interaction::Pointer)
                    .on_right_press(right_msg)
                    .into()
            };

            return row![
                tri_btn(
                    btn0_icon,
                    btn0_msg,
                    Message::ToggleFooterBtn0Alt,
                    false,
                ),
                tri_btn(
                    btn1_icon,
                    btn1_msg,
                    Message::ToggleFooterBtn1Alt,
                    btn1_active,
                ),
                tri_btn(
                    btn2_icon,
                    btn2_msg,
                    Message::ToggleFooterBtn2Alt,
                    btn2_active,
                ),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into();
        }

        let action_btn = |icon_el: Element<'a, Message>,
                          left_msg: Message,
                          right_msg: Message,
                          is_on: bool|
         -> Element<'a, Message> {
            let b = button(
                container(icon_el)
                    .width(Length::Fill)
                    .height(Length::Fixed(bar_h))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(1))
            .height(Length::Shrink)
            .padding(0)
            .style(move |theme: &Theme, status| {
                let base = theme::container::buffer_text_input(theme);
                let hovered = matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                );
                let bubble_color =
                    theme.styles().buffer.background_text_input;
                let show_white = is_on || hovered;
                button::Style {
                    background: if terminal {
                        Some(super::terminal_background().into())
                    } else if line_skin {
                        Some(theme.styles().general.background.into())
                    } else {
                        base.background
                    },
                    text_color: theme.styles().text.primary.color,
                    border: Border {
                        radius: if terminal {
                            0.0.into()
                        } else {
                            10.0.into()
                        },
                        width: if show_white || line_skin || terminal {
                            1.5
                        } else {
                            0.0
                        },
                        color: if show_white {
                            iced::Color::WHITE
                        } else if terminal {
                            super::terminal_rule()
                        } else if line_skin {
                            bubble_color
                        } else {
                            iced::Color::TRANSPARENT
                        },
                    },
                    shadow: iced::Shadow::default(),
                    ..Default::default()
                }
            })
            .on_press(left_msg);

            mouse_area(b)
                .interaction(mouse::Interaction::Pointer)
                .on_right_press(right_msg)
                .into()
        };

        row![
            action_btn(
                btn0_icon,
                btn0_msg,
                Message::ToggleFooterBtn0Alt,
                false,
            ),
            action_btn(
                btn1_icon,
                btn1_msg,
                Message::ToggleFooterBtn1Alt,
                btn1_active,
            ),
            action_btn(
                btn2_icon,
                btn2_msg,
                Message::ToggleFooterBtn2Alt,
                btn2_active,
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    pub fn view<'a>(
        &'a self,
        servers: &server::Map,
        clients: &'a data::client::Map,
        models: &'a model::Manager,
        panes: &'a Panes,
        server_icons: &'a server_icon::Manager,
        config: &'a Config,
        file_transfers: &'a file_transfer::Manager,
        version: &'a Version,
        theme: &'a Theme,
        show_muted_buffers: bool,
        typing_animation: Option<&'a typing::Animation>,
        buttons_in_sidebar: bool,
    ) -> Option<Element<'a, Message>> {
        if self.hidden {
            return None;
        }

        let terminal = super::terminal_skin_enabled();
        let line_skin = super::line_skin_enabled();
        let is_horizontal = config.sidebar.position.is_horizontal();

        let selected_server = panes.get_focused().and_then(|(_, _, pane)| {
            match pane.buffer.upstream() {
                Some(buffer::Upstream::Server(server)) => Some(server.clone()),
                _ => None,
            }
        });
        let channel_list_server = self
            .channel_list_server
            .clone()
            .filter(|server| selected_server.as_ref() == Some(server));

        let inbox_auto_hidden = !terminal
            && matches!(
                config.sidebar.position,
                sidebar::Position::Left | sidebar::Position::Right
            )
            && super::load_graphical_inbox_mode() == super::InboxMode::Auto
            && match panes.get_focused().map(|(_, _, pane)| &pane.buffer) {
                Some(crate::buffer::Buffer::Channel(channel)) => {
                    !channel.graphical_inbox_visible
                        && channel.input_view.is_empty()
                }
                Some(crate::buffer::Buffer::Query(query)) => {
                    !query.graphical_inbox_visible
                        && query.input_view.is_empty()
                }
                _ => false,
            };

        let is_config_editor_focused =
            panes.iter_visible().any(|(window_id, pane, state)| {
                Focus {
                    window: window_id,
                    pane,
                } == panes.focus
                    && state.buffer.internal().as_ref()
                        == Some(&buffer::Internal::ConfigEditor)
            });

        let content = |width| {
            let footer_bar = self.footer_action_bar(
                config,
                models,
                file_transfers,
                version,
                theme,
                show_muted_buffers,
                is_horizontal,
                selected_server.as_ref(),
            );

            let save_config_button: Option<Element<'a, Message>> =
                is_config_editor_focused.then(|| {
                    let dimensions =
                        Dimensions::from(&config::sidebar::Sidebar::default());

                    button(
                        container(
                            icon::checkmark().style(theme::text::success),
                        )
                        .width(dimensions.icon_size)
                        .height(dimensions.icon_size)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                    )
                    .padding(4)
                    .width(Length::Shrink)
                    .on_press(Message::PaneSaveConfig)
                    .into()
                });

            let mut buffers = vec![];

            if let Some(server) = channel_list_server.as_ref() {
                buffers.extend(sidebar_channel_list_items(
                    server, clients, config, theme, width,
                ));
            } else {
                let sidebar_buffer_groups = self.sidebar_buffer_groups(
                    servers,
                    clients,
                    models,
                    panes,
                    config,
                    show_muted_buffers,
                    false,
                );

                if is_horizontal {
                    buffers.push(space::horizontal().width(4).into());
                }

            for (index, sidebar_buffer_group) in
                sidebar_buffer_groups.into_iter().enumerate()
            {
                if index > 0 {
                    if is_horizontal {
                        buffers.push(
                            space::horizontal()
                                .width(config.sidebar.spacing.server)
                                .into(),
                        );
                    } else {
                        buffers.push(
                            space::vertical()
                                .height(config.sidebar.spacing.server)
                                .into(),
                        );
                    }
                }

                match sidebar_buffer_group {
                    SidebarBufferGroup::Upstream {
                        server,
                        visible_buffers,
                        connection_status,
                        has_collapsible_buffers,
                        casemapping,
                        server_icon_enabled,
                        server_sidebar_visibility,
                    } => {
                        let server_has_unread =
                            models.server_has_unread(&server);
                        let supports_detach =
                            clients.get_server_supports_detach(&server);

                        for buffer_data in visible_buffers {
                            let is_unread = buffer_data.has_unread
                                || self
                                    .unread_buffers
                                    .contains(&buffer_data.kind);
                            let is_highlight = buffer_data.has_highlight
                                || self
                                    .highlight_buffers
                                    .contains(&buffer_data.kind);

                            let context = UpstreamButtonContext {
                                config,
                                panes,
                                server_icons,
                                buffer: buffer_data.buffer,
                                kind: buffer_data.kind,
                                indicators: buffer_data.indicators,
                                has_unread: is_unread,
                                has_highlight: is_highlight,
                                connection_status,
                                server_has_collapsible_buffers:
                                    has_collapsible_buffers,
                                _server_has_unread: server_has_unread,
                                supports_detach,
                                clients,
                                casemapping,
                                server_icon_enabled,
                                server_sidebar_visibility,
                                models,
                                width,
                                theme,
                                collapse: &self.collapse,
                                typing_animation,
                            };

                            buffers.push(upstream_buffer_button(context));
                        }
                    }

                    SidebarBufferGroup::Internal { visible_buffers } => {
                        for buffer_data in visible_buffers {
                            buffers.push(internal_buffer_button(
                                config,
                                panes,
                                buffer_data.buffer,
                                buffer_data.kind,
                                buffer_data.indicators,
                                models,
                                width,
                                theme,
                            ));
                        }
                    }
                }
            }
            }

            let bubble_style = move |theme: &Theme| {
                if terminal {
                    container::Style {
                        background: Some(
                            super::terminal_background().into(),
                        ),
                        border: Border {
                            color: super::terminal_rule(),
                            width: 1.5,
                            radius: 0.0.into(),
                        },
                        ..Default::default()
                    }
                } else {
                    let mut st = theme::container::buffer_text_input(theme);
                    if line_skin {
                        st.background =
                            Some(theme.styles().general.background.into());
                    }
                    st.border = Border {
                        radius: 10.0.into(),
                        width: 1.5,
                        color: theme.styles().buffer.background_text_input,
                    };
                    st
                }
            };

            match config.sidebar.position {
                sidebar::Position::Left | sidebar::Position::Right => {
                    let column_padding = if matches!(
                        config.sidebar.position,
                        sidebar::Position::Left
                    ) {
                        padding::right(2)
                    } else {
                        padding::left(2)
                    };

                    let buffers = column![
                        Scrollable::new(
                            Column::with_children(buffers)
                                .spacing(1)
                                .padding(column_padding)
                        )
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::default()
                                .width(config.sidebar.scrollbar.width)
                                .scroller_width(
                                    config.sidebar.scrollbar.scroller_width
                                )
                                .spacing(4)
                        ))
                        .style(if config.sidebar.scrollbar.hidden {
                            theme::scrollable::hidden
                        } else {
                            theme::scrollable::primary
                        })
                        .smooth_scroll(config.runtime.smooth_scrolling)
                    ];

                    let list_bubble = container(buffers)
                        .width(width)
                        .height(Length::Fill)
                        .padding(padding::vertical(6).horizontal(6))
                        .style(bubble_style);

                    let mut content = column![list_bubble]
                        .extend(save_config_button);
                    if !inbox_auto_hidden {
                        content = content
                            .push(container(footer_bar).width(width));
                    }
                    let content = content
                        .width(width)
                        .height(Length::Fill)
                        .spacing(8);

                    container(content).height(Length::Fill)
                }
                sidebar::Position::Top | sidebar::Position::Bottom => {
                    let input_font_size =
                        config.font.size.map_or(theme::TEXT_SIZE, f32::from);
                    let bar_h = (input_font_size * 1.2 + 21.0).round();

                    let buffers = row![
                        Scrollable::new(
                            Row::with_children(buffers)
                                .spacing(2)
                                .align_y(Alignment::Center)
                        )
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::default()
                                .width(config.sidebar.scrollbar.width)
                                .scroller_width(
                                    config.sidebar.scrollbar.scroller_width
                                )
                                .spacing(4)
                        ))
                        .style(if config.sidebar.scrollbar.hidden {
                            theme::scrollable::hidden
                        } else {
                            theme::scrollable::primary
                        })
                        .smooth_scroll(config.runtime.smooth_scrolling)
                    ];

                    let list_bubble = container(buffers)
                        .width(Length::Fill)
                        .height(Length::Fixed(bar_h))
                        .padding(padding::horizontal(8))
                        .align_y(Alignment::Center)
                        .style(bubble_style);

                    let content = row![list_bubble]
                        .extend(save_config_button)
                        .push(footer_bar)
                        .spacing(8)
                        .align_y(Alignment::Center);

                    container(content)
                }
            }
        };

        let platform_specific_padding =
            platform_specific::sidebar_padding(config);
        let buttons_in_sidebar_visible = buttons_in_sidebar
            && crate::buffer::right_panel::window_controls_visible();
        let side_top_padding = if buttons_in_sidebar_visible {
            crate::buffer::right_panel::sidebar_buttons_reserved_height()
                + platform_specific_padding as f32
        } else {
            8.0 + platform_specific_padding as f32
        };

        let outer_padding = match config.sidebar.position {
            sidebar::Position::Left => padding::top(side_top_padding)
                .bottom(8)
                .left(8)
                .right(0),
            sidebar::Position::Right => padding::top(side_top_padding)
                .bottom(8)
                .right(8)
                .left(0),
            sidebar::Position::Top => padding::top(8 + platform_specific_padding)
                .left(8)
                .right(8)
                .bottom(0),
            sidebar::Position::Bottom => padding::bottom(8)
                .left(8)
                .right(8)
                .top(platform_specific_padding),
        };

        let pos = config.sidebar.position;
        let bg_style = move |theme: &Theme| {
            let r = if terminal { 0.0 } else { 24.0 };
            let radius = match pos {
                sidebar::Position::Left => iced::border::Radius {
                    top_left: r,
                    bottom_left: r,
                    top_right: 0.0,
                    bottom_right: 0.0,
                },
                sidebar::Position::Right => iced::border::Radius {
                    top_left: 0.0,
                    bottom_left: 0.0,
                    top_right: r,
                    bottom_right: r,
                },
                sidebar::Position::Top => iced::border::Radius {
                    top_left: r,
                    top_right: r,
                    bottom_left: 0.0,
                    bottom_right: 0.0,
                },
                sidebar::Position::Bottom => iced::border::Radius {
                    top_left: 0.0,
                    top_right: 0.0,
                    bottom_left: r,
                    bottom_right: r,
                },
            };
            container::Style {
                background: Some(theme.styles().general.background.into()),
                border: Border {
                    radius,
                    ..Default::default()
                },
                ..Default::default()
            }
        };

        if is_horizontal {
            let content = container(
                content(Length::Shrink)
                    .width(Length::Fill)
                    .padding(outer_padding),
            )
            .height(Length::Shrink)
            .style(bg_style);

            return Some(content.into());
        }

        let sidebar_width = self.effective_sidebar_width(config);
        let content: Element<'a, Message> = container(
            content(Length::Fixed(sidebar_width)),
        )
        .width(Length::Fixed(sidebar_width + 8.0))
        .height(Length::Fill)
        .padding(outer_padding)
        .style(bg_style)
        .into();

        let base_width = crate::buffer::right_panel::base_panel_width(config);
        let edge_on_right = matches!(config.sidebar.position, sidebar::Position::Left);
        let handle = crate::buffer::right_panel::panel_resize_handle(
            sidebar_width,
            base_width,
            edge_on_right,
            Message::ResizeSidebar,
        );
        let handle_layer = container(handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(if edge_on_right {
                Alignment::End
            } else {
                Alignment::Start
            });

        Some(iced::widget::stack![content, handle_layer].into())
    }
}
enum SidebarBufferGroup {
    Upstream {
        server: Server,
        visible_buffers: Vec<UpstreamBufferSidebarData>,
        connection_status: ConnectionStatus,
        casemapping: isupport::CaseMap,
        has_collapsible_buffers: bool,
        server_icon_enabled: bool,
        server_sidebar_visibility: SidebarVisibility,
    },
    Internal {
        visible_buffers: Vec<InternalBufferSidebarData>,
    },
}

struct UpstreamBufferSidebarData {
    buffer: buffer::Upstream,
    kind: history::Kind,
    is_visible_pane: bool,
    has_unread: bool,
    #[allow(dead_code)] // TODO: Cycle highlights
    has_highlight: bool,
    indicators: IndicatorState,
}

impl UpstreamBufferSidebarData {
    fn from_upstream_buffer(
        buffer: buffer::Upstream,
        kind: history::Kind,
        muted: bool,
        casemapping: isupport::CaseMap,
        show_muted_buffers: bool,
        models: &model::Manager,
        panes: &Panes,
        config: &Config,
    ) -> Option<Self> {
        let is_visible_pane = panes
            .iter_visible()
            .any(|(_, _, state)| state.buffer.upstream() == Some(&buffer));

        let has_unread = models.has_unread(&kind);

        let is_unread_query =
            matches!(buffer, buffer::Upstream::Query(_, _)) && has_unread;

        let has_highlight = models.has_highlight(&kind);

        let indicators = IndicatorState {
            unread: has_unread
                && !(is_unread_query
                    && config.sidebar.unread_indicator.query_as_highlight)
                && (config.sidebar.unread_indicator.show_on_open_buffers
                    || !is_visible_pane)
                && config.sidebar.unread_indicator.should_indicate(
                    buffer.target().as_ref(),
                    buffer.as_server(),
                    casemapping,
                ),
            highlight: (has_highlight
                || (is_unread_query
                    && config.sidebar.unread_indicator.query_as_highlight))
                && (config.sidebar.highlight_indicator.show_on_open_buffers
                    || !is_visible_pane)
                && config.sidebar.highlight_indicator.should_indicate(
                    buffer.target().as_ref(),
                    buffer.as_server(),
                    casemapping,
                ),
        };

        if muted
            && !is_visible_pane
            && !indicators.unread
            && !indicators.highlight
            && !show_muted_buffers
        {
            return None;
        }

        Some(Self {
            buffer,
            kind,
            is_visible_pane,
            has_unread,
            has_highlight,
            indicators,
        })
    }

    fn collapse_indicators(
        &mut self,
        collapsed_buffers: &[UpstreamBufferSidebarData],
    ) {
        for collapsed_buffer_data in collapsed_buffers {
            self.indicators.merge(collapsed_buffer_data.indicators);
        }
    }
}

struct InternalBufferSidebarData {
    buffer: buffer::Internal,
    kind: Option<history::Kind>,
    has_unread: bool,
    #[expect(dead_code)] // TODO: Cycle highlights
    has_highlight: bool,
    indicators: IndicatorState,
}

impl InternalBufferSidebarData {
    fn from_internal_buffer(
        buffer: buffer::Internal,
        muted: bool,
        show_muted_buffers: bool,
        models: &model::Manager,
        panes: &Panes,
        config: &Config,
    ) -> Option<Self> {
        let kind =
            history::Kind::from_buffer(data::Buffer::Internal(buffer.clone()));

        let is_visible_pane = panes.iter_visible().any(|(_, _, state)| {
            state.buffer.internal().as_ref() == Some(&buffer)
        });

        let has_unread =
            kind.as_ref().is_some_and(|kind| models.has_unread(kind));

        let has_highlight =
            kind.as_ref().is_some_and(|kind| models.has_highlight(kind));

        let indicators = IndicatorState {
            unread: has_unread
                && (config.sidebar.unread_indicator.show_on_open_buffers
                    || !is_visible_pane),
            highlight: has_highlight
                && (config.sidebar.highlight_indicator.show_on_open_buffers
                    || !is_visible_pane),
        };

        if muted
            && !is_visible_pane
            && !indicators.unread
            && !indicators.highlight
            && !show_muted_buffers
        {
            return None;
        }

        Some(Self {
            buffer,
            kind,
            has_unread,
            has_highlight,
            indicators,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Entry {
    Context,
    HorizontalRule,
    ChannelDiscovery,
    Connect,
    DisableAutoconnect,
    ClearBuffer,
    Close(window::Id, pane_grid::Pane),
    CloseAllQueries,
    NewPane,
    Popout,
    Replace,
    Swap(window::Id, pane_grid::Pane),
    Detach,
    Leave,
    Remove,
}

impl Entry {
    fn list(
        buffer: &buffer::Buffer,
        num_panes: usize,
        open_as_window_pane: Option<(window::Id, pane_grid::Pane)>,
        focus: Focus,
        connection_status: Option<ConnectionStatus>,
        supports_detach: bool,
        has_history: bool,
    ) -> Vec<Self> {
        use Entry::*;

        let mut entries = vec![Context, HorizontalRule];

        if let buffer::Buffer::Upstream(buffer::Upstream::Server(_)) = buffer {
            entries.push(ChannelDiscovery);

            if let Some(connection_status) = &connection_status {
                match connection_status {
                    ConnectionStatus::Connected { .. } => {
                        entries.extend([CloseAllQueries, Remove]);
                    }
                    ConnectionStatus::Disconnected {
                        autoconnect,
                        connecting,
                    } => {
                        if !*connecting {
                            entries.push(Connect);
                        }
                        if *autoconnect {
                            entries.push(DisableAutoconnect);
                        }
                        entries.push(Remove);
                    }
                }
            }
        }

        if has_history && matches!(buffer, buffer::Buffer::Upstream(_)) {
            entries.push(ClearBuffer);
        }

        match open_as_window_pane {
            None => {
                entries.extend([NewPane, Popout, Replace]);
            }
            Some((window, pane)) => {
                if num_panes > 1 {
                    entries.push(Close(window, pane));
                }
                if (Focus { window, pane }) != focus {
                    entries.push(Swap(window, pane));
                }
            }
        }

        let connected = connection_status.is_some_and(|connection_status| {
            matches!(connection_status, ConnectionStatus::Connected { .. })
        });

        if connected {
            if matches!(
                buffer,
                buffer::Buffer::Upstream(buffer::Upstream::Channel(_, _))
            ) && supports_detach
            {
                entries.push(Detach);
            }
            entries.push(Leave);
        }
        entries.sort();
        entries
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct IndicatorState {
    unread: bool,
    highlight: bool,
}

impl IndicatorState {
    fn merge(&mut self, other: Self) {
        self.unread |= other.unread;
        self.highlight |= other.highlight;
    }
}

#[derive(Clone)]
struct UpstreamButtonContext<'a> {
    config: &'a Config,
    panes: &'a Panes,
    server_icons: &'a server_icon::Manager,
    buffer: buffer::Upstream,
    kind: history::Kind,
    indicators: IndicatorState,
    has_unread: bool,
    has_highlight: bool,
    connection_status: ConnectionStatus,
    server_has_collapsible_buffers: bool,
    _server_has_unread: bool,
    supports_detach: bool,
    clients: &'a data::client::Map,
    casemapping: isupport::CaseMap,
    server_icon_enabled: bool,
    server_sidebar_visibility: SidebarVisibility,
    models: &'a model::Manager,
    width: Length,
    theme: &'a Theme,
    collapse: &'a collapse::State,
    typing_animation: Option<&'a typing::Animation>,
}

fn sidebar_white_title_style(_theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(iced::Color::WHITE),
    }
}

fn unread_title_style(_theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        // Amarillo (#a68c44) para mensajes nuevos
        color: Some(iced::Color::from_rgb8(0xe7, 0xc5, 0x5d)),
    }
}

fn highlight_title_style(_theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        // Naranjo pastel suave (#F2A679) para menciones o privados
        color: Some(iced::Color::from_rgb8(0xf2, 0xa6, 0x79)),
    }
}

fn upstream_buffer_title<'a>(
    config: &Config,
    buffer: &buffer::Upstream,
    casemapping: isupport::CaseMap,
    title_style: fn(&Theme) -> iced::widget::text::Style,
    title_font: Option<font::Font>,
) -> Vec<Element<'a, Message>> {
    match buffer {
        buffer::Upstream::Server(server) => {
            let font_size = config
                .sidebar
                .primary_font_size
                .or(config.sidebar.secondary_font_size)
                .or(config.font.size)
                .map_or(theme::TEXT_SIZE, f32::from);

            if let Some(network) = &server.network {
                vec![
                    text(network.name.to_string())
                        .line_height(LineHeight::Relative(1.0))
                        .size(font_size)
                        .style(title_style)
                        .font_maybe(title_font.clone())
                        .wrapping(Wrapping::None)
                        .ellipsis(Ellipsis::End)
                        .into(),
                    Space::new().width(6).into(),
                    text(server.name.to_string())
                        .line_height(LineHeight::Relative(1.0))
                        .size(font_size)
                        .style(sidebar_white_title_style)
                        .font_maybe(title_font)
                        .wrapping(Wrapping::None)
                        .ellipsis(Ellipsis::End)
                        .into(),
                ]
            } else {
                vec![
                    text(server.to_string())
                        .line_height(LineHeight::Relative(1.0))
                        .size(font_size)
                        .style(title_style)
                        .font_maybe(title_font)
                        .wrapping(Wrapping::None)
                        .ellipsis(Ellipsis::End)
                        .into(),
                ]
            }
        }
        buffer::Upstream::Channel(_, channel) => {
            let raw_channel = channel.as_str();
            let display_channel =
                config.sidebar.channel_name_casing.map_or_else(
                    || raw_channel.to_owned(),
                    |casing| casing.apply(raw_channel, casemapping),
                );

            vec![
                text(display_channel)
                    .line_height(LineHeight::Relative(1.0))
                    .size_maybe(
                        config
                            .sidebar
                            .secondary_font_size
                            .or(config.font.size)
                            .map(f32::from),
                    )
                    .style(title_style)
                    .font_maybe(title_font)
                    .wrapping(Wrapping::None)
                    .ellipsis(Ellipsis::End)
                    .into(),
            ]
        }
        buffer::Upstream::Query(_, query) => {
            vec![
                text(query.to_string())
                    .line_height(LineHeight::Relative(1.0))
                    .size_maybe(
                        config
                            .sidebar
                            .secondary_font_size
                            .or(config.font.size)
                            .map(f32::from),
                    )
                    .style(title_style)
                    .font_maybe(title_font)
                    .wrapping(Wrapping::None)
                    .ellipsis(Ellipsis::End)
                    .into(),
            ]
        }
    }
}

enum BufferIcon<'a> {
    Icon(Icon<'a>),
    Typing(Element<'a, Message>),
}

fn upstream_buffer_button<'a>(
    context: UpstreamButtonContext<'a>,
) -> Element<'a, Message> {
    let UpstreamButtonContext {
        config,
        panes,
        server_icons,
        buffer,
        kind,
        indicators,
        has_unread,
        has_highlight,
        connection_status,
        server_has_collapsible_buffers,
        clients,
        casemapping,
        server_icon_enabled,
        server_sidebar_visibility,
        models,
        width,
        theme,
        collapse,
        typing_animation,
        ..
    } = &context;

    let open_as_window_pane =
        panes.iter().find_map(|(window_id, pane, state)| {
            (state.buffer.upstream() == Some(buffer))
                .then_some((window_id, pane))
        });

    let focused_as_window_pane =
        panes.iter().find_map(|(window_id, pane, state)| {
            (Focus {
                window: window_id,
                pane,
            } == panes.focus
                && state.buffer.upstream() == Some(buffer))
            .then_some((window_id, pane))
        });

    let can_mark_as_read = models.can_mark_as_read(kind);

    let show_unread_icon =
        indicators.unread && config.sidebar.unread_indicator.has_icon();

    let show_highlight_icon =
        indicators.highlight && config.sidebar.highlight_indicator.has_icon();

    let is_query_with_typing = if config.sidebar.can_show_typing()
        && let buffer::Upstream::Query(server, query) = &buffer
    {
        clients.get_server_show_typing(server)
            && clients.has_query_typing_users(server, query)
    } else {
        false
    };

    let is_unfocused = focused_as_window_pane.is_none();
    let is_highlight = *has_highlight
        || (*has_unread && matches!(buffer, buffer::Upstream::Query(_, _)));

    let buffer_title_style = if is_unfocused && is_highlight {
        highlight_title_style
    } else if is_unfocused && *has_unread {
        unread_title_style
    } else {
        sidebar_white_title_style
    };

    let buffer_title_font = theme::font_style::primary(theme).map(font::get);

    let dimensions = Dimensions::from(&config.sidebar);

    let icon = if dimensions.icon_size > 0
        && let buffer::Upstream::Server(server) = buffer
    {
        if *server_icon_enabled
            && let Some(server_icon) = server_icons.get(server)
        {
            Some(BufferIcon::Icon(Icon::Upstream(server_icon)))
        } else {
            Some(BufferIcon::Icon(Icon::Internal(
                if server.is_bouncer_network() {
                    icon::link()
                } else {
                    icon::connected()
                },
            )))
        }
    } else if is_query_with_typing {
        typing::animate_for_sidebar::<_>(
            *typing_animation,
            config.sidebar.typing_indicator.icon_height,
            &config.buffer.typing.animation,
            theme.styles().text.secondary.color,
        )
        .map(BufferIcon::Typing)
    } else {
        None
    };

    let indicator = if matches!(buffer, buffer::Upstream::Server(_))
        && let ConnectionStatus::Disconnected {
            autoconnect,
            connecting,
        } = connection_status
    {
        Some((
            if *connecting {
                icon::connecting().style(theme::text::success)
            } else if *autoconnect {
                icon::disconnected().style(theme::text::error)
            } else {
                icon::not_connected().style(theme::text::error)
            },
            dimensions.icon_badge_size,
        ))
    } else if matches!(buffer, buffer::Upstream::Server(_))
        && let ConnectionStatus::Connected {
            registration_complete,
        } = connection_status
        && !registration_complete
    {
        Some((
            icon::connecting().style(theme::text::success),
            dimensions.icon_badge_size,
        ))
    } else if show_highlight_icon
        && let Some(highlight_icon) =
            icon::from_icon(config.sidebar.highlight_indicator.icon)
    {
        Some((
            highlight_icon.style(theme::text::highlight_indicator),
            dimensions.highlight_indicator_size,
        ))
    } else if show_unread_icon
        && let Some(unread_icon) =
            icon::from_icon(config.sidebar.unread_indicator.icon)
    {
        Some((
            unread_icon.style(theme::text::unread_indicator),
            dimensions.unread_indicator_size,
        ))
    } else {
        None
    };

    let sidebar_icon_height = match icon {
        Some(BufferIcon::Icon(_)) => dimensions
            .icon_size
            .max(indicator.as_ref().map_or(0, |_| dimensions.icon_badge_size)),
        Some(BufferIcon::Typing(_)) => dimensions.typing_indicator_height,
        None => indicator.as_ref().map_or(1, |(_, size)| *size),
    };

    let mut content = row![].align_y(iced::Alignment::Center);

    if matches!(config.sidebar.position, sidebar::Position::Right) {
        content = content.push(space::horizontal());
    }

    content = content.extend(sidebar_icon(config, icon, indicator, dimensions));

    content = content.extend(upstream_buffer_title(
        config,
        buffer,
        *casemapping,
        buffer_title_style,
        buffer_title_font,
    ));

    if matches!(config.sidebar.position, sidebar::Position::Left) {
        content = content.push(space::horizontal());
    }

    let disclosure = if let buffer::Upstream::Server(server) = buffer {
        let font_size = config
            .sidebar
            .primary_font_size
            .or(config.sidebar.secondary_font_size)
            .or(config.font.size)
            .map_or(theme::TEXT_SIZE, f32::from);

        collapse.disclosure(
            config,
            server,
            *server_sidebar_visibility,
            connection_status,
            *server_has_collapsible_buffers,
            font_size.max(sidebar_icon_height as f32),
        )
    } else {
        None
    };

    let content_width =
        if disclosure.is_some() && !config.sidebar.position.is_horizontal() {
            Length::Fill
        } else {
            *width
        };

    let button_size = disclosure.as_ref().map(|disclosure| disclosure.size);
    let mut base = button(
        content
            .width(content_width)
            .padding(Padding::default().bottom(1)),
    )
    .style(move |theme, status| {
        theme::button::sidebar_buffer(
            theme,
            status,
            focused_as_window_pane.is_some(),
            open_as_window_pane.is_some(),
        )
    })
    .padding(config.sidebar.padding.buffer)
    .on_press({
        match focused_as_window_pane {
            Some((window, pane)) => {
                if let Some(focus_action) =
                    config.actions.sidebar.focused_buffer
                {
                    match focus_action {
                        BufferFocusedAction::ClosePane => {
                            Message::Close(window, pane)
                        }
                    }
                } else {
                    // Re-focus pane on press instead of disabling the button in order
                    // to have hover status of the button for styling
                    Message::Focus(window, pane)
                }
            }
            None => {
                if let Some((window, pane)) = open_as_window_pane {
                    Message::Focus(window, pane)
                } else {
                    let action = config
                        .actions
                        .sidebar
                        .get_buffer_action(BufferRef::Upstream(buffer));

                    match action {
                        BufferAction::NewPane => {
                            Message::New(buffer.clone().into())
                        }
                        BufferAction::ReplacePane => {
                            Message::Replace(buffer.clone().into())
                        }
                        BufferAction::NewWindow => {
                            Message::Popout(buffer.clone().into())
                        }
                    }
                }
            }
        }
    });

    if let Some(button_size) = button_size {
        base = base.height(button_size);
    }

    let base: Element<'a, Message> = if let Some(disclosure) = disclosure {
        let button_size = disclosure.size;
        let message = Message::SetServerVisibility(
            buffer.as_server().clone(),
            disclosure.next_visibility,
        );
        let disclosure_button = button(
            container(disclosure.indicator())
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(button_size)
        .height(button_size)
        .style(|theme, status| {
            theme::button::sidebar_buffer(theme, status, false, false)
        })
        .padding(0)
        .on_press(message);

        row![base, disclosure_button]
            .width(*width)
            .align_y(iced::Alignment::Center)
            .into()
    } else {
        base.into()
    };

    let middle_click_message = match (&buffer, &connection_status) {
        (
            buffer::Upstream::Server(server),
            ConnectionStatus::Disconnected { .. },
        ) => Message::Remove(server.clone()),
        _ => Message::Leave(buffer.clone()),
    };

    let base = mouse_area(base)
        .on_middle_press(middle_click_message)
        .into();

    upstream_buffer_context_menu(
        context,
        base,
        open_as_window_pane,
        can_mark_as_read,
    )
}

fn sidebar_channel_list_items<'a>(
    server: &Server,
    clients: &'a data::client::Map,
    config: &'a Config,
    theme: &'a Theme,
    width: Length,
) -> Vec<Element<'a, Message>> {
    let chantypes = clients.get_server_chantypes_or_default(server);
    let casemapping = clients.get_server_casemapping_or_default(server);
    let text_align = match config.sidebar.position {
        sidebar::Position::Right => Alignment::End,
        _ => Alignment::Start,
    };
    let font_size = config
        .sidebar
        .secondary_font_size
        .or(config.font.size)
        .map(f32::from);

    let status_item = |status: &'static str| -> Element<'a, Message> {
        container(
            text(status)
                .line_height(LineHeight::Relative(1.0))
                .size_maybe(font_size)
                .style(theme::text::secondary)
                .font_maybe(
                    theme::font_style::secondary(theme).map(font::get),
                )
                .wrapping(Wrapping::None)
                .ellipsis(Ellipsis::End),
        )
        .width(width)
        .align_x(text_align)
        .padding(config.sidebar.padding.buffer)
        .into()
    };

    let Some(manager) = clients.get_channel_discovery_manager(server) else {
        return vec![status_item(tr(
            "Loading channels...",
            "Cargando salas...",
        ))];
    };

    let channels = manager.items("", chantypes);
    if channels.is_empty() {
        let status = if !clients.get_server_is_connected(server) {
            tr("Disconnected", "Desconectado")
        } else {
            match manager.status {
                Some(data::channel_discovery::Status::Updated(_)) => {
                    tr("No channels found", "No se encontraron salas")
                }
                _ => tr("Loading channels...", "Cargando salas..."),
            }
        };
        return vec![status_item(status)];
    }

    channels
        .into_iter()
        .map(|(name, _topic, _user_count)| {
            let channel = target::Channel::from_str(
                name.as_str(),
                chantypes,
                casemapping,
            );
            let content = container(
                text(name.as_str())
                    .line_height(LineHeight::Relative(1.0))
                    .size_maybe(font_size)
                    .style(theme::text::primary)
                    .font_maybe(
                        theme::font_style::primary(theme).map(font::get),
                    )
                    .wrapping(Wrapping::None)
                    .ellipsis(Ellipsis::End),
            )
            .width(Length::Fill)
            .align_x(text_align);

            button(
                content
                    .width(width)
                    .padding(Padding::default().bottom(1)),
            )
            .style(|theme, status| {
                theme::button::sidebar_buffer(theme, status, false, false)
            })
            .padding(config.sidebar.padding.buffer)
            .on_press(Message::JoinChannel(server.clone(), channel))
            .into()
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChannelMenuEntry {
    Join,
    Leave,
    ShowServer,
    Clear,
    Remove,
}

fn channel_context_menu<'a>(
    config: &'a Config,
    server: &Server,
    channel: &target::Channel,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let entries = vec![
        ChannelMenuEntry::Join,
        ChannelMenuEntry::Leave,
        ChannelMenuEntry::ShowServer,
        ChannelMenuEntry::Clear,
        ChannelMenuEntry::Remove,
    ];
    let server = server.clone();
    let channel = channel.clone();
    let upstream = buffer::Upstream::Channel(server.clone(), channel.clone());

    context_menu(
        context_menu::MouseButton::default(),
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        Some(mouse::Interaction::Pointer),
        base,
        entries,
        move |entry, length| {
            let (label, message): (&'static str, Message) = match entry {
                ChannelMenuEntry::Join => (
                    tr("Join", "Entrar"),
                    Message::JoinChannel(server.clone(), channel.clone()),
                ),
                ChannelMenuEntry::Leave => (
                    tr("Leave", "Salir"),
                    Message::PartChannel(server.clone(), channel.clone()),
                ),
                ChannelMenuEntry::ShowServer => (
                    tr("Show Server", "Mostrar Servidor"),
                    Message::OpenServerStatus(server.clone()),
                ),
                ChannelMenuEntry::Clear => (
                    tr("Clear", "Limpiar"),
                    Message::ClearBuffer(upstream.clone()),
                ),
                ChannelMenuEntry::Remove => (
                    tr("Remove", "Eliminar"),
                    Message::Leave(upstream.clone()),
                ),
            };

            button(text(label))
                .width(length)
                .padding(config.context_menu.padding.entry)
                .style(|theme, status| {
                    theme::button::context_menu_entry(theme, status, false)
                })
                .on_press(message)
                .into()
        },
    )
    .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerMenuEntry {
    Connect,
    Disconnect,
    Hide,
    Clear,
    Remove,
    ChannelList,
}

fn server_context_menu<'a>(
    config: &'a Config,
    server: &Server,
    is_expanded: bool,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let entries = vec![
        ServerMenuEntry::Connect,
        ServerMenuEntry::Disconnect,
        ServerMenuEntry::Hide,
        ServerMenuEntry::Clear,
        ServerMenuEntry::Remove,
        ServerMenuEntry::ChannelList,
    ];
    let server = server.clone();
    let next_visibility = if is_expanded {
        SidebarVisibility::Collapsed
    } else {
        SidebarVisibility::Expanded
    };
    let upstream = buffer::Upstream::Server(server.clone());

    context_menu(
        context_menu::MouseButton::default(),
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        Some(mouse::Interaction::Pointer),
        base,
        entries,
        move |entry, length| {
            let (label, message): (&'static str, Message) = match entry {
                ServerMenuEntry::Connect => (
                    tr("Connect", "Conectar"),
                    Message::Connect(server.clone()),
                ),
                ServerMenuEntry::Disconnect => (
                    tr("Disconnect", "Desconectar"),
                    Message::Leave(upstream.clone()),
                ),
                ServerMenuEntry::Hide => (
                    tr("Hide", "Ocultar"),
                    Message::SetServerVisibility(
                        server.clone(),
                        next_visibility,
                    ),
                ),
                ServerMenuEntry::Clear => (
                    tr("Clear", "Limpiar"),
                    Message::ClearBuffer(upstream.clone()),
                ),
                ServerMenuEntry::Remove => (
                    tr("Remove", "Eliminar"),
                    Message::RemoveServer(server.clone()),
                ),
                ServerMenuEntry::ChannelList => (
                    tr("Channel list", "Lista de canales"),
                    Message::OpenChannelDiscovery(server.clone()),
                ),
            };

            button(text(label))
                .width(length)
                .padding(config.context_menu.padding.entry)
                .style(|theme, status| {
                    theme::button::context_menu_entry(theme, status, false)
                })
                .on_press(message)
                .into()
        },
    )
    .into()
}

fn upstream_buffer_context_menu<'a>(
    context: UpstreamButtonContext<'a>,
    base: Element<'a, Message>,
    open_as_window_pane: Option<(window::Id, pane_grid::Pane)>,
    _can_mark_as_read: bool,
) -> Element<'a, Message> {
    let UpstreamButtonContext {
        config,
        panes,
        buffer,
        connection_status,
        supports_detach,
        models,
        theme,
        collapse,
        server_sidebar_visibility,
        ..
    } = context;

    if let buffer::Upstream::Server(server) = &buffer {
        let is_expanded =
            collapse.is_expanded(server, server_sidebar_visibility);
        return server_context_menu(config, server, is_expanded, base);
    }

    if let buffer::Upstream::Channel(server, channel) = &buffer {
        return channel_context_menu(config, server, channel, base);
    }

    let entries = Entry::list(
        &buffer.clone().into(),
        panes.len(),
        open_as_window_pane,
        panes.focus,
        Some(connection_status),
        supports_detach,
        true,
    );

    if entries.is_empty() {
        return base;
    }

    context_menu(
        context_menu::MouseButton::default(),
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        Some(mouse::Interaction::Pointer),
        base,
        entries,
        move |entry, length| {
            let (content, message): (
                std::borrow::Cow<'static, str>,
                Option<Message>,
            ) = match entry {
                Entry::CloseAllQueries => {
                    let queries = models
                        .visible_server_queries(buffer.as_server())
                        .into_iter()
                        .cloned()
                        .collect::<Vec<_>>();
                    (
                        tr("Close all queries", "Cerrar todas las consultas")
                            .into(),
                        if queries.is_empty() {
                            None
                        } else {
                            Some(Message::CloseAllQueries(
                                buffer.as_server().clone(),
                                queries,
                            ))
                        },
                    )
                }
                Entry::ClearBuffer => (
                    tr("Clear", "Limpiar").into(),
                    Some(Message::ClearBuffer(buffer.clone())),
                ),
                Entry::ChannelDiscovery => (
                    tr("Channel list", "Lista de canales").into(),
                    Some(Message::OpenChannelDiscovery(
                        buffer.as_server().clone(),
                    )),
                ),
                Entry::NewPane => (
                    tr("Open in new pane", "Abrir en un panel nuevo").into(),
                    Some(Message::New(buffer.clone().into())),
                ),
                Entry::Popout => (
                    tr("Open in new window", "Abrir en una ventana nueva")
                        .into(),
                    Some(Message::Popout(buffer.clone().into())),
                ),
                Entry::Replace => (
                    tr(
                        "Replace current pane",
                        "Reemplazar el panel actual",
                    )
                    .into(),
                    Some(Message::Replace(buffer.clone().into())),
                ),
                Entry::Close(window, pane) => (
                    tr("Close pane", "Cerrar panel").into(),
                    Some(Message::Close(window, pane)),
                ),
                Entry::Swap(window, pane) => (
                    tr(
                        "Swap with current pane",
                        "Intercambiar con el panel actual",
                    )
                    .into(),
                    Some(Message::Swap(window, pane)),
                ),
                Entry::Detach => (
                    tr("Detach from channel", "Separar del canal").into(),
                    Some(Message::Detach(buffer.clone())),
                ),
                Entry::Leave => (
                    match &buffer {
                        buffer::Upstream::Server(_) => {
                            tr("Disconnect", "Desconectar").into()
                        }
                        buffer::Upstream::Channel(_, _) => {
                            tr("Leave", "Salir").into()
                        }
                        buffer::Upstream::Query(_, _) => {
                            tr("Close query", "Cerrar consulta").into()
                        }
                    },
                    Some(Message::Leave(buffer.clone())),
                ),
                Entry::Connect => (
                    tr("Connect to server", "Conectar al servidor").into(),
                    Some(Message::Connect(buffer.as_server().clone())),
                ),
                Entry::DisableAutoconnect => (
                    tr("Disable autoconnect", "Desactivar autoconexión")
                        .into(),
                    Some(Message::DisableAutoconnect(
                        buffer.as_server().clone(),
                    )),
                ),
                Entry::Remove => (
                    tr("Remove", "Eliminar").into(),
                    Some(Message::Remove(buffer.as_server().clone())),
                ),
                Entry::Context => match &buffer {
                    buffer::Upstream::Channel(server, _)
                    | buffer::Upstream::Query(server, _) => {
                        let server_label = server.network.as_ref().map_or_else(
                            || format!("{server}"),
                            |network| network.name.to_string(),
                        );
                        (
                            server_label.into(),
                            Some(Message::OpenServerStatus(server.clone())),
                        )
                    }
                    buffer::Upstream::Server(server) => {
                        return container(
                            text(server.network.as_ref().map_or_else(
                                || format!("{server}"),
                                |network| network.name.to_string(),
                            ))
                            .style(theme::text::primary)
                            .font_maybe(
                                theme::font_style::primary(theme)
                                    .map(font::get),
                            )
                            .width(length),
                        )
                        .padding(config.context_menu.padding.entry)
                        .into();
                    }
                },
                Entry::HorizontalRule => match length {
                    Length::Fill => {
                        return container(rule::horizontal(1))
                            .padding([0, 6])
                            .into();
                    }
                    _ => {
                        return Space::new().width(length).height(1).into();
                    }
                },
            };

            button(text(content))
                .width(length)
                .padding(config.context_menu.padding.entry)
                .style(|theme, status| {
                    theme::button::context_menu_entry(theme, status, false)
                })
                .on_press_maybe(message)
                .into()
        },
    )
    .into()
}

fn internal_buffer_button<'a>(
    config: &'a Config,
    panes: &'a Panes,
    buffer: buffer::Internal,
    kind: Option<history::Kind>,
    indicators: IndicatorState,
    _models: &'a model::Manager,
    width: Length,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let open_as_window_pane =
        panes.iter().find_map(|(window_id, pane, state)| {
            (state.buffer.internal().as_ref() == Some(&buffer))
                .then_some((window_id, pane))
        });

    let focused_as_window_pane =
        panes.iter().find_map(|(window_id, pane, state)| {
            (Focus {
                window: window_id,
                pane,
            } == panes.focus
                && state.buffer.internal().as_ref() == Some(&buffer))
            .then_some((window_id, pane))
        });

    let dimensions = Dimensions::from(&config.sidebar);

    let show_icon = dimensions.icon_size > 0;

    let (icon, badge) = match buffer {
        buffer::Internal::ChannelDiscovery(_) => {
            (show_icon.then_some(icon::channel_discovery()), None)
        }
        buffer::Internal::ConfigEditor => {
            (show_icon.then_some(icon::config()), None)
        }
        buffer::Internal::Search(_) => {
            (show_icon.then_some(icon::search()), None)
        }
        buffer::Internal::FileTransfers => {
            (show_icon.then_some(icon::file_transfer()), None)
        }
        buffer::Internal::Highlights => {
            let badge = if indicators.highlight
                && let Some(highlight_icon) =
                    icon::from_icon(config.sidebar.highlight_indicator.icon)
            {
                Some((
                    highlight_icon.style(theme::text::highlight_indicator),
                    dimensions.highlight_indicator_size,
                ))
            } else {
                None
            };

            (show_icon.then_some(icon::highlights()), badge)
        }
        buffer::Internal::Logs => {
            let badge = if indicators.unread {
                Some((
                    icon::log_indicator().style(if indicators.highlight {
                        theme::text::error
                    } else {
                        theme::text::warning
                    }),
                    dimensions.unread_indicator_size,
                ))
            } else {
                None
            };

            (show_icon.then_some(icon::logs()), badge)
        }
        buffer::Internal::ChannelMonitor => {
            let badge = if indicators.highlight
                && let Some(highlight_icon) =
                    icon::from_icon(config.sidebar.highlight_indicator.icon)
            {
                Some((
                    highlight_icon.style(theme::text::highlight_indicator),
                    dimensions.highlight_indicator_size,
                ))
            } else if indicators.unread
                && let Some(unread_icon) =
                    icon::from_icon(config.sidebar.unread_indicator.icon)
            {
                Some((
                    unread_icon.style(theme::text::unread_indicator),
                    dimensions.unread_indicator_size,
                ))
            } else {
                None
            };

            (show_icon.then_some(icon::channel_monitor()), badge)
        }
    };

    let title: &'static str = (&buffer).into();

    let mut content = row![].align_y(iced::Alignment::Center);

    if matches!(config.sidebar.position, sidebar::Position::Right) {
        content = content.push(space::horizontal());
    }

    content = content.extend(sidebar_icon(
        config,
        icon.map(|icon| BufferIcon::Icon(Icon::Internal(icon))),
        badge,
        dimensions,
    ));

    content = content.push(
        text(title)
            .line_height(LineHeight::Relative(1.0))
            .size_maybe(
                config
                    .sidebar
                    .primary_font_size
                    .or(config.sidebar.secondary_font_size)
                    .or(config.font.size)
                    .map(f32::from),
            )
            .style(theme::text::primary)
            .font_maybe(theme::font_style::primary(theme).map(font::get))
            .wrapping(Wrapping::None)
            .ellipsis(Ellipsis::End),
    );

    if matches!(config.sidebar.position, sidebar::Position::Left) {
        content = content.push(space::horizontal());
    }

    let base =
        button(content.width(width).padding(Padding::default().bottom(1)))
            .style(move |theme, status| {
                theme::button::sidebar_buffer(
                    theme,
                    status,
                    focused_as_window_pane.is_some(),
                    open_as_window_pane.is_some(),
                )
            })
            .padding(config.sidebar.padding.buffer)
            .on_press(match focused_as_window_pane {
                Some((window, pane)) => {
                    if let Some(focus_action) =
                        config.actions.sidebar.focused_buffer
                    {
                        match focus_action {
                            BufferFocusedAction::ClosePane => {
                                Message::Close(window, pane)
                            }
                        }
                    } else {
                        // Re-focus pane on press instead of disabling the button in order
                        // to have hover status of the button for styling
                        Message::Focus(window, pane)
                    }
                }
                None => {
                    if let Some((window, pane)) = open_as_window_pane {
                        Message::Focus(window, pane)
                    } else {
                        let action = config
                            .actions
                            .sidebar
                            .get_buffer_action(BufferRef::Internal(&buffer));

                        match action {
                            BufferAction::NewPane => {
                                Message::New(buffer.clone().into())
                            }
                            BufferAction::ReplacePane => {
                                Message::Replace(buffer.clone().into())
                            }
                            BufferAction::NewWindow => {
                                Message::Popout(buffer.clone().into())
                            }
                        }
                    }
                }
            });

    let entries = Entry::list(
        &buffer.clone().into(),
        panes.len(),
        open_as_window_pane,
        panes.focus,
        None,
        false,
        kind.is_some(),
    );

    if entries.is_empty() {
        base.into()
    } else {
        context_menu(
            context_menu::MouseButton::default(),
            context_menu::Anchor::Cursor,
            context_menu::ToggleBehavior::KeepOpen,
            Some(mouse::Interaction::Pointer),
            base,
            entries,
            move |entry, length| {
                let (content, message) = match entry {
                    Entry::NewPane => (
                        tr("Open in new pane", "Abrir en un panel nuevo"),
                        Some(Message::New(buffer.clone().into())),
                    ),
                    Entry::Popout => (
                        tr("Open in new window", "Abrir en una ventana nueva"),
                        Some(Message::Popout(buffer.clone().into())),
                    ),
                    Entry::Replace => (
                        tr(
                            "Replace current pane",
                            "Reemplazar el panel actual",
                        ),
                        Some(Message::Replace(buffer.clone().into())),
                    ),
                    Entry::Close(window, pane) => (
                        tr("Close pane", "Cerrar panel"),
                        Some(Message::Close(window, pane)),
                    ),
                    Entry::Swap(window, pane) => (
                        tr(
                            "Swap with current pane",
                            "Intercambiar con el panel actual",
                        ),
                        Some(Message::Swap(window, pane)),
                    ),
                    Entry::Context => {
                        return container(
                            text(title)
                                .style(theme::text::primary)
                                .font_maybe(
                                    theme::font_style::primary(theme)
                                        .map(font::get),
                                )
                                .width(length),
                        )
                        .padding(config.context_menu.padding.entry)
                        .into();
                    }
                    Entry::HorizontalRule => match length {
                        Length::Fill => {
                            return container(rule::horizontal(1))
                                .padding([0, 6])
                                .into();
                        }
                        _ => {
                            return Space::new().width(length).height(1).into();
                        }
                    },
                    _ => {
                        return row![].into();
                    }
                };

                button(text(content))
                    .width(length)
                    .padding(config.context_menu.padding.entry)
                    .style(|theme, status| {
                        theme::button::context_menu_entry(theme, status, false)
                    })
                    .on_press_maybe(message)
                    .into()
            },
        )
        .into()
    }
}

enum Icon<'a> {
    Upstream(&'a Image),
    Internal(TextColorSvg<'a, Theme>),
}

fn sidebar_icon<'a>(
    config: &'a Config,
    icon: Option<BufferIcon<'a>>,
    indicator: Option<(TextColorSvg<'a, Theme>, u32)>,
    dimensions: Dimensions,
) -> impl IntoIterator<Item = Element<'a, Message>> {
    let (icon, icon_height, icon_left_spacing): (
        Option<Element<'a, Message>>,
        u32,
        f32,
    ) = match icon {
        Some(BufferIcon::Icon(icon)) => {
            let icon: Element<'a, Message> = match icon {
                Icon::Upstream(server_icon) => container(image::from_data(
                    server_icon,
                    true,
                    ContentFit::Contain,
                ))
                .width(dimensions.icon_size)
                .height(dimensions.icon_size)
                .into(),
                Icon::Internal(icon) => container(icon)
                    .width(dimensions.icon_size)
                    .height(dimensions.icon_size)
                    .into(),
            };

            let badge: Option<Element<'a, Message>> =
                indicator.map(move |(indicator, _)| {
                    container(
                        indicator
                            .width(Length::Shrink)
                            .content_fit(ContentFit::Contain),
                    )
                    .style(move |theme: &Theme| container::Style {
                        text_color: None,
                        background: Some(
                            theme.styles().buttons.primary.background.into(),
                        ),
                        border: Border {
                            radius: dimensions.icon_badge_size.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    })
                    .width(dimensions.icon_badge_size)
                    .height(dimensions.icon_badge_size)
                    .padding(dimensions.icon_badge_padding as f32)
                    .into()
                });

            (
                Some(
                    stack![
                        row![
                            Space::new().width(dimensions.icon_badge_padding),
                            column![
                                Space::new()
                                    .height(dimensions.icon_badge_padding),
                                icon
                            ]
                        ]
                        .align_y(iced::Alignment::Center),
                        badge,
                    ]
                    .into(),
                ),
                dimensions.icon_size,
                dimensions
                    .max_indicator_size()
                    .saturating_sub(dimensions.icon_badge_size)
                    as f32
                    / 2.0,
            )
        }
        Some(BufferIcon::Typing(typing_indicator)) => (
            Some(typing_indicator),
            dimensions.typing_indicator_height,
            dimensions
                .max_indicator_size()
                .saturating_sub(dimensions.typing_indicator_width)
                as f32
                / 2.0,
        ),
        None => {
            if let Some((indicator, indicator_size)) = indicator {
                (
                    Some(
                        container(
                            indicator
                                .width(Length::Shrink)
                                .content_fit(ContentFit::Contain),
                        )
                        .width(indicator_size)
                        .height(indicator_size)
                        .into(),
                    ),
                    indicator_size,
                    dimensions
                        .max_indicator_size()
                        .saturating_sub(indicator_size)
                        as f32
                        / 2.0,
                )
            } else {
                (None, 1, 0.0)
            }
        }
    };

    if config.sidebar.position.is_horizontal() {
        if let Some(icon) = icon {
            Either::Left(vec![icon, Space::new().width(8).into()].into_iter())
        } else {
            Either::Right(iter::empty())
        }
    } else {
        Either::Left(
            vec![
                stack![
                    Space::new()
                        .width(dimensions.max_icon_width())
                        .height(icon_height),
                    icon.map(|icon| row![
                        Space::new().width(icon_left_spacing),
                        icon
                    ])
                ]
                .into(),
                Space::new().width(8).into(),
            ]
            .into_iter(),
        )
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct Dimensions {
    icon_size: u32,
    icon_badge_size: u32,
    icon_badge_padding: u32,
    unread_indicator_size: u32,
    highlight_indicator_size: u32,
    typing_indicator_width: u32,
    typing_indicator_height: u32,
}

impl From<&config::sidebar::Sidebar> for Dimensions {
    fn from(config: &config::sidebar::Sidebar) -> Self {
        let (icon_size, icon_badge_padding, icon_badge_size) =
            match config.primary_icon {
                PrimaryIcon::Size(icon_size) => {
                    let icon_badge_padding = 2;
                    let icon_badge_size =
                        (icon_size / 3).max(4) + 2 * icon_badge_padding;

                    (icon_size, icon_badge_padding, icon_badge_size)
                }
                PrimaryIcon::Hidden => (0, 0, 0),
            };

        let unread_indicator_size = if config.unread_indicator.has_icon() {
            config.unread_indicator.icon_size
        } else {
            0
        };

        let highlight_indicator_size = if config.highlight_indicator.has_icon()
        {
            config.highlight_indicator.icon_size
        } else {
            0
        };

        let (typing_indicator_width, typing_indicator_height) = if config
            .typing_indicator
            .can_show(config.position.is_horizontal())
        {
            (
                3 * config.typing_indicator.icon_height
                    + 2 * typing::DOT_SIDEBAR_SPACING,
                config.typing_indicator.icon_height,
            )
        } else {
            (0, 0)
        };

        Self {
            icon_size,
            icon_badge_size,
            icon_badge_padding,
            unread_indicator_size,
            highlight_indicator_size,
            typing_indicator_width,
            typing_indicator_height,
        }
    }
}

impl Dimensions {
    fn max_indicator_size(&self) -> u32 {
        self.icon_badge_size
            .max(self.unread_indicator_size)
            .max(self.highlight_indicator_size)
            .max(self.typing_indicator_height)
    }

    fn max_icon_width(&self) -> u32 {
        self.icon_size
            .max(self.unread_indicator_size)
            .max(self.highlight_indicator_size)
            .max(self.typing_indicator_width)
    }
}

#[derive(Debug, Clone, Copy)]
enum ConnectionStatus {
    Connected { registration_complete: bool },
    Disconnected { autoconnect: bool, connecting: bool },
}
