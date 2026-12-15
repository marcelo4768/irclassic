use data::buffer::BuffersContext;
use data::history::{self, model, storage};
use data::message::{self, Limit, Temporal};
use data::{Config, Image, client, preview};
use iced::widget::{self, button, container, row, stack, text, text_editor};
use iced::{Alignment, Length, Size, Task, padding};

use super::{context_menu, scroll_view};
use crate::widget::{Element, decorate, tooltip};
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
}

pub fn view<'a>(
    state: &'a Logs,
    _models: &'a model::Manager,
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
        button(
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
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .width(26)
        .height(26)
        .padding(0)
        .style(move |theme: &Theme, status| {
            let mut bg = theme.styles().general.background;
            let hovered = matches!(status, button::Status::Hovered);
            if hovered {
                bg.a = 0.85;
            }
            button::Style {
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
    .on_press(Message::DragWindow);

    let max_btn =
        iced::widget::mouse_area(circle_btn("□", Message::MaximizeWindow))
            .on_right_press(Message::ToggleFullscreenWindow);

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
        .width(Length::Fixed(panel_width))
        .padding(5)
        .style(theme::container::buffer_text_input);

    let top_bar = iced::widget::mouse_area(
        container(header_box)
            .width(Length::Fill)
            .padding(padding::top(8).right(8).left(8).bottom(0))
            .align_x(iced::alignment::Horizontal::Right),
    )
    .on_press(Message::DragWindow);

    let close_btn = tooltip(
        button(
            container(
                text("✕")
                    .line_height(iced::widget::text::LineHeight::Relative(1.0))
                    .size(18)
                    .style(theme::text::primary),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .width(36)
        .height(36)
        .style(move |theme: &Theme, status| {
            let base = theme::container::buffer_text_input(theme);
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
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
        .on_press(Message::Close),
        config.tooltips.show_for_buttons().then_some("Cerrar"),
        tooltip::Position::Top,
        theme,
    );

    let floating_close = container(close_btn)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding::right(16).bottom(8))
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom);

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
            .padding(padding::top(50).bottom(50).left(55).right(55)),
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

    container(
        stack![interactive_editor, top_bar, floating_close]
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
        }
    }

    pub fn focus(&self) -> Task<Message> {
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
        }
    }
}
