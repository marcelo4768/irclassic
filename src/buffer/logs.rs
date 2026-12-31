use data::buffer::BuffersContext;
use data::history::{self, model, storage};
use data::message::{self, Limit, Temporal};
use data::{Config, Image, Server, client, preview};
use iced::widget::{self, button, container, row, text, text_editor};
use iced::{Alignment, Length, Size, Task, padding};

use super::{context_menu, scroll_view};
use crate::widget::{Element, decorate};
use crate::{Theme, font, theme};

pub const ARROW_SCROLL_STEP: f32 = 38.0;

#[derive(Debug, Clone)]
pub enum Message {
    ScrollView(scroll_view::Message),
    EditorAction(text_editor::Action),
    SyncLogs,
    Close,
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    ScrollBy(f32),
    CopySelection,
    RightPanel(crate::buffer::right_panel::Action),
    ToggleContentSearch,
    ContentSearchChanged(String),
    ContentSearchNext,
    PanelModeBuffers,
    PanelModeConfig,
}

pub enum Event {
    ContextMenu(context_menu::Event),
    MarkAsRead,
    OpenUrl(String),
    ImagePreview(Image),
    ExpandMessage(message::Time, history::Id),
    ContractMessage(message::Time, history::Id),
    Close,
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    ResizeRightPanel(f32),
    PanelSetting(crate::buffer::right_panel::PanelSetting),
    SaveAndReloadConfig,
    OpenServerStatus(Server),
    OpenBuffer(data::buffer::Upstream),
}

pub fn view<'a>(
    state: &'a Logs,
    clients: &'a client::Map,
    _models: &'a model::Manager,
    sidebar: &'a crate::screen::dashboard::sidebar::Sidebar,
    config: &'a Config,
    theme: &'a Theme,
    _channels_context: &'a dyn context_menu::ChannelsContext,
) -> Element<'a, Message> {
    let editor = text_editor(&state.content)
        .id(state.editor_id.clone())
        .padding(8)
        .height(Length::Fill)
        .font(font::CODE.clone())
        .style(theme::text_editor::primary)
        .on_action(Message::EditorAction);

    let yellow = iced::Color::from_rgb8(0xe7, 0xc5, 0x5d);
    let panel_width = sidebar.effective_right_panel_width(config);

    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let circle_btn = |glyph: &'static str,
                      action: Message|
     -> Element<'a, Message> {
        button(
            container(
                text(glyph)
                    .size(16)
                    .line_height(iced::widget::text::LineHeight::Relative(1.0))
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
            button::Style {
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
    .on_press(Message::DragWindow);

    let max_icon = if sidebar.is_fullscreen || sidebar.is_maximized {
        "❐"
    } else {
        "□"
    };
    let max_btn: Element<'a, Message> = if sidebar.is_fullscreen {
        circle_btn(max_icon, Message::MaximizeWindow)
    } else {
        iced::widget::mouse_area(circle_btn(
            max_icon,
            Message::MaximizeWindow,
        ))
        .on_right_press(Message::ToggleFullscreenWindow)
        .into()
    };

    let header_row = row![
        drag_area,
        circle_btn("─", Message::MinimizeWindow),
        max_btn,
        circle_btn("✕", Message::CloseWindow),
    ]
    .spacing(5)
    .width(Length::Fill)
    .align_y(Alignment::Center);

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
        .on_press(Message::DragWindow)
        .into();


    #[derive(Default)]
    struct LogsDragState {
        dragging: bool,
        last_cursor: Option<iced::Point>,
        last_tick: Option<std::time::Instant>,
    }

    let interactive_editor = decorate(
        container(editor)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(
                padding::top(24)
                    .bottom(if state.search_open { 8 } else { 24 })
                    .left(55)
                    .right(55),
            ),
    )
    .update(
        |state: &mut LogsDragState,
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

            let bounds = layout.bounds();
            match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed {
                    button: iced::mouse::Button::Left,
                    ..
                }) => {
                    if cursor.is_over(bounds) {
                        state.dragging = true;
                        state.last_cursor = cursor.position();
                    }
                }
                iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                    position,
                }) => {
                    state.last_cursor = Some(*position);
                    if state.dragging {
                        let edge = 55.0;
                        if position.y <= bounds.y + edge
                            || position.y >= bounds.y + bounds.height - edge
                        {
                            shell.request_redraw();
                        }
                    }
                }
                iced::Event::Window(iced::window::Event::RedrawRequested(
                    _,
                )) => {
                    if state.dragging
                        && let Some(pos) = state.last_cursor
                    {
                        let edge = 55.0;
                        let can_tick = state.last_tick.is_none_or(|t| {
                            t.elapsed() >= std::time::Duration::from_millis(45)
                        });
                        if can_tick
                            && (pos.y <= bounds.y + edge
                                || pos.y >= bounds.y + bounds.height - edge)
                        {
                            state.last_tick = Some(std::time::Instant::now());
                            let dir = if pos.y <= bounds.y + edge {
                                -1.0
                            } else {
                                1.0
                            };
                            shell.publish(Message::ScrollBy(dir));
                            shell.request_redraw();
                        }
                    }
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => {
                    if state.dragging {
                        state.dragging = false;
                        shell.publish(Message::CopySelection);
                    }
                }
                _ => {}
            }
        },
    );

    let mut chat_col = iced::widget::column![interactive_editor]
        .width(Length::Fill)
        .height(Length::Fill);
    let input_font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    if state.search_open {
        let search_box = container(
            iced::widget::text_input("Buscar en logs...", &state.search_query)
                .id(state.search_id.clone())
                .on_input(Message::ContentSearchChanged)
                .on_submit(Message::ContentSearchNext)
                .size(input_font_size)
                .font(font::PRIMARY.clone().into())
                .padding([8, 12])
                .width(Length::Fill)
                .style(|theme, status| {
                    let mut st = theme::text_input::primary(theme, status);
                    st.background = iced::Color::TRANSPARENT.into();
                    st.border.width = 0.0;
                    st
                }),
        )
        .width(Length::Fill)
        .style(move |theme: &Theme| {
            if line_skin {
                let mut st = theme::container::buffer_text_input(theme);
                st.background = Some(theme.styles().general.background.into());
                st.border = iced::Border {
                    radius: 10.0.into(),
                    width: 1.5,
                    color: theme.styles().buffer.background_text_input,
                };
                st
            } else {
                theme::container::buffer_text_input(theme)
            }
        });
        let search_inbox = container(search_box)
            .width(Length::Fill)
            .padding(padding::top(0).left(8).right(8).bottom(8));
        chat_col = chat_col.push(search_inbox);
    }
    let tri_h = (input_font_size * 1.2 + 21.0).round();
    let tri_icon_sz = input_font_size + 3.0;
    let trio_btn = |content_el: Element<'a, Message>,
                    active: bool,
                    on_press: Message|
     -> Element<'a, Message> {
        button(
            container(content_el)
                .width(Length::Fill)
                .height(Length::Fixed(tri_h))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .width(Length::FillPortion(1))
        .height(Length::Shrink)
        .style(move |theme: &Theme, status| {
            let base = theme::container::buffer_text_input(theme);
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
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
        .into()
    };
    let search_btn = trio_btn(
        crate::icon::search()
            .width(tri_icon_sz)
            .height(tri_icon_sz)
            .style(theme::text::secondary)
            .into(),
        state.search_open,
        Message::ToggleContentSearch,
    );
    let buffers_btn = trio_btn(
        text("#")
            .line_height(iced::widget::text::LineHeight::Relative(1.0))
            .size(tri_icon_sz)
            .font(font::PRIMARY.clone())
            .style(theme::text::secondary)
            .into(),
        state.right_panel.mode
            == crate::buffer::right_panel::Mode::BuffersList,
        Message::PanelModeBuffers,
    );
    let config_btn = trio_btn(
        crate::icon::settings()
            .size(tri_icon_sz)
            .style(theme::text::secondary)
            .into(),
        state.right_panel.mode == crate::buffer::right_panel::Mode::Config,
        Message::PanelModeConfig,
    );
    let panel_left = matches!(
        crate::screen::dashboard::load_panel_side(),
        crate::screen::dashboard::ButtonsSide::Left
    );
    let trio_row = container(
        if panel_left {
            row![config_btn, buffers_btn, search_btn]
        } else {
            row![search_btn, buffers_btn, config_btn]
        }
        .spacing(4)
        .width(Length::Fill)
        .align_y(Alignment::Center),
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
            clients,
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

pub struct Logs {
    pub scroll_view: scroll_view::State,
    editor_id: widget::Id,
    content: text_editor::Content,
    rendered_count: usize,
    search_open: bool,
    search_query: String,
    search_id: widget::Id,
    pub right_panel: crate::buffer::right_panel::State,
}

impl std::fmt::Debug for Logs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Logs")
            .field("rendered_count", &self.rendered_count)
            .finish()
    }
}

impl Clone for Logs {
    fn clone(&self) -> Self {
        Self {
            scroll_view: self.scroll_view.clone(),
            editor_id: self.editor_id.clone(),
            content: text_editor::Content::with_text(&self.content.text()),
            rendered_count: self.rendered_count,
            search_open: self.search_open,
            search_query: self.search_query.clone(),
            search_id: self.search_id.clone(),
            right_panel: self.right_panel.clone(),
        }
    }
}

fn format_logs_plain(
    models: &model::Manager,
    config: &Config,
) -> (String, usize) {
    let limit = Limit::Bottom(2000);
    let mut lines = Vec::new();

    if let Some(model::View {
        old_messages,
        new_messages,
        ..
    }) = models.view(history::KindRef::Logs, &limit, config)
    {
        for message in old_messages.iter().chain(&new_messages) {
            if let message::Source::Internal(message::source::Internal::Logs(
                level,
            )) = &message.inner.source
            {
                let ts = config
                    .buffer
                    .format_timestamp(&message.time().utc)
                    .unwrap_or_default();
                let lvl = if config.buffer.nickname.alignment.is_right() {
                    format!("{level: >5}")
                } else {
                    format!("{level: <5}")
                };
                if ts.is_empty() {
                    lines.push(format!("{lvl} {}", message.inner.text()));
                } else {
                    lines.push(format!("{ts} {lvl} {}", message.inner.text()));
                }
            }
        }
    }

    let count = lines.len();
    (lines.join("\n"), count)
}

impl Logs {
    pub fn new(
        pane_size: Size,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Self {
        let initial_text = std::fs::read_to_string(
            data::environment::data_dir().join("logs.txt"),
        )
        .unwrap_or_default();
        let mut content = text_editor::Content::with_text(&initial_text);
        content.perform(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        ));

        Self {
            scroll_view: scroll_view::State::new(
                pane_size,
                history::Kind::Logs,
                storage,
                config,
            ),
            editor_id: widget::Id::unique(),
            content,
            rendered_count: 0,
            search_open: false,
            search_query: String::new(),
            search_id: widget::Id::unique(),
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
            return iced::widget::operation::focus(id);
        }

        let id = self.editor_id.clone();
        let focus_task = iced::widget::operation::is_focused(id.clone()).then(
            move |is_focused| {
                if is_focused {
                    Task::none()
                } else {
                    iced::widget::operation::focus(id.clone())
                }
            },
        );

        Task::batch([Task::done(Message::SyncLogs), focus_task])
    }

    pub fn update(
        &mut self,
        message: Message,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        models: &model::Manager,
        storage: &mut storage::Manager,
        previews: &preview::Collection,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        let (plain, count) = format_logs_plain(models, config);
        if count != self.rendered_count {
            self.content = text_editor::Content::with_text(&plain);
            self.content.perform(text_editor::Action::Move(
                text_editor::Motion::DocumentEnd,
            ));
            self.rendered_count = count;
        }
        match message {
            Message::EditorAction(action) => {
                // Solo permitir acciones de cursor, selección y desplazamiento (solo lectura)
                if !action.is_edit() {
                    self.content.perform(action);
                    if let Some(selected) = self.content.selection()
                        && !selected.is_empty()
                    {
                        return (
                            Task::batch([
                                iced::clipboard::write(selected.clone())
                                    .discard(),
                                iced::clipboard::write_primary(selected)
                                    .discard(),
                            ]),
                            None,
                        );
                    }
                }
                (Task::none(), None)
            }
            Message::CopySelection => {
                if let Some(selected) = self.content.selection()
                    && !selected.is_empty()
                {
                    return (
                        Task::batch([
                            iced::clipboard::write(selected.clone()).discard(),
                            iced::clipboard::write_primary(selected).discard(),
                        ]),
                        None,
                    );
                }
                (Task::none(), None)
            }
            Message::ScrollBy(delta_y) => {
                let motion = if delta_y < 0.0 {
                    text_editor::Motion::Up
                } else {
                    text_editor::Motion::Down
                };
                if self.content.selection().is_some() {
                    self.content.perform(text_editor::Action::Select(motion));
                } else {
                    self.content.perform(text_editor::Action::Move(motion));
                }
                (Task::none(), None)
            }

            Message::ScrollView(message) => {
                let (command, event) = self.scroll_view.update(
                    message,
                    &mut None,
                    false,
                    history::KindRef::Logs,
                    None,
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
                    scroll_view::Event::OpenBuffer(..) => None,
                    scroll_view::Event::GoToMessage(..) => None,
                    scroll_view::Event::RequestOlderChathistory => None,
                    scroll_view::Event::PreviewChanged => None,
                    scroll_view::Event::HidePreview(..) => None,
                    scroll_view::Event::MarkAsRead => Some(Event::MarkAsRead),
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
            Message::Close => (Task::none(), Some(Event::Close)),
            Message::MinimizeWindow => {
                (Task::none(), Some(Event::MinimizeWindow))
            }
            Message::MaximizeWindow => {
                (Task::none(), Some(Event::MaximizeWindow))
            }
            Message::ToggleFullscreenWindow => {
                (Task::none(), Some(Event::ToggleFullscreenWindow))
            }
            Message::CloseWindow => (Task::none(), Some(Event::CloseWindow)),
            Message::DragWindow => (Task::none(), Some(Event::DragWindow)),
            Message::SyncLogs => (Task::none(), None),
            Message::ToggleContentSearch => {
                self.search_open = !self.search_open;
                if self.search_open {
                    (iced::widget::operation::focus(self.search_id.clone()), None)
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
            Message::PanelModeBuffers => {
                self.right_panel.mode =
                    crate::buffer::right_panel::Mode::BuffersList;
                self.right_panel.search.clear();
                (Task::none(), None)
            }
            Message::PanelModeConfig => {
                self.right_panel.mode =
                    crate::buffer::right_panel::Mode::Config;
                self.right_panel.search.clear();
                (Task::none(), None)
            }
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
                crate::buffer::right_panel::Action::OpenBuffer(upstream) => {
                    (Task::none(), Some(Event::OpenBuffer(upstream)))
                }
                crate::buffer::right_panel::Action::PanelSetting(ps) => {
                    (Task::none(), Some(Event::PanelSetting(ps)))
                }
                crate::buffer::right_panel::Action::MinimizeWindow => {
                    (Task::none(), Some(Event::MinimizeWindow))
                }
                crate::buffer::right_panel::Action::MaximizeWindow => {
                    (Task::none(), Some(Event::MaximizeWindow))
                }
                crate::buffer::right_panel::Action::ToggleFullscreenWindow => {
                    (Task::none(), Some(Event::ToggleFullscreenWindow))
                }
                crate::buffer::right_panel::Action::CloseWindow => {
                    (Task::none(), Some(Event::CloseWindow))
                }
                crate::buffer::right_panel::Action::DragWindow => {
                    (Task::none(), Some(Event::DragWindow))
                }
                crate::buffer::right_panel::Action::ResizeRightPanel(width) => {
                    (Task::none(), Some(Event::ResizeRightPanel(width)))
                }
                action @ (crate::buffer::right_panel::Action::AiEntryChanged { .. }
                | crate::buffer::right_panel::Action::AiEntryFocused { .. }
                | crate::buffer::right_panel::Action::AiEntryAddAfter(_)
                | crate::buffer::right_panel::Action::AiEntryRemove(_)
                | crate::buffer::right_panel::Action::AiEntrySelectAll { .. }
                | crate::buffer::right_panel::Action::AiEntryPaste { .. }
                | crate::buffer::right_panel::Action::AiEntryPasted { .. }
                | crate::buffer::right_panel::Action::AiEntryCopy { .. }) => {
                    if let Some(task) = self.right_panel.handle_ai_action(&action) {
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
