use data::dashboard::BufferAction;
use data::history::{self, model, storage};
use data::target::{self, Target};
use data::{Config, Server, buffer};
use std::sync::LazyLock;

use iced::widget::{
    Scrollable, Space, button, column, container, image, responsive, row,
    scrollable, text,
};
use iced::{Length, Task, alignment, padding};

static START_LOGO_HANDLE: LazyLock<image::Handle> = LazyLock::new(|| {
    image::Handle::from_bytes(
        include_bytes!("../../assets/logo.png").as_slice(),
    )
});
static WINK_LOGO_HANDLE: LazyLock<image::Handle> = LazyLock::new(|| {
    image::Handle::from_bytes(
        include_bytes!("../../assets/wink.png").as_slice(),
    )
});

use crate::Theme;
use crate::screen::dashboard::sidebar;
use crate::widget::Element;

#[derive(Debug, Clone)]
pub enum Message {
    RightPanel(super::right_panel::Action),
    ScrollToManual(f32),
    ToggleAutoLang,
}

pub enum Event {
    OpenBuffers(Server, Vec<(Target, BufferAction)>),
    OpenInternalBuffer(buffer::Internal),
    SidebarAction(sidebar::Message),
    OpenServerStatus(Server),
    DisconnectServer(Server),
    OpenQuery(Server, target::Query),
    CloseQuery(Server, target::Query),
    CloseChannel(Server, target::Channel),
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    PanelSetting(crate::buffer::right_panel::PanelSetting),
}

#[derive(Debug, Clone)]
pub struct Empty {
    pub right_panel: super::right_panel::State,
    pub dummy_server: Server,
    pub scroll_id: iced::widget::Id,
    pub manual_only: bool,
}

impl Default for Empty {
    fn default() -> Self {
        Self::new()
    }
}

impl Empty {
    pub fn new() -> Self {
        Self {
            right_panel: super::right_panel::State::new(
                super::right_panel::Mode::BuffersList,
            ),
            dummy_server: Server::from(std::sync::Arc::<str>::from("")),
            scroll_id: iced::widget::Id::unique(),
            manual_only: false,
        }
    }

    pub fn manual() -> Self {
        let mut s = Self::new();
        s.manual_only = true;
        s
    }

    pub fn update(
        &mut self,
        message: Message,
        clients: &mut data::client::Map,
        storage: &mut storage::Manager,
    ) -> (Task<Message>, Option<Event>) {
        match message {
            Message::RightPanel(action) => match action {
                super::right_panel::Action::ToggleFullscreenWindow => {
                    (Task::none(), Some(Event::ToggleFullscreenWindow))
                }
                super::right_panel::Action::ConnectServer(srv) => (
                    Task::none(),
                    Some(Event::SidebarAction(
                        crate::screen::dashboard::sidebar::Message::Connect(srv),
                    )),
                ),
                super::right_panel::Action::DisconnectServer(srv) => {
                    (Task::none(), Some(Event::DisconnectServer(srv)))
                }
                super::right_panel::Action::RemoveServerFromPanel(srv) => (
                    Task::none(),
                    Some(Event::SidebarAction(
                        crate::screen::dashboard::sidebar::Message::RemoveServer(srv),
                    )),
                ),
                super::right_panel::Action::Scrolled(scroll) => {
                    self.right_panel.viewport_height =
                        scroll.viewport.bounds.height;
                    (Task::none(), None)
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
                    (Task::none(), None)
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
                    (Task::none(), Some(event))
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
                super::right_panel::Action::ClickedOutside => {
                    self.right_panel.mode = super::right_panel::Mode::Hidden;
                    self.right_panel.opened_by_wheel = false;
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                    (Task::none(), None)
                }
                super::right_panel::Action::MinimizeWindow => {
                    (Task::none(), Some(Event::MinimizeWindow))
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
                super::right_panel::Action::ContextMenu(_)
                | super::right_panel::Action::SelectEmojiCategory(_)
                | super::right_panel::Action::InsertEmoji(_)
                | super::right_panel::Action::PinEmojiPicker
                | super::right_panel::Action::RemoveRecentEmoji(_) => {
                    (Task::none(), None)
                }
                super::right_panel::Action::MenuSaveAndReloadConfig => {
                    (Task::none(), None)
                }
                super::right_panel::Action::PanelSetting(ps) => {
                    (Task::none(), Some(Event::PanelSetting(ps)))
                }
            },
            Message::ScrollToManual(y) => (
                iced::widget::operation::scroll_to(
                    self.scroll_id.clone(),
                    scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(y),
                    },
                    iced::widget::operation::Animation::default(),
                ),
                None,
            ),
            Message::ToggleAutoLang => {
                crate::screen::dashboard::toggle_app_lang();
                (Task::none(), None)
            }
        }
    }

    pub fn focus(&self) -> Task<Message> {
        iced::widget::operation::focus(self.right_panel.search_id.clone())
    }
}

fn circle_icon_btn<'a>(
    handle: image::Handle,
    diameter: f32,
    msg: Message,
) -> Element<'a, Message> {
    button(
        image(handle)
            .width(diameter)
            .height(diameter)
            .content_fit(iced::ContentFit::Contain),
    )
    .width(diameter)
    .height(diameter)
    .padding(0)
    .style(move |_theme: &Theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: None,
            border: iced::Border {
                radius: (diameter / 2.0).into(),
                width: if hovered { 2.0 } else { 0.0 },
                color: if hovered {
                    iced::Color::from_rgb8(0xa6, 0x8c, 0x44)
                } else {
                    iced::Color::TRANSPARENT
                },
            },
            ..Default::default()
        }
    })
    .on_press(msg)
    .into()
}

pub fn view<'a>(
    state: &'a Empty,
    clients: &'a data::client::Map,
    models: &'a model::Manager,
    config: &'a Config,
    sidebar: &'a sidebar::Sidebar,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let smooth = config.runtime.smooth_scrolling;
    let base_font = config.font.size.map_or(crate::theme::TEXT_SIZE, f32::from);
    let scroll_id = state.scroll_id.clone();

    let center_prompt = responsive(move |size| -> Element<'a, Message> {
        let hero_h = (size.height - 68.0).max(340.0);

        let use_es = crate::screen::dashboard::load_app_lang()
            == crate::screen::dashboard::AppLang::Es;
        let welcome_title = if use_es {
            "Bienvenido a IRClassic"
        } else {
            "Welcome to IRClassic"
        };
        let press_label = if use_es {
            "Pulsa para empezar"
        } else {
            "Press to start"
        };
        let bubble_base: Element<'a, Message> = container(
            column![
                text(welcome_title).size(base_font * 2.0),
                text(press_label).size(base_font * 2.0),
            ]
            .spacing(20)
            .align_x(iced::Alignment::Center),
        )
        .padding(padding::vertical(22).horizontal(36))
        .style(crate::theme::container::buffer_text_input)
        .into();

        let bubble_prompt: Element<'a, Message> = {
                let lang_btn = button(
                    container(
                        text(if use_es { "ES" } else { "EN" })
                            .size(11)
                            .font(crate::font::PRIMARY.clone())
                            .style(crate::theme::text::primary),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(iced::Alignment::Center)
                    .align_y(iced::Alignment::Center),
                )
                .width(34)
                .height(34)
                .padding(0)
                .style(|theme: &Theme, status| {
                    let hovered = matches!(status, button::Status::Hovered);
                    let yellow = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);
                    button::Style {
                        background: Some(
                            theme.styles().general.background.into(),
                        ),
                        text_color: theme.styles().text.primary.color,
                        border: iced::Border {
                            radius: 17.0.into(),
                            width: 1.5,
                            color: if hovered {
                                yellow
                            } else {
                                theme.styles().general.border
                            },
                        },
                        ..Default::default()
                    }
                })
                .on_press(Message::ToggleAutoLang);

                iced::widget::stack![
                    bubble_base,
                    container(lang_btn)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding(padding::right(8).bottom(8))
                        .align_x(alignment::Horizontal::Right)
                        .align_y(alignment::Vertical::Bottom),
                ]
                .into()
            };

        let start_button = circle_icon_btn(
            START_LOGO_HANDLE.clone(),
            192.0,
            Message::RightPanel(
                super::right_panel::Action::MenuSaveAndReloadConfig,
            ),
        );

        let hero_box = container(
            column![bubble_prompt, start_button]
                .spacing(28)
                .align_x(iced::Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(hero_h))
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center);

        let manual_label = if use_es {
            "Manual de usuario"
        } else {
            "User Manual"
        };
        let raw_manual = include_str!("../../assets/manual.txt");
        let (manual_es, manual_en) = raw_manual
            .split_once("=== EN ===")
            .unwrap_or((raw_manual, raw_manual));
        let manual_body = if use_es {
            manual_es.trim()
        } else {
            manual_en.trim()
        };
        let manual_title = button(
            row![text(manual_label), text("▼")]
                .spacing(9)
                .align_y(iced::Alignment::Center),
        )
        .padding(padding::vertical(10).horizontal(22))
        .style(|theme: &Theme, status| {
            let base = crate::theme::container::buffer_text_input(theme);
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: base.background,
                text_color: theme.styles().text.primary.color,
                border: iced::Border {
                    radius: base.border.radius,
                    width: if hovered { 1.5 } else { 0.0 },
                    color: if hovered {
                        iced::Color::from_rgb8(0xa6, 0x8c, 0x44)
                    } else {
                        iced::Color::TRANSPARENT
                    },
                },
                ..Default::default()
            }
        })
        .on_press(Message::ScrollToManual((hero_h - 16.0).max(0.0)));

        let wink_button = circle_icon_btn(
            WINK_LOGO_HANDLE.clone(),
            288.0,
            Message::RightPanel(
                super::right_panel::Action::MenuSaveAndReloadConfig,
            ),
        );

        let page = if state.manual_only {
            column![
                Space::new().height(24),
                container(text(manual_body)).width(720),
                Space::new().height(20),
                wink_button,
                Space::new().height(48),
            ]
            .width(Length::Fill)
            .align_x(iced::Alignment::Center)
        } else {
            column![
                hero_box,
                manual_title,
                Space::new().height(56),
                container(text(manual_body)).width(720),
                Space::new().height(20),
                wink_button,
                Space::new().height(48),
            ]
            .width(Length::Fill)
            .align_x(iced::Alignment::Center)
        };

        Scrollable::new(page)
            .id(scroll_id.clone())
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::default().width(0).scroller_width(0),
            ))
            .style(crate::theme::scrollable::hidden)
            .smooth_scroll(smooth)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    });

    let header_only = super::right_panel::view(
        &state.right_panel,
        true,
        false,
        super::right_panel::ActiveContext::Empty,
        &[],
        clients,
        models,
        sidebar,
        config,
        theme,
    )
    .map(Message::RightPanel);

    iced::widget::stack![
        center_prompt,
        container(header_only)
            .width(Length::Fill)
            .padding(padding::right(8))
            .align_x(alignment::Horizontal::Right)
            .align_y(alignment::Vertical::Top),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
