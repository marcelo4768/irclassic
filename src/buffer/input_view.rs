use std::borrow::Cow;
use std::collections::VecDeque;
use std::convert;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use data::buffer::{self, BuffersContext, Upstream};
use data::capabilities::{
    MultilineBatchKind, MultilineLimits, multiline_concat_lines,
};
use data::client::{self, ClientsContext};
use data::config::buffer::text_input::{AutoFormat, Autocomplete};
use data::dashboard::BufferAction;
use data::history::filter::FilterChain;
use data::history::{self, model, storage};
use data::input::{self, CodeFence, RawInput};
use data::rate_limit::TokenPriority;
use data::server::Server;
use data::target::Target;
use data::user::{ChannelUsers, Nick};
use data::{Config, User, command, message, metadata, shortcut};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Shell, mouse};
use iced::keyboard::{Key, key};
use iced::widget::text::{self, LineHeight};
use iced::widget::{
    self, Column, Row, Scrollable, Space, button, center, column, container,
    mouse_area, operation, row, rule, scrollable, stack, text_editor,
    text_input,
};
use iced::{
    Alignment, Length, Task, clipboard, event, keyboard, padding, touch,
};
use itertools::Itertools;
use jiff::SignedDuration;
use tokio::time;
use unicode_segmentation::UnicodeSegmentation;

use self::completion::Completion;
use self::exec::run as execute_shell_command;
use super::message_focus::FocusDirection;
use crate::widget::user_display::UserDisplay;
use crate::widget::{
    Element, Renderer, anchored_overlay, context_menu, decorate, double_pass,
    reply_preview_content, text, text_editor_key_bindings, tooltip,
};
use crate::{Theme, font, theme};

mod completion;
mod exec;

const TYPING_REFRESH_INTERVAL: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputBufferKind {
    Channel,
    Query,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusAction {
    Redact,
    Reply,
    CopyText,
    OpenReactionModal,
    OpenLink,
}

#[derive(Debug, Clone)]
pub struct ChannelPill {
    pub server: Server,
    pub channel: data::target::Channel,
    pub has_unread: bool,
    pub has_highlight: bool,
}

#[derive(Debug, Clone)]
pub struct PmPill {
    pub server: Server,
    pub query: data::target::Query,
    pub has_unread: bool,
}

pub enum Event {
    InputSent {
        open_buffers: Vec<(Target, BufferAction)>,
        was_join_command: bool,
    },
    OpenBuffers {
        server: Server,
        targets: Vec<(Target, BufferAction)>,
    },
    OpenInternalBuffer(buffer::Internal),
    OpenServer(String),
    LeaveBuffers {
        targets: Vec<Target>,
        reason: Option<String>,
    },
    Reconnect(Server),
    FilehostUpload {
        server: Server,
        target: Option<Target>,
        file_paths: Vec<std::path::PathBuf>,
        upload_ids: Vec<u32>,
        abort_registrations: Vec<futures::future::AbortRegistration>,
    },
    NavigateFocus(FocusDirection, bool),
    ExitFocus,
    FocusAction(FocusAction),
    ToggleSidebar,
    ToggleSidebarVisibility,
    ToggleUserList,
    TogglePanelConfig,
    TogglePanelEmojis,
    TogglePanelNicks,
    TogglePanelBuffers,
    ToggleServerChannelList,
    OpenAddServer,
    FocusPanelSearch,
    OpenSwissTransfer,
    HidePanel,
    CyclePanelWheel(bool),
    CyclePanelSwipe(bool),
    OpenChannel(Server, data::target::Channel),
    CloseChannel(Server, data::target::Channel),
    OpenQuery(Server, data::target::Query),
    CloseQuery(Server, data::target::Query),
    ChatSearchChanged(Option<String>),
    ToggleRoomTranslate(bool),
}

#[derive(Debug, Clone)]
pub enum Message {
    Action(text_editor::Action),
    InputChanged(String),
    SubmitInput,
    SelectAllInput,
    ToggleUserList,
    ExecFinished {
        buffer: Upstream,
        result: Result<String, String>,
    },
    TranslatedInput {
        buffer: Upstream,
        text: String,
        original: String,
    },
    SmileyPressStart,
    SmileyPressCancel,
    SmileyHoldTick(u64),
    SmileyHovered(bool),
    SmileyWinkTick(u64),
    LeftHoldStart,
    LeftHoldCancel,
    LeftHoldTick(u64),
    Btn2HoldStart,
    Btn2HoldCancel,
    Btn2HoldTick(u64),
    SendHoldStart,
    SendHoldCancel,
    SendHoldTick(u64),
    ToggleRoomTranslate,
    TogglePanelConfig,
    TogglePanelEmojis,
    TogglePanelNicks,
    TogglePanelBuffers,
    ToggleBtn0Alt,
    ToggleBtn1Alt,
    ToggleBtn2Alt,
    CycleSmileyBtnMode,
    ToggleServerChannelList,
    OpenAddServer,
    FocusPanelSearch,
    OpenSwissTransfer,
    HidePanel,
    CyclePanelWheel(bool),
    CyclePanelSwipe(bool),
    CloseEmojiPicker,
    EmojiSearchChanged(String),
    EmojiPickerScaleChanged(f32),
    SelectEmojiCategory(crate::emoji::Category),
    InsertEmoji(String),
    RemoveRecentEmoji(String),
    ToggleSidebar,
    SysInfoReceived(iced::system::Information),
    Send,
    SendMe,
    ClearChat,
    SendTranslatedEnglish,
    FocusInput,
    OpenChannel(Server, data::target::Channel),
    CloseChannel(Server, data::target::Channel),
    Kill(text_editor_key_bindings::Kill, bool),
    SelectCompletion(usize),
    Tab(bool),
    Up(bool),
    Down(bool),
    Escape,
    SendCommand {
        buffer: Upstream,
        command: command::Irc,
    },
    SendLines {
        buffer: Upstream,
        lines: VecDeque<input::Parsed>,
    },
    Paste,
    MiddlePaste,
    Copy,
    UploadSmart,
    SmartUploaded(Result<String, String>),
    UploadFile,
    FilesSelected(Vec<std::path::PathBuf>),
    FilesDropped(Vec<std::path::PathBuf>),
    SmartFileSelectedUploaded {
        id: u32,
        result: Option<Result<String, String>>,
    },
    FileDroppedUploaded {
        buffer: Upstream,
        result: Option<Result<String, String>>,
    },
    FilehostUploadDone {
        id: u32,
        url: Option<String>,
    },
    UploadAnimTick,
    CancelUploads,
    SpinnerHovered(bool),
    SetDraftReply {
        msgid: message::Id,
        time: message::Time,
        to_nick: Nick,
    },
    ClearDraftReply,
    NavigateFocus(FocusDirection, bool),
    ExitFocus,
    FocusAction(FocusAction),
    OpenQuery(Server, data::target::Query),
    CloseQuery(Server, data::target::Query),
    StartEditNick,
    NickDraftChanged(String),
    SubmitEditNick,
    CancelEditNick,
    ToggleChatSearch,
    WakeChecked(bool, Option<char>),
}

#[derive(Debug, Clone)]
enum Notice {
    Error(String),
    Warning(String),
}

#[allow(dead_code)]
fn kill_binding(
    kill: text_editor_key_bindings::Kill,
) -> text_editor::Binding<Message> {
    text_editor::Binding::Custom(Message::Kill(kill, true))
}

#[allow(dead_code)]
fn platform_specific_key_bindings(
    key_press: text_editor::KeyPress,
    selection: Option<&str>,
) -> Option<text_editor::Binding<Message>> {
    paste_key_binding(&key_press).or_else(|| {
        text_editor_key_bindings::platform_kill(
            &key_press,
            selection.is_some(),
            |kill| text_editor::Binding::Custom(Message::Kill(kill, false)),
        )
    })
}

#[cfg(target_os = "macos")]
fn paste_key_binding(
    key_press: &text_editor::KeyPress,
) -> Option<text_editor::Binding<Message>> {
    (matches!(key_press.key.as_ref(), iced::keyboard::Key::Character("v"))
        && key_press.modifiers.logo())
    .then_some(text_editor::Binding::Custom(Message::Paste))
}

#[cfg(not(target_os = "macos"))]
fn paste_key_binding(
    key_press: &text_editor::KeyPress,
) -> Option<text_editor::Binding<Message>> {
    match key_press.key.as_ref() {
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Insert)
            if key_press.modifiers.shift() && key_press.text.is_none() =>
        {
            Some(text_editor::Binding::Custom(Message::Paste))
        }
        iced::keyboard::Key::Character("v")
            if key_press.modifiers.control() =>
        {
            Some(text_editor::Binding::Custom(Message::Paste))
        }
        _ => None,
    }
}

struct IsInputFocused {
    id: widget::Id,
    focused: bool,
}

impl iced::advanced::widget::Operation for IsInputFocused {
    fn focusable(
        &mut self,
        id: Option<&widget::Id>,
        _bounds: iced::Rectangle,
        state: &mut dyn iced::advanced::widget::operation::Focusable,
    ) {
        if id.is_some_and(|id| *id == self.id) && state.is_focused() {
            self.focused = true;
        }
    }

    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(
            &mut dyn iced::advanced::widget::Operation,
        ),
    ) {
        if !self.focused {
            operate(self);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputMenuEntry {
    Copy,
    Paste,
}

#[derive(Default)]
struct InputClickState {
    last_left_click: Option<(Instant, iced::Point)>,
}

const FLOATING_EMOJI_COLUMNS: usize = 6;
const FLOATING_EMOJI_ROWS: usize = 6;
const FLOATING_EMOJI_CELL: f32 = 36.0;
const FLOATING_EMOJI_GAP: f32 = 4.0;
const FLOATING_EMOJI_SCALE_MIN: f32 = 1.0;
const FLOATING_EMOJI_SCALE_MAX: f32 = 1.5;
const FLOATING_EMOJI_BASE_PADDING: f32 = 8.0;
const FLOATING_EMOJI_BASE_SPACING: f32 = 6.0;
const FLOATING_EMOJI_BASE_CATEGORY_HEIGHT: f32 = 32.0;
const FLOATING_EMOJI_BASE_SEARCH_HEIGHT: f32 = 32.0;
const FLOATING_EMOJI_BASE_GRID_WIDTH: f32 = FLOATING_EMOJI_COLUMNS as f32
    * FLOATING_EMOJI_CELL
    + (FLOATING_EMOJI_COLUMNS - 1) as f32 * FLOATING_EMOJI_GAP;
const FLOATING_EMOJI_BASE_GRID_HEIGHT: f32 = FLOATING_EMOJI_ROWS as f32
    * FLOATING_EMOJI_CELL
    + (FLOATING_EMOJI_ROWS - 1) as f32 * FLOATING_EMOJI_GAP;
const FLOATING_EMOJI_BASE_POPUP_WIDTH: f32 =
    FLOATING_EMOJI_BASE_GRID_WIDTH + FLOATING_EMOJI_BASE_PADDING * 2.0;
const FLOATING_EMOJI_BASE_POPUP_HEIGHT: f32 = FLOATING_EMOJI_BASE_GRID_HEIGHT
    + FLOATING_EMOJI_BASE_CATEGORY_HEIGHT
    + FLOATING_EMOJI_BASE_SEARCH_HEIGHT
    + FLOATING_EMOJI_BASE_SPACING * 2.0
    + FLOATING_EMOJI_BASE_PADDING * 2.0;

fn floating_emoji_picker<'a>(
    state: &'a State,
    config: &'a Config,
    scale: f32,
    panel_on_left: bool,
) -> Element<'a, Message> {
    let scale =
        scale.clamp(FLOATING_EMOJI_SCALE_MIN, FLOATING_EMOJI_SCALE_MAX);
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let query = state.emoji_search.trim();
    let emoji_list: Vec<String> = if !query.is_empty() {
        crate::emoji::matching_emojis_bilingual(query)
            .into_iter()
            .map(|emoji| emoji.as_str().to_string())
            .collect()
    } else if state.emoji_category == crate::emoji::Category::Recent {
        state.recent_emojis.iter().rev().cloned().collect()
    } else {
        crate::emoji::emojis_by_category(state.emoji_category)
            .into_iter()
            .map(|emoji| emoji.as_str().to_string())
            .collect()
    };

    let cell_size = FLOATING_EMOJI_CELL * scale;
    let cell_gap = FLOATING_EMOJI_GAP * scale;
    let emoji_font_size = 22.0 * scale;
    let grid_width = FLOATING_EMOJI_BASE_GRID_WIDTH * scale;
    let grid_height = FLOATING_EMOJI_BASE_GRID_HEIGHT * scale;

    let grid_rows: Vec<Element<'a, Message>> = emoji_list
        .chunks(FLOATING_EMOJI_COLUMNS)
        .map(|chunk| {
            let mut cells: Vec<Element<'a, Message>> = chunk
                .iter()
                .map(|emoji| {
                    let insertion = emoji.clone();
                    let cell = container(
                        text(emoji.clone())
                            .line_height(LineHeight::Relative(1.0))
                            .size(emoji_font_size),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center);

                    button(cell)
                        .width(Length::Fixed(cell_size))
                        .height(Length::Fixed(cell_size))
                        .padding(0)
                        .style(move |theme: &Theme, status| {
                            let hovered = matches!(
                                status,
                                button::Status::Hovered
                                    | button::Status::Pressed
                            );
                            let yellow =
                                iced::Color::from_rgb8(0xe7, 0xc5, 0x5d);
                            button::Style {
                                background: Some(
                                    iced::Color::TRANSPARENT.into(),
                                ),
                                text_color: theme.styles().text.primary.color,
                                border: iced::Border {
                                    radius: (8.0 * scale).into(),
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
                        .on_press(Message::InsertEmoji(insertion))
                        .into()
                })
                .collect();

            for _ in chunk.len()..FLOATING_EMOJI_COLUMNS {
                cells.push(
                    Space::new()
                        .width(Length::Fixed(cell_size))
                        .height(Length::Fixed(cell_size))
                        .into(),
                );
            }

            Row::with_children(cells)
                .spacing(cell_gap)
                .width(Length::Fixed(grid_width))
                .into()
        })
        .collect();

    let grid_content: Element<'a, Message> = if grid_rows.is_empty() {
        container(
            text(crate::screen::dashboard::tr(
                "No emojis found",
                "Sin emojis encontrados",
            ))
            .size(13.0 * scale)
            .style(theme::text::secondary),
        )
        .width(Length::Fixed(grid_width))
        .height(Length::Fixed(grid_height))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
    } else {
        Column::with_children(grid_rows)
            .spacing(cell_gap)
            .width(Length::Fixed(grid_width))
            .into()
    };

    let grid_scroll = Scrollable::new(
        container(grid_content).width(Length::Fixed(grid_width)),
    )
    .id(state.emoji_grid_scroll_id.clone())
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::default().width(0).scroller_width(0),
    ))
    .style(theme::scrollable::hidden)
    .smooth_scroll(config.runtime.smooth_scrolling)
    .width(Length::Fixed(grid_width))
    .height(Length::Fixed(grid_height));

    let mut categories = Vec::with_capacity(1 + crate::emoji::Category::ALL.len());
    categories.push(crate::emoji::Category::Recent);
    categories.extend(crate::emoji::Category::ALL);

    let category_size = FLOATING_EMOJI_BASE_CATEGORY_HEIGHT * scale;
    let category_spacing = 4.0 * scale;
    let category_buttons: Vec<Element<'a, Message>> = categories
        .into_iter()
        .map(|category| {
            let is_selected = state.emoji_category == category;
            let button = button(
                container(
                    text(category.icon())
                        .line_height(LineHeight::Relative(1.0))
                        .size(18.0 * scale)
                        .font(font::PRIMARY.clone()),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(category_size))
            .height(Length::Fixed(category_size))
            .padding(0)
            .style(move |theme: &Theme, status| {
                let hovered = matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                );
                let yellow = iced::Color::from_rgb8(0xe7, 0xc5, 0x5d);
                button::Style {
                    background: Some(iced::Color::TRANSPARENT.into()),
                    text_color: theme.styles().text.primary.color,
                    border: iced::Border {
                        radius: (category_size / 2.0).into(),
                        width: if is_selected || hovered { 1.5 } else { 0.0 },
                        color: if is_selected {
                            yellow
                        } else if hovered {
                            iced::Color::WHITE
                        } else {
                            iced::Color::TRANSPARENT
                        },
                    },
                    ..Default::default()
                }
            })
            .on_press(Message::SelectEmojiCategory(category));
            button.into()
        })
        .collect();

    let categories_scrollable = Scrollable::new(
        Row::with_children(category_buttons)
            .spacing(category_spacing)
            .height(Length::Fixed(category_size))
            .align_y(Alignment::Center),
    )
    .id(state.emoji_category_scroll_id.clone())
    .direction(scrollable::Direction::Horizontal(
        scrollable::Scrollbar::default().width(0).scroller_width(0),
    ))
    .style(theme::scrollable::hidden)
    .width(Length::Fill)
    .height(Length::Fixed(category_size));

    let categories_scroll: Element<'a, Message> = decorate(categories_scrollable)
        .update(
            |drag_start: &mut Option<iced::Point>,
             inner: &mut Element<'a, Message>,
             tree: &mut Tree,
             event: &iced::Event,
             layout: Layout,
             cursor: mouse::Cursor,
             renderer: &Renderer,
             shell: &mut Shell<'_, Message>,
             viewport: &iced::Rectangle| {
                match event {
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Left,
                        ..
                    }) if cursor.is_over(layout.bounds()) => {
                        *drag_start = cursor.position();
                    }
                    iced::Event::Mouse(mouse::Event::CursorMoved {
                        position,
                    })
                    | iced::Event::Touch(touch::Event::FingerMoved {
                        position,
                        ..
                    }) => {
                        if let Some(prev) = *drag_start {
                            let dx = position.x - prev.x;
                            let dy = position.y - prev.y;
                            let delta_x = if dx.abs() >= dy.abs() {
                                dx
                            } else {
                                dy
                            };
                            if delta_x.abs() >= 2.0 {
                                *drag_start = Some(*position);
                                let synth = iced::Event::Mouse(
                                    mouse::Event::WheelScrolled {
                                        delta: mouse::ScrollDelta::Pixels {
                                            x: delta_x,
                                            y: 0.0,
                                        },
                                    },
                                );
                                inner.as_widget_mut().update(
                                    tree, &synth, layout, cursor, renderer,
                                    shell, viewport,
                                );
                                shell.capture_event();
                                return;
                            }
                        }
                    }
                    iced::Event::Touch(touch::Event::FingerPressed {
                        position,
                        ..
                    }) if layout.bounds().contains(*position) => {
                        *drag_start = Some(*position);
                    }
                    iced::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Left,
                    ))
                    | iced::Event::Touch(
                        touch::Event::FingerLifted { .. }
                        | touch::Event::FingerLost { .. },
                    ) => {
                        *drag_start = None;
                    }
                    iced::Event::Mouse(mouse::Event::WheelScrolled { delta })
                        if cursor.is_over(layout.bounds()) =>
                    {
                        let horizontal_delta = match *delta {
                            mouse::ScrollDelta::Lines { x, y } => {
                                mouse::ScrollDelta::Lines {
                                    x: if x != 0.0 { x } else { y },
                                    y: 0.0,
                                }
                            }
                            mouse::ScrollDelta::Pixels { x, y } => {
                                mouse::ScrollDelta::Pixels {
                                    x: if x != 0.0 { x } else { y },
                                    y: 0.0,
                                }
                            }
                        };
                        let translated = iced::Event::Mouse(
                            mouse::Event::WheelScrolled {
                                delta: horizontal_delta,
                            },
                        );
                        inner.as_widget_mut().update(
                            tree, &translated, layout, cursor, renderer,
                            shell, viewport,
                        );
                        shell.capture_event();
                        return;
                    }
                    _ => {}
                }

                inner.as_widget_mut().update(
                    tree, event, layout, cursor, renderer, shell, viewport,
                );
            },
        )
        .into();

    let search_height = FLOATING_EMOJI_BASE_SEARCH_HEIGHT * scale;
    let search_input = text_input("", &state.emoji_search)
        .id(state.emoji_search_id.clone())
        .on_input(Message::EmojiSearchChanged)
        .size(16.0 * scale)
        .padding(
            padding::vertical(4.0 * scale).horizontal(6.0 * scale),
        )
        .width(Length::Fill)
        .style(|theme: &Theme, status| {
            let mut st = theme::text_input::primary(theme, status);
            st.background = iced::Color::TRANSPARENT.into();
            st.border.width = 0.0;
            st
        });

    let search_box = container(search_input)
        .width(Length::Fill)
        .height(Length::Fixed(search_height))
        .padding(
            padding::top(4.0 * scale)
                .bottom(4.0 * scale)
                .left(8.0 * scale)
                .right(8.0 * scale),
        )
        .align_y(Alignment::Center)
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

    let popup_style = move |theme: &Theme| {
        let mut st = theme::container::buffer_text_input(theme);
        let solid_background = iced::Color {
            a: 1.0,
            ..theme.styles().general.background
        };
        st.background =
            Some(iced::Background::Color(solid_background));
        st.border = iced::Border {
            radius: 10.0.into(),
            width: 1.5,
            color: theme.styles().buffer.background_text_input,
        };
        st
    };

    let popup_padding = FLOATING_EMOJI_BASE_PADDING * scale;
    let popup_spacing = FLOATING_EMOJI_BASE_SPACING * scale;
    let popup = container(
        column![grid_scroll, categories_scroll, search_box]
            .spacing(popup_spacing)
            .width(Length::Fill),
    )
    .width(Length::Fixed(FLOATING_EMOJI_BASE_POPUP_WIDTH * scale))
    .height(Length::Fixed(FLOATING_EMOJI_BASE_POPUP_HEIGHT * scale))
    .padding(padding::all(popup_padding))
    .style(popup_style);

    let resize_drag = move |drag: &mut Option<(iced::Point, f32)>,
                       _inner: &mut Element<'a, Message>,
                       _tree: &mut Tree,
                       event: &iced::Event,
                       layout: Layout,
                       cursor: mouse::Cursor,
                       _renderer: &Renderer,
                       shell: &mut Shell<'_, Message>,
                       _viewport: &iced::Rectangle| {
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed {
                button: mouse::Button::Left,
                ..
            }) if cursor.is_over(layout.bounds()) => {
                if let Some(position) = cursor.position() {
                    *drag = Some((position, scale));
                    shell.capture_event();
                }
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((start, start_scale)) = *drag {
                    let dx = position.x - start.x;
                    let dy = position.y - start.y;
                    let base_w = FLOATING_EMOJI_BASE_POPUP_WIDTH;
                    let base_h = FLOATING_EMOJI_BASE_POPUP_HEIGHT;
                    let ds = if panel_on_left {
                        // Top-right handle: grow towards the right and upwards.
                        (dx * base_w - dy * base_h)
                            / (base_w * base_w + base_h * base_h)
                    } else {
                        // Top-left handle: grow towards the left and upwards.
                        -(dx * base_w + dy * base_h)
                            / (base_w * base_w + base_h * base_h)
                    };
                    let new_scale = (start_scale + ds).clamp(
                        FLOATING_EMOJI_SCALE_MIN,
                        FLOATING_EMOJI_SCALE_MAX,
                    );
                    if (new_scale - scale).abs() > 0.0005 {
                        shell.publish(Message::EmojiPickerScaleChanged(
                            new_scale,
                        ));
                    }
                    shell.capture_event();
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left,
            )) => {
                if drag.is_some() {
                    *drag = None;
                    shell.capture_event();
                }
            }
            _ => {}
        }
    };

    let resize_cursor = if panel_on_left {
        // Top-right corner: NESW diagonal.
        mouse::Interaction::ResizingDiagonallyUp
    } else {
        // Top-left corner: NWSE diagonal.
        mouse::Interaction::ResizingDiagonallyDown
    };
    let resize_align_x = if panel_on_left {
        Alignment::End
    } else {
        Alignment::Start
    };

    let resize_handle: Element<'a, Message> = decorate(
        mouse_area(
            Space::new()
                .width(Length::Fixed(14.0))
                .height(Length::Fixed(14.0)),
        )
        .interaction(resize_cursor),
    )
    .update(resize_drag)
    .mouse_interaction(
        move |drag: &Option<(iced::Point, f32)>,
              _inner: &Element<'a, Message>,
              _tree: &Tree,
              layout: Layout,
              cursor: mouse::Cursor,
              _viewport: &iced::Rectangle,
              _renderer: &Renderer| {
            if drag.is_some() || cursor.is_over(layout.bounds()) {
                resize_cursor
            } else {
                mouse::Interaction::None
            }
        },
    )
    .into();

    stack![
        popup,
        container(resize_handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(resize_align_x)
            .align_y(Alignment::Start)
    ]
    .width(Length::Fixed(FLOATING_EMOJI_BASE_POPUP_WIDTH * scale))
    .height(Length::Fixed(FLOATING_EMOJI_BASE_POPUP_HEIGHT * scale))
    .into()
}

pub fn view<'a>(
    buffer_kind: InputBufferKind,
    state: &'a State,
    our_user: Option<&User>,
    channel_users: Option<&'a ChannelUsers>,
    _show_user_count: bool,
    show_recents_bar: bool,
    focused_channel_placeholder: Option<String>,
    open_pms: Vec<PmPill>,
    available_channels: Vec<ChannelPill>,
    server: &'a Server,
    registry: &'a dyn metadata::Registry,
    config: &'a Config,
    theme: &'a Theme,
    filehost_url: Option<&'a str>,
    right_panel_width: f32,
    nicklist_arrow_navigation: bool,
) -> Element<'a, Message> {
    const INPUT_ROW_SPACING: u32 = 4;

    let has_content = state
        .input_content
        .lines()
        .any(|line| !line.text.trim().is_empty());
    let terminal = crate::screen::dashboard::terminal_skin_enabled();
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let graphical_emojis_mode =
        crate::screen::dashboard::load_graphical_emojis_mode();
    let smiley_pos = if !terminal
        && matches!(
            buffer_kind,
            InputBufferKind::Channel | InputBufferKind::Query
        )
        && !state.chat_search_active
        && has_content
    {
        graphical_emojis_mode
    } else {
        crate::screen::dashboard::GraphicalEmojisMode::Off
    };
    let show_smiley = match crate::screen::dashboard::load_send_button_mode() {
        crate::screen::dashboard::SendButtonMode::Left => matches!(
            smiley_pos,
            crate::screen::dashboard::GraphicalEmojisMode::Left
                | crate::screen::dashboard::GraphicalEmojisMode::MiddleLeft
        ),
        _ => matches!(
            smiley_pos,
            crate::screen::dashboard::GraphicalEmojisMode::MiddleRight
                | crate::screen::dashboard::GraphicalEmojisMode::Right
        ),
    };
    let show_nick_btn =
        !terminal && crate::screen::dashboard::load_graphical_nick_button();
    let show_room_translate_btn =
        crate::screen::dashboard::load_translate_mode()
            == crate::screen::dashboard::TranslateMode::On
            && crate::screen::dashboard::load_translate_behavior()
                == crate::screen::dashboard::TranslateBehavior::Auto
            && !has_content
            && !state.chat_search_active
            && matches!(
                buffer_kind,
                InputBufferKind::Channel | InputBufferKind::Query
            );
    let maybe_room_translate_btn: Option<Element<'a, Message>> =
        show_room_translate_btn.then(|| {
            let active = state.room_translate_active;
            let btn = button(
                container(
                    text("Tr")
                        .size(12)
                        .line_height(LineHeight::Relative(1.0))
                        .font(font::PRIMARY.clone())
                        .style(theme::text::primary),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .width(30)
            .height(30)
            .padding(0)
            .style(move |theme: &Theme, status| {
                let hovered = matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                );
                let border_color = if hovered || active {
                    iced::Color::WHITE
                } else {
                    theme.styles().buffer.background_text_input
                };
                button::Style {
                    background: Some(iced::Color::TRANSPARENT.into()),
                    text_color: theme.styles().text.primary.color,
                    border: iced::Border {
                        radius: 15.0.into(),
                        width: 1.5,
                        color: border_color,
                    },
                    shadow: iced::Shadow::default(),
                    ..Default::default()
                }
            })
            .on_press(Message::ToggleRoomTranslate);
            btn.into()
        });

    let input_font_size =
        config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let style = move |theme: &Theme, status| {
        let mut st = match &state.notice {
            Some(Notice::Warning(_)) => {
                let mut st = theme::text_input::primary(theme, status);
                st.border = iced::Border {
                    radius: 4.0.into(),
                    width: 1.0,
                    color: theme
                        .styles()
                        .text
                        .warning
                        .color
                        .unwrap_or(theme.styles().text.error.color),
                };
                st
            }
            Some(Notice::Error(_)) => theme::text_input::error(theme, status),
            None => theme::text_input::primary(theme, status),
        };

        st.background = iced::Color::TRANSPARENT.into();
        if terminal {
            st.border = iced::Border {
                radius: 0.0.into(),
                width: 0.0,
                color: iced::Color::TRANSPARENT,
            };
            st.value = crate::screen::dashboard::terminal_foreground();
            st.placeholder = crate::screen::dashboard::terminal_rule();
        }

        if !has_content {
            st.value = iced::Color::TRANSPARENT;
        }

        st
    };

    let text_input = text_input("", &state.input_text)
        .font(font::PRIMARY.clone().into())
        .id(state.input_id.clone())
        .size(input_font_size)
        .padding([2, 4])
        .width(Length::Fill)
        .style(style)
        .on_input(Message::InputChanged)
        .on_submit(Message::SubmitInput);

    let input_id = state.input_id.clone();
    let text_input = decorate(text_input).update(
        move |click: &mut InputClickState,
              inner: &mut Element<'a, Message>,
              tree: &mut Tree,
              event: &iced::Event,
              layout: Layout,
              cursor: mouse::Cursor,
              renderer: &Renderer,
              shell: &mut Shell<'_, Message>,
              viewport: &iced::Rectangle| {
            let mut input_focused = || {
                let mut operation = IsInputFocused {
                    id: input_id.clone(),
                    focused: false,
                };
                inner.as_widget_mut().operate(
                    tree,
                    layout,
                    viewport,
                    renderer,
                    &mut operation,
                );
                operation.focused
            };

            let mut capture_enter_after_update = false;

            match event {
                event::Event::Keyboard(keyboard::Event::KeyPressed {
                    key, ..
                }) if !shell.is_event_captured() => match key {
                    // Tab is handled as inbox autocompletion by the dashboard;
                    // capture it here so the native text_input neither inserts
                    // a literal tab nor moves focus to another widget.
                    Key::Named(key::Named::Tab) if input_focused() => {
                        shell.capture_event();
                        return;
                    }
                    // The native single-line text_input ignores Up/Down, so
                    // route them to sent-message history unless the right
                    // panel user list owns arrow navigation.
                    Key::Named(key::Named::ArrowUp)
                        if input_focused() && !nicklist_arrow_navigation =>
                    {
                        shell.capture_event();
                        shell.publish(Message::Up(false));
                        return;
                    }
                    Key::Named(key::Named::ArrowDown)
                        if input_focused() && !nicklist_arrow_navigation =>
                    {
                        shell.capture_event();
                        shell.publish(Message::Down(false));
                        return;
                    }
                    // Let the focused inbox process `on_submit` normally, then
                    // consume the key so global Enter handlers cannot also run.
                    Key::Named(key::Named::Enter) if input_focused() => {
                        capture_enter_after_update = true;
                    }
                    _ => {}
                },
                event::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Left,
                    ..
                }) => {
                    if let Some(position) =
                        cursor.position_over(layout.bounds())
                    {
                        let double_click = click.last_left_click.is_some_and(
                            |(at, last)| {
                                at.elapsed() < Duration::from_millis(300)
                                    && last.distance(position) < 6.0
                            },
                        );
                        click.last_left_click =
                            Some((Instant::now(), position));

                        if double_click && !shell.is_event_captured() {
                            shell.capture_event();
                            shell.publish(Message::SelectAllInput);
                            return;
                        }
                    }
                }
                event::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Middle,
                    ..
                }) if cursor.is_over(layout.bounds()) => {
                    shell.capture_event();
                    shell.publish(Message::MiddlePaste);
                    return;
                }
                _ => {}
            }

            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);

            if capture_enter_after_update {
                shell.capture_event();
            }
        },
    );

    let input_has_content = has_content;
    let wrapped_input: Element<'a, Message> = context_menu(
        context_menu::MouseButton::Right,
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::Close,
        Some(mouse::Interaction::Pointer),
        text_input,
        vec![InputMenuEntry::Copy, InputMenuEntry::Paste],
        move |entry, length| {
            let (label, message) = match entry {
                InputMenuEntry::Copy => (
                    crate::screen::dashboard::tr("Copy", "Copiar"),
                    input_has_content.then_some(Message::Copy),
                ),
                InputMenuEntry::Paste => {
                    (
                        crate::screen::dashboard::tr("Paste", "Pegar"),
                        Some(Message::Paste),
                    )
                }
            };

            button(
                text(label)
                    .font(font::PRIMARY.clone())
                    .size(input_font_size - 2.0)
                    .style(theme::text::primary),
            )
            .width(length)
            .padding(config.context_menu.padding.entry)
            .on_press_maybe(message)
            .into()
        },
    )
    .into();

    let maybe_upload_spinner: Option<crate::widget::Element<'a, Message>> =
        (state.uploading > 0).then(|| {
            let icon: crate::widget::Element<'a, Message> =
                if state.spinner_hovered {
                    crate::icon::cancel()
                        .size(15)
                        .style(theme::text::error)
                        .into()
                } else {
                    let t = state.upload_anim * std::f32::consts::TAU;
                    let spinner = crate::icon::spinner(t + 0.4 * t.sin());
                    if state.uploading > 1 {
                        row![spinner, text(state.uploading).size(12)]
                            .align_y(iced::Alignment::Center)
                            .spacing(2)
                            .into()
                    } else {
                        spinner.into()
                    }
                };
            let width = if state.uploading > 1 { 28 } else { 23 };
            tooltip(
                mouse_area(
                    button(center(icon))
                        .padding(4)
                        .width(width)
                        .height(23)
                        .style(|theme, status| {
                            let mut style =
                                theme::button::secondary(theme, status, false);
                            if status != iced::widget::button::Status::Hovered {
                                style.background = None;
                            }
                            style
                        })
                        .on_press(Message::CancelUploads),
                )
                .on_enter(Message::SpinnerHovered(true))
                .on_exit(Message::SpinnerHovered(false)),
                Some("Cancel uploads"),
                tooltip::Position::Top,
                theme,
            )
        });

    let maybe_upload_button =
        (filehost_url.is_some() && config.filehost.button()).then(|| {
            tooltip(
                button(center(crate::icon::plus().size(15)))
                    .padding(4)
                    .width(23)
                    .height(23)
                    .style(|theme, status| {
                        theme::button::secondary(theme, status, false)
                    })
                    .on_press(Message::UploadFile),
                config.tooltips.show_for_buttons().then_some("Upload file"),
                tooltip::Position::Top,
                theme,
            )
        });

    let maybe_reply_bar = state.reply_preview.as_ref().map(|reply_preview| {
        reply_bar(reply_preview, channel_users, registry, config, theme)
    });

    let smiley_mode = state.smiley_btn_mode;
    let is_winking = state.smiley_hovered || state.smiley_winking;
    let smiley_inner: Element<'a, Message> = match smiley_mode {
        1 => container(
            crate::icon::plus().size(20).style(theme::text::secondary),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
        2 => container(
            crate::icon::share().size(20).style(theme::text::secondary),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
        _ => container(
            text(if is_winking { "\u{1F609}" } else { "\u{1F642}" })
                .line_height(LineHeight::Relative(1.0))
                .size(34),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding::bottom(3))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
    };

    let smiley_visual: Element<'a, Message> =
        decorate(button(smiley_inner).padding(0).width(36).height(36).style(
            |theme, status| {
                let mut st = theme::button::secondary(theme, status, false);
                st.background = None;
                st.border = iced::Border::default();
                st
            },
        ))
        .draw(
            move |_: &(),
                  inner: &Element<'a, Message>,
                  tree: &Tree,
                  renderer: &mut Renderer,
                  theme: &Theme,
                  style: &iced::advanced::renderer::Style,
                  layout: Layout,
                  cursor: mouse::Cursor,
                  viewport: &iced::Rectangle| {
                inner.as_widget().draw(
                    tree, renderer, theme, style, layout, cursor, viewport,
                );
                if smiley_mode == 1 || smiley_mode == 2 {
                    use iced::advanced::Renderer as _;
                    let hovered = cursor.is_over(layout.bounds());
                    let color = if hovered {
                        iced::Color::from_rgb8(0xa6, 0x8c, 0x44)
                    } else {
                        theme.styles().buffer.background_text_input
                    };
                    renderer.fill_quad(
                        iced::advanced::renderer::Quad {
                            bounds: layout.bounds(),
                            border: iced::Border {
                                radius: 18.0.into(),
                                width: 1.5,
                                color,
                            },
                            shadow: iced::Shadow::default(),
                            snap: true,
                        },
                        iced::Color::TRANSPARENT,
                    );
                }
            },
        )
        .into();

    let smiley_interactive = decorate(
        mouse_area(smiley_visual)
            .on_middle_press(Message::CyclePanelWheel(true))
            .on_right_press(Message::CycleSmileyBtnMode)
            .on_enter(Message::SmileyHovered(true))
            .on_exit(Message::SmileyHovered(false)),
    )
    .update(
        move |left_pressed_at: &mut Option<Instant>,
              inner: &mut Element<'a, Message>,
              tree: &mut Tree,
              event: &iced::Event,
              layout: Layout,
              cursor: mouse::Cursor,
              renderer: &Renderer,
              shell: &mut Shell<'_, Message>,
              viewport: &iced::Rectangle| {
            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);

            const LEFT_HOLD_DURATION: Duration = Duration::from_millis(450);

            match event {
                event::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Left,
                    ..
                }) => {
                    if cursor.is_over(layout.bounds()) {
                        if smiley_mode == 0 {
                            *left_pressed_at = Some(Instant::now());
                            shell.publish(Message::LeftHoldStart);
                        } else if smiley_mode == 1 {
                            shell.publish(Message::UploadSmart);
                        } else {
                            shell.publish(Message::OpenSwissTransfer);
                        }
                    }
                }
                event::Event::Mouse(mouse::Event::ButtonReleased(
                    mouse::Button::Left,
                )) => {
                    if let Some(start) = left_pressed_at.take() {
                        shell.publish(Message::LeftHoldCancel);
                        if cursor.is_over(layout.bounds())
                            && start.elapsed() < LEFT_HOLD_DURATION
                        {
                            shell.publish(Message::TogglePanelEmojis);
                        }
                    }
                }
                _ => {}
            }
        },
    );

    let emoji_button = container(smiley_interactive).padding(padding::right(8));

    let status_font_size =
        config.font.size.map_or(theme::TEXT_SIZE, f32::from) - 1.0;

    let has_any_pm = !open_pms.is_empty();
    let has_unread_pm = open_pms.iter().any(|pm| pm.has_unread);

    let maybe_pm_label: Option<Element<'a, Message>> = has_any_pm.then(|| {
        let pv_style = if has_unread_pm {
            theme::text::highlight_indicator
        } else {
            theme::text::secondary
        };

        let pv_button = container(
            text("PV")
                .line_height(LineHeight::Relative(1.0))
                .size(status_font_size)
                .style(pv_style)
                .font(font::PRIMARY.clone()),
        )
        .height(Length::Fixed(28.0))
        .padding(padding::horizontal(4).bottom(2))
        .align_y(Alignment::Center);

        let pm_indices: Vec<usize> = (0..open_pms.len()).collect();

        context_menu(
            context_menu::MouseButton::Left,
            context_menu::Anchor::AboveWidget,
            context_menu::ToggleBehavior::Close,
            Some(mouse::Interaction::Pointer),
            pv_button,
            pm_indices,
            move |idx, length| {
                let pm = &open_pms[idx];
                let server_open = pm.server.clone();
                let query_open = pm.query.clone();
                let server_close = pm.server.clone();
                let query_close = pm.query.clone();

                let label_style = if pm.has_unread {
                    theme::text::highlight_indicator
                } else {
                    theme::text::primary
                };

                mouse_area(
                    button(
                        text(pm.query.to_string())
                            .style(label_style)
                            .font(font::PRIMARY.clone()),
                    )
                    .width(length)
                    .padding(config.context_menu.padding.entry)
                    .on_press(Message::OpenQuery(server_open, query_open)),
                )
                .on_middle_press(Message::CloseQuery(server_close, query_close))
                .into()
            },
        )
        .into()
    });

    let channel_strip_area: Option<Element<'a, Message>> =
        (show_recents_bar && !has_content).then(|| {
            let channel_items: Vec<Element<'a, Message>> = available_channels
                .into_iter()
                .map(|pill| {
                    let color_style = if pill.has_highlight {
                        |_: &Theme| iced::widget::text::Style {
                            color: Some(iced::Color::from_rgb8(
                                0xf2, 0xa6, 0x79,
                            )),
                        }
                    } else if pill.has_unread {
                        |_: &Theme| iced::widget::text::Style {
                            color: Some(iced::Color::from_rgb8(
                                0xa6, 0x8c, 0x44,
                            )),
                        }
                    } else {
                        theme::text::secondary
                    };
                    let label = text(pill.channel.to_string())
                        .line_height(LineHeight::Relative(1.0))
                        .size(status_font_size)
                        .style(color_style)
                        .font(font::PRIMARY.clone());
                    let server_open = pill.server.clone();
                    let channel_open = pill.channel.clone();

                    let pill_widget: Element<'a, Message> = mouse_area(
                        container(label)
                            .height(Length::Fixed(28.0))
                            .padding(padding::horizontal(4).bottom(2))
                            .align_y(Alignment::Center),
                    )
                    .interaction(mouse::Interaction::Pointer)
                    .on_press(Message::OpenChannel(server_open, channel_open))
                    .on_middle_press(Message::CloseChannel(
                        pill.server,
                        pill.channel,
                    ))
                    .into();
                    decorate(pill_widget)
                        .draw(
                            |_: &(),
                             inner: &Element<'a, Message>,
                             tree: &Tree,
                             renderer: &mut Renderer,
                             theme: &Theme,
                             style: &iced::advanced::renderer::Style,
                             layout: Layout,
                             cursor: mouse::Cursor,
                             viewport: &iced::Rectangle| {
                                let bounds = layout.bounds();
                                if bounds.x >= viewport.x - 0.5
                                    && bounds.x + bounds.width
                                        <= viewport.x + viewport.width + 0.5
                                {
                                    inner.as_widget().draw(
                                        tree, renderer, theme, style, layout,
                                        cursor, viewport,
                                    );
                                }
                            },
                        )
                        .into()
                })
                .collect();

            let recents_id = state.recents_scroll_id.clone();
            let scrollable_channels: Element<'a, Message> = decorate(
                Scrollable::new(
                    Row::with_children(channel_items)
                        .height(Length::Fixed(28.0))
                        .spacing(6)
                        .align_y(Alignment::Center),
                )
                .id(recents_id)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::default().width(0).scroller_width(0),
                ))
                .style(theme::scrollable::hidden),
            )
            .update(
                |drag_start: &mut Option<iced::Point>,
                 inner: &mut Element<'a, Message>,
                 tree: &mut Tree,
                 event: &iced::Event,
                 layout: Layout,
                 cursor: mouse::Cursor,
                 renderer: &Renderer,
                 shell: &mut Shell<'_, Message>,
                 viewport: &iced::Rectangle| {
                    match event {
                        event::Event::Mouse(mouse::Event::ButtonPressed {
                            button: mouse::Button::Left,
                            ..
                        }) if cursor.is_over(layout.bounds()) => {
                            *drag_start = cursor.position();
                        }
                        event::Event::Mouse(mouse::Event::CursorMoved {
                            position,
                        }) => {
                            if let Some(prev) = *drag_start {
                                let dx = position.x - prev.x;
                                let dy = position.y - prev.y;
                                let delta_x = if dx.abs() >= dy.abs() {
                                    dx
                                } else {
                                    dy
                                };
                                if delta_x.abs() >= 2.0 {
                                    *drag_start = Some(*position);
                                    let synth = event::Event::Mouse(
                                        mouse::Event::WheelScrolled {
                                            delta: mouse::ScrollDelta::Pixels {
                                                x: delta_x,
                                                y: 0.0,
                                            },
                                        },
                                    );
                                    inner.as_widget_mut().update(
                                        tree, &synth, layout, cursor, renderer,
                                        shell, viewport,
                                    );
                                    shell.capture_event();
                                    return;
                                }
                            }
                        }
                        event::Event::Mouse(mouse::Event::ButtonReleased(
                            mouse::Button::Left,
                        )) => {
                            *drag_start = None;
                        }
                        event::Event::Mouse(mouse::Event::WheelScrolled {
                            delta,
                        }) if cursor.is_over(layout.bounds()) => {
                            let horizontal_delta = match *delta {
                                mouse::ScrollDelta::Lines { x, y } => {
                                    mouse::ScrollDelta::Lines {
                                        x: if x != 0.0 { x } else { -y },
                                        y: 0.0,
                                    }
                                }
                                mouse::ScrollDelta::Pixels { x, y } => {
                                    mouse::ScrollDelta::Pixels {
                                        x: if x != 0.0 { x } else { -y },
                                        y: 0.0,
                                    }
                                }
                            };

                            let translated_event = event::Event::Mouse(
                                mouse::Event::WheelScrolled {
                                    delta: horizontal_delta,
                                },
                            );

                            inner.as_widget_mut().update(
                                tree,
                                &translated_event,
                                layout,
                                cursor,
                                renderer,
                                shell,
                                viewport,
                            );
                            shell.capture_event();
                            return;
                        }
                        _ => {}
                    }

                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );
                },
            )
            .into();

            container(
                row![Space::new().width(Length::Fill), scrollable_channels]
                    .height(Length::Fixed(28.0))
                    .align_y(Alignment::Center),
            )
            .width(Length::FillPortion(1))
            .height(Length::Fixed(28.0))
            .align_y(Alignment::Center)
            .into()
        });

    let nicklist_width = right_panel_width;
    // Cuando la cara feliz está visible, reduce el ancho desde la derecha (8px spacing + 36px cara + 8px margen)
    let send_button_width = if show_smiley {
        (nicklist_width - 52.0).max(24.0)
    } else {
        nicklist_width
    };

    let input_font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let input_row_height = bottom_row_height(input_font_size);

    let left_nick_area: Option<Element<'a, Message>> =
        show_nick_btn.then(|| {
            let yellow = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);
            let current_nick = our_user
                .map(|u| u.nickname().to_string())
                .unwrap_or_else(|| "Nick".to_string());

            if state.editing_nick {
                let nick_editor =
                    iced::widget::text_input("", &state.nick_draft)
                        .id(state.nick_input_id.clone())
                        .on_input(Message::NickDraftChanged)
                        .on_submit(Message::SubmitEditNick)
                        .size(input_font_size)
                        .font(font::PRIMARY.clone().into())
                        .align_x(iced::alignment::Horizontal::Center)
                        .padding(padding::vertical(8).horizontal(10))
                        .width(Length::Fixed(130.0))
                        .style(move |theme: &Theme, status| {
                            let mut st =
                                theme::text_input::primary(theme, status);
                            st.background = if line_skin {
                                theme.styles().general.background.into()
                            } else {
                                theme
                                    .styles()
                                    .buffer
                                    .background_text_input
                                    .into()
                            };
                            st.border = iced::Border {
                                radius: 10.0.into(),
                                width: 1.5,
                                color: yellow,
                            };
                            st
                        });

                decorate(nick_editor)
                    .update(
                        |_: &mut (),
                         inner: &mut Element<'a, Message>,
                         tree: &mut Tree,
                         event: &iced::Event,
                         layout: Layout,
                         cursor: mouse::Cursor,
                         renderer: &Renderer,
                         shell: &mut Shell<'_, Message>,
                         viewport: &iced::Rectangle| {
                            if let event::Event::Keyboard(
                                keyboard::Event::KeyPressed {
                                    key:
                                        keyboard::Key::Named(
                                            key::Named::Escape,
                                        ),
                                    ..
                                },
                            ) = event
                            {
                                shell.publish(Message::CancelEditNick);
                                return;
                            }
                            if let event::Event::Mouse(
                                mouse::Event::ButtonPressed {
                                    button: mouse::Button::Left,
                                    ..
                                },
                            ) = event
                                && !cursor.is_over(layout.bounds())
                            {
                                shell.publish(Message::CancelEditNick);
                                return;
                            }
                            inner.as_widget_mut().update(
                                tree, event, layout, cursor, renderer, shell,
                                viewport,
                            );
                        },
                    )
                    .into()
            } else {
                let nick_label = container(
                    text(current_nick)
                        .size(input_font_size)
                        .style(theme::text::secondary)
                        .font(font::PRIMARY.clone()),
                )
                .height(Length::Fixed(input_row_height))
                .padding(padding::horizontal(14))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center);

                button(nick_label)
                    .height(Length::Shrink)
                    .padding(0)
                    .style(move |theme: &Theme, status| {
                        let base = theme::container::buffer_text_input(theme);
                        let active = matches!(
                            status,
                            button::Status::Hovered | button::Status::Pressed
                        );
                        let bubble_color =
                            theme.styles().buffer.background_text_input;
                        button::Style {
                            background: if line_skin {
                                Some(theme.styles().general.background.into())
                            } else {
                                base.background
                            },
                            text_color: theme.styles().text.primary.color,
                            border: iced::Border {
                                radius: base.border.radius,
                                width: if active || line_skin {
                                    1.5
                                } else {
                                    0.0
                                },
                                color: if active {
                                    yellow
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
                    .on_press(Message::StartEditNick)
                    .into()
            }
        });

    let send_mode = crate::screen::dashboard::load_send_button_mode();
    let hide_send_btn = has_content
        && !state.chat_search_active
        && send_mode == crate::screen::dashboard::SendButtonMode::Off;
    let external_send_area: Option<Element<'a, Message>> =
        (!terminal && !hide_send_btn).then(|| {
            build_external_send_area(
                buffer_kind,
                state,
                has_content,
                send_button_width,
                input_font_size,
                line_skin,
                theme,
                !config.sidebar.hidden,
            )
        });

    let input_font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);

    let placeholder_text = if !has_content {
        focused_channel_placeholder.unwrap_or_default()
    } else {
        String::new()
    };

    let placeholder_overlay = container(
        text(placeholder_text)
            .size(input_font_size)
            .font(font::PRIMARY.clone())
            .style(move |theme: &Theme| iced::widget::text::Style {
                color: Some(if terminal {
                    crate::screen::dashboard::terminal_rule()
                } else if line_skin {
                    iced::Color::from_rgb8(0x4c, 0x52, 0x5d)
                } else {
                    theme.styles().general.background
                }),
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(padding::left(4))
    .align_x(Alignment::Start)
    .align_y(Alignment::Center);

    let split_active = !has_content && show_recents_bar;
    let input_width = if split_active {
        Length::FillPortion(1)
    } else {
        Length::Fill
    };

    let input_widget_padding_y = if terminal {
        6.0
    } else {
        ((input_row_height - input_font_size * 1.375 - 4.0) / 2.0)
            .max(6.0)
    };
    let input_widget =
        container(iced::widget::stack![wrapped_input, placeholder_overlay])
            .width(input_width)
            .height(Length::Fixed(input_row_height))
            .padding(padding::vertical(input_widget_padding_y))
            .align_y(Alignment::Center);

    let center_divider: Option<Element<'a, Message>> =
        split_active.then(|| {
            container(
                Space::new()
                    .width(Length::Fixed(1.5))
                    .height(Length::Fixed(22.0)),
            )
            .width(Length::Fixed(1.5))
            .height(Length::Fixed(22.0))
            .style(|_| container::Style {
                background: Some(iced::Color::WHITE.into()),
                ..Default::default()
            })
            .into()
        });

    let mut input_row_inner = row![];
    input_row_inner = input_row_inner.extend(maybe_room_translate_btn);
    input_row_inner = input_row_inner.push(input_widget);
    input_row_inner = input_row_inner.extend(center_divider);
    if terminal {
        input_row_inner = input_row_inner.extend(channel_strip_area);
    } else {
        input_row_inner = input_row_inner
            .extend(channel_strip_area)
            .extend(maybe_upload_spinner.into_iter().chain(maybe_upload_button))
            .extend(maybe_pm_label);
    }
    let input_row_inner = input_row_inner
        .spacing(INPUT_ROW_SPACING)
        .height(Length::Shrink)
        .align_y(Alignment::Center);

    let input_row: Element<'a, Message> = decorate(
        container(input_row_inner)
            .width(Length::Fill)
            .padding(padding::left(if terminal { 12 } else { 8 }).right(8))
            .style(move |theme: &Theme| {
                if terminal {
                    container::Style::default()
                } else if line_skin {
                    let mut st = theme::container::buffer_text_input(theme);
                    st.background =
                        Some(theme.styles().general.background.into());
                    st.border = iced::Border {
                        radius: 10.0.into(),
                        width: 1.5,
                        color: theme.styles().buffer.background_text_input,
                    };
                    st
                } else {
                    theme::container::buffer_text_input(theme)
                }
            }),
    )
    .update(
        |(wheel_acc, drag_start_y): &mut (f32, Option<f32>),
         inner: &mut Element<'a, Message>,
         tree: &mut Tree,
         event: &iced::Event,
         layout: Layout,
         cursor: mouse::Cursor,
         renderer: &Renderer,
         shell: &mut Shell<'_, Message>,
         viewport: &iced::Rectangle| {
            const SWIPE_STEP_PX: f32 = 16.0;

            // The native single-line text_input consumes wheel events even
            // though it cannot scroll; intercept them first for message history.
            if let event::Event::Mouse(mouse::Event::WheelScrolled { delta }) =
                event
                && !shell.is_event_captured()
                && cursor.is_over(layout.bounds())
            {
                let step = match *delta {
                    mouse::ScrollDelta::Lines { y, .. } => y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 24.0,
                };

                if (step > 0.0 && *wheel_acc < 0.0)
                    || (step < 0.0 && *wheel_acc > 0.0)
                {
                    *wheel_acc = 0.0;
                }
                *wheel_acc += step;

                if *wheel_acc >= 1.0 {
                    *wheel_acc = 0.0;
                    shell.capture_event();
                    shell.publish(Message::Up(false));
                } else if *wheel_acc <= -1.0 {
                    *wheel_acc = 0.0;
                    shell.capture_event();
                    shell.publish(Message::Down(false));
                }
            }

            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);

            match event {
                event::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Left,
                    ..
                }) => {
                    if cursor.is_over(layout.bounds())
                        && let Some(pos) = cursor.position()
                    {
                        *drag_start_y = Some(pos.y);
                    }
                }
                event::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    if let Some(start_y) = *drag_start_y {
                        let dy = position.y - start_y;
                        if dy <= -SWIPE_STEP_PX {
                            *drag_start_y = Some(position.y);
                            shell.capture_event();
                            shell.publish(Message::Up(false));
                        } else if dy >= SWIPE_STEP_PX {
                            *drag_start_y = Some(position.y);
                            shell.capture_event();
                            shell.publish(Message::Down(false));
                        }
                    }
                }
                event::Event::Mouse(mouse::Event::ButtonReleased(
                    mouse::Button::Left,
                )) => {
                    *drag_start_y = None;
                }
                _ => {}
            }
        },
    )
    .into();

    let send_on_left = if has_content && !state.chat_search_active {
        send_mode == crate::screen::dashboard::SendButtonMode::Left
    } else {
        matches!(
            crate::screen::dashboard::load_panel_side(),
            crate::screen::dashboard::ButtonsSide::Left
        )
    };
    let input_row_with_extras = if send_on_left {
        match smiley_pos {
            crate::screen::dashboard::GraphicalEmojisMode::Left => row![]
                .push(emoji_button)
                .extend(external_send_area)
                .extend(left_nick_area)
                .push(input_row),
            crate::screen::dashboard::GraphicalEmojisMode::MiddleLeft => row![]
                .extend(external_send_area)
                .push(emoji_button)
                .extend(left_nick_area)
                .push(input_row),
            crate::screen::dashboard::GraphicalEmojisMode::MiddleRight => row![]
                .extend(external_send_area)
                .extend(left_nick_area)
                .push(input_row)
                .push(emoji_button),
            crate::screen::dashboard::GraphicalEmojisMode::Right => row![]
                .extend(external_send_area)
                .extend(left_nick_area)
                .push(input_row)
                .push(emoji_button),
            crate::screen::dashboard::GraphicalEmojisMode::Off => row![]
                .extend(external_send_area)
                .extend(left_nick_area)
                .push(input_row),
        }
    } else {
        match smiley_pos {
            crate::screen::dashboard::GraphicalEmojisMode::Left => row![]
                .push(emoji_button)
                .extend(left_nick_area)
                .push(input_row)
                .extend(external_send_area),
            crate::screen::dashboard::GraphicalEmojisMode::MiddleLeft => row![]
                .push(emoji_button)
                .extend(left_nick_area)
                .push(input_row)
                .extend(external_send_area),
            crate::screen::dashboard::GraphicalEmojisMode::MiddleRight => row![]
                .extend(left_nick_area)
                .push(input_row)
                .push(emoji_button)
                .extend(external_send_area),
            crate::screen::dashboard::GraphicalEmojisMode::Right => row![]
                .extend(left_nick_area)
                .push(input_row)
                .extend(external_send_area)
                .push(emoji_button),
            crate::screen::dashboard::GraphicalEmojisMode::Off => row![]
                .extend(left_nick_area)
                .push(input_row)
                .extend(external_send_area),
        }
    };
    let input_row_with_extras: Element<'a, Message> = input_row_with_extras
        .width(Length::Fill)
        .height(Length::Shrink)
        .spacing(8)
        .align_y(Alignment::Center)
        .into();

    let input_row_with_extras: Element<'a, Message> =
        if state.emoji_picker_open
            && crate::screen::dashboard::load_emoji_picker_mode()
                == crate::screen::dashboard::EmojiPickerMode::Floating
        {
            let panel_on_left = matches!(
                crate::screen::dashboard::load_panel_side(),
                crate::screen::dashboard::ButtonsSide::Left
            );
            let anchor = if panel_on_left {
                anchored_overlay::Anchor::AboveTopLeft
            } else {
                anchored_overlay::Anchor::AboveTopRight
            };
            anchored_overlay(
                input_row_with_extras,
                floating_emoji_picker(
                    state,
                    config,
                    state.emoji_picker_scale,
                    panel_on_left,
                ),
                anchor,
                8.0,
                Some(Box::new(|| Message::CloseEmojiPicker)),
            )
        } else {
            input_row_with_extras
        };

    let input_column = column![
        if let Some(bar) = maybe_reply_bar {
            bar
        } else {
            row![].into()
        },
        input_row_with_extras,
    ]
    .spacing(0);

    let content = column![input_column].spacing(4).padding(if terminal {
        padding::top(4).bottom(4).left(8).right(8)
    } else {
        padding::top(8).bottom(8).left(8).right(8)
    });

    let base_content: Element<'a, Message> =
        if config.tooltips.show_for_autocomplete() {
            let overlay = || -> Element<'a, Message> {
                let cursor = state.input_content.cursor();
                column![
                    state.completion.view(
                        state.input_content.text().as_str(),
                        cursor.position.index,
                        cursor.selection.is_some(),
                        server,
                        config,
                        theme,
                        Message::SelectCompletion,
                    ),
                    state
                        .notice
                        .as_ref()
                        .map(|notice| notice_view(notice, theme)),
                ]
                .padding([0, 8])
                .spacing(4)
                .into()
            };

            let overlay = double_pass(
                row![]
                    .extend(maybe_our_user(our_user, registry, config, theme))
                    .push(overlay())
                    .spacing(INPUT_ROW_SPACING),
                row![Space::new().width(Length::Fill), overlay()],
            );

            anchored_overlay(
                content,
                overlay,
                anchored_overlay::Anchor::AboveTop,
                4.0,
                None,
            )
        } else {
            column![content].into()
        };

    base_content
}

fn bottom_row_height(input_font_size: f32) -> f32 {
    (input_font_size * 1.2 + 21.0).round()
}

fn build_external_send_area<'a>(
    buffer_kind: InputBufferKind,
    state: &'a State,
    has_content: bool,
    send_button_width: f32,
    input_font_size: f32,
    line_skin: bool,
    _theme: &'a Theme,
    sidebar_visible: bool,
) -> Element<'a, Message> {
    let yellow = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);
    let row_height = bottom_row_height(input_font_size);
    let is_winking = state.smiley_hovered || state.smiley_winking;

    if has_content && !state.chat_search_active {
        let send_en_mode = state.send_en_mode;
        let label_text = if send_en_mode { "send-en" } else { "send" };

        let send_label = container(
            text(label_text)
                .size(input_font_size)
                .style(theme::text::secondary)
                .font(font::PRIMARY.clone()),
        )
        .width(Length::Fill)
        .height(Length::Fixed(row_height))
        .padding(0)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center);

        let send_btn = button(send_label)
            .width(Length::Fixed(send_button_width))
            .height(Length::Fixed(row_height))
            .padding(0)
            .style(move |theme: &Theme, status| {
                let base = theme::container::buffer_text_input(theme);
                let active = matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                );
                let bubble_color = theme.styles().buffer.background_text_input;
                button::Style {
                    background: if line_skin {
                        Some(theme.styles().general.background.into())
                    } else {
                        base.background
                    },
                    text_color: theme.styles().text.primary.color,
                    border: iced::Border {
                        radius: base.border.radius,
                        width: if active || line_skin || send_en_mode {
                            1.5
                        } else {
                            0.0
                        },
                        color: if active || send_en_mode {
                            yellow
                        } else if line_skin {
                            bubble_color
                        } else {
                            iced::Color::TRANSPARENT
                        },
                    },
                    shadow: iced::Shadow::default(),
                    ..Default::default()
                }
            });

        let send_mouse_area: Element<'a, Message> = mouse_area(send_btn)
            .interaction(mouse::Interaction::Pointer)
            .on_right_press(Message::SendMe)
            .on_middle_press(Message::ClearChat)
            .on_exit(Message::SendHoldCancel)
            .into();

        return decorate(send_mouse_area)
            .update(
                move |(pressed_at, drag_y, wheel_acc, last_step): &mut (
                    Option<Instant>,
                    Option<f32>,
                    f32,
                    Option<Instant>,
                ),
                      inner: &mut Element<'a, Message>,
                      tree: &mut Tree,
                      event: &iced::Event,
                      layout: Layout,
                      cursor: mouse::Cursor,
                      renderer: &Renderer,
                      shell: &mut Shell<'_, Message>,
                      viewport: &iced::Rectangle| {
                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );
                    const HOLD: Duration = Duration::from_millis(500);
                    const COOL: Duration = Duration::from_millis(450);
                    match event {
                        event::Event::Mouse(mouse::Event::ButtonPressed {
                            button: mouse::Button::Left,
                            ..
                        }) if cursor.is_over(layout.bounds()) => {
                            *pressed_at = Some(Instant::now());
                            *drag_y = cursor.position().map(|p| p.y);
                            shell.publish(Message::SendHoldStart);
                        }
                        event::Event::Mouse(mouse::Event::CursorMoved {
                            position,
                        }) => {
                            if let Some(sy) = *drag_y {
                                let dy = position.y - sy;
                                if dy.abs() >= 18.0 {
                                    *drag_y = None;
                                    *pressed_at = None;
                                    shell.publish(Message::SendHoldCancel);
                                    if last_step
                                        .is_none_or(|t| t.elapsed() >= COOL)
                                    {
                                        *last_step = Some(Instant::now());
                                        shell.publish(if dy < 0.0 {
                                            Message::CyclePanelSwipe(true)
                                        } else {
                                            Message::HidePanel
                                        });
                                    }
                                }
                            }
                        }
                        event::Event::Mouse(mouse::Event::ButtonReleased(
                            mouse::Button::Left,
                        )) => {
                            *drag_y = None;
                            if let Some(at) = pressed_at.take() {
                                shell.publish(Message::SendHoldCancel);
                                if cursor.is_over(layout.bounds())
                                    && at.elapsed() < HOLD
                                {
                                    shell.publish(if send_en_mode {
                                        Message::SendTranslatedEnglish
                                    } else {
                                        Message::Send
                                    });
                                }
                            }
                        }
                        event::Event::Mouse(mouse::Event::WheelScrolled {
                            delta,
                        }) if cursor.is_over(layout.bounds()) => {
                            let step = match *delta {
                                mouse::ScrollDelta::Lines { y, .. } => y,
                                mouse::ScrollDelta::Pixels { y, .. } => {
                                    y / 24.0
                                }
                            };
                            *wheel_acc = if (step > 0.0 && *wheel_acc < 0.0)
                                || (step < 0.0 && *wheel_acc > 0.0)
                            {
                                step
                            } else {
                                *wheel_acc + step
                            };
                            if wheel_acc.abs() >= 1.0
                                && last_step.is_none_or(|t| t.elapsed() >= COOL)
                            {
                                let up = *wheel_acc > 0.0;
                                *wheel_acc = 0.0;
                                *last_step = Some(Instant::now());
                                shell.publish(if up {
                                    Message::CyclePanelSwipe(true)
                                } else {
                                    Message::HidePanel
                                });
                            }
                        }
                        _ => {}
                    }
                },
            )
            .into();
    }

    let tri_w = ((send_button_width - 8.0) / 3.0).max(1.0);
    let tri_btn = |icon_el: Element<'a, Message>,
                   left_msg: Message,
                   right_msg: Option<Message>|
     -> Element<'a, Message> {
        let b = button(
            container(icon_el)
                .width(Length::Fill)
                .height(Length::Fixed(row_height))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(tri_w))
        .height(Length::Shrink)
        .padding(0)
        .style(move |theme: &Theme, status| {
            let base = theme::container::buffer_text_input(theme);
            let active = matches!(
                status,
                button::Status::Hovered | button::Status::Pressed
            );
            let bubble_color = theme.styles().buffer.background_text_input;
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
                        yellow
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

        let mut ma = mouse_area(b).interaction(mouse::Interaction::Pointer);
        if let Some(rmsg) = right_msg {
            ma = ma.on_right_press(rmsg);
        }
        ma.into()
    };

    let smiley_tri_btn =
        |icon_el: Element<'a, Message>| -> Element<'a, Message> {
            let b = button(
                container(icon_el)
                    .width(Length::Fill)
                    .height(Length::Fixed(row_height))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fixed(tri_w))
            .height(Length::Shrink)
            .padding(0)
            .style(move |theme: &Theme, status| {
                let base = theme::container::buffer_text_input(theme);
                let active = matches!(
                    status,
                    button::Status::Hovered | button::Status::Pressed
                );
                let bubble_color =
                    theme.styles().buffer.background_text_input;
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
                        color: if line_skin {
                            bubble_color
                        } else {
                            iced::Color::TRANSPARENT
                        },
                    },
                    shadow: iced::Shadow::default(),
                    ..Default::default()
                }
            })
            .on_press(Message::TogglePanelEmojis);

            let base_btn: Element<'a, Message> = mouse_area(b)
                .interaction(mouse::Interaction::Pointer)
                .on_right_press(Message::ToggleBtn0Alt)
                .into();
            decorate(
                mouse_area(base_btn)
                    .on_enter(Message::SmileyHovered(true))
                    .on_exit(Message::SmileyHovered(false)),
            )
                .update(
                    |pressed_at: &mut Option<Instant>,
                     inner: &mut Element<'a, Message>,
                     tree: &mut Tree,
                     event: &iced::Event,
                     layout: Layout,
                     cursor: mouse::Cursor,
                     renderer: &Renderer,
                     shell: &mut Shell<'_, Message>,
                     viewport: &iced::Rectangle| {
                        if let event::Event::Mouse(
                            mouse::Event::ButtonPressed {
                                button: mouse::Button::Left,
                                ..
                            },
                        ) = event
                            && cursor.is_over(layout.bounds())
                        {
                            *pressed_at = Some(Instant::now());
                            shell.publish(Message::LeftHoldStart);
                            return;
                        }
                        if let event::Event::Mouse(
                            mouse::Event::ButtonReleased(mouse::Button::Left),
                        ) = event
                        {
                            if let Some(at) = pressed_at.take() {
                                shell.publish(Message::LeftHoldCancel);
                                if cursor.is_over(layout.bounds())
                                    && at.elapsed() < Duration::from_millis(450)
                                {
                                    shell.publish(Message::TogglePanelEmojis);
                                }
                            }
                            return;
                        }
                        inner.as_widget_mut().update(
                            tree, event, layout, cursor, renderer, shell,
                            viewport,
                        );
                    },
                )
                .into()
        };

    let gear_tri_btn = |right_msg: Option<Message>| -> Element<'a, Message> {
        let base_btn = tri_btn(
            crate::icon::settings()
                .size(input_font_size + 3.0)
                .style(theme::text::secondary)
                .into(),
            Message::TogglePanelConfig,
            right_msg,
        );
        decorate(mouse_area(base_btn).on_exit(Message::SmileyPressCancel))
            .update(
                |pressed_at: &mut Option<Instant>,
                 inner: &mut Element<'a, Message>,
                 tree: &mut Tree,
                 event: &iced::Event,
                 layout: Layout,
                 cursor: mouse::Cursor,
                 renderer: &Renderer,
                 shell: &mut Shell<'_, Message>,
                 viewport: &iced::Rectangle| {
                    if let event::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Left,
                        ..
                    }) = event
                        && cursor.is_over(layout.bounds())
                    {
                        *pressed_at = Some(Instant::now());
                        shell.publish(Message::SmileyPressStart);
                        return;
                    }
                    if let event::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Left,
                    )) = event
                    {
                        if let Some(at) = pressed_at.take() {
                            shell.publish(Message::SmileyPressCancel);
                            if cursor.is_over(layout.bounds())
                                && at.elapsed() < Duration::from_millis(500)
                            {
                                shell.publish(Message::TogglePanelConfig);
                            }
                        }
                        return;
                    }
                    inner.as_widget_mut().update(
                        tree, event, layout, cursor, renderer, shell, viewport,
                    );
                },
            )
            .into()
    };

    let sidebar_tri_btn =
        |icon_el: Element<'a, Message>,
         short_msg: Message|
         -> Element<'a, Message> {
            let base_btn = tri_btn(
                icon_el,
                short_msg.clone(),
                Some(Message::ToggleBtn2Alt),
            );
            decorate(base_btn)
                .update(
                    move |pressed_at: &mut Option<Instant>,
                          inner: &mut Element<'a, Message>,
                          tree: &mut Tree,
                          event: &iced::Event,
                          layout: Layout,
                          cursor: mouse::Cursor,
                          renderer: &Renderer,
                          shell: &mut Shell<'_, Message>,
                          viewport: &iced::Rectangle| {
                        if let event::Event::Mouse(
                            mouse::Event::ButtonPressed {
                                button: mouse::Button::Left,
                                ..
                            },
                        ) = event
                            && cursor.is_over(layout.bounds())
                        {
                            *pressed_at = Some(Instant::now());
                            shell.publish(Message::Btn2HoldStart);
                            return;
                        }
                        if let event::Event::Mouse(
                            mouse::Event::ButtonReleased(mouse::Button::Left),
                        ) = event
                        {
                            if let Some(at) = pressed_at.take() {
                                if at.elapsed() < Duration::from_millis(450) {
                                    shell.publish(Message::Btn2HoldCancel);
                                    if cursor.is_over(layout.bounds()) {
                                        shell.publish(short_msg.clone());
                                    }
                                }
                            }
                            return;
                        }
                        inner.as_widget_mut().update(
                            tree, event, layout, cursor, renderer, shell,
                            viewport,
                        );
                    },
                )
                .into()
        };

    let panel_left = matches!(
        crate::screen::dashboard::load_panel_side(),
        crate::screen::dashboard::ButtonsSide::Left
    );
    match buffer_kind {
        InputBufferKind::Server => {
            let b_hash = tri_btn(
                text("#")
                    .size(input_font_size + 3.0)
                    .line_height(LineHeight::Relative(1.0))
                    .font(font::PRIMARY.clone())
                    .style(theme::text::secondary)
                    .into(),
                Message::ToggleServerChannelList,
                None,
            );
            let b_search = tri_btn(
                crate::icon::plus()
                    .size(input_font_size + 3.0)
                    .style(theme::text::secondary)
                    .into(),
                Message::OpenAddServer,
                None,
            );
            let b_gear = gear_tri_btn(None);
            if panel_left {
                row![b_gear, b_search, b_hash]
            } else {
                row![b_hash, b_search, b_gear]
            }
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        }
        InputBufferKind::Channel => {
            let b0 = if state.btn0_alt {
                tri_btn(
                    crate::icon::plus()
                        .size(input_font_size + 3.0)
                        .style(theme::text::secondary)
                        .into(),
                    Message::UploadSmart,
                    Some(Message::ToggleBtn0Alt),
                )
            } else {
                smiley_tri_btn(
                    text(if is_winking {
                        "\u{1F609}"
                    } else {
                        "\u{263A}\u{FE0E}"
                    })
                        .size(input_font_size + 3.0)
                        .line_height(LineHeight::Relative(1.0))
                        .font(font::PRIMARY.clone())
                        .style(theme::text::secondary)
                        .into(),
                )
            };
            let b1 = if state.btn1_alt {
                tri_btn(
                    crate::icon::search()
                        .width(input_font_size + 3.0)
                        .height(input_font_size + 3.0)
                        .style(theme::text::secondary)
                        .into(),
                    Message::ToggleChatSearch,
                    Some(Message::ToggleBtn1Alt),
                )
            } else {
                tri_btn(
                    crate::icon::people()
                        .size(input_font_size + 3.0)
                        .style(theme::text::secondary)
                        .into(),
                    Message::TogglePanelNicks,
                    Some(Message::ToggleBtn1Alt),
                )
            };
            let b2 = if state.btn2_alt {
                gear_tri_btn(Some(Message::ToggleBtn2Alt))
            } else {
                let b2_msg = if sidebar_visible {
                    Message::ToggleSidebar
                } else {
                    Message::TogglePanelBuffers
                };
                sidebar_tri_btn(
                    text("#")
                        .size(input_font_size + 3.0)
                        .line_height(LineHeight::Relative(1.0))
                        .font(font::PRIMARY.clone())
                        .style(theme::text::secondary)
                        .into(),
                    b2_msg,
                )
            };
            if panel_left {
                row![b2, b1, b0]
            } else {
                row![b0, b1, b2]
            }
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        }
        InputBufferKind::Query => {
            let b0 = if state.btn0_alt {
                tri_btn(
                    crate::icon::plus()
                        .size(input_font_size + 3.0)
                        .style(theme::text::secondary)
                        .into(),
                    Message::UploadSmart,
                    Some(Message::ToggleBtn0Alt),
                )
            } else {
                smiley_tri_btn(
                    text(if is_winking {
                        "\u{1F609}"
                    } else {
                        "\u{263A}\u{FE0E}"
                    })
                        .size(input_font_size + 3.0)
                        .line_height(LineHeight::Relative(1.0))
                        .font(font::PRIMARY.clone())
                        .style(theme::text::secondary)
                        .into(),
                )
            };

            let b1 = if state.btn1_alt {
                tri_btn(
                    crate::icon::search()
                        .width(input_font_size + 3.0)
                        .height(input_font_size + 3.0)
                        .style(theme::text::secondary)
                        .into(),
                    Message::ToggleChatSearch,
                    Some(Message::ToggleBtn1Alt),
                )
            } else {
                tri_btn(
                    crate::icon::share()
                        .size(input_font_size + 3.0)
                        .style(theme::text::secondary)
                        .into(),
                    Message::OpenSwissTransfer,
                    Some(Message::ToggleBtn1Alt),
                )
            };

            let b2 = if state.btn2_alt {
                gear_tri_btn(Some(Message::ToggleBtn2Alt))
            } else {
                let b2_msg = if sidebar_visible {
                    Message::ToggleSidebar
                } else {
                    Message::TogglePanelBuffers
                };
                sidebar_tri_btn(
                    text("#")
                        .size(input_font_size + 3.0)
                        .line_height(LineHeight::Relative(1.0))
                        .font(font::PRIMARY.clone())
                        .style(theme::text::secondary)
                        .into(),
                    b2_msg,
                )
            };

            if panel_left {
                row![b2, b1, b0]
            } else {
                row![b0, b1, b2]
            }
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        }
    }
}

fn maybe_our_user<'a>(
    our_user: Option<&User>,
    registry: &'a dyn metadata::Registry,
    config: &'a Config,
    theme: &'a Theme,
) -> impl IntoIterator<Item = Element<'a, Message>> {
    if config.buffer.text_input.nickname.enabled {
        our_user
            .map(|user| {
                let user_display = UserDisplay::new(
                    user,
                    config.buffer.text_input.nickname.show_access_levels,
                    config.buffer.nickname.show_bot_icon,
                    false,
                    registry,
                    &config.display.nickname,
                    None,
                    config.display.truncation_character,
                    None,
                    true,
                );

                vec![
                    container(user_display.into_element(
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
                    ))
                    .padding(padding::right(4))
                    .into(),
                    rule::vertical(1.0).into(),
                ]
            })
            .unwrap_or_default()
    } else {
        vec![]
    }
    .into_iter()
}
fn reply_bar<'a>(
    reply_preview: &'a message::ReplyPreview,
    channel_users: Option<&'a ChannelUsers>,
    registry: &'a dyn metadata::Registry,
    config: &'a Config,
    theme: &'a Theme,
) -> crate::widget::Element<'a, Message> {
    let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from) * 0.85;

    let reply_preview = reply_preview_content(
        Some(reply_preview),
        false,
        false,
        font_size,
        channel_users,
        registry,
        config,
        theme,
    );

    container(
        row![
            crate::icon::reply().style(theme::text::primary),
            row![
                text("Replying to ")
                    .style(theme::text::primary)
                    .size(font_size),
                reply_preview
            ]
            .width(Length::Fill),
            tooltip(
                button(center(crate::icon::cancel()))
                    .on_press(Message::ClearDraftReply)
                    .width(20)
                    .height(20)
                    .style(|theme, status| {
                        theme::button::secondary(theme, status, false)
                    })
                    .padding(5),
                Some(format!(
                    "Remove reply ({})",
                    shortcut::KeyBind::from((
                        Key::Named(key::Named::Escape),
                        keyboard::Modifiers::default()
                    ))
                )),
                widget::tooltip::Position::Top,
                theme,
            )
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([2, 8])
    .into()
}

fn notice_view<'a, 'b, Message: 'a>(
    notice: &'a Notice,
    theme: &'a Theme,
) -> Element<'a, Message> {
    container(match notice {
        Notice::Warning(notice_string) => text(notice_string)
            .style(theme::text::warning)
            .font_maybe(theme::font_style::warning(theme).map(font::get)),
        Notice::Error(notice_string) => text(notice_string)
            .style(theme::text::error)
            .font_maybe(theme::font_style::error(theme).map(font::get)),
    })
    .padding(8)
    .style(theme::container::tooltip)
    .into()
}

#[derive(Debug, Clone)]
pub struct State {
    input_id: widget::Id,
    recents_scroll_id: widget::Id,
    input_content: text_editor::Content,
    input_text: String,
    wake_manual_char: Option<(char, Instant)>,
    parsed: Vec<Result<input::Parsed, input::Error>>,
    notice: Option<Notice>,
    completion: Completion,
    selected_history: Option<usize>,
    last_typing_at: Option<Instant>,
    uploading: usize,
    next_upload_id: u32,
    upload_anim: f32,
    spinner_hovered: bool,
    smiley_hovered: bool,
    smiley_winking: bool,
    smiley_wink_gen: u64,
    upload_abort_handles: Vec<futures::future::AbortHandle>,
    draft_reply: Option<input::DraftReply>,
    reply_preview: Option<message::ReplyPreview>,
    emoji_picker_open: bool,
    emoji_search_id: widget::Id,
    emoji_search: String,
    emoji_category: crate::emoji::Category,
    emoji_picker_scale: f32,
    emoji_grid_scroll_id: widget::Id,
    emoji_category_scroll_id: widget::Id,
    recent_emojis: Vec<String>,
    smiley_hold_gen: u64,
    left_hold_gen: u64,
    btn2_hold_gen: u64,
    send_hold_gen: u64,
    send_en_mode: bool,
    pub room_translate_active: bool,
    editing_nick: bool,
    nick_draft: String,
    nick_input_id: widget::Id,
    chat_search_active: bool,
    btn0_alt: bool,
    btn1_alt: bool,
    btn2_alt: bool,
    smiley_btn_mode: u8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            input_id: widget::Id::unique(),
            recents_scroll_id: widget::Id::unique(),
            input_content: text_editor::Content::new(),
            input_text: String::new(),
            wake_manual_char: None,
            parsed: Vec::new(),
            notice: None,
            completion: Completion::default(),
            selected_history: None,
            last_typing_at: None,
            uploading: 0,
            next_upload_id: 0,
            upload_anim: 0.0,
            spinner_hovered: false,
            smiley_hovered: false,
            smiley_winking: false,
            smiley_wink_gen: 0,
            upload_abort_handles: Vec::new(),
            draft_reply: None,
            reply_preview: None,
            emoji_picker_open: false,
            emoji_search_id: widget::Id::unique(),
            emoji_search: String::new(),
            emoji_category: crate::emoji::Category::Recent,
            emoji_picker_scale: FLOATING_EMOJI_SCALE_MIN,
            emoji_grid_scroll_id: widget::Id::unique(),
            emoji_category_scroll_id: widget::Id::unique(),
            recent_emojis: load_recent_emojis(),
            smiley_hold_gen: 0,
            left_hold_gen: 0,
            btn2_hold_gen: 0,
            send_hold_gen: 0,
            send_en_mode: false,
            room_translate_active: false,
            editing_nick: false,
            nick_draft: String::new(),
            nick_input_id: widget::Id::unique(),
            chat_search_active: false,
            btn0_alt: false,
            btn1_alt: false,
            btn2_alt: false,
            smiley_btn_mode: 0,
        }
    }
}

impl State {
    pub fn is_emoji_picker_open(&self) -> bool {
        self.emoji_picker_open
    }

    pub fn is_editing_nick(&self) -> bool {
        self.editing_nick
    }

    pub fn is_empty(&self) -> bool {
        self.input_content.text().is_empty()
    }
    pub fn recent_emojis(&self) -> &[String] {
        &self.recent_emojis
    }
    pub fn wake_and_focus(&self, ch: Option<char>) -> Task<Message> {
        if self.editing_nick {
            return Task::none();
        }
        operation::is_focused(self.input_id.clone())
            .map(move |focused| Message::WakeChecked(focused, ch))
    }
    pub fn new(
        cache: input::Cache<'_>,
        buffer: &buffer::Upstream,
        clients: &client::Map,
        storage: &storage::Manager,
        config: &Config,
    ) -> Self {
        let mut input_content = if cache.draft_message.is_empty() {
            text_editor::Content::new()
        } else {
            text_editor::Content::with_text(cache.draft_message)
        };

        input_content.perform(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        ));
        let input_text = input_content.text();

        let mut state = Self {
            input_content,
            input_text,
            draft_reply: cache.draft_reply.cloned(),
            ..Self::default()
        };

        state.process_completion_and_notice(buffer, clients, storage, config);

        state
    }

    pub fn draft_reply(&self) -> Option<&input::DraftReply> {
        self.draft_reply.as_ref()
    }

    pub fn set_reply_preview(&mut self, reply_preview: message::ReplyPreview) {
        self.reply_preview = Some(reply_preview);
    }

    pub fn update(
        &mut self,
        message: Message,
        in_focus_mode: bool,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        models: &model::Manager,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        let result = self.update_inner(
            message,
            in_focus_mode,
            buffer,
            clients,
            buffers_context,
            focused_window,
            models,
            storage,
            config,
        );
        self.input_text = self.input_content.text();
        result
    }

    fn update_inner(
        &mut self,
        message: Message,
        in_focus_mode: bool,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        models: &model::Manager,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        let current_target = buffer.target();

        match message {
            Message::InputChanged(value) => {
                if let Some((c, at)) = self.wake_manual_char.take() {
                    // If the same key event that woke the inbox is also
                    // delivered to the freshly focused text_input, ignore the
                    // duplicate insertion instead of doubling the character.
                    let duplicate = at.elapsed() < Duration::from_millis(30)
                        && (value.strip_suffix(c)
                            == Some(self.input_text.as_str())
                            || value.strip_prefix(c)
                                == Some(self.input_text.as_str()));
                    if duplicate {
                        return (Task::none(), None);
                    }
                }
                self.input_content = text_editor::Content::with_text(&value);
                self.input_content.perform(text_editor::Action::Move(
                    text_editor::Motion::DocumentEnd,
                ));
                self.notice = None;
                self.selected_history = None;
                self.parse_lines_and_maybe_send_typing_status(
                    buffer, clients, config,
                );
                self.process_completion_and_notice(
                    buffer, clients, storage, config,
                );
                self.maybe_send_typing_status(buffer, clients);
                if self.chat_search_active {
                    return (
                        Task::none(),
                        Some(Event::ChatSearchChanged(Some(value))),
                    );
                }
                storage.record_draft(RawInput {
                    buffer: buffer.clone(),
                    text: self.input_content.text(),
                    reply: self.draft_reply.clone(),
                });
                (Task::none(), None)
            }
            Message::SubmitInput => {
                let message = if self.send_en_mode {
                    Message::SendTranslatedEnglish
                } else {
                    Message::Send
                };
                return self.update(
                    message,
                    in_focus_mode,
                    buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
            }
            Message::SelectAllInput => {
                let id = self.input_id.clone();
                return (
                    Task::batch([
                        operation::focus(id.clone()),
                        operation::select_all(id),
                    ]),
                    None,
                );
            }
            Message::ToggleSidebar => {
                (Task::none(), Some(Event::ToggleSidebar))
            }
            Message::OpenQuery(server, query) => {
                (Task::none(), Some(Event::OpenQuery(server, query)))
            }
            Message::CloseQuery(server, query) => {
                (Task::none(), Some(Event::CloseQuery(server, query)))
            }
            Message::StartEditNick => {
                self.editing_nick = true;
                self.nick_draft.clear();
                (operation::focus(self.nick_input_id.clone()), None)
            }
            Message::NickDraftChanged(val) => {
                self.nick_draft = val;
                (Task::none(), None)
            }
            Message::SubmitEditNick => {
                self.editing_nick = false;
                let new_nick = self.nick_draft.trim().to_string();
                if !new_nick.is_empty() {
                    let current = clients
                        .nickname(buffer.as_server())
                        .map(ToString::to_string)
                        .unwrap_or_default();
                    if new_nick != current {
                        let cmd = command::Irc::Nick(new_nick);
                        let srv_buf = buffer::Upstream::Server(
                            buffer.as_server().clone(),
                        );
                        if let Some(encoded) =
                            data::Input::from_command(srv_buf.clone(), cmd)
                                .encoded()
                        {
                            clients.send_from_buffer(
                                &srv_buf,
                                encoded,
                                TokenPriority::User,
                            );
                        }
                    }
                }
                (self.focus(), None)
            }
            Message::CancelEditNick => {
                self.editing_nick = false;
                (self.focus(), None)
            }
            Message::WakeChecked(already_focused, ch) => {
                if let Some(c) = ch {
                    // `Event::Char` is only emitted for key presses not
                    // captured by the focused widget, so insert the character
                    // even if another wake just applied focus before this
                    // message was handled.
                    self.input_content.perform(
                        text_editor::Action::Move(
                            text_editor::Motion::DocumentEnd,
                        ),
                    );
                    self.input_content.perform(
                        text_editor::Action::Edit(
                            text_editor::Edit::Insert(c),
                        ),
                    );
                    self.input_content.perform(
                        text_editor::Action::Move(
                            text_editor::Motion::DocumentEnd,
                        ),
                    );
                    self.input_text = self.input_content.text();
                    self.wake_manual_char = Some((c, Instant::now()));
                    (self.focus(), None)
                } else if already_focused {
                    (Task::none(), None)
                } else {
                    (self.focus(), None)
                }
            }
            Message::ToggleChatSearch => {
                self.chat_search_active = !self.chat_search_active;
                let event = if self.chat_search_active {
                    let q = self.input_content.text();
                    Some(Event::ChatSearchChanged(Some(q)))
                } else {
                    self.input_content = text_editor::Content::new();
                    self.completion.reset();
                    Some(Event::ChatSearchChanged(None))
                };
                (self.focus(), event)
            }
            Message::ToggleUserList => {
                (Task::none(), Some(Event::ToggleUserList))
            }
            Message::CloseEmojiPicker => {
                self.emoji_picker_open = false;
                self.emoji_search.clear();
                (self.focus(), None)
            }
            Message::SmileyHovered(hovered) => {
                self.smiley_hovered = hovered;
                if !hovered {
                    self.smiley_winking = false;
                    self.smiley_wink_gen =
                        self.smiley_wink_gen.wrapping_add(1);
                    self.left_hold_gen = self.left_hold_gen.wrapping_add(1);
                }
                (Task::none(), None)
            }
            Message::SmileyWinkTick(generation) => {
                if self.smiley_wink_gen == generation {
                    self.smiley_winking = false;
                    self.smiley_wink_gen =
                        self.smiley_wink_gen.wrapping_add(1);
                }
                (Task::none(), None)
            }
            Message::SmileyPressStart => {
                self.smiley_hold_gen = self.smiley_hold_gen.wrapping_add(1);
                let generation = self.smiley_hold_gen;
                (
                    Task::perform(
                        time::sleep(Duration::from_secs(1)),
                        move |()| Message::SmileyHoldTick(generation),
                    ),
                    None,
                )
            }
            Message::SmileyPressCancel => {
                self.smiley_hold_gen = self.smiley_hold_gen.wrapping_add(1);
                (Task::none(), None)
            }
            Message::SmileyHoldTick(generation) => {
                if self.smiley_hold_gen == generation {
                    self.smiley_hold_gen = self.smiley_hold_gen.wrapping_add(1);
                }
                (Task::none(), None)
            }
            Message::LeftHoldStart => {
                self.left_hold_gen = self.left_hold_gen.wrapping_add(1);
                let generation = self.left_hold_gen;
                (
                    Task::perform(
                        time::sleep(Duration::from_millis(450)),
                        move |()| Message::LeftHoldTick(generation),
                    ),
                    None,
                )
            }
            Message::LeftHoldCancel => {
                self.left_hold_gen = self.left_hold_gen.wrapping_add(1);
                (Task::none(), None)
            }
            Message::LeftHoldTick(generation) => {
                if self.left_hold_gen == generation {
                    self.left_hold_gen = self.left_hold_gen.wrapping_add(1);
                    crate::screen::dashboard::toggle_emoticons_mode();
                    (Task::none(), None)
                } else {
                    (Task::none(), None)
                }
            }
            Message::Btn2HoldStart => {
                self.btn2_hold_gen = self.btn2_hold_gen.wrapping_add(1);
                let generation = self.btn2_hold_gen;
                (
                    Task::perform(
                        time::sleep(Duration::from_millis(450)),
                        move |()| Message::Btn2HoldTick(generation),
                    ),
                    None,
                )
            }
            Message::Btn2HoldCancel => {
                self.btn2_hold_gen = self.btn2_hold_gen.wrapping_add(1);
                (Task::none(), None)
            }
            Message::Btn2HoldTick(generation) => {
                if self.btn2_hold_gen == generation {
                    self.btn2_hold_gen = self.btn2_hold_gen.wrapping_add(1);
                    (Task::none(), Some(Event::ToggleSidebarVisibility))
                } else {
                    (Task::none(), None)
                }
            }
            Message::SendHoldStart => {
                if matches!(buffer, buffer::Upstream::Server(_)) {
                    return (Task::none(), None);
                }
                self.send_hold_gen = self.send_hold_gen.wrapping_add(1);
                let generation = self.send_hold_gen;
                (
                    Task::perform(
                        time::sleep(Duration::from_millis(500)),
                        move |()| Message::SendHoldTick(generation),
                    ),
                    None,
                )
            }
            Message::SendHoldCancel => {
                self.send_hold_gen = self.send_hold_gen.wrapping_add(1);
                (Task::none(), None)
            }
            Message::SendHoldTick(generation) => {
                if self.send_hold_gen == generation {
                    self.send_hold_gen = self.send_hold_gen.wrapping_add(1);
                    self.send_en_mode = !self.send_en_mode;
                }
                (Task::none(), None)
            }
            Message::ToggleRoomTranslate => {
                self.room_translate_active = !self.room_translate_active;
                if self.room_translate_active {
                    self.send_en_mode = true;
                }
                (
                    Task::none(),
                    Some(Event::ToggleRoomTranslate(
                        self.room_translate_active,
                    )),
                )
            }
            Message::TogglePanelConfig => {
                (Task::none(), Some(Event::TogglePanelConfig))
            }
            Message::TogglePanelEmojis => {
                self.smiley_winking = true;
                self.smiley_wink_gen = self.smiley_wink_gen.wrapping_add(1);
                let generation = self.smiley_wink_gen;
                let wink_task = Task::perform(
                    time::sleep(Duration::from_millis(280)),
                    move |()| Message::SmileyWinkTick(generation),
                );

                if crate::screen::dashboard::load_emoji_picker_mode()
                    == crate::screen::dashboard::EmojiPickerMode::Floating
                {
                    self.emoji_picker_open = !self.emoji_picker_open;
                    self.emoji_search.clear();
                    if self.emoji_picker_open {
                        let focus_task = operation::focus(
                            self.emoji_search_id.clone(),
                        );
                        (Task::batch([wink_task, focus_task]), None)
                    } else {
                        (wink_task, None)
                    }
                } else {
                    self.emoji_picker_open = false;
                    (wink_task, Some(Event::TogglePanelEmojis))
                }
            }
            Message::TogglePanelNicks => {
                (Task::none(), Some(Event::TogglePanelNicks))
            }
            Message::TogglePanelBuffers => {
                (Task::none(), Some(Event::TogglePanelBuffers))
            }
            Message::ToggleServerChannelList => {
                (Task::none(), Some(Event::ToggleServerChannelList))
            }
            Message::OpenAddServer => {
                (Task::none(), Some(Event::OpenAddServer))
            }
            Message::FocusPanelSearch => {
                (Task::none(), Some(Event::FocusPanelSearch))
            }
            Message::OpenSwissTransfer => {
                let _ = crate::open_url::open("https://swisstransfer.com");
                (Task::none(), None)
            }
            Message::CycleSmileyBtnMode => {
                self.smiley_btn_mode = (self.smiley_btn_mode + 1) % 3;
                (Task::none(), None)
            }
            Message::ToggleBtn0Alt => {
                self.btn0_alt = !self.btn0_alt;
                (Task::none(), None)
            }
            Message::ToggleBtn1Alt => {
                self.btn1_alt = !self.btn1_alt;
                (Task::none(), None)
            }
            Message::ToggleBtn2Alt => {
                self.btn2_alt = !self.btn2_alt;
                (Task::none(), None)
            }
            Message::HidePanel => (Task::none(), Some(Event::HidePanel)),
            Message::CyclePanelWheel(forward) => {
                (Task::none(), Some(Event::CyclePanelWheel(forward)))
            }
            Message::CyclePanelSwipe(forward) => {
                (Task::none(), Some(Event::CyclePanelSwipe(forward)))
            }
            Message::EmojiSearchChanged(query) => {
                self.emoji_search = query;
                (
                    operation::scroll_to(
                        self.emoji_grid_scroll_id.clone(),
                        scrollable::AbsoluteOffset {
                            x: None,
                            y: Some(0.0),
                        },
                        operation::Animation::default(),
                    ),
                    None,
                )
            }
            Message::EmojiPickerScaleChanged(scale) => {
                self.emoji_picker_scale = scale.clamp(
                    FLOATING_EMOJI_SCALE_MIN,
                    FLOATING_EMOJI_SCALE_MAX,
                );
                (Task::none(), None)
            }
            Message::SelectEmojiCategory(category) => {
                self.emoji_category = category;
                self.emoji_search.clear();
                (
                    operation::scroll_to(
                        self.emoji_grid_scroll_id.clone(),
                        scrollable::AbsoluteOffset {
                            x: None,
                            y: Some(0.0),
                        },
                        operation::Animation::default(),
                    ),
                    None,
                )
            }
            Message::RemoveRecentEmoji(emoji) => {
                self.recent_emojis.retain(|e| e != &emoji);
                save_recent_emojis(&self.recent_emojis);
                (Task::none(), None)
            }
            Message::InsertEmoji(emoji) => {
                self.recent_emojis.retain(|e| e != &emoji);
                self.recent_emojis.insert(0, emoji.clone());
                self.recent_emojis.truncate(36);
                save_recent_emojis(&self.recent_emojis);
                self.emoji_picker_open = false;
                self.emoji_search.clear();
                self.input_content.perform(text_editor::Action::Move(
                    text_editor::Motion::DocumentEnd,
                ));

                let current = self.input_content.text();
                let to_insert =
                    if !current.is_empty() && !current.ends_with(' ') {
                        format!(" {emoji}")
                    } else {
                        emoji
                    };

                self.input_content.perform(text_editor::Action::Edit(
                    text_editor::Edit::Paste(std::sync::Arc::new(to_insert)),
                ));

                storage.record_draft(RawInput {
                    buffer: buffer.clone(),
                    text: self.input_content.text(),
                    reply: self.draft_reply.clone(),
                });

                (self.focus(), None)
            }

            Message::ExecFinished { buffer, result } => match result {
                Ok(output) => {
                    let parsed = input::parse(
                        buffer.clone(),
                        &AutoFormat::Disabled,
                        output.as_str(),
                        None,
                        clients.nickname(buffer.as_server()),
                        buffer.as_channel().map(|target| {
                            clients
                                .get_channels(buffer.as_server())
                                .any(|channel| target == channel)
                        }),
                        clients.get_server_is_connected(buffer.as_server()),
                        clients.get_isupport_ref(buffer.as_server()),
                        clients.get_capabilities_ref(buffer.as_server()),
                        clients.get_features_ref(buffer.as_server()),
                        clients.get_filehost(buffer.as_server()),
                        clients.get_relay_bytes(buffer.as_server()),
                        config,
                    );

                    match parsed {
                        Ok(input::Parsed::Internal(
                            command::Internal::Exec(_),
                        )) => {
                            self.notice = Some(Notice::Error(String::from(
                                "exec output cannot invoke /exec",
                            )));

                            (Task::none(), None)
                        }
                        Ok(parsed) => self.send_input_line(
                            parsed,
                            &buffer,
                            clients,
                            buffers_context,
                            focused_window,
                            storage,
                            config,
                        ),
                        Err(error) => {
                            self.notice =
                                Some(Notice::Error(error.to_string()));
                            (Task::none(), None)
                        }
                    }
                }
                Err(error) => {
                    self.notice = Some(Notice::Error(error));
                    (Task::none(), None)
                }
            },
            Message::TranslatedInput {
                buffer,
                text,
                original,
            } => {
                record_sent_translation(&text, &original);
                self.input_content = text_editor::Content::with_text(&text);
                self.parse_lines(&buffer, clients, config);
                self.input_content = text_editor::Content::new();

                let lines = self
                    .parsed
                    .drain(..)
                    .filter_map(Result::ok)
                    .filter(|parsed| parsed.code_fence().is_none())
                    .collect();

                self.send_input_lines(
                    lines,
                    &buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    storage,
                    config,
                )
            }
            Message::SysInfoReceived(info) => {
                let sysinfo_config = &config.buffer.commands.sysinfo;

                let sysinfo_parts = [
                    // OS
                    sysinfo_config.os.then(|| {
                        info.system_version.as_deref().map_or_else(
                            || "OS: Unknown".to_string(),
                            |version| {
                                if let Some(kernel) = &info.system_kernel {
                                    format!("OS: {version} ({kernel})")
                                } else {
                                    format!("OS: {version}")
                                }
                            },
                        )
                    }),
                    // CPU
                    sysinfo_config
                        .cpu
                        .then(|| format!("CPU: {}", info.cpu_brand.trim())),
                    // Memory
                    sysinfo_config.memory.then(|| {
                        let total_gb = (info.memory_total as f64
                            / (1024.0 * 1024.0 * 1024.0))
                            .ceil()
                            as u64;
                        format!("MEM: {total_gb} GB")
                    }),
                    // GPU
                    sysinfo_config.gpu.then(|| {
                        format!(
                            "GPU: {} ({})",
                            info.graphics_adapter.trim(),
                            info.graphics_backend.trim()
                        )
                    }),
                    // Uptime
                    sysinfo_config
                        .uptime
                        .then(|| {
                            uptime_lib::get().ok().map(|uptime| {
                                format!(
                                    "UP: {:#}",
                                    SignedDuration::from_secs(
                                        i64::try_from(uptime.as_secs())
                                            .unwrap_or(i64::MAX),
                                    )
                                )
                            })
                        })
                        .flatten(),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();

                // If no sysinfo is enabled, don't send anything
                if sysinfo_parts.is_empty() {
                    return (Task::none(), None);
                }

                let message = sysinfo_parts.join(" ");

                if let Ok(parsed) = input::parse(
                    buffer.clone(),
                    &AutoFormat::Disabled,
                    message.as_str(),
                    None,
                    clients.nickname(buffer.as_server()),
                    buffer.as_channel().map(|target| {
                        clients
                            .get_channels(buffer.as_server())
                            .any(|channel| target == channel)
                    }),
                    clients.get_server_is_connected(buffer.as_server()),
                    clients.get_isupport_ref(buffer.as_server()),
                    clients.get_capabilities_ref(buffer.as_server()),
                    clients.get_features_ref(buffer.as_server()),
                    clients.get_filehost(buffer.as_server()),
                    clients.get_relay_bytes(buffer.as_server()),
                    config,
                ) {
                    self.send_input_line(
                        parsed,
                        buffer,
                        clients,
                        buffers_context,
                        focused_window,
                        storage,
                        config,
                    )
                } else {
                    (Task::none(), None)
                }
            }
            Message::FocusInput => {
                return (self.focus(), None);
            }
            Message::OpenChannel(server, channel) => {
                return (
                    Task::none(),
                    Some(Event::OpenChannel(server, channel)),
                );
            }
            Message::CloseChannel(server, channel) => {
                return (
                    Task::none(),
                    Some(Event::CloseChannel(server, channel)),
                );
            }

            Message::ClearChat => {
                storage.clear_model(history::Kind::from(buffer.clone()));
                (Task::none(), None)
            }
            Message::SendMe => {
                let current = self.input_content.text();
                let trimmed = current.trim();
                if trimmed.is_empty() {
                    return (Task::none(), None);
                }

                let prefixed = if trimmed.starts_with("/me ") {
                    trimmed.to_string()
                } else {
                    format!("/me {trimmed}")
                };

                self.input_content = text_editor::Content::with_text(&prefixed);

                return self.update(
                    Message::Send,
                    false,
                    buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
            }
            Message::SendTranslatedEnglish => {
                let current = self.input_content.text();
                let trimmed = current.trim();
                if trimmed.is_empty() {
                    return (Task::none(), None);
                }

                let prefixed = if trimmed.starts_with("!en ") {
                    trimmed.to_string()
                } else {
                    format!("!en {trimmed}")
                };

                self.input_content = text_editor::Content::with_text(&prefixed);

                return self.update(
                    Message::Send,
                    false,
                    buffer,
                    clients,
                    buffers_context,
                    focused_window,
                    models,
                    storage,
                    config,
                );
            }
            Message::Send => {
                if self.chat_search_active {
                    return (
                        self.focus(),
                        Some(Event::ChatSearchChanged(Some(
                            self.input_content.text(),
                        ))),
                    );
                }
                let cursor = self.input_content.cursor();

                // Reset notice
                self.notice = None;
                // Reset selected history
                self.selected_history = None;

                let visible_completion =
                    config.tooltips.show_for_autocomplete()
                        && self
                            .completion
                            .view(
                                self.input_content.text().as_str(),
                                cursor.position.index,
                                cursor.selection.is_some(),
                                buffer.as_server(),
                                config,
                                &Theme::default(),
                                Message::SelectCompletion,
                            )
                            .is_some();

                if visible_completion
                    && let Some(entry) = self.completion.select(config)
                    && let Some(line) = self
                        .input_content
                        .line(cursor.position.line)
                        .map(|line| line.text)
                {
                    let chantypes = clients
                        .get_server_chantypes_or_default(buffer.as_server());
                    let actions = entry.complete_input(
                        &line,
                        cursor.position.index,
                        chantypes,
                        config,
                    );

                    self.on_completion(buffer, storage, actions, true)
                } else if let Some(to_translate) = {
                    let raw_text = self.input_content.text();
                    let trimmed = raw_text.trim();
                    trimmed
                        .strip_prefix("!en ")
                        .or_else(|| trimmed.strip_prefix("!EN "))
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(ToString::to_string)
                } {
                    self.completion.reset();
                    storage.record_input_history(
                        buffer,
                        self.input_content.text().clone(),
                    );
                    self.input_content = text_editor::Content::new();
                    self.reset_typing();

                    let buffer = buffer.clone();
                    let original = to_translate.clone();
                    return (
                        Task::batch([
                            self.focus(),
                            Task::perform(
                                async move {
                                    translate_local(&to_translate, "es", "en")
                                        .await
                                        .unwrap_or(to_translate)
                                },
                                move |text| Message::TranslatedInput {
                                    buffer: buffer.clone(),
                                    text,
                                    original: original.clone(),
                                },
                            ),
                        ]),
                        None,
                    );
                    // IRCv3 draft/multiline forbids messages consisting
                    // entirely of blank lines, so we will take that as an
                    // IRC norm and require the same
                } else if !self.input_content.text().trim().is_empty() {
                    let current_text = self.input_content.text();
                    if current_text.trim_start().starts_with("/validate")
                        && current_text.contains(['\n', '\r'])
                    {
                        let single_line = current_text
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .collect::<Vec<_>>()
                            .join(" ");
                        self.input_content =
                            text_editor::Content::with_text(&single_line);
                    }
                    self.parse_lines(buffer, clients, config);

                    let check_line = cursor
                        .position
                        .line
                        .min(self.parsed.len().saturating_sub(1));

                    if let Some(Err(error)) = self.parsed.get(check_line) {
                        self.notice = Some(Notice::Error(error.to_string()));

                        return (self.focus(), None);
                    } else if let Some((position, line, error)) =
                        self.parsed.iter().enumerate().find_map(
                            |(position, parsed)| {
                                if let Err(error) = parsed
                                    && let Some(line) = self
                                        .input_content
                                        .line(position)
                                        .map(|line| line.text)
                                {
                                    Some((position, line, error))
                                } else {
                                    None
                                }
                            },
                        )
                    {
                        const MAX_SNIPPET_LEN: usize = 64;

                        let line_snippet =
                            if UnicodeSegmentation::graphemes(&*line, true)
                                .count()
                                <= MAX_SNIPPET_LEN
                            {
                                line
                            } else {
                                let mut line_snippet =
                                    UnicodeSegmentation::graphemes(
                                        &*line, true,
                                    )
                                    .take(MAX_SNIPPET_LEN)
                                    .collect::<String>();
                                line_snippet.push('…');

                                Cow::Owned(line_snippet)
                            };

                        self.notice = Some(Notice::Error(format!(
                            "error on line {}: {line_snippet}\
                           \n{error}",
                            position + 1
                        )));

                        return (self.focus(), None);
                    }

                    self.completion.reset();

                    storage.record_input_history(
                        buffer,
                        self.input_content.text().clone(),
                    );
                    self.input_content = text_editor::Content::new();
                    self.reset_typing();

                    let lines = self
                        .parsed
                        .drain(..)
                        .filter_map(Result::ok)
                        .filter(|parsed| parsed.code_fence().is_none())
                        .collect();

                    let (task, event) = self.send_input_lines(
                        lines,
                        buffer,
                        clients,
                        buffers_context,
                        focused_window,
                        storage,
                        config,
                    );

                    (Task::batch(vec![task, self.focus()]), event)
                } else {
                    (self.focus(), None)
                }
            }
            Message::Tab(reverse) => {
                if self.chat_search_active {
                    let current = self.input_content.text();
                    let trimmed = current.trim();
                    if !trimmed.is_empty()
                        && let Some(channel) = buffer.as_channel()
                        && let Some(users) = clients
                            .get_channel_users(buffer.as_server(), channel)
                    {
                        let lower = trimmed.to_ascii_lowercase();
                        let mut matches: Vec<String> = users
                            .into_iter()
                            .map(|u| u.nickname().to_string())
                            .filter(|n| {
                                n.to_ascii_lowercase().starts_with(&lower)
                            })
                            .collect();
                        matches.sort_by_key(|a| a.to_ascii_lowercase());
                        matches.dedup();
                        if !matches.is_empty() {
                            let next = if let Some(pos) = matches
                                .iter()
                                .position(|n| n.eq_ignore_ascii_case(trimmed))
                            {
                                let idx = if reverse {
                                    (pos + matches.len() - 1) % matches.len()
                                } else {
                                    (pos + 1) % matches.len()
                                };
                                matches[idx].clone()
                            } else {
                                matches[0].clone()
                            };
                            self.input_content =
                                text_editor::Content::with_text(&next);
                            self.input_content.perform(
                                text_editor::Action::Move(
                                    text_editor::Motion::DocumentEnd,
                                ),
                            );
                            return (
                                self.focus(),
                                Some(Event::ChatSearchChanged(Some(next))),
                            );
                        }
                    }
                    return (self.focus(), None);
                }
                let cursor_position = self.input_content.cursor().position;

                if let Some(entry) = self.completion.tab(reverse, config)
                    && let Some(line) = self
                        .input_content
                        .line(cursor_position.line)
                        .map(|line| line.text)
                {
                    let chantypes = clients
                        .get_server_chantypes_or_default(buffer.as_server());
                    let actions = entry.complete_input(
                        &line,
                        cursor_position.index,
                        chantypes,
                        config,
                    );

                    let (task, event) =
                        self.on_completion(buffer, storage, actions, true);

                    // If there is only one tab candidate process the completion immediately.
                    if self
                        .completion
                        .tab_candidate_count()
                        .is_some_and(|count| count == 1)
                    {
                        self.process_completion_and_notice(
                            buffer, clients, storage, config,
                        );
                    }
                    (Task::batch([task, self.focus()]), event)
                } else {
                    (self.focus(), None)
                }
            }
            Message::SelectCompletion(index) => {
                let input = self.input_content.text();
                let cursor_position =
                    self.input_content.cursor().position.index;

                if let Some(entry) = self.completion.select_at(index, config) {
                    let chantypes = clients
                        .get_server_chantypes_or_default(buffer.as_server());
                    let actions = entry.complete_input(
                        input.as_str(),
                        cursor_position,
                        chantypes,
                        config,
                    );

                    let (task, event) =
                        self.on_completion(buffer, storage, actions, true);
                    self.process_completion_and_notice(
                        buffer, clients, storage, config,
                    );
                    (Task::batch([task, self.focus()]), event)
                } else {
                    (Task::none(), None)
                }
            }
            Message::Up(shift) => {
                // If holding shift, the user presumably wants to adjust the
                // selection bounds and not navigate history/picker (which do
                // not utilize shift)
                if shift {
                    self.input_content.perform(text_editor::Action::Select(
                        text_editor::Motion::DocumentStart,
                    ));

                    return (Task::none(), None);
                }

                if self.completion.arrow(completion::Arrow::Up) {
                    return (Task::none(), None);
                }

                let cache = storage.input(buffer);

                self.completion.reset();

                if !cache.history.is_empty() {
                    let max_index = cache.history.len().saturating_sub(1);
                    let next_index = if let Some(index) = self.selected_history {
                        if index >= max_index {
                            self.selected_history = Some(max_index);
                            self.input_content.perform(
                                text_editor::Action::Move(
                                    text_editor::Motion::DocumentStart,
                                ),
                            );

                            return (Task::none(), None);
                        }

                        index + 1
                    } else {
                        0
                    };

                    let Some(new_input) =
                        cache.history.get(next_index).cloned()
                    else {
                        self.selected_history = None;
                        return (Task::none(), None);
                    };
                    self.selected_history = Some(next_index);

                    let (task, event) = self.on_history_navigation(
                        buffer, clients, storage, config, &new_input, false,
                    );
                    (Task::batch([task, self.focus()]), event)
                } else {
                    self.input_content.perform(text_editor::Action::Move(
                        text_editor::Motion::DocumentStart,
                    ));

                    (Task::none(), None)
                }
            }
            Message::Down(shift) => {
                // If holding shift, the user presumably wants to adjust the
                // selection bounds and not navigate history/picker (which do
                // not utilize shift)
                if shift {
                    self.input_content.perform(text_editor::Action::Select(
                        text_editor::Motion::DocumentEnd,
                    ));

                    return (Task::none(), None);
                }

                if self.completion.arrow(completion::Arrow::Down) {
                    return (Task::none(), None);
                }

                let cache = storage.input(buffer);

                self.completion.reset();

                if let Some(index) = self.selected_history {
                    if index == 0 {
                        self.selected_history = None;
                        let (task, event) = self.on_history_navigation(
                            buffer, clients, storage, config, "", true,
                        );
                        (Task::batch([task, self.focus()]), event)
                    } else if let Some(new_input) =
                        cache.history.get(index - 1).cloned()
                    {
                        self.selected_history = Some(index - 1);
                        let (task, event) = self.on_history_navigation(
                            buffer, clients, storage, config, &new_input, false,
                        );
                        (Task::batch([task, self.focus()]), event)
                    } else {
                        self.selected_history = None;
                        let (task, event) = self.on_history_navigation(
                            buffer, clients, storage, config, "", true,
                        );
                        (Task::batch([task, self.focus()]), event)
                    }
                } else {
                    let (task, event) = self.on_history_navigation(
                        buffer, clients, storage, config, "", true,
                    );
                    (Task::batch([task, self.focus()]), event)
                }
            }
            // Capture escape so that closing context menu or commands/emojis
            // picker does not defocus input.  Escape actions are handled by
            // `Dashboard::handle_event` to allow global state to be considered.
            Message::Escape => {
                if self.editing_nick {
                    self.editing_nick = false;
                    (self.focus(), None)
                } else if self.emoji_picker_open {
                    self.emoji_picker_open = false;
                    self.emoji_search.clear();
                    (self.focus(), None)
                } else {
                    (Task::none(), None)
                }
            }
            Message::SendCommand { buffer, command } => {
                let input = data::Input::from_command(buffer.clone(), command)
                    .encoded();

                // Send command.
                if let Some(input) = input {
                    clients.send_from_buffer(
                        &buffer,
                        input,
                        TokenPriority::User,
                    );
                }

                (Task::none(), None)
            }
            Message::SendLines {
                buffer: send_buffer,
                lines,
            } => self.send_input_lines(
                lines,
                &send_buffer,
                clients,
                buffers_context,
                focused_window,
                storage,
                config,
            ),
            Message::Paste => {
                let can_paste_files = config.filehost.paste();

                let max_lines = config.buffer.text_input.max_lines;

                let current = TextInfo {
                    bytes: self.input_content.text().len(),
                    lines: self.input_content.line_count(),
                };

                let limit = (config.buffer.text_input.upload_long_paste
                    && can_paste_files)
                    .then(|| {
                        let multiline_limits =
                            clients.get_multiline_limits(buffer.as_server());

                        let max_bytes = multiline_limits.map_or_else(
                            || {
                                buffer.target().map_or(usize::MAX, |target| {
                                    max_lines.saturating_mul(
                                        MultilineLimits::concat_bytes(
                                            clients.get_relay_bytes(
                                                buffer.as_server(),
                                            ),
                                            MultilineBatchKind::PRIVMSG,
                                            target.as_str(),
                                        ),
                                    )
                                })
                            },
                            |limits| limits.max_bytes,
                        );

                        let max_lines = multiline_limits
                            .as_ref()
                            .and_then(|limits| limits.max_lines)
                            .map_or(max_lines, |limit| max_lines.min(limit));

                        TextInfo {
                            bytes: max_bytes,
                            lines: max_lines,
                        }
                    });

                let task =
                    read_clipboard(can_paste_files, max_lines, current, limit);

                let (close_task, event) =
                    Self::close_context_menu(vec![task]);

                (Task::batch([self.focus(), close_task]), event)
            }
            Message::MiddlePaste => {
                let max_lines = config.buffer.text_input.max_lines;
                let current = TextInfo {
                    bytes: self.input_content.text().len(),
                    lines: self.input_content.line_count(),
                };

                let task = read_middle_clipboard(max_lines, current);

                (Task::batch([self.focus(), task]), None)
            }
            Message::Copy => {
                let text_to_copy = self
                    .input_content
                    .selection()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| self.input_content.text());

                let task = if !text_to_copy.is_empty() {
                    Task::batch([
                        clipboard::write(text_to_copy.clone()).discard(),
                        clipboard::write_primary(text_to_copy).discard(),
                    ])
                } else {
                    Task::none()
                };

                Self::close_context_menu(vec![task])
            }
            Message::UploadSmart => {
                let task = Task::perform(
                    pick_and_upload_smart(),
                    Message::SmartUploaded,
                );

                Self::close_context_menu(vec![task])
            }
            Message::SmartUploaded(Ok(url)) => {
                self.insert_text(&url);

                storage.record_draft(RawInput {
                    buffer: buffer.clone(),
                    text: self.input_content.text(),
                    reply: self.draft_reply.clone(),
                });

                (self.focus(), None)
            }
            Message::SmartUploaded(Err(err)) => {
                if err != "Selección cancelada" {
                    log::error!("Error subiendo archivo: {err}");
                    self.notice = Some(Notice::Error(err));
                }
                (self.focus(), None)
            }

            Message::UploadFile => (
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_files()
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|handle| handle.path().to_path_buf())
                            .collect()
                    },
                    Message::FilesSelected,
                ),
                None,
            ),
            Message::FilesSelected(file_paths) if !file_paths.is_empty() => {
                let task = self
                    .start_smart_insert_uploads(file_paths, buffer, storage);
                (task, None)
            }
            Message::FilesSelected(_) => (Task::none(), None),
            Message::FilesDropped(file_paths) if !file_paths.is_empty() => {
                if buffer.target().is_some() {
                    let task =
                        self.start_smart_drop_uploads(file_paths, buffer);
                    (task, None)
                } else {
                    let task = self.start_smart_insert_uploads(
                        file_paths, buffer, storage,
                    );
                    (task, None)
                }
            }
            Message::FilesDropped(_) => (Task::none(), None),
            Message::SmartFileSelectedUploaded { id, result } => {
                self.uploading = self.uploading.saturating_sub(1);
                if self.uploading == 0 {
                    self.next_upload_id = 0;
                    self.spinner_hovered = false;
                }

                let ghost = upload_ghost(id);
                match result {
                    Some(Ok(url)) => {
                        replace_ghost_with_url(
                            &mut self.input_content,
                            ghost,
                            Some(url),
                        );
                    }
                    Some(Err(err)) => {
                        replace_ghost_with_url(
                            &mut self.input_content,
                            ghost,
                            None,
                        );
                        self.notice = Some(Notice::Error(err));
                    }
                    None => {
                        replace_ghost_with_url(
                            &mut self.input_content,
                            ghost,
                            None,
                        );
                    }
                }

                storage.record_draft(RawInput {
                    buffer: buffer.clone(),
                    text: self.input_content.text(),
                    reply: self.draft_reply.clone(),
                });

                (self.focus(), None)
            }
            Message::FileDroppedUploaded { buffer, result } => {
                self.uploading = self.uploading.saturating_sub(1);
                if self.uploading == 0 {
                    self.next_upload_id = 0;
                    self.spinner_hovered = false;
                }

                match result {
                    Some(Ok(url)) => {
                        let parsed = input::parse(
                            buffer.clone(),
                            &AutoFormat::Disabled,
                            &url,
                            None,
                            clients.nickname(buffer.as_server()),
                            buffer.as_channel().map(|target| {
                                clients
                                    .get_channels(buffer.as_server())
                                    .any(|channel| target == channel)
                            }),
                            clients.get_server_is_connected(buffer.as_server()),
                            clients.get_isupport_ref(buffer.as_server()),
                            clients.get_capabilities_ref(buffer.as_server()),
                            clients.get_features_ref(buffer.as_server()),
                            clients.get_filehost(buffer.as_server()),
                            clients.get_relay_bytes(buffer.as_server()),
                            config,
                        );

                        match parsed {
                            Ok(parsed) => {
                                let saved_draft_reply = self.draft_reply.take();
                                let saved_reply_preview =
                                    self.reply_preview.take();
                                let res = self.send_input_line(
                                    parsed,
                                    &buffer,
                                    clients,
                                    buffers_context,
                                    focused_window,
                                    storage,
                                    config,
                                );
                                self.draft_reply = saved_draft_reply;
                                self.reply_preview = saved_reply_preview;
                                res
                            }
                            Err(error) => {
                                self.notice =
                                    Some(Notice::Error(error.to_string()));
                                (Task::none(), None)
                            }
                        }
                    }
                    Some(Err(err)) => {
                        log::error!("Error subiendo archivo arrastrado: {err}");
                        self.notice = Some(Notice::Error(err));
                        (Task::none(), None)
                    }
                    None => (Task::none(), None),
                }
            }
            Message::UploadAnimTick => {
                if self.uploading > 0 {
                    self.upload_anim =
                        (self.upload_anim + 0.06).rem_euclid(1.0);
                    (Self::schedule_anim_tick(), None)
                } else {
                    (Task::none(), None)
                }
            }
            Message::CancelUploads => {
                for handle in self.upload_abort_handles.drain(..) {
                    handle.abort();
                }
                self.uploading = 0;
                self.next_upload_id = 0;
                self.spinner_hovered = false;
                (Task::none(), None)
            }
            Message::SpinnerHovered(hovered) => {
                self.spinner_hovered = hovered;
                (Task::none(), None)
            }
            Message::NavigateFocus(direction, repeat) => {
                (Task::none(), Some(Event::NavigateFocus(direction, repeat)))
            }
            Message::ExitFocus => (self.focus(), Some(Event::ExitFocus)),
            Message::FocusAction(action) => {
                (Task::none(), Some(Event::FocusAction(action)))
            }
            Message::SetDraftReply {
                msgid,
                time,
                to_nick,
            } => {
                let is_self_reply = clients
                    .nickname(buffer.as_server())
                    .is_some_and(|own| *own == to_nick);
                let should_insert_nick = config.buffer.reply.insert_nick
                    && !matches!(buffer, buffer::Upstream::Query(..))
                    && !is_self_reply;
                let suffix =
                    &config.buffer.text_input.autocomplete.completion_suffixes
                        [0];
                // Strip old nick prefix if replacing an existing reply
                if should_insert_nick && let Some(old_reply) = &self.draft_reply
                {
                    let old_prefix_str = format!("{}{suffix}", old_reply.nick);
                    let current_text = self.input_content.text();
                    if current_text.starts_with(&old_prefix_str) {
                        let stripped =
                            current_text[old_prefix_str.len()..].to_string();
                        let delta = -(old_prefix_str.chars().count() as i64);
                        let cursor = adjust_cursor(
                            &self.input_content,
                            &stripped,
                            0,
                            0,
                            delta,
                        );
                        self.input_content =
                            text_editor::Content::with_text(&stripped);
                        self.input_content.move_to(cursor);
                    }
                }

                self.draft_reply = Some(input::DraftReply {
                    id: msgid,
                    time,
                    nick: to_nick.to_string(),
                });

                if should_insert_nick {
                    let prefix_str = format!("{to_nick}{suffix}");
                    let current_text = self.input_content.text();
                    if !current_text.starts_with(&prefix_str) {
                        let replaced = format!("{prefix_str}{current_text}");
                        let delta = prefix_str.chars().count() as i64;
                        let cursor = adjust_cursor(
                            &self.input_content,
                            &replaced,
                            0,
                            0,
                            delta,
                        );
                        self.input_content =
                            text_editor::Content::with_text(&replaced);
                        self.input_content.move_to(cursor);
                        storage.record_draft(RawInput {
                            buffer: buffer.clone(),
                            text: self.input_content.text(),
                            reply: self.draft_reply.clone(),
                        });
                    }
                }

                if let Some(draft_reply) = &self.draft_reply {
                    let kind =
                        history::Kind::from_upstream_buffer(buffer.clone());
                    self.reply_preview = models.generate_reply_preview(
                        &kind,
                        &draft_reply.id,
                        &draft_reply.time,
                    );
                }

                (self.focus(), None)
            }
            Message::ClearDraftReply => {
                let _ = self.clear_draft_reply(buffer, storage, config);

                (self.focus(), None)
            }
            Message::FilehostUploadDone { id, url } => {
                self.uploading = self.uploading.saturating_sub(1);
                // ids are sequential per upload batch â€” resetting when idle
                if self.uploading == 0 {
                    self.next_upload_id = 0;
                }

                let ghost = upload_ghost(id);

                replace_ghost_with_url(&mut self.input_content, ghost, url);
                storage.record_draft(RawInput {
                    buffer: buffer.clone(),
                    text: self.input_content.text(),
                    reply: self.draft_reply.clone(),
                });

                (Task::none(), None)
            }
            Message::Kill(kill, save_to_clipboard) => {
                let task = text_editor_key_bindings::perform_kill(
                    &mut self.input_content,
                    kill,
                    save_to_clipboard,
                    config.buffer.text_input.kill_to_clipboard,
                );

                (task, None)
            }
            Message::Action(action) => {
                if in_focus_mode
                    && matches!(action, text_editor::Action::Click(_, _))
                {
                    return (Task::none(), Some(Event::ExitFocus));
                }

                let action =
                    if matches!(action, text_editor::Action::SelectWord)
                        && !self.input_content.text().is_empty()
                    {
                        text_editor::Action::SelectAll
                    } else {
                        action
                    };

                self.input_content.perform(action.clone());

                match &action {
                    text_editor::Action::Edit(_) => {
                        self.parse_lines_and_maybe_send_typing_status(
                            buffer, clients, config,
                        );

                        let cursor = self.input_content.cursor();

                        self.notice = None;
                        self.selected_history = None;

                        if let Some(line) = self
                            .input_content
                            .line(cursor.position.line)
                            .map(|line| line.text)
                        {
                            let users =
                                buffer.as_channel().and_then(|channel| {
                                    clients.get_channel_users(
                                        buffer.as_server(),
                                        channel,
                                    )
                                });
                            let topic = buffer
                                .as_channel()
                                .and_then(|channel| {
                                    clients.get_channel_topic(
                                        buffer.as_server(),
                                        channel,
                                    )
                                })
                                .and_then(|topic| topic.raw.as_deref());
                            let last_seen = storage.get_last_seen(buffer);
                            let filters =
                                FilterChain::borrow(storage.get_filters());
                            let is_connected = clients
                                .get_server_is_connected(buffer.as_server());
                            let isupport =
                                clients.get_isupport_ref(buffer.as_server());
                            let features =
                                clients.get_features_ref(buffer.as_server());

                            self.completion.process(
                                &line,
                                cursor.position.index,
                                cursor.selection.is_some(),
                                clients.nickname(buffer.as_server()),
                                users,
                                filters,
                                last_seen,
                                clients.get_channels(buffer.as_server()),
                                current_target.as_ref(),
                                topic,
                                buffer.as_server(),
                                is_connected,
                                isupport,
                                features,
                                config,
                            );

                            let actions = self
                                .completion
                                .complete_emoji(&line, cursor.position.index);

                            self.set_notice(cursor.position.line);

                            if let Some(actions) = actions {
                                for action in actions.into_iter() {
                                    self.input_content.perform(action);
                                }
                            }
                        }

                        self.maybe_send_typing_status(buffer, clients);

                        if self.chat_search_active {
                            return (
                                Task::none(),
                                Some(Event::ChatSearchChanged(Some(
                                    self.input_content.text(),
                                ))),
                            );
                        }

                        storage.record_draft(RawInput {
                            buffer: buffer.clone(),
                            text: self.input_content.text(),
                            reply: self.draft_reply.clone(),
                        });

                        (Task::none(), None)
                    }
                    text_editor::Action::Move(_)
                    | text_editor::Action::Click(_, _)
                    | text_editor::Action::Drag(_)
                    | text_editor::Action::Select(_)
                    | text_editor::Action::SelectWord
                    | text_editor::Action::SelectLine
                    | text_editor::Action::SelectAll => {
                        self.process_completion_and_notice(
                            buffer, clients, storage, config,
                        );

                        (Task::none(), None)
                    }
                    _ => (Task::none(), None),
                }
            }
        }
    }

    // TODO: Create a parse_line variant that updates only a single line's
    // parsed update (and any following lines whose parsed value might change)
    fn parse_lines(
        &mut self,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        config: &Config,
    ) {
        let nickname = clients.nickname(buffer.as_server());
        let in_channel = buffer.as_channel().map(|target| {
            clients
                .get_channels(buffer.as_server())
                .any(|channel| target == channel)
        });
        let mode = buffer.as_channel().and_then(|target| {
            clients.get_channel_mode(buffer.as_server(), target)
        });
        let is_connected = clients.get_server_is_connected(buffer.as_server());
        let isupport = clients.get_isupport_ref(buffer.as_server());
        let capabilities = clients.get_capabilities_ref(buffer.as_server());
        let features = clients.get_features_ref(buffer.as_server());
        let filehost = clients.get_filehost(buffer.as_server());
        let relay_bytes = clients.get_relay_bytes(buffer.as_server());

        if self.input_content.text().is_empty() {
            self.parsed = Vec::new();
            return;
        }

        let auto_format = if mode.is_some_and(|m| m.contains("c")) {
            &AutoFormat::ForceDisabled
        } else {
            &config.buffer.text_input.auto_format
        };

        let raw_text = self.input_content.text();
        let text = raw_text.trim_end_matches(['\n', '\r']);

        self.parsed = input_lines(text)
            .scan(None, |open_code_fence: &mut Option<CodeFence>, line| {
                let line = if line.is_empty()
                    && !capabilities.contains_multiline_limits()
                {
                    // Send a space to emulate an empty line
                    Cow::Owned(String::from(' '))
                } else {
                    Cow::Borrowed(line)
                };

                let parsed = input::parse(
                    buffer.clone(),
                    auto_format,
                    &line,
                    open_code_fence.as_ref(),
                    nickname,
                    in_channel,
                    is_connected,
                    isupport,
                    capabilities,
                    features,
                    filehost,
                    relay_bytes,
                    config,
                );

                if open_code_fence.is_some() {
                    if parsed
                        .as_ref()
                        .ok()
                        .and_then(|parsed| parsed.code_fence())
                        .is_some()
                    {
                        *open_code_fence = None;
                    }
                } else if let Some(code_fence) =
                    parsed.as_ref().ok().and_then(|parsed| parsed.code_fence())
                {
                    *open_code_fence = Some(code_fence.clone());
                }

                Some(parsed)
            })
            .collect();
    }

    fn insert_upload_ghost(&mut self, id: u32) {
        // TODO (casper): Can we do better here? What does other programs do?
        let ghost = upload_ghost(id);
        let content = self.input_content.text();
        let cursor_char = line_index_to_char(
            &self.input_content,
            self.input_content.cursor().position.line,
            self.input_content.cursor().position.index,
        );

        // if the ghost would be inserted directly adjacent to a word,
        // pad it with a space so it doesn't run into surrounding text.
        let prefix = if self.input_content.cursor().selection.is_none()
            && cursor_char > 0
            && content
                .chars()
                .nth(cursor_char - 1)
                .is_some_and(|c| !c.is_whitespace())
        {
            " "
        } else {
            ""
        };

        let suffix = if self.input_content.cursor().selection.is_none()
            && let Some(ch) = content.chars().nth(cursor_char)
            && !ch.is_whitespace()
        {
            " "
        } else {
            ""
        };

        let insert = format!("{prefix}{ghost}{suffix}");

        self.input_content.perform(text_editor::Action::Edit(
            text_editor::Edit::Paste(std::sync::Arc::new(insert)),
        ));
        reset_undo_history(&mut self.input_content);
    }

    fn schedule_anim_tick() -> Task<Message> {
        Task::perform(time::sleep(Duration::from_millis(50)), |()| {
            Message::UploadAnimTick
        })
    }

    fn close_context_menu(
        tasks: Vec<Task<Message>>,
    ) -> (Task<Message>, Option<Event>) {
        (
            Task::batch(
                vec![context_menu::close(convert::identity).discard()]
                    .into_iter()
                    .chain(tasks)
                    .collect::<Vec<_>>(),
            ),
            None,
        )
    }

    fn send_input_lines(
        &mut self,
        mut lines: VecDeque<input::Parsed>,
        buffer: &Upstream,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        let (send_count, line_count) = if let Some(multiline_limits) =
            clients.get_multiline_limits(buffer.as_server())
            && let Some(target) = buffer.target().as_ref()
        {
            let casemapping =
                clients.get_server_casemapping_or_default(buffer.as_server());

            let mut multiline_byte_count = 0;
            let mut multiline_line_count = 0;
            let mut multiline_batch_kind = None;
            let mut multiline_concat_bytes = 0;

            let max_lines = if let Some(max_lines) = multiline_limits.max_lines
            {
                max_lines.min(lines.len())
            } else {
                lines.len()
            };

            let send_count = lines
                .iter()
                .take(max_lines)
                .position(|line| {
                    if let Some((text, batch_kind)) =
                        line.multiline_content(casemapping)
                    {
                        if let Some(multiline_batch_kind) = multiline_batch_kind
                        {
                            if batch_kind != multiline_batch_kind {
                                return true;
                            }
                        } else {
                            multiline_batch_kind = Some(batch_kind);
                            multiline_concat_bytes =
                                MultilineLimits::concat_bytes(
                                    clients.get_relay_bytes(buffer.as_server()),
                                    batch_kind,
                                    target.as_str(),
                                );
                        }

                        multiline_byte_count += text.len();

                        if multiline_byte_count > multiline_limits.max_bytes {
                            true
                        } else if let Some(max_lines) =
                            multiline_limits.max_lines
                            && multiline_concat_bytes > 0
                        {
                            multiline_line_count += multiline_concat_lines(
                                multiline_concat_bytes,
                                text,
                            )
                            .len();

                            multiline_line_count > max_lines
                        } else {
                            false
                        }
                    } else {
                        true
                    }
                })
                .map_or(max_lines, |position| position.max(1));

            (send_count, multiline_line_count)
        } else {
            (1.min(lines.len()), 1.min(lines.len()))
        };

        let remaining_lines = lines.split_off(send_count);

        let (send_task, event) = if line_count > 1 {
            self.send_input_line_batch(
                lines,
                buffer,
                clients,
                buffers_context,
                focused_window,
                storage,
                config,
            )
        } else if let Some(line) = lines.pop_front() {
            self.send_input_line(
                line,
                buffer,
                clients,
                buffers_context,
                focused_window,
                storage,
                config,
            )
        } else {
            return (Task::none(), None);
        };

        if remaining_lines.is_empty() {
            return (send_task, event);
        }

        let delay =
            Duration::from_millis(config.buffer.text_input.send_line_delay);
        let next_message = Message::SendLines {
            buffer: buffer.clone(),
            lines: remaining_lines,
        };
        let next_task = if delay.is_zero() {
            Task::done(next_message)
        } else {
            Task::perform(time::sleep(delay), move |()| next_message)
        };

        (send_task.chain(next_task), event)
    }

    fn send_input_line_batch(
        &mut self,
        lines: VecDeque<input::Parsed>,
        buffer: &Upstream,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        let inputs = lines
            .into_iter()
            .filter_map(|parsed| match parsed {
                input::Parsed::Internal(_) | input::Parsed::CodeFence(_) => {
                    None
                }
                input::Parsed::Input(input) => Some(input),
            })
            .collect::<Vec<_>>();

        let encoded = inputs
            .iter()
            .filter_map(data::Input::encoded)
            .collect::<Vec<_>>();

        let reply_id = self
            .draft_reply
            .as_ref()
            .map(|input::DraftReply { id, .. }| id);

        let labeled_response_context = clients
            .send_multiline_batch_from_buffer(
                buffer,
                encoded,
                TokenPriority::User,
                reply_id,
            );

        if let Some(nick) = clients.nickname(buffer.as_server()) {
            let mut user = nick.to_owned().into();
            let mut channel_users = None;

            let chantypes =
                clients.get_server_chantypes_or_default(buffer.as_server());
            let statusmsg =
                clients.get_server_statusmsg_or_default(buffer.as_server());
            let casemapping =
                clients.get_server_casemapping_or_default(buffer.as_server());
            let supports_echoes =
                clients.get_server_supports_echoes(buffer.as_server());

            // Resolve our attributes if sending this message in a channel
            if let buffer::Upstream::Channel(server, channel) = &buffer {
                channel_users = clients.get_channel_users(server, channel);

                if let Some(user_with_attributes) =
                    clients.resolve_user_attributes(server, channel, &user)
                {
                    user = user_with_attributes.clone();
                }
            }

            if let Some(mut message) = inputs
                .into_iter()
                .filter_map(|input| {
                    input.messages(
                        user.clone(),
                        channel_users,
                        buffer.as_server(),
                        chantypes,
                        statusmsg,
                        casemapping,
                        supports_echoes,
                        storage.get_reroute_rules(),
                    )
                })
                .flatten()
                .reduce(|mut batch_message, message| {
                    match (&mut batch_message.content, message.content) {
                        (
                            message::Content::Plain(batch_text),
                            message::Content::Plain(message_text),
                        ) => {
                            batch_text.push('\n');
                            batch_text.push_str(message_text.as_str());
                        }
                        (
                            message::Content::Plain(batch_text),
                            message::Content::Fragments(message_fragments),
                        ) => {
                            batch_text.push('\n');
                            let mut fragments = vec![message::Fragment::Text(
                                batch_text.to_string(),
                            )];
                            fragments.extend(message_fragments);

                            batch_message.content =
                                message::Content::Fragments(fragments);
                        }
                        (
                            message::Content::Fragments(batch_fragments),
                            message::Content::Plain(message_text),
                        ) => {
                            batch_fragments.push(message::Fragment::Text(
                                format!("\n{message_text}"),
                            ));
                        }
                        (
                            message::Content::Fragments(batch_fragments),
                            message::Content::Fragments(message_fragments),
                        ) => {
                            batch_fragments.push(message::Fragment::Text(
                                "\n".to_string(),
                            ));
                            batch_fragments.extend(message_fragments);
                        }
                        (message::Content::Log(_), _)
                        | (_, message::Content::Log(_)) => (),
                    }

                    match (
                        batch_message.as_command_mut(),
                        message.direction.as_command(),
                    ) {
                        (
                            Some(command::Irc::Msg(_, batch_text)),
                            Some(command::Irc::Msg(_, text)),
                        )
                        | (
                            Some(command::Irc::Notice(_, batch_text)),
                            Some(command::Irc::Notice(_, text)),
                        ) => {
                            batch_text.push('\n');
                            batch_text.push_str(text.as_str());
                        }
                        _ => (),
                    }

                    batch_message
                })
            {
                if let Some(input::DraftReply { id: reply_id, .. }) =
                    &self.draft_reply
                {
                    message.reply_to = Some(reply_id.clone());
                }

                let message_with_context = message::MessageWithContext {
                    inner: message,
                    highlight: None,
                    historical: false,
                    labeled_response_context: None,
                    notification_allowed: false,
                }
                .with_labeled_response_context(labeled_response_context);

                storage.write(
                    vec![storage::Update::Message(
                        Some(buffer.as_server().clone()),
                        message_with_context,
                    )],
                    clients,
                    buffers_context,
                    focused_window,
                    config,
                );
            }
        }

        self.reply_preview = None;
        self.draft_reply = None;

        (
            Task::none(),
            Some(Event::InputSent {
                open_buffers: vec![],
                was_join_command: false,
            }),
        )
    }

    fn send_input_line(
        &mut self,
        parsed: input::Parsed,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        let input = match parsed {
            input::Parsed::Internal(command) => {
                match command {
                    command::Internal::OpenBuffers(targets) => {
                        return (
                            Task::none(),
                            Some(Event::OpenBuffers {
                                server: buffer.as_server().clone(),
                                targets: targets
                                    .into_iter()
                                    .map(|target| match target {
                                        Target::Channel(_) => (
                                            target,
                                            config
                                                .actions
                                                .buffer
                                                .message_channel,
                                        ),
                                        Target::Query(_) => (
                                            target,
                                            config.actions.buffer.message_user,
                                        ),
                                    })
                                    .collect(),
                            }),
                        );
                    }
                    command::Internal::LeaveBuffers(targets, reason) => {
                        return (
                            Task::none(),
                            Some(Event::LeaveBuffers { targets, reason }),
                        );
                    }
                    command::Internal::Detach(channels) => {
                        return (
                            Task::none(),
                            Some(Event::LeaveBuffers {
                                targets: channels
                                    .into_iter()
                                    .map(Target::Channel)
                                    .collect(),
                                reason: Some("detach".to_string()),
                            }),
                        );
                    }
                    command::Internal::Hop(first, rest) => {
                        let has_channel_argument =
                            first.as_ref().is_some_and(|s| s.starts_with('#'));

                        // Channel to join, either from first argument or buffer channel
                        let target_channel = if has_channel_argument {
                            // Use first argument as channel.
                            first.clone()
                        } else {
                            // If first argument isn't a channel, we use buffer channel
                            buffer
                                .as_channel()
                                .map(|chan| chan.as_str().to_string())
                        };

                        // If we don't have a target channel for some reason we return
                        let Some(target_channel) = target_channel else {
                            return (Task::none(), None);
                        };

                        let message = if has_channel_argument {
                            // If first argument is a channel, we use second argument as message
                            rest
                        } else {
                            // Otherwise we use both arguments
                            match (first.as_deref(), rest.as_deref()) {
                                (Some(a), Some(b)) => Some(format!("{a} {b}")),
                                (Some(a), None) => Some(a.to_string()),
                                (None, Some(b)) => Some(b.to_string()),
                                (None, None) => None,
                            }
                        };

                        // Part channel. Might not exist if we execute on a query/server.
                        let part_command =
                            buffer.as_channel().and_then(|channel| {
                                data::Input::from_command(
                                    buffer.clone(),
                                    command::Irc::Part(
                                        channel.as_str().to_string(),
                                        message,
                                    ),
                                )
                                .encoded()
                            });

                        // Send part command.
                        if let Some(part_command) = part_command {
                            clients.send_from_buffer(
                                buffer,
                                part_command,
                                TokenPriority::User,
                            );
                        }

                        // Create a delay task that will execute the join after waiting
                        let buffer_clone = buffer.clone();
                        let target_channel_clone = target_channel.clone();

                        let delayed_join_task = Task::perform(
                            time::sleep(Duration::from_millis(100)),
                            move |()| Message::SendCommand {
                                buffer: buffer_clone,
                                command: command::Irc::Join(
                                    target_channel_clone,
                                    None,
                                ),
                            },
                        );

                        let chantypes = clients
                            .get_server_chantypes_or_default(
                                buffer.as_server(),
                            );
                        let statusmsg = clients
                            .get_server_statusmsg_or_default(
                                buffer.as_server(),
                            );
                        let casemapping = clients
                            .get_server_casemapping_or_default(
                                buffer.as_server(),
                            );

                        let target = Target::parse(
                            target_channel.as_str(),
                            chantypes,
                            statusmsg,
                            casemapping,
                        );

                        let event = has_channel_argument.then_some({
                            let buffer_action = match buffer {
                                // If it's a channel, we want to replace it when hopping to a new channel.
                                Upstream::Channel(..) => {
                                    BufferAction::ReplacePane
                                }
                                // If it's a server or query, we want to follow config for actions.
                                Upstream::Server(..) | Upstream::Query(..) => {
                                    config.actions.buffer.message_channel
                                }
                            };

                            Event::OpenBuffers {
                                server: buffer.as_server().clone(),
                                targets: vec![(target, buffer_action)],
                            }
                        });

                        return (delayed_join_task, event);
                    }
                    command::Internal::ChannelDiscovery => {
                        return (
                            Task::none(),
                            Some(Event::OpenInternalBuffer(
                                buffer::Internal::ChannelDiscovery(Some(
                                    buffer.as_server().clone(),
                                )),
                            )),
                        );
                    }
                    command::Internal::Search(query) => {
                        let query = (!query.is_empty()).then_some(query);

                        return (
                            Task::none(),
                            Some(Event::OpenInternalBuffer(
                                buffer::Internal::Search(query),
                            )),
                        );
                    }
                    command::Internal::Delay(_) => {
                        return (Task::none(), None);
                    }
                    command::Internal::ClearBuffer => {
                        let kind = history::Kind::from(buffer.clone());

                        storage.clear_model(kind);

                        return (Task::none(), None);
                    }
                    command::Internal::SysInfo => {
                        return (
                            iced::system::information()
                                .map(Message::SysInfoReceived),
                            None,
                        );
                    }
                    command::Internal::Connect(server) => {
                        return (Task::none(), Some(Event::OpenServer(server)));
                    }
                    command::Internal::Reconnect => {
                        return (
                            Task::none(),
                            Some(Event::Reconnect(buffer.as_server().clone())),
                        );
                    }
                    command::Internal::Upload(_)
                        if !config.filehost.enabled =>
                    {
                        return (Task::none(), None);
                    }
                    command::Internal::Upload(path) => {
                        let file_path = std::path::PathBuf::from(&path);
                        if !file_path.exists() {
                            self.notice = Some(Notice::Error(format!(
                                "file not found: {path}"
                            )));
                            return (Task::none(), None);
                        }
                        let task = self.start_smart_insert_uploads(
                            vec![file_path],
                            buffer,
                            storage,
                        );
                        return (task, None);
                    }
                    command::Internal::Exec(command) => {
                        if !config.buffer.commands.exec.enabled {
                            self.notice = Some(Notice::Error(
                                input::Error::Command(
                                    command::Error::CommandNotEnabled {
                                        command: "exec",
                                    },
                                )
                                .to_string(),
                            ));

                            return (Task::none(), None);
                        }

                        let buffer = buffer.clone();
                        let exec = config.buffer.commands.exec.clone();

                        return (
                            Task::perform(
                                execute_shell_command(
                                    command,
                                    exec.timeout,
                                    exec.max_output_bytes,
                                ),
                                move |result| Message::ExecFinished {
                                    buffer,
                                    result,
                                },
                            ),
                            None,
                        );
                    }
                }
            }

            input::Parsed::Input(input) => input,
            input::Parsed::CodeFence(_) => {
                return (Task::none(), None);
            }
        };

        let labeled_response_context =
            if let Some(mut encoded) = input.encoded() {
                let reply_id = self
                    .draft_reply
                    .as_ref()
                    .map(|input::DraftReply { id, .. }| id);

                encoded.set_reply_to(reply_id);

                clients.send_from_buffer(buffer, encoded, TokenPriority::User)
            } else {
                None
            };

        if let Some(nick) = clients.nickname(buffer.as_server()) {
            let mut messages_with_context = vec![];

            let mut user = nick.to_owned().into();
            let mut channel_users = None;

            let chantypes =
                clients.get_server_chantypes_or_default(buffer.as_server());
            let statusmsg =
                clients.get_server_statusmsg_or_default(buffer.as_server());
            let casemapping =
                clients.get_server_casemapping_or_default(buffer.as_server());
            let supports_echoes =
                clients.get_server_supports_echoes(buffer.as_server());

            // Resolve our attributes if sending this message in a channel
            if let buffer::Upstream::Channel(server, channel) = &buffer {
                channel_users = clients.get_channel_users(server, channel);

                if let Some(user_with_attributes) =
                    clients.resolve_user_attributes(server, channel, &user)
                {
                    user = user_with_attributes.clone();
                }
            }

            if let Some(messages) = input.messages(
                user,
                channel_users,
                buffer.as_server(),
                chantypes,
                statusmsg,
                casemapping,
                supports_echoes,
                storage.get_reroute_rules(),
            ) {
                for mut message in messages {
                    if let Some(input::DraftReply { id: reply_id, .. }) =
                        &self.draft_reply
                    {
                        message.reply_to = Some(reply_id.clone());
                    }

                    messages_with_context.push(
                        message::MessageWithContext {
                            inner: message,
                            highlight: None,
                            historical: false,
                            labeled_response_context: None,
                            notification_allowed: false,
                        }
                        .with_labeled_response_context(
                            labeled_response_context.clone(),
                        ),
                    );
                }
            }

            if !messages_with_context.is_empty() {
                storage.write(
                    messages_with_context
                        .into_iter()
                        .map(|message| {
                            storage::Update::Message(
                                Some(buffer.as_server().clone()),
                                message,
                            )
                        })
                        .collect(),
                    clients,
                    buffers_context,
                    focused_window,
                    config,
                );
            }
        }

        self.reply_preview = None;
        self.draft_reply = None;

        let (open_buffers, was_join_command) =
            if let Some(command::Irc::Join(targets, _)) = input.command() {
                let chantypes =
                    clients.get_server_chantypes_or_default(buffer.as_server());
                let statusmsg =
                    clients.get_server_statusmsg_or_default(buffer.as_server());
                let casemapping = clients
                    .get_server_casemapping_or_default(buffer.as_server());

                (
                    targets
                        .split(',')
                        .filter_map(|target| {
                            let target = Target::parse(
                                target,
                                chantypes,
                                statusmsg,
                                casemapping,
                            );

                            matches!(target, Target::Channel(_)).then_some((
                                target,
                                config.actions.buffer.join_channel,
                            ))
                        })
                        .collect(),
                    true,
                )
            } else {
                (vec![], false)
            };

        (
            Task::none(),
            Some(Event::InputSent {
                open_buffers,
                was_join_command,
            }),
        )
    }

    pub fn process_completion_and_notice(
        &mut self,
        buffer: &buffer::Upstream,
        clients: &client::Map,
        storage: &storage::Manager,
        config: &Config,
    ) {
        let cursor = self.input_content.cursor();

        if let Some(line) = self
            .input_content
            .line(cursor.position.line)
            .map(|line| line.text)
        {
            let current_target = buffer.target();
            let users = buffer.as_channel().and_then(|channel| {
                clients.get_channel_users(buffer.as_server(), channel)
            });
            let topic = buffer
                .as_channel()
                .and_then(|channel| {
                    clients.get_channel_topic(buffer.as_server(), channel)
                })
                .and_then(|topic| topic.raw.as_deref());
            let last_seen = storage.get_last_seen(buffer);
            let filters = FilterChain::borrow(storage.get_filters());
            let is_connected =
                clients.get_server_is_connected(buffer.as_server());
            let isupport = clients.get_isupport_ref(buffer.as_server());
            let features = clients.get_features_ref(buffer.as_server());

            self.completion.process(
                &line,
                cursor.position.index,
                cursor.selection.is_some(),
                clients.nickname(buffer.as_server()),
                users,
                filters,
                last_seen,
                clients.get_channels(buffer.as_server()),
                current_target.as_ref(),
                topic,
                buffer.as_server(),
                is_connected,
                isupport,
                features,
                config,
            );

            // Reset notice state
            self.notice = None;

            self.set_notice(cursor.position.line);
        }
    }

    fn on_completion(
        &mut self,
        buffer: &buffer::Upstream,
        storage: &mut storage::Manager,
        actions: Vec<text_editor::Action>,
        record_draft: bool,
    ) -> (Task<Message>, Option<Event>) {
        for action in actions.into_iter() {
            self.input_content.perform(action);
        }
        self.input_content.perform(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        ));
        self.input_text = self.input_content.text();

        if record_draft {
            storage.record_draft(RawInput {
                buffer: buffer.clone(),
                text: self.input_content.text(),
                reply: self.draft_reply.clone(),
            });
        }

        (Task::none(), None)
    }

    fn on_history_navigation(
        &mut self,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        text: &str,
        record_draft: bool,
    ) -> (Task<Message>, Option<Event>) {
        if record_draft {
            storage.record_draft(RawInput {
                buffer: buffer.clone(),
                text: text.to_string(),
                reply: self.draft_reply.clone(),
            });
        }

        // update the input content
        self.input_content = text_editor::Content::with_text(text);
        // move the cursor to the end of the input
        self.input_content.perform(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        ));

        self.parse_lines_and_maybe_send_typing_status(buffer, clients, config);

        // Cursor movement above does not always trigger an Action::Move
        self.process_completion_and_notice(buffer, clients, storage, config);

        (Task::none(), None)
    }

    pub fn focus(&self) -> Task<Message> {
        if self.editing_nick {
            operation::focus(self.nick_input_id.clone())
        } else {
            let id = self.input_id.clone();
            Task::batch([
                operation::focus(id.clone()),
                operation::move_cursor_to_end(id),
            ])
        }
    }

    pub fn reset(&mut self) {
        self.notice = None;
        self.completion = Completion::default();
        self.selected_history = None;
    }

    fn start_smart_insert_uploads(
        &mut self,
        file_paths: Vec<std::path::PathBuf>,
        buffer: &Upstream,
        storage: &mut storage::Manager,
    ) -> Task<Message> {
        let was_idle = self.uploading == 0;
        self.uploading += file_paths.len();

        let upload_ids: Vec<u32> = file_paths
            .iter()
            .map(|_| {
                self.next_upload_id += 1;
                self.next_upload_id
            })
            .collect();

        if buffer.target().is_some() {
            for &id in &upload_ids {
                self.insert_upload_ghost(id);
            }
            storage.record_draft(RawInput {
                buffer: buffer.clone(),
                text: self.input_content.text(),
                reply: self.draft_reply.clone(),
            });
        }

        let (handles, registrations): (Vec<_>, Vec<_>) = file_paths
            .iter()
            .map(|_| futures::future::AbortHandle::new_pair())
            .unzip();
        self.upload_abort_handles.extend(handles);

        let anim = was_idle
            .then(Self::schedule_anim_tick)
            .unwrap_or_else(Task::none);

        let tasks = file_paths
            .into_iter()
            .zip(upload_ids)
            .zip(registrations)
            .map(|((path, id), registration)| {
                Task::perform(
                    async move {
                        let is_temp_paste = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("halloy-paste-"))
                            && path.starts_with(std::env::temp_dir());

                        let result = futures::future::Abortable::new(
                            upload_path_smart(&path),
                            registration,
                        )
                        .await
                        .ok();

                        if is_temp_paste {
                            let _ = tokio::fs::remove_file(&path).await;
                        }

                        Message::SmartFileSelectedUploaded { id, result }
                    },
                    convert::identity,
                )
            });

        Task::batch(std::iter::once(anim).chain(tasks))
    }

    fn start_smart_drop_uploads(
        &mut self,
        file_paths: Vec<std::path::PathBuf>,
        buffer: &Upstream,
    ) -> Task<Message> {
        let was_idle = self.uploading == 0;
        self.uploading += file_paths.len();

        let (handles, registrations): (Vec<_>, Vec<_>) = file_paths
            .iter()
            .map(|_| futures::future::AbortHandle::new_pair())
            .unzip();
        self.upload_abort_handles.extend(handles);

        let anim = was_idle
            .then(Self::schedule_anim_tick)
            .unwrap_or_else(Task::none);

        let target_buffer = buffer.clone();
        let tasks = file_paths.into_iter().zip(registrations).map(
            |(path, registration)| {
                let buf = target_buffer.clone();
                Task::perform(
                    async move {
                        let result = futures::future::Abortable::new(
                            upload_path_smart(&path),
                            registration,
                        )
                        .await
                        .ok();

                        Message::FileDroppedUploaded {
                            buffer: buf,
                            result,
                        }
                    },
                    convert::identity,
                )
            },
        );

        Task::batch(std::iter::once(anim).chain(tasks))
    }

    pub fn insert_text(&mut self, text: &str) {
        self.input_content.perform(text_editor::Action::Move(
            text_editor::Motion::DocumentEnd,
        ));

        let current = self.input_content.text();
        let to_insert = if !current.is_empty() && !current.ends_with(' ') {
            format!(" {text}")
        } else {
            text.to_string()
        };

        self.input_content.perform(text_editor::Action::Edit(
            text_editor::Edit::Paste(std::sync::Arc::new(to_insert)),
        ));
        self.input_text = self.input_content.text();
    }

    pub fn insert_user(
        &mut self,
        nick: Nick,
        buffer: buffer::Upstream,
        storage: &mut storage::Manager,
        autocomplete: &Autocomplete,
    ) {
        let suffix = &autocomplete.completion_suffixes[0];
        let current_text = self.input_content.text();

        let insert_text = if current_text.starts_with(suffix) {
            format!("{nick}")
        } else {
            format!("{nick}{suffix}")
        };

        let replaced = format!("{insert_text}{current_text}");
        let delta = insert_text.chars().count() as i64;
        let cursor = adjust_cursor(&self.input_content, &replaced, 0, 0, delta);

        self.input_content = text_editor::Content::with_text(&replaced);
        self.input_content.move_to(cursor);
        self.input_text = self.input_content.text();

        storage.record_draft(RawInput {
            buffer,
            text: self.input_content.text(),
            reply: self.draft_reply.clone(),
        });
    }

    pub fn close_picker(&mut self) -> bool {
        let mut closed = self.completion.close_picker();
        if self.emoji_picker_open {
            self.emoji_picker_open = false;
            self.emoji_search.clear();
            closed = true;
        }
        closed
    }

    pub fn clear_draft_reply(
        &mut self,
        buffer: &buffer::Upstream,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> bool {
        self.reply_preview = None;

        if self.draft_reply.is_some() {
            if config.buffer.reply.insert_nick
                && !matches!(buffer, buffer::Upstream::Query(..))
                && let Some(draft_reply) = &self.draft_reply
            {
                let suffix =
                    &config.buffer.text_input.autocomplete.completion_suffixes
                        [0];
                let prefix_str = format!("{}{suffix}", draft_reply.nick);
                let current_text = self.input_content.text();
                if current_text.starts_with(&prefix_str) {
                    let stripped = current_text[prefix_str.len()..].to_string();
                    let delta = -(prefix_str.chars().count() as i64);
                    let cursor = adjust_cursor(
                        &self.input_content,
                        &stripped,
                        0,
                        0,
                        delta,
                    );
                    self.input_content =
                        text_editor::Content::with_text(&stripped);
                    self.input_content.move_to(cursor);
                }
            }

            self.draft_reply = None;
            self.input_text = self.input_content.text();

            storage.record_draft(RawInput {
                buffer: buffer.clone(),
                text: self.input_content.text(),
                reply: None,
            });

            true
        } else {
            false
        }
    }

    fn parse_lines_and_maybe_send_typing_status(
        &mut self,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        config: &Config,
    ) {
        self.parse_lines(buffer, clients, config);
        self.maybe_send_typing_status(buffer, clients);
    }

    fn typing_transition(
        &mut self,
        text: &str,
        enabled: bool,
        now: Instant,
    ) -> Option<command::Typing> {
        if !enabled {
            self.last_typing_at = None;

            return None;
        }

        if text.is_empty() {
            return self.last_typing_at.take().map(|_| command::Typing::Done);
        }

        if self.last_typing_at.is_none_or(|last| {
            now.duration_since(last) >= TYPING_REFRESH_INTERVAL
        }) {
            self.last_typing_at = Some(now);

            return Some(command::Typing::Active);
        }

        None
    }

    fn maybe_send_typing_status(
        &mut self,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
    ) {
        let text = self.current_line_text();
        let enabled = self.can_send_typing_status(buffer, clients);

        if !enabled {
            if self.last_typing_at.is_some() {
                self.send_typing_status(buffer, clients, command::Typing::Done);
            }

            self.last_typing_at = None;

            return;
        }

        if let Some(status) =
            self.typing_transition(&text, enabled, Instant::now())
        {
            self.send_typing_status(buffer, clients, status);
        }
    }

    fn current_line_text(&self) -> String {
        let cursor_position = self.input_content.cursor().position;

        self.input_content
            .line(cursor_position.line)
            .map(|line| line.text.to_string())
            .unwrap_or_default()
    }

    fn reset_typing(&mut self) {
        self.last_typing_at = None;
    }

    fn send_typing_status(
        &self,
        buffer: &buffer::Upstream,
        clients: &mut client::Map,
        status: command::Typing,
    ) {
        let Some(target) = buffer.target() else {
            return;
        };

        let encoded = data::Input::from_command(
            buffer.clone(),
            command::Irc::Typing {
                target: target.to_string(),
                value: status,
            },
        )
        .encoded();

        if let Some(encoded) = encoded {
            clients.send_from_buffer(buffer, encoded, TokenPriority::Low);
        }
    }

    fn can_send_typing_status(
        &self,
        buffer: &buffer::Upstream,
        clients: &client::Map,
    ) -> bool {
        clients.get_server_share_typing(buffer.as_server())
            && self.is_message_like_input(buffer, clients)
    }

    fn is_message_like_input(
        &self,
        buffer: &buffer::Upstream,
        clients: &client::Map,
    ) -> bool {
        let cursor_position = self.input_content.cursor().position;
        let casemapping =
            clients.get_server_casemapping_or_default(buffer.as_server());

        self.parsed
            .get(cursor_position.line)
            .and_then(|parsed| parsed.as_ref().ok())
            .and_then(|parsed| parsed.multiline_batch_kind(casemapping))
            .is_some_and(|kind| kind == MultilineBatchKind::PRIVMSG)
    }

    fn set_notice(&mut self, line: usize) {
        match self.parsed.get(line) {
            Some(Err(error)) if show_while_typing(error) => {
                self.notice = Some(Notice::Error(error.to_string()));
            }
            Some(Ok(parsed)) => {
                if let Some(warning) = parsed.warning() {
                    self.notice = Some(Notice::Warning(warning.to_string()));
                }
            }
            _ => (),
        }
    }
}

fn input_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
}

fn show_while_typing(error: &input::Error) -> bool {
    match error {
        input::Error::ExceedsByteLimit { .. }
        | input::Error::Command(
            command::Error::InvalidModeString
            | command::Error::ArgTooLong { .. }
            | command::Error::TooManyTargets { .. }
            | command::Error::NotPositiveInteger
            | command::Error::InvalidChannelName { .. }
            | command::Error::InvalidServerUrl
            | command::Error::InvalidChathistoryMessageReference
            | command::Error::InvalidChathistoryOptionalMessageReference
            | command::Error::InvalidChathistoryTimestamp
            | command::Error::ChathistoryLimitTooLarge { .. }
            | command::Error::ExecDisabled
            | command::Error::CommandNotAvailable { .. }
            | command::Error::CommandNotEnabled { .. },
        ) => true,
        input::Error::Command(command::Error::IncorrectArgCount {
            actual,
            max,
            ..
        }) => actual > max,
        input::Error::Command(command::Error::InvalidSubcommand {
            is_partial_valid,
            ..
        }) => !is_partial_valid,
        input::Error::Command(
            command::Error::MissingSlash
            | command::Error::HasDoubleSlash
            | command::Error::MissingCommand
            | command::Error::NoModeString
            | command::Error::Connected
            | command::Error::Disconnected
            | command::Error::NotInChannel,
        ) => false,
    }
}

// arboard returns paths ending with \r
// https://github.com/1Password/arboard/issues/216
fn clean_path(path: std::path::PathBuf) -> std::path::PathBuf {
    let path_string = path.to_string_lossy();
    let cleaned = path_string.strip_suffix("\r").unwrap_or(&path_string);
    std::path::PathBuf::from(cleaned)
}

#[derive(Debug, Clone, Copy)]
struct TextInfo {
    bytes: usize,
    lines: usize,
}

fn read_clipboard(
    has_filehost: bool,
    max_lines: usize,
    current: TextInfo,
    limit: Option<TextInfo>,
) -> Task<Message> {
    let handle_text = move |content| {
        handle_text_clipboard_content(content, max_lines, current, limit)
            .unwrap_or(Task::none())
    };

    if has_filehost {
        Task::batch(vec![
            clipboard::read(clipboard::Kind::Image)
                .map(handle_clipboard_content),
            clipboard::read(clipboard::Kind::Files)
                .map(handle_clipboard_content),
        ])
        .collect()
        .then(move |maybe_tasks| {
            let upload_tasks: Vec<_> =
                maybe_tasks.into_iter().flatten().collect();

            if upload_tasks.is_empty() {
                clipboard::read(clipboard::Kind::Text).then(handle_text)
            } else {
                Task::batch(upload_tasks)
            }
        })
    } else {
        clipboard::read(clipboard::Kind::Text).then(handle_text)
    }
}

fn handle_clipboard_content(
    content: Result<Arc<clipboard::Content>, clipboard::Error>,
) -> Option<Task<Message>> {
    match Arc::unwrap_or_clone(content.ok()?) {
        clipboard::Content::Image(clipboard_image) => {
            let rgba_image: image::RgbaImage = image::ImageBuffer::from_raw(
                clipboard_image.size.width,
                clipboard_image.size.height,
                clipboard_image.rgba.to_vec(),
            )?;

            let path = std::env::temp_dir()
                .join(format!("halloy-paste-{}.png", uuid::Uuid::now_v7()));

            rgba_image.save(&path).ok()?;

            Some(Task::done(Message::FilesSelected(vec![path])))
        }
        clipboard::Content::Files(paths) => {
            let cleaned_paths = paths.into_iter().map(clean_path).collect();

            Some(Task::done(Message::FilesSelected(cleaned_paths)))
        }
        _ => None,
    }
}

fn handle_text_clipboard_content(
    content: Result<Arc<clipboard::Content>, clipboard::Error>,
    max_lines: usize,
    current: TextInfo,
    limit: Option<TextInfo>,
) -> Option<Task<Message>> {
    match Arc::unwrap_or_clone(content.ok()?) {
        clipboard::Content::Text(text) | clipboard::Content::Html(text) => {
            if let Some(limit) = limit
                && (text.len() > limit.bytes.saturating_sub(current.bytes)
                    || text.lines().count()
                        > limit.lines.saturating_sub(current.lines) + 1)
            {
                let path = std::env::temp_dir()
                    .join(format!("halloy-paste-{}.txt", uuid::Uuid::now_v7()));

                std::fs::write(&path, text.as_bytes()).ok()?;

                Some(Task::done(Message::FilesSelected(vec![path])))
            } else {
                let truncated_text = text
                    .lines()
                    .take(max_lines.saturating_sub(current.lines) + 1)
                    .join("\n");

                Some(Task::done(Message::Action(text_editor::Action::Edit(
                    text_editor::Edit::Paste(truncated_text.into()),
                ))))
            }
        }
        _ => None,
    }
}

fn upload_ghost(id: u32) -> String {
    if id <= 1 {
        String::from("[Uploading...]")
    } else {
        format!("[Uploading...{id}]")
    }
}

/// Converts a `(line, col)` position to a flat char offset.
///
/// `text_editor::Content` uses 2D positions, but offset arithmetic requires a
/// flat char index.
fn line_index_to_char(
    content: &text_editor::Content,
    line: usize,
    col: usize,
) -> usize {
    let text = content.text();
    let mut pos = 0;
    for (i, l) in text.lines().enumerate() {
        if i == line {
            let mut byte_offset = 0;
            for grapheme in UnicodeSegmentation::graphemes(l, true) {
                if byte_offset >= col {
                    break;
                }
                byte_offset += grapheme.len();
                pos += 1;
            }
            return pos;
        }
        pos += UnicodeSegmentation::graphemes(l, true).count() + 1;
    }
    pos
}

/// Converts a flat grapheme-cluster offset back to a `(line, index)` position.
///
/// `start_pos` is the number of grapheme clusters from the start of `text`.
/// The returned `index` is a byte offset within the line, matching how
/// `text_editor::Position` encodes index.
///
/// Inverse of [`line_index_to_char`]. Used after offset arithmetic to produce a
/// position suitable for `move_to`.
fn char_to_line_index(text: &str, start_pos: usize) -> text::Position {
    let mut remaining = start_pos;
    let mut fallback = text::Position { line: 0, index: 0 };
    for (i, line) in text.lines().enumerate() {
        let mut count = 0;
        let mut byte_col = 0;
        for grapheme in UnicodeSegmentation::graphemes(line, true) {
            if count >= remaining {
                break;
            }
            byte_col += grapheme.len();
            count += 1;
        }
        if count == remaining {
            return text::Position {
                line: i,
                index: byte_col,
            };
        }
        remaining -= count + 1;
        // track the end of the last seen line so that an out-of-bounds
        // start_pos clamps to the end of the text
        fallback = text::Position {
            line: i,
            index: line.len(),
        };
    }
    fallback
}

/// Adjusts a flat char offset around a text replacement.
///
/// `replace_start..replace_start+replace_len` is the replaced region; `delta`
/// is the signed change in length. Offsets before the region are unchanged,
/// offsets inside it clamp to the end of the replacement, and offsets after it
/// are shifted by `delta`.
fn adjust_char_pos(
    char_pos: usize,
    replace_start: usize,
    replace_len: usize,
    delta: i64,
) -> usize {
    if char_pos > replace_start + replace_len {
        // cursor was after the replaced region â€” shift it by how much the content changed
        (char_pos as i64 + delta).max(0) as usize
    } else if char_pos >= replace_start {
        // cursor was inside the replaced region â€” land at the end of whatever replaced it.
        ((replace_start + replace_len) as i64 + delta).max(0) as usize
    } else {
        char_pos
    }
}

/// Adjusts the cursor (position and selection) of `content` for a text replacement.
///
/// `replaced` is the new text after replacement; `replace_start`, `replace_len`,
/// and `delta` describe the replaced region, as in [`adjust_char_pos`].
fn adjust_cursor(
    content: &text_editor::Content,
    replaced: &str,
    replace_start: usize,
    replace_len: usize,
    delta: i64,
) -> text_editor::Cursor {
    let cursor = content.cursor();
    text_editor::Cursor {
        position: char_to_line_index(
            replaced,
            adjust_char_pos(
                line_index_to_char(
                    content,
                    cursor.position.line,
                    cursor.position.index,
                ),
                replace_start,
                replace_len,
                delta,
            ),
        ),
        selection: cursor.selection.map(|sel| {
            char_to_line_index(
                replaced,
                adjust_char_pos(
                    line_index_to_char(content, sel.line, sel.index),
                    replace_start,
                    replace_len,
                    delta,
                ),
            )
        }),
    }
}

fn replace_ghost_with_url(
    input_content: &mut text_editor::Content,
    ghost: String,
    url: Option<String>,
) {
    let content = input_content.text();

    match url {
        Some(url) => {
            if let Some(ghost_byte_pos) = content.find(&ghost) {
                let ghost_char_pos = UnicodeSegmentation::graphemes(
                    &content[..ghost_byte_pos],
                    true,
                )
                .count();
                let replaced = content.replacen(&ghost, &url, 1);
                let delta =
                    url.chars().count() as i64 - ghost.chars().count() as i64;
                let cursor = adjust_cursor(
                    input_content,
                    &replaced,
                    ghost_char_pos,
                    ghost.chars().count(),
                    delta,
                );
                *input_content = text_editor::Content::with_text(&replaced);
                input_content.move_to(cursor);
            } else {
                // the user edited the ghost away while uploading â€” append it rather than losing it
                input_content.perform(text_editor::Action::Move(
                    text_editor::Motion::DocumentEnd,
                ));
                // insert a space if there is none immediately before the URL
                if !input_content.text().trim_end().is_empty() {
                    input_content.perform(text_editor::Action::Edit(
                        text_editor::Edit::Insert(' '),
                    ));
                }
                input_content.perform(text_editor::Action::Edit(
                    text_editor::Edit::Paste(std::sync::Arc::new(url)),
                ));
            }
        }
        None => {
            // upload failed or cancelled

            // the ghost may have inserted surrounding spaces; try widest match
            // first so we don't leave a stray space behind.
            let found = [
                format!(" {ghost} "),
                format!(" {ghost}"),
                format!("{ghost} "),
                ghost.clone(),
            ]
            .into_iter()
            .find_map(|s| content.find(&s).map(|pos| (s, pos)));

            if let Some((search, ghost_byte_pos)) = found {
                let ghost_char_pos = UnicodeSegmentation::graphemes(
                    &content[..ghost_byte_pos],
                    true,
                )
                .count();
                let replaced = content.replacen(&search, "", 1);
                let delta = -(search.chars().count() as i64);
                let cursor = adjust_cursor(
                    input_content,
                    &replaced,
                    ghost_char_pos,
                    search.chars().count(),
                    delta,
                );
                *input_content = text_editor::Content::with_text(&replaced);
                input_content.move_to(cursor);
            }
        }
    }
}

fn reset_undo_history(content: &mut text_editor::Content) {
    let text = content.text();
    let cursor = content.cursor();

    *content = text_editor::Content::with_text(&text);
    content.move_to(cursor);
}

fn recent_emojis_path() -> std::path::PathBuf {
    data::environment::data_dir().join("recent_emojis.txt")
}

fn load_recent_emojis() -> Vec<String> {
    std::fs::read_to_string(recent_emojis_path())
        .map(|content| {
            content
                .lines()
                .filter(|line| !line.trim().is_empty())
                .take(36)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn save_recent_emojis(emojis: &[String]) {
    let path = recent_emojis_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let content = emojis
        .iter()
        .take(36)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::write(path, content);
}

static SENT_ORIGINALS: OnceLock<Mutex<std::collections::HashMap<String, String>>> =
    OnceLock::new();

fn sent_originals() -> &'static Mutex<std::collections::HashMap<String, String>> {
    SENT_ORIGINALS
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn record_sent_translation(translated: &str, original: &str) {
    if translated.trim().is_empty() || original.trim().is_empty() {
        return;
    }
    if let Ok(mut map) = sent_originals().lock() {
        map.insert(translated.trim().to_string(), original.to_string());
    }
}

pub(crate) fn original_spanish_for(translated: &str) -> Option<String> {
    sent_originals()
        .lock()
        .ok()
        .and_then(|map| map.get(translated.trim()).cloned())
}

fn normalize_ai_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/chat/completions")
    }
}

fn language_name(code: &str) -> String {
    match code.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => "English".to_string(),
        "es" | "spanish" | "español" | "espanol" => "Spanish".to_string(),
        _ => code.trim().to_string(),
    }
}

async fn translate_with_ai_provider(
    api_url: &str,
    api_key: &str,
    model: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Option<String> {
    let from_lang = language_name(from);
    let to_lang = language_name(to);
    let system_prompt = format!(
        "You are a translator. Translate the user text from {from_lang} to {to_lang}. Output ONLY the translated text without quotes, explanations, or extra formatting."
    );
    let body = serde_json::json!({
        "model": model,
        "temperature": 0.1,
        "messages": [
            {
                "role": "system",
                "content": system_prompt,
            },
            {
                "role": "user",
                "content": text,
            }
        ]
    });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .ok()?;
    let response = client
        .post(api_url)
        .header("Authorization", format!("Bearer {}", api_key.trim()))
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|err| {
            log::warn!("Fallo traducción IA ({api_url}): {err}");
            err
        })
        .ok()?;

    if !response.status().is_success() {
        log::warn!(
            "Fallo traducción IA ({api_url}): estado {}",
            response.status()
        );
        return None;
    }

    let json: serde_json::Value = response.json().await.ok()?;
    let content = json
        .pointer("/choices/0/message/content")
        .and_then(serde_json::Value::as_str)?
        .trim()
        .trim_matches('"')
        .trim()
        .to_string();

    (!content.is_empty()).then_some(content)
}

pub async fn translate_local(
    text: &str,
    from: &str,
    to: &str,
) -> Option<String> {
    use crate::screen::dashboard::{
        load_ai_translate_entries, mark_ai_entry_failed,
    };

    let entries = load_ai_translate_entries();
    for (index, entry) in entries.iter().enumerate() {
        let api_key = entry.api_key.trim();
        let model = entry.model.trim();
        let url = entry.url.trim();
        if api_key.is_empty() || model.is_empty() || url.is_empty() {
            continue;
        }
        let endpoint = normalize_ai_url(url);
        if let Some(translated) = translate_with_ai_provider(
            &endpoint,
            api_key,
            model,
            text,
            from,
            to,
        )
        .await
        {
            mark_ai_entry_failed(index, false);
            return Some(translated);
        }
        mark_ai_entry_failed(index, true);
    }

    None
}

fn read_middle_clipboard(max_lines: usize, current: TextInfo) -> Task<Message> {
    Task::batch(vec![
        clipboard::read(clipboard::Kind::Image).map(handle_clipboard_content),
        clipboard::read(clipboard::Kind::Files).map(handle_clipboard_content),
    ])
    .collect()
    .then(move |maybe_tasks| {
        let upload_tasks: Vec<_> =
            maybe_tasks.into_iter().flatten().collect();

        if upload_tasks.is_empty() {
            clipboard::read(clipboard::Kind::Text).then(move |text_result| {
                handle_text_clipboard_content(
                    text_result, max_lines, current, None,
                )
                .unwrap_or(Task::none())
            })
        } else {
            Task::batch(upload_tasks)
        }
    })
}

pub(crate) async fn pick_and_upload_smart() -> Result<String, String> {
    let client_id = crate::screen::dashboard::load_imgur_client_id();
    pick_and_upload_smart_with_client_id(client_id).await
}

pub(crate) async fn pick_and_upload_smart_with_client_id(
    imgur_client_id: String,
) -> Result<String, String> {
    let file = rfd::AsyncFileDialog::new()
        .pick_file()
        .await
        .ok_or_else(|| "Selección cancelada".to_string())?;

    upload_path_smart_with_client_id(file.path(), &imgur_client_id).await
}

pub(crate) async fn upload_path_smart(
    path: &std::path::Path,
) -> Result<String, String> {
    let client_id = crate::screen::dashboard::load_imgur_client_id();
    upload_path_smart_with_client_id(path, &client_id).await
}

fn is_image_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
            )
        })
}

const IMAGEKIT_PRIVATE_KEY: &str = "private_rvShXc5kKA1XtpHCKN0IVjJhjOs=";

async fn upload_path_smart_with_client_id(
    path: &std::path::Path,
    imgbb_api_key: &str,
) -> Result<String, String> {
    let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload.bin")
        .to_string();

    if is_image_path(path) {
        match upload_to_imagekit(bytes.clone(), filename.clone()).await {
            Ok(url) => Ok(url),
            Err(ik_err) => {
                log::warn!(
                    "ImageKit falló ({ik_err}), usando ImgBB como respaldo"
                );
                upload_to_imgbb(bytes, filename, imgbb_api_key).await
            }
        }
    } else {
        match upload_to_litterbox(bytes.clone(), filename.clone()).await {
            Ok(url) => Ok(url),
            Err(lb_err) => {
                log::warn!(
                    "Litterbox falló ({lb_err}), usando ImageKit como respaldo"
                );
                upload_to_imagekit(bytes, filename).await
            }
        }
    }
}

async fn upload_to_imagekit(
    bytes: Vec<u8>,
    filename: String,
) -> Result<String, String> {
    let part =
        reqwest::multipart::Part::bytes(bytes).file_name(filename.clone());
    let form = reqwest::multipart::Form::new()
        .text("fileName", filename)
        .text("useUniqueFileName", "true")
        .part("file", part);

    let client = reqwest::Client::new();
    let resp = client
        .post("https://upload.imagekit.io/api/v1/files/upload")
        .basic_auth(IMAGEKIT_PRIVATE_KEY, Option::<&str>::None)
        .header("User-Agent", "halloy")
        .multipart(form)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| {
        format!("Respuesta inválida de ImageKit ({status}): {e} | {body}")
    })?;

    if !status.is_success() {
        let err_msg = json["message"].as_str().unwrap_or(&body);
        return Err(format!("Error de ImageKit ({status}): {err_msg}"));
    }

    let url = json["url"]
        .as_str()
        .map(str::trim)
        .ok_or_else(|| format!("Respuesta inesperada de ImageKit: {body}"))?;

    if !url.starts_with("http") {
        return Err(format!("URL inválida de ImageKit: {url}"));
    }

    Ok(url.to_string())
}

async fn upload_to_imgbb(
    bytes: Vec<u8>,
    filename: String,
    api_key: &str,
) -> Result<String, String> {
    let key = if api_key.trim().is_empty() {
        "f79e13b348e7465d18a84c62d0ff113f"
    } else {
        api_key.trim()
    };

    let part = reqwest::multipart::Part::bytes(bytes).file_name(filename);
    let form = reqwest::multipart::Form::new()
        .text("key", key.to_string())
        .part("image", part);

    let client = reqwest::Client::new();
    let resp = client
        .post("https://api.imgbb.com/1/upload?key=f79e13b348e7465d18a84c62d0ff113f")
        .header("User-Agent", "halloy")
        .multipart(form)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| {
        format!("Respuesta inválida de ImgBB ({status}): {e} | {body}")
    })?;

    if !status.is_success() || !json["success"].as_bool().unwrap_or(false) {
        let err_msg = json["error"]["message"].as_str().unwrap_or(&body);
        return Err(format!("Error de ImgBB ({status}): {err_msg}"));
    }

    let url = json["data"]["url"]
        .as_str()
        .map(str::trim)
        .ok_or_else(|| format!("Respuesta inesperada de ImgBB: {body}"))?;

    if !url.starts_with("http") {
        return Err(format!("URL inválida de ImgBB: {url}"));
    }

    Ok(url.to_string())
}

async fn upload_to_litterbox(
    bytes: Vec<u8>,
    filename: String,
) -> Result<String, String> {
    let part = reqwest::multipart::Part::bytes(bytes).file_name(filename);
    let form = reqwest::multipart::Form::new()
        .text("reqtype", "fileupload")
        .text("time", "72h")
        .part("fileToUpload", part);

    let client = reqwest::Client::new();
    let resp = client
        .post("https://litterbox.catbox.moe/resources/internals/api.php")
        .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64)")
        .multipart(form)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    let url = text.trim();

    if !status.is_success() {
        return Err(format!("Error de Litterbox ({status}): {url}"));
    }

    if !url.starts_with("http")
        || url.contains("<html")
        || url.contains("<!DOCTYPE")
    {
        return Err(format!(
            "Respuesta inválida de Litterbox (no es una URL HTTP válida): {url}"
        ));
    }

    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_to_line_index_single_line() {
        let tests = [
            ("hello", 3),
            ("ì•ˆë…•í•˜ì„¸ìš”", 3),
            ("ðŸ‘©ðŸ¾â€ðŸš’ ðŸ’¬ðŸ‘‹ðŸ¾ðŸ—ºï¸", 3),
        ];

        for (text, chars_to_the_right) in tests {
            let mut content: text_editor::Content =
                text_editor::Content::with_text(text);

            for _ in 0..chars_to_the_right {
                content.perform(text_editor::Action::Move(
                    text_editor::Motion::Right,
                ));
            }

            let content_pos = content.cursor().position;

            let pos = char_to_line_index(text, chars_to_the_right);

            assert_eq!(
                pos, content_pos,
                "text: {text:?} chars_to_the_right: {chars_to_the_right}"
            );
        }
    }

    #[test]
    fn char_to_line_index_second_line() {
        let tests = [
            ("hello\nworld", 7),
            ("ì•ˆë…•í•˜ì„¸ìš”\nì—¬ëŸ¬ë¶„", 7),
            ("ðŸ‘©ðŸ¾â€ðŸš’ ðŸ’¬ðŸ‘‹ðŸ¾\nðŸ—ºï¸", 6),
        ];

        for (text, chars_to_the_right) in tests {
            let mut content: text_editor::Content =
                text_editor::Content::with_text(text);

            for _ in 0..chars_to_the_right {
                content.perform(text_editor::Action::Move(
                    text_editor::Motion::Right,
                ));
            }

            let content_pos = content.cursor().position;

            let pos = char_to_line_index(text, chars_to_the_right);

            assert_eq!(
                pos, content_pos,
                "text: {text:?} chars_to_the_right: {chars_to_the_right}"
            );
        }
    }

    #[test]
    fn char_to_line_index_start_of_second_line() {
        let pos = char_to_line_index("hello\nworld", 6);
        assert_eq!(pos.line, 1);
        assert_eq!(pos.index, 0);
    }

    #[test]
    fn char_to_line_index_past_end_clamps() {
        let pos = char_to_line_index("hello", 100);
        assert_eq!(pos.line, 0);
        assert_eq!(pos.index, 5);
    }

    #[test]
    fn char_to_line_index_empty_string() {
        let pos = char_to_line_index("", 0);
        assert_eq!(pos.line, 0);
        assert_eq!(pos.index, 0);
    }

    #[test]
    fn adjust_char_pos_before_region_unchanged() {
        // cursor at 2, region at 5..8 â€” unaffected
        assert_eq!(adjust_char_pos(2, 5, 3, -3), 2);
    }

    #[test]
    fn adjust_char_pos_after_region_shifts() {
        // cursor at 10, region at 5..8, replaced with 1 char (delta -2)
        assert_eq!(adjust_char_pos(10, 5, 3, -2), 8);
    }

    #[test]
    fn adjust_char_pos_inside_region_clamps_to_end_of_replacement() {
        // cursor at 6, region at 5..8, replaced with 1 char (delta -2)
        // end of replacement = 5 + 3 - 2 = 6
        assert_eq!(adjust_char_pos(6, 5, 3, -2), 6);
    }

    #[test]
    fn adjust_char_pos_at_region_start_treated_as_inside() {
        // cursor exactly at replace_start is inside
        assert_eq!(adjust_char_pos(5, 5, 3, -2), 6);
    }

    #[test]
    fn adjust_char_pos_positive_delta() {
        // region at 5..8 replaced with 6 chars (delta +3), cursor at 10
        assert_eq!(adjust_char_pos(10, 5, 3, 3), 13);
    }

    fn set_cursor(
        content: &mut text_editor::Content,
        motion: i64,
        select: i64,
    ) {
        if motion > 0 {
            content.perform(text_editor::Action::Move(
                text_editor::Motion::DocumentStart,
            ));
            for _ in 0..motion {
                content.perform(text_editor::Action::Move(
                    text_editor::Motion::Right,
                ));
            }
        } else {
            content.perform(text_editor::Action::Move(
                text_editor::Motion::DocumentEnd,
            ));
            for _ in 0..-motion {
                content.perform(text_editor::Action::Move(
                    text_editor::Motion::Left,
                ));
            }
        }

        if select > 0 {
            for _ in 0..select {
                content.perform(text_editor::Action::Select(
                    text_editor::Motion::Right,
                ));
            }
        } else {
            for _ in 0..-select {
                content.perform(text_editor::Action::Select(
                    text_editor::Motion::Left,
                ));
            }
        }
    }

    #[test]
    fn cursor_after_ghost_replaced_with_url() {
        let tests = [
            (
                "hello world",
                2,
                "\nI will tell you what Royalty is\nit is a continuous cutting motion",
                "https://example.com/image.jpg",
                -40,
                10,
            ),
            (
                "hello world",
                2,
                "\nI will tell you what Royalty is\nit is a continuous cutting motion",
                "https://ðŸ—º.example.com/image.jpg",
                -12,
                4,
            ),
            (
                "ì•ˆë…•í•˜ì„¸ìš” ì—¬ëŸ¬ë¶„\n",
                1,
                "\nì‹œê°„ì´ ìœ ì‚´ ê°™ë‹¤",
                "https://example.com/image.jpg",
                -2,
                -2,
            ),
            (
                "ì•ˆë…•í•˜ì„¸ìš” ì—¬ëŸ¬ë¶„\n",
                1,
                "\nì‹œê°„ì´ ìœ ì‚´ ê°™ë‹¤",
                "https://ðŸ—º.example.com/image.jpg",
                5,
                -2,
            ),
            (
                "ðŸ‘©ðŸ¾â€ðŸš’ (",
                1,
                ") ðŸ’¬ðŸ‘‹ðŸ¾ðŸ—ºï¸",
                "https://example.com/image.jpg",
                -2,
                1,
            ),
        ];

        for (ghost_prefix, id, ghost_suffix, url, motion, select) in tests {
            let ghost = upload_ghost(id);

            let mut content: text_editor::Content =
                text_editor::Content::with_text(&format!(
                    "{ghost_prefix}{ghost}{ghost_suffix}"
                ));

            set_cursor(&mut content, motion, select);

            replace_ghost_with_url(
                &mut content,
                ghost.clone(),
                Some(url.to_string()),
            );

            let adjusted_cursor = content.cursor();

            content = text_editor::Content::with_text(&format!(
                "{ghost_prefix}{url}{ghost_suffix}"
            ));

            set_cursor(&mut content, motion, select);

            let cursor = content.cursor();

            assert_eq!(
                adjusted_cursor, cursor,
                "text: {ghost_prefix}{ghost}{ghost_suffix} url: {url} motion: {motion}"
            );
        }
    }
}
