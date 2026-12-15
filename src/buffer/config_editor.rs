use std::ops::Range;

use data::Config;
use data::config::buffer::text_input::KeyBindings;
use iced::widget::text::highlighter::Style;
use iced::widget::{self, container, operation, row, text, text_editor};
use iced::{Length, Task, highlighter, padding};

use crate::appearance::theme;
use crate::widget::{Element, text_editor_key_bindings, tooltip};
use crate::{Theme, font};

#[derive(Debug, Clone)]
pub enum Message {
    Action(text_editor::Action),
    Save,
    Refresh,
    Kill(text_editor_key_bindings::Kill, bool),
    Indent(usize),
    OpenDirectory,
    OpenConfigFile,
    Saved(String, Result<(), String>),
    RightPanel(crate::buffer::right_panel::Action),
    Scrolled(iced::widget::scrollable::Viewport),
    Close,
}

pub enum Event {
    ConfigSaved,
    SaveAndReloadConfig,
    OpenBuffer(data::buffer::Upstream),
    CloseOrDisconnectBuffer(data::buffer::Upstream),
    ClearBuffer(data::buffer::Upstream),
    OpenChannelList(data::Server),
    IgnoreQuery(data::Server, data::target::Query),
    SidebarAction(crate::screen::dashboard::sidebar::Message),
    ConnectServer(data::Server),
    DisconnectServer(data::Server),
    RemoveServerFromPanel(data::Server),
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    Close,
}

#[derive(Debug, Clone)]
struct Error {
    /// Single-line summary shown in the footer.
    message: String,
    /// Full rendered error shown on hover, when available.
    details: Option<String>,
    /// Zero-indexed line to mark in the editor, when available.
    line: Option<usize>,
}

impl Error {
    fn message(message: String) -> Self {
        Self {
            message,
            details: None,
            line: None,
        }
    }

    fn parse(error: &data::config::Error) -> Self {
        let data::config::Error::Parse(parse) = error else {
            return Self::message(error.to_string());
        };

        Self {
            message: match parse.line {
                Some(line) => format!("line {}: {}", line + 1, parse.message),
                None => parse.message.clone(),
            },
            details: Some(parse.details.clone()),
            line: parse.line,
        }
    }
}

#[derive(Debug)]
pub struct ConfigEditor {
    id: widget::Id,
    content: text_editor::Content,
    saved_text: String,
    dirty: bool,
    error: Option<Error>,
    pub right_panel: crate::buffer::right_panel::State,
}

impl Clone for ConfigEditor {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),
            content: text_editor::Content::with_text(&self.content.text()),
            saved_text: self.saved_text.clone(),
            dirty: self.dirty,
            error: self.error.clone(),
            right_panel: self.right_panel.clone(),
        }
    }
}

impl Default for ConfigEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigEditor {
    pub fn new() -> Self {
        let (text, error) = read_config();

        Self {
            id: widget::Id::unique(),
            content: text_editor::Content::with_text(&text),
            saved_text: text,
            dirty: false,
            error,
            right_panel: crate::buffer::right_panel::State::new(
                crate::buffer::right_panel::Mode::BuffersList,
            ),
        }
    }

    pub fn focus(&self) -> Task<Message> {
        let id = self.id.clone();

        operation::is_focused(id.clone()).then(move |is_focused| {
            if is_focused {
                Task::none()
            } else {
                operation::focus(id.clone())
            }
        })
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.dirty
    }

    fn is_dirty(&self) -> bool {
        self.content.text() != self.saved_text
    }

    pub fn config_reloaded(&mut self, error: Option<&data::config::Error>) {
        self.error = error.map(Error::parse);
    }

    fn move_cursor(&mut self, motion: text_editor::Motion) {
        let action = text_editor::Action::Move(motion);
        self.content.perform(action);
    }

    pub fn scroll_up_page(&mut self) {
        self.move_cursor(text_editor::Motion::PageUp);
    }

    pub fn scroll_down_page(&mut self) {
        self.move_cursor(text_editor::Motion::PageDown);
    }

    pub fn scroll_to_start(&mut self) {
        self.move_cursor(text_editor::Motion::DocumentStart);
    }

    pub fn scroll_to_end(&mut self) {
        self.move_cursor(text_editor::Motion::DocumentEnd);
    }

    pub fn update(
        &mut self,
        message: Message,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        match message {
            Message::Action(action) => {
                let is_edit = action.is_edit();

                if is_edit {
                    self.error = None;
                }

                self.content.perform(action);

                if is_edit {
                    self.dirty = self.is_dirty();
                }

                (Task::none(), None)
            }
            Message::Indent(n) => {
                self.content.perform(text_editor::Action::Edit(
                    text_editor::Edit::Paste(std::sync::Arc::new(
                        " ".repeat(n),
                    )),
                ));

                self.error = None;
                self.dirty = self.is_dirty();

                (Task::none(), None)
            }
            Message::Kill(kill, save_to_clipboard) => {
                let task = text_editor_key_bindings::perform_kill(
                    &mut self.content,
                    kill,
                    save_to_clipboard,
                    config.buffer.text_input.kill_to_clipboard,
                );

                self.dirty = self.is_dirty();
                self.error = None;

                (task, None)
            }
            Message::Refresh => {
                let (text, error) = read_config();

                self.content = text_editor::Content::with_text(&text);
                self.saved_text = text;
                self.dirty = false;
                self.error = error;

                (Task::none(), None)
            }
            Message::Save => {
                let contents = self.content.text();
                let saved_text = contents.clone();

                (
                    Task::perform(
                        async move {
                            tokio::fs::write(Config::path(), contents)
                                .await
                                .map_err(|error| error.to_string())
                        },
                        move |result| Message::Saved(saved_text, result),
                    ),
                    None,
                )
            }
            Message::OpenDirectory => {
                let _ = crate::open_url::open(Config::config_dir());

                (Task::none(), None)
            }
            Message::OpenConfigFile => {
                let _ = crate::open_url::open(Config::path());

                (Task::none(), None)
            }
            Message::Saved(saved_text, Ok(())) => {
                self.saved_text = saved_text;
                self.dirty = self.is_dirty();
                self.error = None;

                (Task::none(), Some(Event::ConfigSaved))
            }
            Message::Saved(_, Err(error)) => {
                self.error = Some(Error::message(error));

                (Task::none(), None)
            }
            Message::Scrolled(_) => (Task::none(), None),
            Message::Close => (Task::none(), Some(Event::Close)),
            Message::RightPanel(action) => {
                use crate::buffer::right_panel::Action;
                use crate::screen::dashboard::sidebar;

                match action {
                    Action::ToggleFullscreenWindow => {
                        (Task::none(), Some(Event::ToggleFullscreenWindow))
                    }
                    Action::MenuSaveAndReloadConfig => {
                        (Task::none(), Some(Event::SaveAndReloadConfig))
                    }
                    Action::SearchChanged(q) => {
                        self.right_panel.search = q;
                        (Task::none(), None)
                    }
                    Action::FocusSearch => {
                        self.right_panel.search_focused = true;
                        (
                            iced::widget::operation::focus(
                                self.right_panel.search_id.clone(),
                            ),
                            None,
                        )
                    }
                    Action::BlurSearch => {
                        self.right_panel.search_focused = false;
                        (Task::none(), None)
                    }
                    Action::Scrolled(scroll) => {
                        self.right_panel.viewport_height =
                            scroll.viewport.bounds.height;
                        (Task::none(), None)
                    }
                    Action::OpenBuffer(upstream) => {
                        (Task::none(), Some(Event::OpenBuffer(upstream)))
                    }
                    Action::CloseOrDisconnectBuffer(upstream) => (
                        Task::none(),
                        Some(Event::CloseOrDisconnectBuffer(upstream)),
                    ),
                    Action::ClearBuffer(upstream) => {
                        (Task::none(), Some(Event::ClearBuffer(upstream)))
                    }
                    Action::OpenChannelList(srv) => {
                        self.right_panel.channel_list_server =
                            Some(srv.clone());
                        self.right_panel.mode =
                            crate::buffer::right_panel::Mode::ChannelList;
                        self.right_panel.search.clear();
                        (Task::none(), Some(Event::OpenChannelList(srv)))
                    }
                    Action::IgnoreQuery(srv, q) => {
                        (Task::none(), Some(Event::IgnoreQuery(srv, q)))
                    }
                    Action::ConnectServer(srv) => {
                        (Task::none(), Some(Event::ConnectServer(srv)))
                    }
                    Action::DisconnectServer(srv) => {
                        (Task::none(), Some(Event::DisconnectServer(srv)))
                    }
                    Action::RemoveServerFromPanel(srv) => {
                        (Task::none(), Some(Event::RemoveServerFromPanel(srv)))
                    }
                    Action::MinimizeWindow => {
                        (Task::none(), Some(Event::MinimizeWindow))
                    }
                    Action::MaximizeWindow => {
                        (Task::none(), Some(Event::MaximizeWindow))
                    }
                    Action::CloseWindow => {
                        (Task::none(), Some(Event::CloseWindow))
                    }
                    Action::DragWindow => {
                        (Task::none(), Some(Event::DragWindow))
                    }
                    _ => (Task::none(), None),
                }
            }
        }
    }
}

fn read_config() -> (String, Option<Error>) {
    match std::fs::read_to_string(Config::path()) {
        Ok(text) => (text, None),
        Err(error) => (String::new(), Some(Error::message(error.to_string()))),
    }
}

pub fn view<'a>(
    state: &'a ConfigEditor,
    _clients: &'a data::client::Map,
    _models: &'a data::history::model::Manager,
    _sidebar: &'a crate::screen::dashboard::sidebar::Sidebar,
    config: &'a Config,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let editor = text_editor(&state.content)
        .id(state.id.clone())
        .padding(8)
        .height(Length::Fill)
        .font(font::CODE.clone())
        .style(theme::text_editor::primary)
        .on_action(Message::Action)
        .key_binding(move |key_press| {
            if !key_press.is_focused {
                return None;
            }

            if matches!(
                config.buffer.text_input.key_bindings,
                KeyBindings::Emacs
            ) && let Some(binding) =
                text_editor_key_bindings::emacs(&key_press, |kill| {
                    text_editor::Binding::Custom(Message::Kill(kill, true))
                })
            {
                return Some(binding);
            }

            if let Some(binding) = text_editor_key_bindings::platform_kill(
                &key_press,
                state.content.selection().is_some(),
                |kill| text_editor::Binding::Custom(Message::Kill(kill, false)),
            ) {
                return Some(binding);
            }

            if matches!(
                key_press.key.as_ref(),
                iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab)
            ) && !key_press.modifiers.shift()
                && !key_press.modifiers.control()
                && !key_press.modifiers.alt()
                && !key_press.modifiers.logo()
            {
                return Some(match config.config_editor.indent {
                    data::config::config_editor::Indent::Tab => {
                        text_editor::Binding::Insert('\t')
                    }
                    data::config::config_editor::Indent::Spaces(n) => {
                        text_editor::Binding::Custom(Message::Indent(n))
                    }
                });
            }

            text_editor::Binding::from_key_press(key_press)
        })
        .highlight_with::<ConfigParser>(
            Settings {
                inner: highlighter::Settings {
                    token: "toml".to_owned(),
                },
                error_line: state.error.as_ref().and_then(|error| error.line),
            },
            config_highlight,
        );

    let yellow = iced::Color::from_rgb8(0xe7, 0xc5, 0x5d);
    let panel_width = config
        .buffer
        .channel
        .nicklist
        .width
        .unwrap_or(228.0)
        .max(228.0);

    let circle_btn = |glyph: &'static str,
                      action: Message|
     -> Element<'a, Message> {
        iced::widget::button(
            container(
                text(glyph)
                    .size(13)
                    .line_height(iced::widget::text::LineHeight::Relative(1.0))
                    .style(|_| iced::widget::text::Style {
                        color: Some(iced::Color::BLACK),
                    }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::Alignment::Center)
            .align_y(iced::Alignment::Center),
        )
        .width(26)
        .height(26)
        .padding(0)
        .style(move |theme: &Theme, status| {
            let mut bg = theme.styles().general.background;
            let hovered =
                matches!(status, iced::widget::button::Status::Hovered);
            if hovered {
                bg.a = 0.85;
            }
            iced::widget::button::Style {
                background: Some(bg.into()),
                text_color: iced::Color::BLACK,
                border: iced::Border {
                    radius: 13.0.into(),
                    width: if hovered { 1.5 } else { 0.0 },
                    color: if hovered {
                        yellow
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

    let drag_area = iced::widget::mouse_area(
        iced::widget::Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(26.0)),
    )
    .on_press(Message::RightPanel(
        crate::buffer::right_panel::Action::DragWindow,
    ));

    let max_btn = iced::widget::mouse_area(circle_btn(
        "□",
        Message::RightPanel(crate::buffer::right_panel::Action::MaximizeWindow),
    ))
    .on_right_press(Message::RightPanel(
        crate::buffer::right_panel::Action::ToggleFullscreenWindow,
    ));

    let header_row = row![
        drag_area,
        circle_btn(
            "─",
            Message::RightPanel(
                crate::buffer::right_panel::Action::MinimizeWindow,
            ),
        ),
        max_btn,
        circle_btn(
            "✕",
            Message::RightPanel(
                crate::buffer::right_panel::Action::CloseWindow,
            ),
        ),
    ]
    .spacing(5)
    .width(Length::Fill)
    .align_y(iced::Alignment::Center);

    let header_box = container(header_row)
        .width(Length::Fixed(panel_width))
        .padding(5)
        .style(theme::container::buffer_text_input);

    let top_bar = iced::widget::mouse_area(
        container(header_box)
            .width(Length::Fill)
            .padding(padding::top(8).right(8).left(8).bottom(0))
            .align_x(iced::alignment::Horizontal::Right),
    )
    .on_press(Message::RightPanel(
        crate::buffer::right_panel::Action::DragWindow,
    ));

    let content = container(editor)
        .padding(padding::top(50).bottom(50).left(55).right(55))
        .width(Length::Fill)
        .height(Length::Fill);

    let action_btn = |glyph: &'static str,
                      tip: &'static str,
                      msg: Message|
     -> Element<'a, Message> {
        tooltip(
            iced::widget::button(
                container(
                    text(glyph)
                        .line_height(iced::widget::text::LineHeight::Relative(
                            1.0,
                        ))
                        .size(18)
                        .style(theme::text::primary),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::Alignment::Center)
                .align_y(iced::Alignment::Center),
            )
            .padding(0)
            .width(36)
            .height(36)
            .style(move |theme: &Theme, status| {
                let base = theme::container::buffer_text_input(theme);
                let hovered =
                    matches!(status, iced::widget::button::Status::Hovered);
                iced::widget::button::Style {
                    background: base.background,
                    text_color: theme.styles().text.primary.color,
                    border: iced::Border {
                        radius: 18.0.into(),
                        width: if hovered { 1.5 } else { 0.0 },
                        color: if hovered {
                            yellow
                        } else {
                            iced::Color::TRANSPARENT
                        },
                    },
                    ..Default::default()
                }
            })
            .on_press(msg),
            config.tooltips.show_for_buttons().then_some(tip),
            tooltip::Position::Top,
            theme,
        )
    };

    let mut bottom_buttons = row![].spacing(8).align_y(iced::Alignment::Center);
    if state.dirty {
        bottom_buttons = bottom_buttons.push(action_btn(
            "✓",
            "Guardar cambios",
            Message::Save,
        ));
    }
    bottom_buttons = bottom_buttons.push(action_btn(
        "✕",
        "Cerrar",
        Message::Close,
    ));

    let floating_controls = container(bottom_buttons)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding::right(16).bottom(8))
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom);

    container(
        iced::widget::stack![content, top_bar, floating_controls]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(|theme: &Theme| container::Style {
        background: Some(theme.styles().general.background.into()),
        border: iced::Border {
            radius: 24.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

#[derive(Debug, Clone, PartialEq)]
struct Settings {
    inner: highlighter::Settings,
    /// Zero-indexed line of a config parse error, marked as an error.
    error_line: Option<usize>,
}

enum Code {
    Syntax(iced::Code),
    Error,
}

// iced toml parser, with the config error lines.
struct ConfigParser {
    inner: highlighter::Parser,
    error_line: Option<usize>,
}

type ConfigCodeIterator<'a> =
    Box<dyn Iterator<Item = (Range<usize>, Code)> + 'a>;

impl ConfigParser {
    fn new(settings: &Settings) -> Self {
        Self {
            inner: highlighter::Parser::new(&settings.inner),
            error_line: settings.error_line,
        }
    }

    fn update(&mut self, settings: &Settings) {
        self.inner.update(&settings.inner);
        self.error_line = settings.error_line;
    }

    fn change_line(&mut self, line: usize) {
        self.inner.change_line(line);
    }

    fn parse_line(&mut self, line: &str) -> ConfigCodeIterator<'_> {
        if Some(self.inner.current_line()) == self.error_line {
            self.inner.parse_line(line).for_each(drop);

            Box::new(std::iter::once((0..line.len(), Code::Error)))
        } else {
            Box::new(
                self.inner
                    .parse_line(line)
                    .map(|(range, code)| (range, Code::Syntax(code))),
            )
        }
    }

    fn current_line(&self) -> usize {
        self.inner.current_line()
    }
}

impl text::Parser for ConfigParser {
    type Settings = Settings;
    type Output = Code;
    type Iterator<'a> = ConfigCodeIterator<'a>;

    fn new(settings: &Self::Settings) -> Self {
        Self::new(settings)
    }

    fn update(&mut self, new_settings: &Self::Settings) {
        self.update(new_settings);
    }

    fn change_line(&mut self, line: usize) {
        self.change_line(line);
    }

    fn parse_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.parse_line(line)
    }

    fn current_line(&self) -> usize {
        self.current_line()
    }
}

fn config_highlight(output: Code, theme: &Theme) -> Style {
    let background =
        data::appearance::theme::to_hsl(theme.styles().general.background);

    let syntax_theme = if background.lightness < 0.5 {
        iced::Theme::SolarizedDark
    } else {
        iced::Theme::SolarizedLight
    };

    match output {
        Code::Syntax(code) => code.highlight(&syntax_theme),
        Code::Error => Style {
            color: Some(theme.styles().text.error.color),
            style: None,
        },
    }
}
