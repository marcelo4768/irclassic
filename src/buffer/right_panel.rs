use crate::buffer::context_menu;
use crate::screen::dashboard::sidebar::Sidebar;
use crate::widget::user_display::UserDisplay;
use crate::widget::{Column, Element, decorate, text};
use crate::{Theme, font, theme};
use data::client::ClientsContext;
use data::history::{self, model};
use data::user::{ChannelUsers, Nick};
use data::{Config, Server, User, buffer, isupport, metadata, target};
use iced::widget::text::LineHeight;
use iced::widget::{
    Scrollable, Space, button, column, container, mouse_area, row, scrollable,
    text_input,
};
use iced::{Alignment, Border, Length, mouse, padding};

pub const PANEL_WIDTH: f32 = 228.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    NickList,
    Emojis,
    BuffersList,
    ChannelList,
    Config,
    Hidden,
}

impl Mode {
    pub fn next_channel(self) -> Self {
        match self {
            Self::NickList => Self::Emojis,
            Self::Emojis => Self::BuffersList,
            Self::BuffersList | Self::ChannelList | Self::Config => {
                Self::NickList
            }
            Self::Hidden => Self::Emojis,
        }
    }

    pub fn next_non_channel(self) -> Self {
        match self {
            Self::Hidden | Self::NickList => Self::Emojis,
            Self::Emojis => Self::BuffersList,
            Self::BuffersList | Self::ChannelList | Self::Config => {
                Self::Hidden
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSetting {
    ToggleMode,
    ToggleLineSkin,
    ToggleRecentChannels,
    ToggleLayoutTiling,
    ToggleInputNick,
    CycleSizeApp,
    OpenThemes,
    CycleWallpaper,
    OpenFonts,
    OpenIgnored,
    TogglePreviews,
    ToggleTyping,
    ToggleBadges,
    ToggleReactions,
    ToggleTranslate,
    ToggleServerMessages,
    ToggleBubbleStyle,
    CyclePrivateMessages,
    OpenConfigEditor,
    OpenLogs,
    CycleTopic,
    CycleButtons,
    CyclePanel,
    CycleInbox,
    CycleTitleBar,
    CycleEmojis,
    CycleSend,
    ToggleAppLang,
    OpenAddServers,
    OpenUserManual,
}

#[derive(Debug, Clone)]
pub enum Action {
    ContextMenu(context_menu::Message),
    Scrolled(scrollable::Scroll),
    SearchChanged(String),
    FocusSearch,
    BlurSearch,
    SelectEmojiCategory(crate::emoji::Category),
    InsertEmoji(String),
    PinEmojiPicker,
    RemoveRecentEmoji(String),
    OpenBuffer(buffer::Upstream),
    CloseOrDisconnectBuffer(buffer::Upstream),
    ClearBuffer(buffer::Upstream),
    OpenChannelList(Server),
    IgnoreQuery(Server, target::Query),
    ClickedOutside,
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    MenuSaveAndReloadConfig,
    PanelSetting(PanelSetting),
    ConnectServer(Server),
    DisconnectServer(Server),
    RemoveServerFromPanel(Server),
}

#[derive(Debug, Clone)]
pub struct State {
    pub mode: Mode,
    pub prev_mode: Mode,
    pub emoji_category: crate::emoji::Category,
    pub scroll_id: iced::widget::Id,
    pub search_id: iced::widget::Id,
    pub search: String,
    pub search_focused: bool,
    pub viewport_height: f32,
    pub channel_list_server: Option<Server>,
    pub opened_by_wheel: bool,
    pub emoji_pinned: bool,
    pub show_recents_bar: bool,
}

impl State {
    pub fn new(default_mode: Mode) -> Self {
        Self {
            mode: default_mode,
            prev_mode: default_mode,
            emoji_category: crate::emoji::Category::Recent,
            scroll_id: iced::widget::Id::unique(),
            search_id: iced::widget::Id::unique(),
            search: String::new(),
            search_focused: false,
            viewport_height: 300.0,
            channel_list_server: None,
            opened_by_wheel: false,
            emoji_pinned: false,
            show_recents_bar: true,
        }
    }

    pub fn toggle_target_mode(&mut self, target: Mode, is_channel: bool) {
        if target == Mode::NickList && !is_channel {
            return;
        }

        if self.mode == target {
            self.mode = Mode::Hidden;
        } else {
            if self.mode != Mode::Emojis {
                self.prev_mode = self.mode;
            }
            self.mode = target;
            if target == Mode::Emojis {
                self.emoji_category = crate::emoji::Category::Recent;
            }
        }
        self.search.clear();
        self.search_focused = false;
        self.opened_by_wheel = false;
    }

    pub fn cycle_wheel(
        &mut self,
        forward: bool,
        is_channel: bool,
        from_swipe: bool,
    ) {
        if self.mode != Mode::Emojis {
            self.prev_mode = self.mode;
        }

        let next_mode = if self.mode == Mode::Hidden {
            Mode::Emojis
        } else if is_channel {
            match (self.mode, forward) {
                (Mode::Emojis, true) => Mode::NickList,
                (Mode::NickList, true) => Mode::BuffersList,
                (
                    Mode::BuffersList | Mode::ChannelList | Mode::Config,
                    true,
                ) => Mode::Emojis,
                (Mode::Emojis, false) => Mode::BuffersList,
                (
                    Mode::BuffersList | Mode::ChannelList | Mode::Config,
                    false,
                ) => Mode::NickList,
                (Mode::NickList, false) => Mode::Emojis,
                (Mode::Hidden, _) => Mode::Emojis,
            }
        } else {
            match self.mode {
                Mode::Emojis => Mode::BuffersList,
                _ => Mode::Emojis,
            }
        };

        if next_mode != Mode::Emojis {
            self.prev_mode = next_mode;
        } else {
            self.emoji_category = crate::emoji::Category::Recent;
        }

        self.mode = next_mode;
        self.emoji_pinned = false;
        self.search.clear();
        self.search_focused = false;
        self.opened_by_wheel = from_swipe;
    }

    pub fn restore_after_send(&mut self) {
        if self.emoji_pinned {
            return;
        }
        if self.mode == Mode::Emojis {
            self.mode = self.prev_mode;
            if self.mode == Mode::Hidden {
                self.opened_by_wheel = false;
            }
            self.emoji_category = crate::emoji::Category::Recent;
            self.search.clear();
            self.search_focused = false;
        }
    }
}

pub enum ActiveContext<'a> {
    Channel {
        server: &'a Server,
        channel: &'a target::Channel,
        prefix: &'a [isupport::PrefixMap],
        registry: &'a dyn metadata::Registry,
        previews: &'a data::preview::Collection,
        users: Option<&'a ChannelUsers>,
        our_user: Option<&'a User>,
        selected_nick: Option<&'a Nick>,
    },
    Query {
        server: &'a Server,
        query: &'a target::Query,
    },
    Server {
        server: &'a Server,
    },
    Empty,
    ConfigEditor,
}

fn build_config_rows<'a>(
    state: &'a State,
    query_lower: &str,
    inner_max_w: f32,
    font_size: f32,
    status_font_size: f32,
    terminal: bool,
    line_skin: bool,
    config: &'a Config,
) -> Vec<Element<'a, Action>> {
    use crate::screen::dashboard as dash;
    let mut out: Vec<Element<'a, Action>> = Vec::new();
    let max_text_w = (inner_max_w - 16.0).max(40.0);
    let yellow = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);

    let panel_align = match dash::load_panel_side() {
        dash::ButtonsSide::Left => Alignment::Start,
        dash::ButtonsSide::Right => Alignment::End,
    };

    let make_bubble = |name: &'static str,
                       val: Option<String>,
                       act: PanelSetting|
     -> Element<'a, Action> {
        let mut col = column![
            container(
                text(name)
                    .size(font_size)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .style(theme::text::primary)
                    .font(font::PRIMARY.clone())
            )
            .width(Length::Shrink.max(max_text_w))
            .clip(true),
        ]
        .spacing(2)
        .align_x(panel_align);
        if let Some(v) = val {
            col = col.push(
                container(
                    text(v)
                        .size(status_font_size)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .style(move |_: &Theme| iced::widget::text::Style {
                            color: Some(yellow),
                        })
                        .font(font::PRIMARY.clone()),
                )
                .width(Length::Shrink.max(max_text_w))
                .clip(true),
            );
        }
        let b = container(col)
            .width(Length::Shrink.max(inner_max_w))
            .padding(padding::vertical(6).horizontal(8))
            .style(move |theme: &Theme| {
                if terminal {
                    container::Style {
                        border: Border {
                            color: dash::terminal_rule(),
                            width: 1.0,
                            radius: 0.0.into(),
                        },
                        ..Default::default()
                    }
                } else if line_skin {
                    let mut st = theme::container::buffer_text_input(theme);
                    st.background =
                        Some(theme.styles().general.background.into());
                    st.border = Border {
                        color: theme.styles().buffer.background_text_input,
                        width: 1.5,
                        radius: 10.0.into(),
                    };
                    st
                } else {
                    theme::container::buffer_text_input(theme)
                }
            });
        mouse_area(b)
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::PanelSetting(act))
            .into()
    };
    let mut push_section =
        |title: &'static str,
         items: Vec<(&'static str, Option<String>, PanelSetting)>| {
            let filtered: Vec<_> = items
                .into_iter()
                .filter(|(n, _, _)| {
                    query_lower.is_empty()
                        || n.to_ascii_lowercase().contains(query_lower)
                        || title.to_ascii_lowercase().contains(query_lower)
                })
                .collect();
            if filtered.is_empty() {
                return;
            }
            for (n, v, a) in filtered {
                if !out.is_empty() {
                    out.push(Space::new().height(8).into());
                }
                out.push(make_bubble(n, v, a));
            }
        };
    let sc = f32::from(config.scale_factor);
    let sc_lbl = if (sc - 0.5).abs() < 0.01 {
        dash::tr("Minimal", "Mínimo")
    } else if (sc - 0.8).abs() < 0.01 {
        dash::tr("Small", "Pequeño")
    } else if (sc - 1.0).abs() < 0.01 {
        "Normal"
    } else if (sc - 1.5).abs() < 0.01 {
        dash::tr("Large", "Grande")
    } else if (sc - 2.0).abs() < 0.01 {
        dash::tr("Huge", "Enorme")
    } else {
        dash::tr("Customized", "Personalizado")
    };
    let is_tiling = matches!(
        config.actions.sidebar.buffer,
        data::dashboard::BufferAction::NewPane
    );
    let mut app_items = vec![
        (
            dash::tr("Line Skin", "Borde fino"),
            Some(
                if dash::load_graphical_line_skin() {
                    "On"
                } else {
                    "Off"
                }
                .into(),
            ),
            PanelSetting::ToggleLineSkin,
        ),
        (
            dash::tr("Recent Channels", "Salas recientes"),
            Some(if state.show_recents_bar { "On" } else { "Off" }.into()),
            PanelSetting::ToggleRecentChannels,
        ),
        (
            dash::tr("Layout Tiling", "Mosaico"),
            Some(if is_tiling { "On" } else { "Off" }.into()),
            PanelSetting::ToggleLayoutTiling,
        ),
        (
            "Nick",
            Some(
                if dash::load_graphical_nick_button() {
                    "On"
                } else {
                    "Off"
                }
                .into(),
            ),
            PanelSetting::ToggleInputNick,
        ),
        (
            dash::tr("Size App", "Escala"),
            Some(sc_lbl.into()),
            PanelSetting::CycleSizeApp,
        ),
        (
            dash::tr("Themes", "Temas"),
            Some(dash::load_active_theme_label().into()),
            PanelSetting::OpenThemes,
        ),
    ];
    let wp_is_on =
        !matches!(dash::load_wallpaper_mode(), dash::WallpaperMode::None)
            || dash::load_chat_border_line();
    app_items.push((
        dash::tr("Wallpaper", "Fondo"),
        Some(if wp_is_on { "On" } else { "Off" }.into()),
        PanelSetting::CycleWallpaper,
    ));
    push_section(dash::tr("Appearance", "Apariencia"), app_items);
    let (_tr_on, rx_on) = dash::load_feature_flags();
    let badges_on = config.buffer.nickname.show_bot_icon
        || !matches!(
            config.buffer.nickname.show_access_levels,
            data::config::buffer::AccessLevelFormat::None
        );
    let mut msg_items = vec![
        (
            dash::tr("Fonts", "Fuentes"),
            Some(dash::load_mode_font_family()),
            PanelSetting::OpenFonts,
        ),
        (
            dash::tr("Ignored", "Ignorados"),
            Some(dash::load_ignored_entries_from_config().len().to_string()),
            PanelSetting::OpenIgnored,
        ),
        (
            dash::tr("Previews", "Vistas previas"),
            Some(
                if dash::is_preview_enabled_in_config() {
                    "On"
                } else {
                    "Off"
                }
                .into(),
            ),
            PanelSetting::TogglePreviews,
        ),
        (
            dash::tr("Typing", "Escribiendo"),
            Some(
                if config.buffer.typing.show {
                    "On"
                } else {
                    "Off"
                }
                .into(),
            ),
            PanelSetting::ToggleTyping,
        ),
        (
            dash::tr("Badges", "Insignias"),
            Some(if badges_on { "On" } else { "Off" }.into()),
            PanelSetting::ToggleBadges,
        ),
        (
            dash::tr("Reactions", "Reacciones"),
            Some(if rx_on { "On" } else { "Off" }.into()),
            PanelSetting::ToggleReactions,
        ),
        (
            dash::tr("Translate", "Traducir"),
            Some(dash::load_translate_mode().label().into()),
            PanelSetting::ToggleTranslate,
        ),
        (
            dash::tr("Notifications", "Notificaciones"),
            Some(dash::load_notificaciones_mode().label().into()),
            PanelSetting::ToggleServerMessages,
        ),
    ];
    let bubble = matches!(
        config.buffer.nickname.alignment,
        data::buffer::Alignment::Top
    );
    msg_items.push((
        dash::tr("Style", "Estilo"),
        Some(if bubble { "On" } else { "Off" }.into()),
        PanelSetting::ToggleBubbleStyle,
    ));
    msg_items.push((
        dash::tr("Private Messages", "Mensajes privados"),
        Some(dash::load_allow_messages_mode().label().into()),
        PanelSetting::CyclePrivateMessages,
    ));
    push_section(dash::tr("Messages", "Mensajes"), msg_items);
    let sys_items = vec![
        (
            dash::tr("Settings", "Configuración"),
            None,
            PanelSetting::OpenConfigEditor,
        ),
        (dash::tr("Logs", "Registros"), None, PanelSetting::OpenLogs),
        (
            dash::tr("Topic", "Tema de sala"),
            Some(dash::load_graphical_topic_mode().label().into()),
            PanelSetting::CycleTopic,
        ),
        (
            dash::tr("Buttons", "Botones"),
            Some(format!(
                "{} · {}",
                dash::load_buttons_side().label(),
                dash::load_graphical_buttons_mode().label()
            )),
            PanelSetting::CycleButtons,
        ),
        (
            "Panel",
            Some(format!(
                "{} · {}",
                dash::load_panel_side().label(),
                dash::load_graphical_panel_mode().label()
            )),
            PanelSetting::CyclePanel,
        ),
        (
            dash::tr("Inbox", "Entrada"),
            Some(dash::load_graphical_inbox_mode().label().into()),
            PanelSetting::CycleInbox,
        ),
        (
            dash::tr("Title bar", "Barra de título"),
            Some(dash::load_title_bar_mode().label().into()),
            PanelSetting::CycleTitleBar,
        ),
        (
            "Emojis",
            Some(dash::load_graphical_emojis_mode().label().into()),
            PanelSetting::CycleEmojis,
        ),
        (
            dash::tr("Send", "Enviar"),
            Some(dash::load_send_button_mode().label().into()),
            PanelSetting::CycleSend,
        ),
        (
            dash::tr("Language", "Idioma"),
            Some(dash::load_app_lang().label().into()),
            PanelSetting::ToggleAppLang,
        ),
        (
            dash::tr("Add Servers", "Añadir servidores"),
            None,
            PanelSetting::OpenAddServers,
        ),
        (
            dash::tr("User Manual", "Manual de usuario"),
            None,
            PanelSetting::OpenUserManual,
        ),
    ];
    push_section(dash::tr("Application", "Aplicación"), sys_items);
    out
}

pub fn view<'a>(
    state: &'a State,
    force_header_only: bool,
    inbox_visible: bool,
    context: ActiveContext<'a>,
    recent_emojis: &'a [String],
    clients: &'a data::client::Map,
    models: &'a model::Manager,
    sidebar: &'a Sidebar,
    config: &'a Config,
    theme: &'a Theme,
) -> Element<'a, Action> {
    let nicklist_config = &config.buffer.channel.nicklist;
    let terminal = crate::screen::dashboard::terminal_skin_enabled();
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let query_lower = state.search.trim().to_ascii_lowercase();
    let width = nicklist_config
        .width
        .unwrap_or(PANEL_WIDTH)
        .max(PANEL_WIDTH);
    let circle_btn =
        |glyph: &'static str, action: Action| -> Element<'a, Action> {
            button(
                container(
                    text(glyph)
                        .size(16)
                        .line_height(LineHeight::Relative(1.0))
                        .style(theme::text::primary),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .width(32)
            .height(32)
            .padding(0)
            .style(move |theme: &Theme, status| {
                let hovered = matches!(status, button::Status::Hovered);
                if line_skin {
                    return button::Style {
                        background: None,
                        text_color: if hovered {
                            iced::Color::from_rgb8(0xa6, 0x8c, 0x44)
                        } else {
                            theme.styles().text.primary.color
                        },
                        border: Border::default(),
                        ..Default::default()
                    };
                }
                let mut bg = theme.styles().general.background;
                if hovered {
                    bg.a = 0.85;
                }
                button::Style {
                    background: Some(bg.into()),
                    text_color: theme.styles().text.primary.color,
                    border: Border {
                        radius: 16.0.into(),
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
            .on_press(action)
            .into()
        };

    let drag_area = mouse_area(
        Space::new().width(Length::Fill).height(Length::Fixed(32.0)),
    )
    .on_press(Action::DragWindow);

    let max_btn = mouse_area(circle_btn("□", Action::MaximizeWindow))
        .on_right_press(Action::ToggleFullscreenWindow);

    let buttons_side = crate::screen::dashboard::load_buttons_side();
    let header_row = match buttons_side {
        crate::screen::dashboard::ButtonsSide::Right => row![
            drag_area,
            circle_btn("─", Action::MinimizeWindow),
            max_btn,
            circle_btn("✕", Action::CloseWindow),
        ],
        crate::screen::dashboard::ButtonsSide::Left => row![
            circle_btn("✕", Action::CloseWindow),
            max_btn,
            circle_btn("─", Action::MinimizeWindow),
            drag_area,
        ],
    }
    .spacing(5)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let graphical_buttons_mode =
        crate::screen::dashboard::load_graphical_buttons_mode();

    let raw_header: Element<'a, Action> = container(header_row)
        .width(Length::Fill)
        .padding(2)
        .style(move |theme: &Theme| {
            let mut st = theme::container::buffer_text_input(theme);
            st.background = Some(theme.styles().general.background.into());
            st.border = Border {
                radius: 10.0.into(),
                width: 1.5,
                color: theme.styles().buffer.background_text_input,
            };
            st
        })
        .into();

    let header_box: Element<'a, Action> = match graphical_buttons_mode {
        crate::screen::dashboard::ZoneMode
::Off => container(
            Space::new().width(Length::Fill).height(Length::Fixed(0.0)),
        )
        .width(Length::Fill)
        .height(Length::Fixed(0.0))
        .into(),
        crate::screen::dashboard::ZoneMode
::Auto => {
            decorate(raw_header)
                .update(
                    |hovered: &mut bool,
                     inner: &mut Element<'a, Action>,
                     tree: &mut iced::advanced::widget::Tree,
                     event: &iced::Event,
                     layout: iced::advanced::Layout,
                     cursor: iced::mouse::Cursor,
                     renderer: &crate::widget::Renderer,
                     shell: &mut iced::advanced::Shell<'_, Action>,
                     viewport: &iced::Rectangle| {
                        if let iced::Event::Mouse(
                            iced::mouse::Event::CursorMoved { .. },
                        ) = event
                        {
                            let now_over = cursor.is_over(layout.bounds());
                            if *hovered != now_over {
                                *hovered = now_over;
                                shell.request_redraw();
                            }
                        }
                        if *hovered {
                            inner.as_widget_mut().update(
                                tree, event, layout, cursor, renderer, shell,
                                viewport,
                            );
                        }
                    },
                )
                .draw(
                    |hovered: &bool,
                     inner: &Element<'a, Action>,
                     tree: &iced::advanced::widget::Tree,
                     renderer: &mut crate::widget::Renderer,
                     theme: &Theme,
                     style: &iced::advanced::renderer::Style,
                     layout: iced::advanced::Layout,
                     cursor: iced::mouse::Cursor,
                     viewport: &iced::Rectangle| {
                        if *hovered {
                            inner.as_widget().draw(
                                tree, renderer, theme, style, layout, cursor,
                                viewport,
                            );
                        }
                    },
                )
                .into()
        }
        crate::screen::dashboard::ZoneMode
::On => raw_header,
    };

    let buttons_off = matches!(
        graphical_buttons_mode,
        crate::screen::dashboard::ZoneMode
::Off
    );
    let panel_mode = state.mode;
    let opened_by_wheel = state.opened_by_wheel;
    if panel_mode == Mode::Hidden {
        return Space::new().width(0).height(0).into();
    }
    if force_header_only {
        if buttons_off {
            return Space::new().width(0).height(0).into();
        }
        let (h_align, pad) = match buttons_side {
            crate::screen::dashboard::ButtonsSide::Right => {
                (Alignment::End, padding::top(8).bottom(0).left(8).right(8))
            }
            crate::screen::dashboard::ButtonsSide::Left => {
                (Alignment::Start, padding::top(8).bottom(0).left(8).right(8))
            }
        };
        return container(
            container(header_box)
                .width(Length::Fixed(width - 4.0 + 16.0))
                .height(Length::Shrink)
                .padding(pad),
        )
        .width(Length::Fill)
        .height(Length::Shrink)
        .align_x(h_align)
        .into();
    }

    let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let status_font_size = font_size - 1.0;

    let user_count_opt: Option<usize> = match &context {
        ActiveContext::Channel { users, .. } => {
            Some(users.map_or(0, ChannelUsers::len))
        }
        ActiveContext::Query { .. }
        | ActiveContext::Server { .. }
        | ActiveContext::Empty
        | ActiveContext::ConfigEditor => None,
    };

    let is_buffers_mode = state.mode == Mode::BuffersList;
    let is_config_mode = state.mode == Mode::Config;
    let is_emojis_mode = state.mode == Mode::Emojis;
    let is_recent_emojis = is_emojis_mode
        && query_lower.is_empty()
        && state.emoji_category == crate::emoji::Category::Recent;
    let anchor_bottom = is_buffers_mode || is_recent_emojis;

    let rows: Vec<Element<'a, Action>> = match state.mode {
        Mode::NickList | Mode::Hidden => {
            if let ActiveContext::Channel {
                server,
                channel,
                prefix,
                registry,
                previews,
                users,
                our_user,
                selected_nick,
            } = context
            {
                users
                    .into_iter()
                    .flatten()
                    .filter(|user| {
                        query_lower.is_empty()
                            || user
                                .nickname()
                                .as_str()
                                .to_ascii_lowercase()
                                .contains(&query_lower)
                    })
                    .map(|user| {
                        let user_display = UserDisplay::new(
                            user,
                            if terminal {
                                data::config::buffer::AccessLevelFormat::None
                            } else {
                                nicklist_config.show_access_levels
                            },
                            nicklist_config.show_bot_icon && !terminal,
                            false,
                            registry,
                            &config.display.nicklist_nickname,
                            nicklist_config
                                .truncate
                                .or(config.buffer.nickname.truncate),
                            config.display.truncation_character,
                            None,
                            false,
                        );

                        let is_selected =
                            selected_nick == Some(user.nickname());
                        let nick_color = theme::selectable_text::nickname(
                            theme,
                            config,
                            user,
                            None,
                            user.is_away(),
                            false,
                        )
                        .color;

                        let nick_el = user_display.into_element(
                            user,
                            user.is_away(),
                            false,
                            None,
                            None,
                            false,
                            false,
                            false,
                            theme,
                            config,
                        );

                        let styled_box = container(
                            container(nick_el).width(Length::Fill).clip(true),
                        )
                        .width(Length::Fill)
                        .padding(padding::vertical(2).left(8).right(6))
                        .style(move |theme: &Theme| {
                            if is_selected {
                                let color = nick_color.unwrap_or_else(|| {
                                    theme
                                        .styles()
                                        .buttons
                                        .secondary
                                        .border_active
                                        .unwrap_or(
                                            theme.styles().general.border,
                                        )
                                });
                                container::Style {
                                    border: Border {
                                        color,
                                        width: 2.0,
                                        radius: 4.0.into(),
                                    },
                                    ..Default::default()
                                }
                            } else {
                                container::Style::default()
                            }
                        });

                        let clipped_box: Element<'a, context_menu::Message> =
                            decorate(styled_box)
                                .draw(
                                    |_: &(),
                                     inner: &Element<
                                        'a,
                                        context_menu::Message,
                                    >,
                                     tree: &iced::advanced::widget::Tree,
                                     renderer: &mut crate::widget::Renderer,
                                     theme: &Theme,
                                     style: &iced::advanced::renderer::Style,
                                     layout: iced::advanced::Layout,
                                     cursor: iced::mouse::Cursor,
                                     viewport: &iced::Rectangle| {

let bounds = layout.bounds();
if bounds.y >= viewport.y
&& bounds.y + bounds.height
<= viewport.y
+ viewport.height
{
inner.as_widget().draw(
tree, renderer, theme, style,
layout, cursor, viewport,
);
}
},
)
.into();
                        context_menu::user(
                            clipped_box,
                            server,
                            prefix,
                            Some(channel),
                            registry,
                            previews,
                            user,
                            Some(user),
                            our_user,
                            None,
                            config,
                            theme,
                            config
                                .actions
                                .nicklist
                                .click_username
                                .as_ref()
                                .unwrap_or(
                                    &config.actions.buffer.click_username,
                                ),
                        )
                        .map(Action::ContextMenu)
                    })
                    .collect()
            } else {
                Vec::new()
            }
        }
        Mode::BuffersList => {
            let inner_max_w = (width - 16.0).max(60.0);
            let item_max_w = (inner_max_w - 12.0).max(40.0);
            let mut server_bubbles: Vec<Element<'a, Action>> = Vec::new();
            for srv in clients.servers() {
                let srv_status = clients.status(srv);
                let is_disconnected =
                    matches!(srv_status, data::client::Status::Disconnected);
                let server_label = srv.network.as_ref().map_or_else(
                    || srv.name.to_string(),
                    |n| n.name.to_string(),
                );
                let server_matches = query_lower.is_empty()
                    || server_label.to_ascii_lowercase().contains(&query_lower);
                let matching_channels: Vec<&target::Channel> = clients
                    .get_channels(srv)
                    .filter(|ch| {
                        server_matches
                            || ch
                                .as_str()
                                .to_ascii_lowercase()
                                .contains(&query_lower)
                    })
                    .collect();
                let matching_queries: Vec<&target::Query> = models
                    .visible_server_queries(srv)
                    .into_iter()
                    .filter(|q| {
                        server_matches
                            || q.as_str()
                                .to_ascii_lowercase()
                                .contains(&query_lower)
                    })
                    .collect();
                if !server_matches
                    && matching_channels.is_empty()
                    && matching_queries.is_empty()
                {
                    continue;
                }
                let mut block: Vec<Element<'a, Action>> = Vec::new();
                let is_active_srv = matches!(
                    &context,
                    ActiveContext::Server { server } if *server == srv
                );
                let srv_upstream = buffer::Upstream::Server(srv.clone());
                let srv_box = container(
                    container(
                        text(server_label)
                            .size(status_font_size)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .style(|_: &Theme| iced::widget::text::Style {
                                color: Some(iced::Color::from_rgb8(
                                    0xa6, 0x8c, 0x44,
                                )),
                            })
                            .font(font::PRIMARY.clone()),
                    )
                    .width(Length::Shrink.max((item_max_w - 8.0).max(20.0)))
                    .clip(true),
                )
                .width(Length::Shrink)
                .padding(padding::vertical(3).horizontal(4))
                .style(move |_: &Theme| {
                    if is_active_srv {
                        container::Style {
                            border: Border {
                                color: iced::Color::from_rgb8(0xa6, 0x8c, 0x44),
                                width: 1.5,
                                radius: 10.0.into(),
                            },
                            ..Default::default()
                        }
                    } else {
                        container::Style::default()
                    }
                });
                #[derive(Debug, Clone, Copy)]
                enum BufferEntryMenu {
                    Connect,
                    Disconnect,
                    ChannelList,
                    Ignore,
                    Clear,
                    Close,
                }

                let srv_clickable = mouse_area(srv_box)
                    .interaction(mouse::Interaction::Pointer)
                    .on_press(Action::OpenBuffer(srv_upstream.clone()))
                    .on_middle_press(Action::RemoveServerFromPanel(
                        srv.clone(),
                    ));

                let srv_for_open = srv_upstream.clone();
                let srv_for_conn = srv.clone();
                let srv_for_disc = srv.clone();
                let srv_for_list = srv.clone();
                let srv_for_clear = srv_upstream.clone();
                let srv_for_remove = srv.clone();

                let srv_entries = if is_disconnected {
                    vec![
                        BufferEntryMenu::Connect,
                        BufferEntryMenu::Clear,
                        BufferEntryMenu::Close,
                    ]
                } else {
                    vec![
                        BufferEntryMenu::Disconnect,
                        BufferEntryMenu::ChannelList,
                        BufferEntryMenu::Clear,
                        BufferEntryMenu::Close,
                    ]
                };

                let srv_menu: Element<'a, Action> =
                    crate::widget::context_menu(
                        crate::widget::context_menu::MouseButton::Right,
                        crate::widget::context_menu::Anchor::Cursor,
                        crate::widget::context_menu::ToggleBehavior::KeepOpen,
                        Some(mouse::Interaction::Pointer),
                        srv_clickable,
                        srv_entries,
                        move |entry, length| {
                            let (label, action) = match entry {
                                BufferEntryMenu::Connect => (
                                    crate::screen::dashboard::tr(
                                        "Connect",
                                        "Conectar",
                                    ),
                                    Action::ConnectServer(srv_for_conn.clone()),
                                ),
                                BufferEntryMenu::Disconnect => (
                                    crate::screen::dashboard::tr(
                                        "Disconnect",
                                        "Desconectar",
                                    ),
                                    Action::DisconnectServer(
                                        srv_for_disc.clone(),
                                    ),
                                ),
                                BufferEntryMenu::ChannelList => (
                                    crate::screen::dashboard::tr(
                                        "Channel List",
                                        "Lista de salas",
                                    ),
                                    Action::OpenChannelList(
                                        srv_for_list.clone(),
                                    ),
                                ),
                                BufferEntryMenu::Clear => (
                                    crate::screen::dashboard::tr(
                                        "Clear",
                                        "Limpiar",
                                    ),
                                    Action::ClearBuffer(srv_for_clear.clone()),
                                ),
                                BufferEntryMenu::Close => (
                                    crate::screen::dashboard::tr(
                                        "Close",
                                        "Cerrar",
                                    ),
                                    Action::RemoveServerFromPanel(
                                        srv_for_remove.clone(),
                                    ),
                                ),
                                BufferEntryMenu::Ignore => unreachable!(),
                            };

                            button(text(label))
                                .width(length)
                                .padding(config.context_menu.padding.entry)
                                .on_press(action)
                                .into()
                        },
                    )
                    .into();

                block.push(
                    decorate(srv_menu)
                        .update(
                            move |_: &mut (),
                                  inner: &mut Element<'a, Action>,
                                  tree: &mut iced::advanced::widget::Tree,
                                  event: &iced::Event,
                                  layout: iced::advanced::Layout,
                                  cursor: iced::mouse::Cursor,
                                  renderer: &crate::widget::Renderer,
                                  shell: &mut iced::advanced::Shell<'_, Action>,
                                  viewport: &iced::Rectangle| {
                                inner.as_widget_mut().update(
                                    tree, event, layout, cursor, renderer,
                                    shell, viewport,
                                );
                                if let iced::Event::Mouse(
                                    iced::mouse::Event::ButtonPressed {
                                        button: iced::mouse::Button::Right,
                                        ..
                                    },
                                ) = event
                                    && cursor.is_over(layout.bounds())
                                {
                                    shell.publish(Action::OpenBuffer(
                                        srv_for_open.clone(),
                                    ));
                                }
                            },
                        )
                        .into(),
                );

                for ch in matching_channels {
                    let is_active = matches!(
                    &context,
                    ActiveContext::Channel { server, channel, .. }
                    if *server == srv && *channel == ch
                    );
                    let kind = history::Kind::Channel(srv.clone(), ch.clone());
                    let has_unread = models.has_unread(&kind)
                        || models.has_highlight(&kind)
                        || sidebar.unread_buffers.contains(&kind)
                        || sidebar.highlight_buffers.contains(&kind);
                    let color_style = if !is_active && has_unread {
                        |_: &Theme| iced::widget::text::Style {
                            color: Some(iced::Color::from_rgb8(
                                0xf2, 0xa6, 0x79,
                            )),
                        }
                    } else {
                        theme::text::primary
                    };
                    let upstream =
                        buffer::Upstream::Channel(srv.clone(), ch.clone());
                    let item_box = container(
                        container(
                            text(ch.to_string())
                                .size(font_size)
                                .wrapping(iced::widget::text::Wrapping::None)
                                .style(color_style)
                                .font(font::PRIMARY.clone()),
                        )
                        .width(Length::Shrink.max((item_max_w - 8.0).max(20.0)))
                        .clip(true),
                    )
                    .width(Length::Shrink)
                    .padding(padding::vertical(3).horizontal(4))
                    .style(move |_: &Theme| {
                        if is_active {
                            container::Style {
                                border: Border {
                                    color: iced::Color::from_rgb8(
                                        0xa6, 0x8c, 0x44,
                                    ),
                                    width: 1.5,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }
                        } else {
                            container::Style::default()
                        }
                    });

                    let ch_clickable = mouse_area(item_box)
                        .interaction(mouse::Interaction::Pointer)
                        .on_press(Action::OpenBuffer(upstream.clone()))
                        .on_middle_press(Action::CloseOrDisconnectBuffer(
                            upstream.clone(),
                        ));
                    let (ch_for_open, ch_for_clear, ch_for_close) =
                        (upstream.clone(), upstream.clone(), upstream);
                    let ch_menu: Element<'a, Action> = crate::widget::context_menu(crate::widget::context_menu::MouseButton::Right, crate::widget::context_menu::Anchor::Cursor, crate::widget::context_menu::ToggleBehavior::KeepOpen, Some(mouse::Interaction::Pointer), ch_clickable, vec![BufferEntryMenu::Clear, BufferEntryMenu::Close], move |entry, length| {
                        let (label, action) = match entry {
                            BufferEntryMenu::Clear => (
                                crate::screen::dashboard::tr("Clear", "Limpiar"),
                                Action::ClearBuffer(ch_for_clear.clone()),
                            ),
                            BufferEntryMenu::Close => (
                                crate::screen::dashboard::tr("Close", "Cerrar"),
                                Action::CloseOrDisconnectBuffer(ch_for_close.clone()),
                            ),
                            _ => unreachable!(),
                        };
                        button(text(label)).width(length).padding(config.context_menu.padding.entry).on_press(action).into()
                    }).into();
                    block.push(decorate(ch_menu).update(move |_: &mut (), inner: &mut Element<'a, Action>, tree: &mut iced::advanced::widget::Tree, event: &iced::Event, layout: iced::advanced::Layout, cursor: iced::mouse::Cursor, renderer: &crate::widget::Renderer, shell: &mut iced::advanced::Shell<'_, Action>, viewport: &iced::Rectangle| {
                        inner.as_widget_mut().update(tree, event, layout, cursor, renderer, shell, viewport);
                        if let iced::Event::Mouse(iced::mouse::Event::ButtonPressed { button: iced::mouse::Button::Right, .. }) = event && cursor.is_over(layout.bounds()) { shell.publish(Action::OpenBuffer(ch_for_open.clone())); }
                    }).into());
                }
                for query in matching_queries {
                    let is_active = matches!(&context, ActiveContext::Query { server, query: active_q } if *server == srv && *active_q == query);
                    let kind = history::Kind::Query(srv.clone(), query.clone());
                    let has_unread = models.has_unread(&kind)
                        || models.has_highlight(&kind)
                        || sidebar.unread_buffers.contains(&kind)
                        || sidebar.highlight_buffers.contains(&kind);
                    let color_style = if !is_active && has_unread {
                        |_: &Theme| iced::widget::text::Style {
                            color: Some(iced::Color::from_rgb8(
                                0xf2, 0xa6, 0x79,
                            )),
                        }
                    } else {
                        |_: &Theme| iced::widget::text::Style {
                            color: Some(iced::Color::from_rgb8(
                                0x7a, 0xa2, 0xf7,
                            )),
                        }
                    };
                    let upstream =
                        buffer::Upstream::Query(srv.clone(), query.clone());
                    let item_box = container(
                        container(
                            text(query.to_string())
                                .size(font_size)
                                .wrapping(iced::widget::text::Wrapping::None)
                                .style(color_style)
                                .font(font::PRIMARY.clone()),
                        )
                        .width(Length::Shrink.max((item_max_w - 8.0).max(20.0)))
                        .clip(true),
                    )
                    .width(Length::Shrink)
                    .padding(padding::vertical(3).horizontal(4))
                    .style(move |_: &Theme| {
                        if is_active {
                            container::Style {
                                border: Border {
                                    color: iced::Color::from_rgb8(
                                        0xa6, 0x8c, 0x44,
                                    ),
                                    width: 1.5,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }
                        } else {
                            container::Style::default()
                        }
                    });
                    let q_clickable = mouse_area(item_box)
                        .interaction(mouse::Interaction::Pointer)
                        .on_press(Action::OpenBuffer(upstream.clone()))
                        .on_middle_press(Action::CloseOrDisconnectBuffer(
                            upstream.clone(),
                        ));
                    let (q_for_open, q_srv, q_target, q_for_clear, q_for_close) = (
                        upstream.clone(),
                        srv.clone(),
                        query.clone(),
                        upstream.clone(),
                        upstream,
                    );
                    let q_menu: Element<'a, Action> = crate::widget::context_menu(crate::widget::context_menu::MouseButton::Right, crate::widget::context_menu::Anchor::Cursor, crate::widget::context_menu::ToggleBehavior::KeepOpen, Some(mouse::Interaction::Pointer), q_clickable, vec![BufferEntryMenu::Ignore, BufferEntryMenu::Clear, BufferEntryMenu::Close], move |entry, length| {
                        let (label, action) = match entry {
                            BufferEntryMenu::Ignore => (
                                crate::screen::dashboard::tr("Ignore", "Ignorar"),
                                Action::IgnoreQuery(q_srv.clone(), q_target.clone()),
                            ),
                            BufferEntryMenu::Clear => (
                                crate::screen::dashboard::tr("Clear", "Limpiar"),
                                Action::ClearBuffer(q_for_clear.clone()),
                            ),
                            BufferEntryMenu::Close => (
                                crate::screen::dashboard::tr("Close", "Cerrar"),
                                Action::CloseOrDisconnectBuffer(q_for_close.clone()),
                            ),
                            BufferEntryMenu::ChannelList
                            | BufferEntryMenu::Connect
                            | BufferEntryMenu::Disconnect => unreachable!(),
                        };

                        button(text(label)).width(length).padding(config.context_menu.padding.entry).on_press(action).into()
                    }).into();
                    block.push(decorate(q_menu).update(move |_: &mut (), inner: &mut Element<'a, Action>, tree: &mut iced::advanced::widget::Tree, event: &iced::Event, layout: iced::advanced::Layout, cursor: iced::mouse::Cursor, renderer: &crate::widget::Renderer, shell: &mut iced::advanced::Shell<'_, Action>, viewport: &iced::Rectangle| {
                        inner.as_widget_mut().update(tree, event, layout, cursor, renderer, shell, viewport);
                        if let iced::Event::Mouse(iced::mouse::Event::ButtonPressed { button: iced::mouse::Button::Right, .. }) = event && cursor.is_over(layout.bounds()) { shell.publish(Action::OpenBuffer(q_for_open.clone())); }
                    }).into());
                }
                let side_align =
                    match crate::screen::dashboard::load_panel_side() {
                        crate::screen::dashboard::ButtonsSide::Left => {
                            Alignment::Start
                        }
                        crate::screen::dashboard::ButtonsSide::Right => {
                            Alignment::End
                        }
                    };
                let bubble = container(
                    Column::from_vec(block)
                        .spacing(2)
                        .align_x(side_align)
                        .width(Length::Shrink),
                )
                .width(Length::Shrink.max(inner_max_w))
                .padding(padding::vertical(6).horizontal(6))
                .style(move |theme: &Theme| {
                    if terminal {
                        container::Style {
                            border: Border {
                                color: crate::screen::dashboard::terminal_rule(
                                ),
                                width: 1.0,
                                radius: 0.0.into(),
                            },
                            ..Default::default()
                        }
                    } else if line_skin {
                        let mut st = theme::container::buffer_text_input(theme);
                        st.background =
                            Some(theme.styles().general.background.into());
                        st.border = Border {
                            color: theme.styles().buffer.background_text_input,
                            width: 1.5,
                            radius: 10.0.into(),
                        };
                        st
                    } else {
                        theme::container::buffer_text_input(theme)
                    }
                });
                server_bubbles.push(bubble.into());
            }
            let mut buf_rows: Vec<Element<'a, Action>> = Vec::new();
            for (idx, bubble) in server_bubbles.into_iter().enumerate() {
                if idx > 0 {
                    buf_rows.push(Space::new().height(8).into());
                }
                buf_rows.push(bubble);
            }
            buf_rows
        }
        Mode::Config => build_config_rows(
            state,
            &query_lower,
            (width - 16.0).max(60.0),
            font_size,
            status_font_size,
            terminal,
            line_skin,
            config,
        ),
        Mode::ChannelList => {
            if let Some(srv) = &state.channel_list_server {
                let chantypes = clients.get_server_chantypes_or_default(srv);
                let casemapping =
                    clients.get_server_casemapping_or_default(srv);

                if let Some(manager) =
                    clients.get_channel_discovery_manager(srv)
                {
                    let items = manager.items(&state.search, chantypes);

                    if items.is_empty() {
                        let status_msg =
                            if !clients.get_server_is_connected(srv) {
                                crate::screen::dashboard::tr(
                                    "Disconnected",
                                    "Desconectado",
                                )
                            } else {
                                match manager.status {
                                Some(
                                    data::channel_discovery::Status::Updated(_),
                                ) => crate::screen::dashboard::tr(
                                    "No channels found",
                                    "No se encontraron salas",
                                ),
                                _ => crate::screen::dashboard::tr(
                                    "Loading channels...",
                                    "Cargando salas...",
                                ),
                            }
                            };

                        vec![
                            container(
                                text(status_msg)
                                    .size(status_font_size)
                                    .style(theme::text::secondary)
                                    .font_maybe(
                                        theme::font_style::secondary(theme)
                                            .map(font::get),
                                    ),
                            )
                            .width(Length::Fill)
                            .padding(padding::vertical(6).left(6).right(6))
                            .into(),
                        ]
                    } else {
                        items
                            .into_iter()
                            .map(|(ch_name, _topic, _user_count)| {
                                let ch = target::Channel::from_str(
                                    ch_name.as_str(),
                                    chantypes,
                                    casemapping,
                                );
                                let is_active = matches!(
                                    &context,
                                    ActiveContext::Channel { server, channel, .. }
                                    if *server == srv && **channel == ch
                                );

                                let upstream = buffer::Upstream::Channel(
                                    srv.clone(),
                                    ch,
                                );
                                let item_box = container(
                                    text(ch_name.as_str())
                                        .size(font_size)
                                        .style(theme::text::primary)
                                        .font_maybe(
                                            theme::font_style::primary(theme)
                                                .map(font::get),
                                        ),
                                )
                                .width(Length::Fill)
                                .padding(padding::vertical(2).left(6).right(6))
                                .style(move |_: &Theme| {
                                    if is_active {
                                        container::Style {
                                            border: Border {
                                                color: iced::Color::from_rgb8(
                                                    0xa6, 0x8c, 0x44,
                                                ),
                                                width: 1.0,
                                                radius: 4.0.into(),
                                            },
                                            ..Default::default()
                                        }
                                    } else {
                                        container::Style::default()
                                    }
                                });

                                mouse_area(item_box)
                                    .interaction(mouse::Interaction::Pointer)
                                    .on_press(Action::OpenBuffer(upstream))
                                    .into()
                            })
                            .collect()
                    }
                } else {
                    vec![
                        container(
                            text(crate::screen::dashboard::tr(
                                "Loading channels...",
                                "Cargando salas...",
                            ))
                            .size(status_font_size)
                            .style(theme::text::secondary)
                            .font_maybe(
                                theme::font_style::secondary(theme)
                                    .map(font::get),
                            ),
                        )
                        .width(Length::Fill)
                        .padding(padding::vertical(6).left(6).right(6))
                        .into(),
                    ]
                }
            } else {
                Vec::new()
            }
        }

        Mode::Emojis => {
            let use_emoticons = crate::screen::dashboard::emoticons_enabled();


            let emoji_list: Vec<(String, String)> = if use_emoticons {
                if !query_lower.is_empty() {
                    crate::emoji::matching_emoticons(&query_lower)
                        .into_iter()
                        .map(|s| (s.to_string(), s.to_string()))
                        .collect()
                } else if state.emoji_category == crate::emoji::Category::Recent
                {
                    let converted: Vec<(String, String)> = recent_emojis
                        .iter()
                        .rev()
                        .map(|item| {
                            let disp = emojis::get(item)
                                .map(|e| {
                                    crate::emoji::emoji_to_emoticon(e)
                                        .to_string()
                                })
                                .unwrap_or_else(|| item.clone());
                            (disp, item.clone())
                        })
                        .collect();
                    if converted.is_empty() {
                        crate::emoji::emoticons_by_category(
                            crate::emoji::Category::Smileys,
                        )
                        .into_iter()
                        .map(|s| (s.to_string(), s.to_string()))
                        .collect()
                    } else {
                        converted
                    }
                } else {
                    crate::emoji::emoticons_by_category(state.emoji_category)
                        .into_iter()
                        .map(|s| (s.to_string(), s.to_string()))
                        .collect()
                }
            } else if !query_lower.is_empty() {
                crate::emoji::matching_emojis(&query_lower)
                    .into_iter()
                    .map(|e| (e.as_str().to_string(), e.as_str().to_string()))
                    .collect()
            } else if state.emoji_category == crate::emoji::Category::Recent {
                recent_emojis
                    .iter()
                    .rev()
                    .map(|s| (s.clone(), s.clone()))
                    .collect()
            } else {
                crate::emoji::emojis_by_category(state.emoji_category)
                    .into_iter()
                    .map(|e| (e.as_str().to_string(), e.as_str().to_string()))
                    .collect()
            };
            let in_recent = query_lower.is_empty()
                && state.emoji_category == crate::emoji::Category::Recent;
            let is_emoji_pinned = state.emoji_pinned;

            emoji_list
                .chunks(if use_emoticons { 3 } else { 4 })
                .map(|chunk| {
                    row(chunk.iter().map(|(s, raw_key)| {
                        let emoji_str = s.clone();
                        let emoji_remove = raw_key.clone();

                        let item_text = if use_emoticons {
                            text(s.clone())
                                .line_height(LineHeight::Relative(1.0))
                                .size(font_size)
                                .font(font::PRIMARY.clone())
                        } else {
                            text(s.clone())
                                .line_height(LineHeight::Relative(1.0))
                                .size(38)
                        };

                        let btn = button(
                            container(item_text)
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .padding(padding::bottom(if use_emoticons {
                                    0
                                } else {
                                    4
                                }))
                                .align_x(Alignment::Center)
                                .align_y(Alignment::Center),
                        )
                        .width(if use_emoticons { 68 } else { 50 })
                        .height(if use_emoticons { 40 } else { 50 })
                        .padding(0)
                        .style(move |theme, status| {
                            let mut st =
                                theme::button::secondary(theme, status, false);
                            st.background = None;
                            if is_emoji_pinned
                                && matches!(status, button::Status::Hovered)
                            {
                                st.border = Border {
                                    color: iced::Color::from_rgb8(
                                        0xa6, 0x8c, 0x44,
                                    ),
                                    width: 1.0,
                                    radius: 10.0.into(),
                                };
                            }
                            st
                        })
                        .on_press(Action::InsertEmoji(emoji_str));

                        let mut area = mouse_area(btn)
                            .on_right_press(Action::PinEmojiPicker);
                        if in_recent {
                            area = area.on_middle_press(
                                Action::RemoveRecentEmoji(emoji_remove),
                            );
                        }
                        area.into()
                    }))
                    .spacing(4)
                    .into()
                })
                .collect()
        }
    };
    let panel_side_align = match crate::screen::dashboard::load_panel_side() {
        crate::screen::dashboard::ButtonsSide::Left => Alignment::Start,
        crate::screen::dashboard::ButtonsSide::Right => Alignment::End,
    };
    let content = Column::from_vec(rows)
        .spacing(if is_emojis_mode { 4 } else { 0 })
        .align_x(panel_side_align)
        .width(if is_emojis_mode {
            Length::Shrink
        } else {
            Length::Fill
        });
    let vertical_scrollbar = if anchor_bottom {
        scrollable::Scrollbar::default()
            .anchor(scrollable::Anchor::End)
            .width(nicklist_config.scrollbar.width)
            .scroller_width(nicklist_config.scrollbar.scroller_width)
            .spacing(4)
    } else {
        scrollable::Scrollbar::default()
            .width(nicklist_config.scrollbar.width)
            .scroller_width(nicklist_config.scrollbar.scroller_width)
            .spacing(4)
    };
    let list_scroll = Scrollable::new(
        container(content)
            .width(Length::Fill)
            .align_x(if is_emojis_mode {
                Alignment::Center
            } else {
                panel_side_align
            })
            .align_y(if anchor_bottom {
                Alignment::End
            } else if is_config_mode {
                Alignment::Center
            } else {
                Alignment::Start
            }),
    )
    .id(state.scroll_id.clone())
    .on_scroll(Action::Scrolled)
    .direction(scrollable::Direction::Vertical(vertical_scrollbar))
    .width(Length::Fill)
    .height(if anchor_bottom {
        Length::Shrink
    } else {
        Length::Fill
    })
    .style(if nicklist_config.scrollbar.hidden {
        theme::scrollable::hidden
    } else {
        theme::scrollable::primary
    })
    .smooth_scroll(config.runtime.smooth_scrolling);

    let use_emoticons_cat = crate::screen::dashboard::emoticons_enabled();

    let maybe_emoji_categories: Option<Element<'a, Action>> = (is_emojis_mode
        && query_lower.is_empty())
    .then(|| {
        let cat_rows: Vec<Element<'a, Action>> = crate::emoji::Category::ALL
            .chunks(4)
            .map(|chunk| {
                row(chunk.iter().map(|&cat| {
                    let is_selected = state.emoji_category == cat;
                    let cat_label = if use_emoticons_cat {
                        match cat {
                            crate::emoji::Category::Recent => "RE",
                            crate::emoji::Category::Smileys => ":)",
                            crate::emoji::Category::People => "o/",
                            crate::emoji::Category::Animals => "=^",
                            crate::emoji::Category::Food => "c]",
                            crate::emoji::Category::Travel => "*>",
                            crate::emoji::Category::Activities => "(o)",
                            crate::emoji::Category::Objects => "[i]",
                            crate::emoji::Category::Symbols => "<3",
                        }
                    } else {
                        cat.icon()
                    };
                    let cat_text = if use_emoticons_cat {
                        text(cat_label)
                            .line_height(LineHeight::Relative(1.0))
                            .size(font_size)
                            .font(font::PRIMARY.clone())
                    } else {
                        text(cat_label)
                            .line_height(LineHeight::Relative(1.0))
                            .size(38)
                    };
                    let btn = button(
                        container(cat_text)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .padding(padding::bottom(if use_emoticons_cat {
                                0
                            } else {
                                4
                            }))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center),
                    )
                    .width(50)
                    .height(if use_emoticons_cat { 36 } else { 50 })
                    .padding(0)
                    .style(move |theme, status| {
                        let mut st =
                            theme::button::secondary(theme, status, false);
                        st.background = None;
                        st.shadow = iced::Shadow::default();
                        if is_selected {
                            st.border = iced::Border {
                                color: iced::Color::from_rgb8(0xa6, 0x8c, 0x44),
                                width: 1.0,
                                radius: if terminal {
                                    0.0.into()
                                } else {
                                    10.0.into()
                                },
                            };
                        } else {
                            st.border.width = 0.0;
                        }
                        st
                    })
                    .on_press(Action::SelectEmojiCategory(cat));
                    mouse_area(btn)
                        .on_right_press(Action::SelectEmojiCategory(
                            crate::emoji::Category::Recent,
                        ))
                        .into()
                }))
                .spacing(4)
                .into()
            })
            .collect();

        let current_cat = state.emoji_category;
        let step_category = move |forward: bool| -> crate::emoji::Category {
            let all = crate::emoji::Category::ALL;
            let idx = all.iter().position(|&c| c == current_cat).unwrap_or(0);
            let next_idx = if forward {
                (idx + 1) % all.len()
            } else {
                (idx + all.len() - 1) % all.len()
            };
            all[next_idx]
        };

        let raw_cat_box: Element<'a, Action> = if terminal {
            column![
                container(
                    Space::new().width(Length::Fill).height(Length::Fixed(1.0)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(1.0))
                .style(|_| container::Style {
                    background: Some(
                        crate::screen::dashboard::terminal_rule().into(),
                    ),
                    ..Default::default()
                }),
                container(
                    column(cat_rows).spacing(4).align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(padding::vertical(8))
                .align_x(Alignment::Center),
            ]
            .width(Length::Fill)
            .spacing(0)
            .into()
        } else {
            container(column(cat_rows).spacing(4).align_x(Alignment::Center))
                .width(Length::Fill)
                .padding(padding::vertical(6))
                .align_x(Alignment::Center)
                .style(move |theme: &Theme| {
                    if line_skin {
                        let mut st = theme::container::buffer_text_input(theme);
                        st.background =
                            Some(theme.styles().general.background.into());
                        st.border = Border {
                            radius: 10.0.into(),
                            width: 1.5,
                            color: theme.styles().buffer.background_text_input,
                        };
                        st
                    } else {
                        theme::container::buffer_text_input(theme)
                    }
                })
                .into()
        };

        decorate(raw_cat_box)
            .update(
                move |(wheel_acc, drag_start_y, last_step_at): &mut (
                    f32,
                    Option<f32>,
                    Option<std::time::Instant>,
                ),
                      inner: &mut Element<'a, Action>,
                      tree: &mut iced::advanced::widget::Tree,
                      event: &iced::Event,
                      layout: iced::advanced::Layout,
                      cursor: iced::mouse::Cursor,
                      renderer: &crate::widget::Renderer,
                      shell: &mut iced::advanced::Shell<'_, Action>,
                      viewport: &iced::Rectangle| {
                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );

                    const STEP_COOLDOWN: std::time::Duration =
                        std::time::Duration::from_millis(420);
                    const SWIPE_THRESHOLD: f32 = 28.0;

                    match event {
                        iced::Event::Mouse(
                            iced::mouse::Event::ButtonPressed {
                                button: iced::mouse::Button::Left,
                                ..
                            },
                        ) => {
                            if cursor.is_over(layout.bounds())
                                && let Some(pos) = cursor.position()
                            {
                                *drag_start_y = Some(pos.y);
                            }
                        }
                        iced::Event::Mouse(
                            iced::mouse::Event::CursorMoved { position },
                        ) => {
                            if let Some(start_y) = *drag_start_y {
                                let dy = position.y - start_y;
                                if dy.abs() >= SWIPE_THRESHOLD {
                                    *drag_start_y = None;
                                    let cooling =
                                        last_step_at.is_some_and(|t| {
                                            t.elapsed() < STEP_COOLDOWN
                                        });
                                    if !cooling {
                                        *last_step_at =
                                            Some(std::time::Instant::now());
                                        shell.publish(
                                            Action::SelectEmojiCategory(
                                                step_category(dy < 0.0),
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                        iced::Event::Mouse(
                            iced::mouse::Event::ButtonReleased(
                                iced::mouse::Button::Left,
                            ),
                        ) => {
                            *drag_start_y = None;
                        }
                        iced::Event::Mouse(
                            iced::mouse::Event::WheelScrolled { delta },
                        ) => {
                            if cursor.is_over(layout.bounds()) {
                                let step = match *delta {
                                    mouse::ScrollDelta::Lines { y, .. } => y,
                                    mouse::ScrollDelta::Pixels {
                                        y, ..
                                    } => y / 40.0,
                                };

                                if (step > 0.0 && *wheel_acc < 0.0)
                                    || (step < 0.0 && *wheel_acc > 0.0)
                                {
                                    *wheel_acc = 0.0;
                                }

                                let cooling = last_step_at.is_some_and(|t| {
                                    t.elapsed() < STEP_COOLDOWN
                                });
                                if cooling {
                                    *wheel_acc = 0.0;
                                    return;
                                }

                                *wheel_acc += step;
                                if *wheel_acc >= 1.0 {
                                    *wheel_acc = 0.0;
                                    *last_step_at =
                                        Some(std::time::Instant::now());
                                    shell.publish(Action::SelectEmojiCategory(
                                        step_category(false),
                                    ));
                                } else if *wheel_acc <= -1.0 {
                                    *wheel_acc = 0.0;
                                    *last_step_at =
                                        Some(std::time::Instant::now());
                                    shell.publish(Action::SelectEmojiCategory(
                                        step_category(true),
                                    ));
                                }
                            }
                        }
                        _ => {}
                    }
                },
            )
            .into()
    });
    let list_bubble = container(list_scroll)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(if anchor_bottom {
            Alignment::End
        } else if is_config_mode {
            Alignment::Center
        } else {
            Alignment::Start
        })
        .padding(if terminal {
            padding::top(4).bottom(0).horizontal(0)
        } else {
            padding::vertical(6).horizontal(8)
        })
        .style(move |theme: &Theme| {
            if terminal {
                container::Style::default()
            } else if line_skin {
                let mut st = theme::container::buffer_text_input(theme);
                st.background = Some(theme.styles().general.background.into());
                st.border = Border {
                    radius: 10.0.into(),
                    width: 1.5,
                    color: theme.styles().buffer.background_text_input,
                };
                st
            } else {
                theme::container::buffer_text_input(theme)
            }
        });

    let users_placeholder = if !state.search_focused && state.search.is_empty()
    {
        if state.mode == Mode::NickList
            && let Some(count) = user_count_opt
        {
            format!(
                "{count} {}",
                crate::screen::dashboard::tr("Users", "Usuarios")
            )
        } else if state.mode == Mode::ChannelList
            && let Some(srv) = &state.channel_list_server
        {
            srv.network
                .as_ref()
                .map_or_else(|| srv.name.to_string(), |n| n.name.to_string())
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    // Caja de búsqueda inferior limpia + botón menú alineado a la derecha en modo servidores/salas
    let search_input = iced::widget::stack![
        container(
            text(users_placeholder)
                .size(status_font_size)
                .style(theme::text::secondary)
                .font_maybe(
                    theme::font_style::secondary(theme).map(font::get),
                ),
        )
        .width(Length::Fill)
        .padding([4, 6])
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
        text_input("", &state.search)
            .id(state.search_id.clone())
            .on_input(Action::SearchChanged)
            .padding([4, 6])
            .width(Length::Fill)
            .style(|theme, status| {
                let mut st = theme::text_input::primary(theme, status);
                st.background = iced::Color::TRANSPARENT.into();
                st.border.width = 0.0;
                st
            }),
    ]
    .width(Length::Fill)
    .height(Length::Shrink);

    let search_icon_el: Element<'a, Action> = container(
        crate::icon::search()
            .width(15)
            .height(15)
            .style(theme::text::secondary),
    )
    .padding(padding::right(2))
    .align_y(Alignment::Center)
    .into();

    let search_row = match crate::screen::dashboard::load_panel_side() {
        crate::screen::dashboard::ButtonsSide::Left => {
            row![search_icon_el, search_input]
        }
        crate::screen::dashboard::ButtonsSide::Right => {
            row![search_input, search_icon_el]
        }
    }
    .spacing(4)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let search_focused = state.search_focused;
    let search_container: Element<'a, Action> = if terminal {
        column![
            container(
                Space::new().width(Length::Fill).height(Length::Fixed(1.0)),
            )
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(|_| container::Style {
                background: Some(
                    crate::screen::dashboard::terminal_rule().into()
                ),
                ..Default::default()
            }),
            container(search_row)
                .width(Length::Fill)
                .height(Length::Fixed(59.0))
                .padding(padding::horizontal(8))
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(
                        crate::screen::dashboard::terminal_background().into(),
                    ),
                    ..Default::default()
                }),
        ]
        .width(Length::Fill)
        .spacing(0)
        .into()
    } else {
        container(search_row)
            .width(Length::Fill)
            .height(Length::Shrink)
            .padding(padding::top(4).bottom(4).left(8).right(8))
            .style(move |theme: &Theme| {
                if line_skin {
                    let mut st = theme::container::buffer_text_input(theme);
                    st.background =
                        Some(theme.styles().general.background.into());
                    st.border = Border {
                        radius: 10.0.into(),
                        width: 1.5,
                        color: theme.styles().buffer.background_text_input,
                    };
                    st
                } else {
                    theme::container::buffer_text_input(theme)
                }
            })
            .into()
    };

    let search_box = decorate(search_container).update(
        move |_: &mut (),
              inner: &mut Element<'a, Action>,
              tree: &mut iced::advanced::widget::Tree,
              event: &iced::Event,
              layout: iced::advanced::Layout,
              cursor: iced::mouse::Cursor,
              renderer: &crate::widget::Renderer,
              shell: &mut iced::advanced::Shell<'_, Action>,
              viewport: &iced::Rectangle| {
            if let iced::Event::Mouse(iced::mouse::Event::ButtonPressed {
                button: iced::mouse::Button::Left,
                ..
            }) = event
            {
                if cursor.is_over(layout.bounds()) {
                    shell.publish(Action::FocusSearch);
                } else if search_focused {
                    shell.publish(Action::BlurSearch);
                }
            }
            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        },
    );

    if terminal {
        let mut terminal_col = column![list_bubble]
            .extend(maybe_emoji_categories)
            .spacing(8)
            .width(Length::Fill)
            .height(Length::Fill);

        if matches!(
            state.mode,
            Mode::NickList
                | Mode::BuffersList
                | Mode::ChannelList
                | Mode::Emojis
        ) {
            terminal_col = terminal_col.push(search_box);
        }

        return container(terminal_col)
            .width(Length::Fixed(width))
            .height(Length::Fill)
            .into();
    }

    let middle_bubbles = column![list_bubble]
        .extend(maybe_emoji_categories)
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill);

    let panel_col = column![middle_bubbles, search_box];

    decorate(
        container(
            panel_col
                .spacing(8)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .padding(
            padding::top(if matches!(context, ActiveContext::ConfigEditor) {
                0
            } else if !buttons_off
                && buttons_side
                    == crate::screen::dashboard::load_panel_side()
            {
                52
            } else {
                8
            })
            .bottom(if inbox_visible { 0 } else { 8 })
            .left(0)
            .right(0),
        ),
    )
    .update(
        move |_: &mut (),
              inner: &mut Element<'a, Action>,
              tree: &mut iced::advanced::widget::Tree,
              event: &iced::Event,
              layout: iced::advanced::Layout,
              cursor: iced::mouse::Cursor,
              renderer: &crate::widget::Renderer,
              shell: &mut iced::advanced::Shell<'_, Action>,
              viewport: &iced::Rectangle| {
            if (panel_mode == Mode::Emojis || opened_by_wheel)
                && let iced::Event::Mouse(iced::mouse::Event::ButtonPressed {
                    button: iced::mouse::Button::Left,
                    ..
                }) = event
                && let Some(pos) = cursor.position()
            {
                let bounds = layout.bounds();
                // Ignora la franja inferior del botón cara feliz para no hacer doble toggle
                let in_emoji_button_zone =
                    pos.x >= bounds.x && pos.y >= bounds.y;
                if !bounds.contains(pos) && !in_emoji_button_zone {
                    shell.publish(Action::ClickedOutside);
                }
            }

            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        },
    )
    .into()
}
