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
static WINK_LOGOS: LazyLock<[image::Handle; 7]> = LazyLock::new(|| {
    [
        image::Handle::from_bytes(include_bytes!("../../assets/wink1.png").as_slice()),
        image::Handle::from_bytes(include_bytes!("../../assets/wink2.png").as_slice()),
        image::Handle::from_bytes(include_bytes!("../../assets/wink3.png").as_slice()),
        image::Handle::from_bytes(include_bytes!("../../assets/wink4.png").as_slice()),
        image::Handle::from_bytes(include_bytes!("../../assets/wink5.png").as_slice()),
        image::Handle::from_bytes(include_bytes!("../../assets/wink6.png").as_slice()),
        image::Handle::from_bytes(include_bytes!("../../assets/wink7.png").as_slice()),
    ]
});

use crate::Theme;
use crate::screen::dashboard::sidebar;
use crate::widget::Element;

#[derive(Debug, Clone)]
pub enum Message {
    RightPanel(super::right_panel::Action),
    ScrollToManual(f32),
    ToggleAutoLang,
    ToggleManualBuffersPanel,
    RevealBuffersPanel,
    ManualToggleChannelList,
    ManualOpenAddServer,
    ManualToggleConfig,
    CycleWinkLogo,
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
    ResizeRightPanel(f32),
    PanelSetting(crate::buffer::right_panel::PanelSetting),
    SaveAndReloadConfig,
}

#[derive(Debug, Clone)]
pub struct Empty {
    pub right_panel: super::right_panel::State,
    pub dummy_server: Server,
    pub scroll_id: iced::widget::Id,
    pub manual_only: bool,
    pub panel_revealed: bool,
    pub wink_index: usize,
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
            panel_revealed: true,
            wink_index: 0,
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
        _clients: &mut data::client::Map,
        storage: &mut storage::Manager,
    ) -> (Task<Message>, Option<Event>) {
        match message {
            Message::RightPanel(action) => {
                let pending_name =
                    self.right_panel.add_server_form.name.trim().to_string();
                if let Some(saved) =
                    self.right_panel.handle_add_server_action(action.clone())
                {
                    if saved && !pending_name.is_empty() {
                        let server = Server::from(std::sync::Arc::<str>::from(
                            pending_name,
                        ));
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
                super::right_panel::Action::Scrolled(scroll) => {
                    self.right_panel.viewport_height =
                        scroll.viewport.bounds.height;
                    self.right_panel.content_height =
                        scroll.viewport.content.height;
                    self.right_panel.scroll_offset_y =
                        scroll.viewport.absolute_offset().y;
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
                super::right_panel::Action::ClickedOutside => (Task::none(), None),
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
            Message::RevealBuffersPanel
            | Message::ToggleManualBuffersPanel
            | Message::ManualToggleChannelList
            | Message::ManualToggleConfig => {
                self.panel_revealed = true;
                self.right_panel.mode = super::right_panel::Mode::BuffersList;
                self.right_panel.opened_by_wheel = false;
                self.right_panel.search.clear();
                self.right_panel.search_focused = false;
                (Task::none(), None)
            }
            Message::ManualOpenAddServer => {
                self.panel_revealed = true;
                if self.right_panel.mode == super::right_panel::Mode::AddServer
                {
                    let _ = self.right_panel.handle_add_server_action(
                        super::right_panel::Action::AddServerCancel,
                    );
                } else {
                    self.right_panel.mode = super::right_panel::Mode::AddServer;
                    self.right_panel.opened_by_wheel = false;
                    self.right_panel.search.clear();
                    self.right_panel.search_focused = false;
                }
                (Task::none(), None)
            }
            Message::CycleWinkLogo => {
                self.wink_index = (self.wink_index + 1) % 7;
                (Task::none(), None)
            }
        }
    }

    pub fn focus(&self) -> Task<Message> {
        if let Some(id) = self.right_panel.focused_input_id() {
            iced::widget::operation::focus(id)
        } else {
            iced::widget::operation::focus(self.right_panel.search_id.clone())
        }
    }
}

fn circle_icon_btn<'a>(
    handle: image::Handle,
    diameter: f32,
) -> Element<'a, Message> {
    container(
        image(handle)
            .width(diameter)
            .height(diameter)
            .content_fit(iced::ContentFit::Contain),
    )
    .width(Length::Fixed(diameter))
    .height(Length::Fixed(diameter))
    .align_x(alignment::Horizontal::Center)
    .align_y(alignment::Vertical::Center)
    .into()
}

pub fn view<'a>(
    state: &'a Empty,
    clients: &'a data::client::Map,
    models: &'a model::Manager,
    config: &'a Config,
    sidebar: &'a sidebar::Sidebar,
    theme: &'a Theme,
    buttons_in_sidebar: bool,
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
        let bubble_prompt: Element<'a, Message> = container(
            column![text(welcome_title).size(base_font * 2.0)]
                .align_x(iced::Alignment::Center),
        )
        .padding(padding::vertical(22).horizontal(36))
        .style(|theme: &Theme| {
            let terminal = crate::screen::dashboard::terminal_skin_enabled();
            container::Style {
                background: Some(theme.styles().general.background.into()),
                border: iced::Border {
                    radius: if terminal { 0.0.into() } else { 10.0.into() },
                    width: 1.5,
                    color: if terminal { iced::Color::WHITE } else { theme.styles().buffer.background_text_input },
                },
                ..Default::default()
            }
        })
        .into();

        let start_button = circle_icon_btn(
            START_LOGO_HANDLE.clone(),
            192.0,
        );

        let hero_box = container(
            column![
                Space::new().height(Length::Fill),
                bubble_prompt,
                Space::new().height(Length::Fill),
                start_button,
                Space::new().height(Length::Fill),
            ]
            .height(Length::Fill)
            .align_x(iced::Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(hero_h))
        .align_x(alignment::Horizontal::Center);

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
            let terminal = crate::screen::dashboard::terminal_skin_enabled();
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(theme.styles().general.background.into()),
                text_color: theme.styles().text.primary.color,
                border: iced::Border {
                    radius: if terminal { 0.0.into() } else { 10.0.into() },
                    width: 1.5,
                    color: if hovered || terminal { iced::Color::WHITE } else { theme.styles().buffer.background_text_input },
                },
                ..Default::default()
            }
        })
        .on_press(Message::ScrollToManual((hero_h - 16.0).max(0.0)));

        let wink_button = button(circle_icon_btn(
            WINK_LOGOS[state.wink_index].clone(),
            288.0,
        ))
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(Message::CycleWinkLogo);

        let page = column![
            hero_box,
            manual_title,
            Space::new().height(56),
            container(text(manual_body)).width(720),
            Space::new().height(20),
            wink_button,
            Space::new().height(48),
        ]
        .width(Length::Fill)
        .align_x(iced::Alignment::Center);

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
        buttons_in_sidebar,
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

    let panel_slot = super::right_panel::view(
        &state.right_panel,
        false,
        buttons_in_sidebar,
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

    let empty_buffers_hint: Option<Element<'a, Message>> = (state
        .right_panel
        .mode
        != super::right_panel::Mode::AddServer
        && clients.is_empty())
    .then(|| {
        let panel_w = sidebar.effective_right_panel_width(config);
        let line_skin = crate::screen::dashboard::line_skin_enabled();
        let btn_plus = button(
            container(
                crate::icon::plus()
                    .size(base_font + 3.0)
                    .style(crate::theme::text::secondary),
            )
            .width(Length::Fill)
            .height(Length::Fixed((base_font * 1.2 + 21.0).round()))
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fixed(((panel_w - 8.0) / 3.0).max(1.0)))
        .padding(0)
        .style(move |theme: &Theme, status| {
            let base = crate::theme::container::buffer_text_input(theme);
            let active = matches!(
                status,
                button::Status::Hovered | button::Status::Pressed
            );
            button::Style {
                background: if line_skin {
                    Some(theme.styles().general.background.into())
                } else {
                    base.background
                },
                text_color: theme.styles().text.primary.color,
                border: iced::Border {
                    radius: 10.0.into(),
                    width: if active || line_skin { 1.5 } else { 0.0 },
                    color: if active {
                        iced::Color::WHITE
                    } else if line_skin {
                        theme.styles().buffer.background_text_input
                    } else {
                        iced::Color::TRANSPARENT
                    },
                },
                ..Default::default()
            }
        })
        .on_press(Message::ManualOpenAddServer);
        let top_label = crate::screen::dashboard::tr("Press", "Presiona");
        let bottom_label = crate::screen::dashboard::tr(
            "to join a chat",
            "para ingresar a un chat",
        );
        container(
            container(
                column![
                    text(top_label)
                        .style(crate::theme::text::secondary)
                        .align_x(alignment::Horizontal::Center),
                    btn_plus,
                    text(bottom_label)
                        .width(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .style(crate::theme::text::secondary),
                ]
                .spacing(8)
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            )
            .width(Length::Fixed(panel_w))
            .height(Length::Fill)
            .padding(padding::horizontal(12))
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding::top(8).bottom(8).right(8))
        .align_x(alignment::Horizontal::Right)
        .into()
    });

    let base: Element<'a, Message> = iced::widget::stack![
        center_prompt,
        container(panel_slot)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding::top(8).bottom(8).right(8))
            .align_x(alignment::Horizontal::Right)
            .align_y(alignment::Vertical::Top),
    ]
    .extend(empty_buffers_hint)
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    if buttons_in_sidebar {
        base
    } else {
        iced::widget::stack![
            base,
            container(header_only)
                .width(Length::Fill)
                .align_y(alignment::Vertical::Top),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}
