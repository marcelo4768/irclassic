use std::ops::Range;

use data::Config;
use data::config::buffer::text_input::KeyBindings;
use iced::widget::text::highlighter::Style;
use iced::widget::{self, container, operation, row, text, text_editor};
use iced::{Length, Task, highlighter, padding};

use crate::appearance::theme;
use crate::widget::{Element, text_editor_key_bindings};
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
    ToggleContentSearch,
    ContentSearchChanged(String),
    ContentSearchNext,
    PanelModeToggle,
    PanelModeConfig,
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
    ResizeRightPanel(f32),
    Close,
    PanelSetting(crate::buffer::right_panel::PanelSetting),
}

#[derive(Debug, Clone)]
struct Error {
    /// Zero-indexed line to mark in the editor, when available.
    line: Option<usize>,
}

impl Error {
    fn message(_message: String) -> Self {
        Self { line: None }
    }

    fn parse(error: &data::config::Error) -> Self {
        let data::config::Error::Parse(parse) = error else {
            return Self::message(error.to_string());
        };

        Self { line: parse.line }
    }
}

#[derive(Debug)]
pub struct ConfigEditor {
    id: widget::Id,
    content: text_editor::Content,
    saved_text: String,
    dirty: bool,
    search_open: bool,
    search_query: String,
    search_id: widget::Id,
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
            search_open: self.search_open,
            search_query: self.search_query.clone(),
            search_id: self.search_id.clone(),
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
            search_open: false,
            search_query: String::new(),
            search_id: widget::Id::unique(),
            error,
            right_panel: crate::buffer::right_panel::State::new(
                crate::buffer::right_panel::Mode::Config,
            ),
        }
    }

    fn jump_to_match(&mut self, advance: bool) {
        let needle = self.search_query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return;
        }
        let full = self.content.text();
        let lower = full.to_ascii_lowercase();
        let cur_line = self.content.cursor().position.line;
        let start_line = if advance { cur_line + 1 } else { cur_line };
        let lines: Vec<&str> = lower.lines().collect();
        let found = (start_line..lines.len())
            .chain(0..start_line.min(lines.len()))
            .find(|&idx| lines[idx].contains(&needle));
        if let Some(target_line) = found {
            self.content.perform(text_editor::Action::Move(
                text_editor::Motion::DocumentStart,
            ));
            for _ in 0..target_line {
                self.content.perform(text_editor::Action::Move(
                    text_editor::Motion::Down,
                ));
            }
        }
    }

    pub fn focus(&self) -> Task<Message> {
        if let Some(id) = self.right_panel.focused_input_id() {
            return operation::focus(id);
        }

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
    pub fn discard_unsaved(&mut self) {
        if self.dirty {
            self.content = text_editor::Content::with_text(&self.saved_text);
            self.dirty = false;
            self.error = None;
        }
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
            Message::ToggleContentSearch => {
                self.search_open = !self.search_open;
                if self.search_open {
                    (operation::focus(self.search_id.clone()), None)
                } else {
                    self.search_query.clear();
                    (Task::none(), None)
                }
            }
            Message::ContentSearchChanged(q) => {
                self.search_query = q;
                self.jump_to_match(false);
                (Task::none(), None)
            }
            Message::ContentSearchNext => {
                self.jump_to_match(true);
                (Task::none(), None)
            }
            Message::PanelModeToggle => {
                self.right_panel.mode =
                    if self.right_panel.mode
                        == crate::buffer::right_panel::Mode::BuffersList
                    {
                        crate::buffer::right_panel::Mode::Config
                    } else {
                        crate::buffer::right_panel::Mode::BuffersList
                    };
                self.right_panel.search.clear();
                (Task::none(), None)
            }
            Message::PanelModeConfig => {
                self.right_panel.mode =
                    crate::buffer::right_panel::Mode::Config;
                self.right_panel.search.clear();
                (Task::none(), None)
            }
            Message::Scrolled(_) => (Task::none(), None),
            Message::Close => (Task::none(), Some(Event::Close)),
            Message::RightPanel(action) => {
                use crate::buffer::right_panel::Action;

                if let Some(saved) =
                    self.right_panel.handle_add_server_action(action.clone())
                {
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
                    Action::EditServer(srv) => {
                        self.right_panel.open_edit_server(&srv);
                        (Task::none(), None)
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
                    Action::ResizeRightPanel(width) => {
                        (Task::none(), Some(Event::ResizeRightPanel(width)))
                    }
                    Action::PanelSetting(ps) => {
                        (Task::none(), Some(Event::PanelSetting(ps)))
                    }
                    action @ (Action::AiEntryChanged { .. }
                    | Action::AiEntryFocused { .. }
                    | Action::AiEntryAddAfter(_)
                    | Action::AiEntryRemove(_)
                    | Action::AiEntrySelectAll { .. }
                    | Action::AiEntryPaste { .. }
                    | Action::AiEntryPasted { .. }
                    | Action::AiEntryCopy { .. }) => {
                        if let Some(task) =
                            self.right_panel.handle_ai_action(&action)
                        {
                            (task.map(Message::RightPanel), None)
                        } else {
                            (Task::none(), None)
                        }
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
    sidebar: &'a crate::screen::dashboard::sidebar::Sidebar,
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
    let panel_width = sidebar.effective_right_panel_width(config);

    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let circle_btn = |glyph: &'static str,
                      action: Message|
     -> Element<'a, Message> {
        iced::widget::button(
            container(
                text(glyph)
                    .size(16)
                    .line_height(iced::widget::text::LineHeight::Relative(1.0))
                    .style(theme::text::primary),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::Alignment::Center)
            .align_y(iced::Alignment::Center),
        )
        .width(32)
        .height(32)
        .padding(0)
        .style(move |theme: &Theme, status| {
            let hovered =
                matches!(status, iced::widget::button::Status::Hovered);
            if line_skin {
                return iced::widget::button::Style {
                    background: None,
                    text_color: if hovered {
                        yellow
                    } else {
                        theme.styles().text.primary.color
                    },
                    border: iced::Border::default(),
                    ..Default::default()
                };
            }
            let mut bg = theme.styles().general.background;
            if hovered {
                bg.a = 0.85;
            }
            iced::widget::button::Style {
                background: Some(bg.into()),
                text_color: theme.styles().text.primary.color,
                border: iced::Border {
                    radius: 16.0.into(),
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

    let max_icon = if sidebar.is_fullscreen || sidebar.is_maximized {
        "❐"
    } else {
        "□"
    };
    let max_btn: Element<'a, Message> = if sidebar.is_fullscreen {
        circle_btn(
            max_icon,
            Message::RightPanel(
                crate::buffer::right_panel::Action::MaximizeWindow,
            ),
        )
    } else {
        iced::widget::mouse_area(circle_btn(
            max_icon,
            Message::RightPanel(
                crate::buffer::right_panel::Action::MaximizeWindow,
            ),
        ))
        .on_right_press(Message::RightPanel(
            crate::buffer::right_panel::Action::ToggleFullscreenWindow,
        ))
        .into()
    };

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
        .width(Length::Fill)
        .padding(2)
        .style(move |theme: &Theme| {
            let mut st = theme::container::buffer_text_input(theme);
            st.background = Some(theme.styles().general.background.into());
            st.border = iced::Border {
                radius: 10.0.into(),
                width: 1.5,
                color: theme.styles().buffer.background_text_input,
            };
            st
        });

    let top_bar: Element<'a, Message> = iced::widget::mouse_area(header_box)
        .on_press(Message::RightPanel(
            crate::buffer::right_panel::Action::DragWindow,
        ))
        .into();

    let content = container(editor)
        .padding(padding::top(24).bottom(if state.search_open { 8 } else { 24 }).left(55).right(55))
        .width(Length::Fill)
        .height(Length::Fill);

    let mut chat_col = iced::widget::column![content]
        .width(Length::Fill)
        .height(Length::Fill);

    if state.search_open {
        let search_inbox = container(
            iced::widget::text_input("Buscar en config.toml...", &state.search_query)
                .id(state.search_id.clone())
                .on_input(Message::ContentSearchChanged)
                .on_submit(Message::ContentSearchNext)
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::text_input::primary),
        )
        .width(Length::Fill)
        .padding(padding::top(0).left(16).right(8).bottom(8))
        .style(theme::container::buffer_text_input);
        chat_col = chat_col.push(search_inbox);
    }

    let input_font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let tri_h = (input_font_size * 1.2 + 21.0).round();
    let trio_btn = |content_el: Element<'a, Message>,
                    active: bool,
                    on_press: Message|
     -> iced::widget::Button<'a, Message, Theme, crate::widget::Renderer> {
        iced::widget::button(
            container(content_el)
                .width(Length::Fill)
                .height(Length::Fixed(tri_h))
                .align_x(iced::Alignment::Center)
                .align_y(iced::Alignment::Center),
        )
        .padding(0)
        .width(Length::FillPortion(1))
        .height(Length::Shrink)
        .style(move |theme: &Theme, status| {
            let base = theme::container::buffer_text_input(theme);
            let hovered =
                matches!(status, iced::widget::button::Status::Hovered);
            iced::widget::button::Style {
                background: Some(theme.styles().general.background.into()),
                text_color: theme.styles().text.primary.color,
                border: iced::Border {
                    radius: if line_skin {
                        10.0.into()
                    } else {
                        base.border.radius
                    },
                    width: 1.5,
                    color: if hovered || active {
                        yellow
                    } else {
                        theme.styles().buffer.background_text_input
                    },
                },
                ..Default::default()
            }
        })
        .on_press(on_press)
    };

    let save_btn: Element<'a, Message> = trio_btn(
        text("✓")
            .line_height(iced::widget::text::LineHeight::Relative(1.0))
            .size(16)
            .style(theme::text::primary)
            .into(),
        state.dirty,
        Message::Save,
    )
    .into();

    let search_btn: Element<'a, Message> = trio_btn(
        crate::icon::search()
            .width(16)
            .height(16)
            .style(theme::text::primary)
            .into(),
        state.search_open,
        Message::ToggleContentSearch,
    )
    .into();

    let right_glyph = if state.right_panel.mode
        == crate::buffer::right_panel::Mode::Config
    {
        "⚙"
    } else {
        "#"
    };
    let mode_btn: Element<'a, Message> = iced::widget::mouse_area(trio_btn(
        text(right_glyph)
            .line_height(iced::widget::text::LineHeight::Relative(1.0))
            .size(16)
            .style(theme::text::primary)
            .into(),
        false,
        Message::PanelModeToggle,
    ))
    .on_right_press(Message::PanelModeConfig)
    .into();

    let panel_left = matches!(
        crate::screen::dashboard::load_panel_side(),
        crate::screen::dashboard::ButtonsSide::Left
    );

    let trio_row = container(
        if panel_left {
            row![mode_btn, search_btn, save_btn]
        } else {
            row![save_btn, search_btn, mode_btn]
        }
        .spacing(4)
        .width(Length::Fill)
        .align_y(iced::Alignment::Center),
    )
    .width(Length::Fill);

    let panel_body = container(
        crate::buffer::right_panel::view(
            &state.right_panel,
            false,
            false,
            true,
            crate::buffer::right_panel::ActiveContext::ConfigEditor,
            &[],
            _clients,
            _models,
            sidebar,
            config,
            theme,
        )
        .map(Message::RightPanel),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    let right_column = container(
        iced::widget::column![top_bar, panel_body, trio_row]
            .spacing(8)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fixed(panel_width + 8.0))
    .height(Length::Fill)
    .padding(if panel_left {
        padding::top(8).right(0).bottom(8).left(8)
    } else {
        padding::top(8).right(8).bottom(8).left(0)
    });

    container(
        if panel_left {
            row![right_column, chat_col]
        } else {
            row![chat_col, right_column]
        }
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
