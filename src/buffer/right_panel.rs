use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::buffer::context_menu;
use crate::screen::dashboard::sidebar::Sidebar;
use crate::widget::text_color_svg::text_color_svg;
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
    sensor, svg, text_input,
};
use iced::{Alignment, Border, Color, Length, mouse, padding};

const WINDOW_CONTROL_SIZE: f32 = 38.0;
const WINDOW_CONTROLS_TOP_PADDING: f32 = 8.0;

static PANEL_RESIZE_RELEASE_EPOCH: AtomicU64 = AtomicU64::new(0);
static WINDOW_CONTROLS_HOVERED: AtomicBool = AtomicBool::new(false);

pub fn set_window_controls_hovered(hovered: bool) {
    WINDOW_CONTROLS_HOVERED.store(hovered, Ordering::Relaxed);
}

pub fn window_controls_visible() -> bool {
    match crate::screen::dashboard::load_graphical_buttons_mode() {
        crate::screen::dashboard::ZoneMode::Off => false,
        crate::screen::dashboard::ZoneMode::On => true,
        crate::screen::dashboard::ZoneMode::Auto => {
            WINDOW_CONTROLS_HOVERED.load(Ordering::Relaxed)
        }
    }
}

#[derive(Default)]
struct PanelResizeState {
    drag: Option<(f32, f32)>,
    epoch: u64,
}

pub fn cancel_panel_resize() {
    PANEL_RESIZE_RELEASE_EPOCH.fetch_add(1, Ordering::Relaxed);
}

pub fn footer_button_height(input_font_size: f32) -> f32 {
    (input_font_size * 1.2 + 21.0).round()
}

pub fn base_panel_width(config: &Config) -> f32 {
    let input_font_size =
        config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    footer_button_height(input_font_size) * 3.0 + 8.0
}

pub fn panel_resize_handle<'a, Message: Clone + 'a>(
    current_width: f32,
    base_width: f32,
    edge_on_right: bool,
    on_resize: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    let min_width = base_width;
    let max_width = base_width * 1.5;
    let direction = if edge_on_right { 1.0 } else { -1.0 };

    let handle = mouse_area(
        Space::new()
            .width(Length::Fixed(6.0))
            .height(Length::Fill),
    )
    .interaction(mouse::Interaction::ResizingHorizontally);

    decorate(handle)
        .update(
            move |state: &mut PanelResizeState,
                  _inner: &mut Element<'a, Message>,
                  _tree: &mut iced::advanced::widget::Tree,
                  event: &iced::Event,
                  layout: iced::advanced::Layout,
                  cursor: mouse::Cursor,
                  _renderer: &crate::widget::Renderer,
                  shell: &mut iced::advanced::Shell<'_, Message>,
                  _viewport: &iced::Rectangle| {
                let current_epoch =
                    PANEL_RESIZE_RELEASE_EPOCH.load(Ordering::Relaxed);
                if state.epoch != current_epoch {
                    state.drag = None;
                    state.epoch = current_epoch;
                }

                match event {
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Left,
                        ..
                    }) if cursor.is_over(layout.bounds()) => {
                        if let Some(position) = cursor.position() {
                            state.drag =
                                Some((position.x, current_width));
                            state.epoch = current_epoch;
                            shell.capture_event();
                        }
                    }
                    iced::Event::Mouse(mouse::Event::CursorMoved {
                        position,
                    }) => {
                        if let Some((start_x, start_width)) = state.drag {
                            let new_width = (start_width
                                + direction * (position.x - start_x))
                                .clamp(min_width, max_width);
                            if (new_width - current_width).abs() > 0.01 {
                                shell.publish(on_resize(new_width));
                            }
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Left,
                    )) => {
                        state.drag = None;
                    }
                    _ => {}
                }
            },
        )
        .mouse_interaction(
            move |state: &PanelResizeState,
                  _inner: &Element<'a, Message>,
                  _tree: &iced::advanced::widget::Tree,
                  layout: iced::advanced::Layout,
                  cursor: mouse::Cursor,
                  _viewport: &iced::Rectangle,
                  _renderer: &crate::widget::Renderer| {
                let current_epoch =
                    PANEL_RESIZE_RELEASE_EPOCH.load(Ordering::Relaxed);
                let dragging = state.drag.is_some()
                    && state.epoch == current_epoch;
                if dragging || cursor.is_over(layout.bounds()) {
                    mouse::Interaction::ResizingHorizontally
                } else {
                    mouse::Interaction::None
                }
            },
        )
        .into()
}

const WINDOW_BORDER_SUBTLE: Color = Color::from_rgb8(0x2c, 0x33, 0x3f);
const WINDOW_TEXT_PRIMARY: Color = Color::from_rgb8(0x8a, 0x8f, 0x98);
const WINDOW_TEXT_SECONDARY: Color = Color::from_rgb8(0x9a, 0xa3, 0xb2);

const WINDOW_ICON_MINIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M5 12H19" stroke="#000000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const WINDOW_ICON_MAXIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="5" y="5" width="14" height="14" rx="2" stroke="#000000" stroke-width="2" stroke-linejoin="round"/></svg>"##;
const WINDOW_ICON_RESTORE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8" y="4" width="11" height="11" rx="2" stroke="#000000" stroke-width="2" stroke-linejoin="round"/><rect x="5" y="9" width="11" height="11" rx="2" stroke="#000000" stroke-width="2" stroke-linejoin="round"/></svg>"##;
const WINDOW_ICON_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M6 6L18 18M18 6L6 18" stroke="#000000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

#[derive(Debug, Clone, Copy)]
enum WindowControlIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn window_control_icon<'a, Message: 'a>(
    icon: WindowControlIcon,
    color: Color,
    size: f32,
) -> Element<'a, Message> {
    let bytes = match icon {
        WindowControlIcon::Minimize => WINDOW_ICON_MINIMIZE,
        WindowControlIcon::Maximize => WINDOW_ICON_MAXIMIZE,
        WindowControlIcon::Restore => WINDOW_ICON_RESTORE,
        WindowControlIcon::Close => WINDOW_ICON_CLOSE,
    };

    text_color_svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_: &Theme| iced::widget::text::Style {
            color: Some(color),
        })
        .into()
}

fn panel_search_box_height(config: &Config) -> f32 {
    let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let line_height = config.font.line_height.unwrap_or(1.375);
    font_size * line_height + 16.0
}

pub fn user_row_height(config: &Config) -> f32 {
    let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    // Matches iced's default `LineHeight::Relative` used by user display text.
    let line_height = config.font.line_height.unwrap_or(1.375);
    font_size * line_height + 4.0
}

pub fn user_list_item_stride(config: &Config) -> f32 {
    // User rows are stacked with zero spacing in the right-panel list.
    user_row_height(config)
}

pub fn fallback_user_list_viewport_height(
    pane_height: f32,
    config: &Config,
) -> f32 {
    let terminal = crate::screen::dashboard::terminal_skin_enabled();
    let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
    let input_row_height = (font_size * 1.2 + 21.0).round();
    let input_view_height =
        input_row_height + if terminal { 8.0 } else { 16.0 };
    let search_height = if terminal {
        60.0
    } else {
        panel_search_box_height(config)
    };
    let panel_vertical_chrome = if terminal {
        12.0
    } else {
        // Panel top/bottom padding, panel column spacing and list bubble padding.
        8.0 + 8.0 + 8.0 + 12.0
    };

    (pane_height - input_view_height - search_height - panel_vertical_chrome)
        .max(user_row_height(config))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    NickList,
    Emojis,
    BuffersList,
    ChannelList,
    Config,
    AddServer,
    Hidden,
}

impl Mode {
    pub fn next_channel(self) -> Self {
        match self {
            Self::NickList => Self::Emojis,
            Self::Emojis => Self::BuffersList,
            Self::BuffersList
            | Self::ChannelList
            | Self::Config
            | Self::AddServer => Self::NickList,
            Self::Hidden => Self::Emojis,
        }
    }

    pub fn next_non_channel(self) -> Self {
        match self {
            Self::Hidden | Self::NickList => Self::Emojis,
            Self::Emojis => Self::BuffersList,
            Self::BuffersList
            | Self::ChannelList
            | Self::Config
            | Self::AddServer => Self::Hidden,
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
    ToggleTranslateBehavior,
    ToggleServerMessages,
    ToggleDmToast,
    ToggleHighlightToast,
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
    CycleEmojiPickerMode,
    CycleSend,
    ToggleSidebarVisibility,
    CycleSidebarOnlyPosition,
    ToggleAppLang,
    OpenAddServers,
    OpenUserManual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiField {
    ApiKey,
    Model,
    Url,
}

impl AiField {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::ApiKey => "api",
            Self::Model => "model",
            Self::Url => "url",
        }
    }
}

pub fn ai_input_id(index: usize, field: AiField) -> iced::widget::Id {
     iced::widget::Id::from(format!(
        "ai_translate_{}_{}",
        index,
        field.suffix()
    ))
}

#[derive(Debug, Clone, Copy)]
enum AiInputMenuEntry {
    Paste,
    Copy,
}

#[allow(private_interfaces)]
#[derive(Debug, Clone)]
pub enum Action {
    ContextMenu(context_menu::Message),
    Scrolled(scrollable::Scroll),
    UserListViewportResized(f32),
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
    MinimizeHoldStart,
    MinimizeHoldCancel,
    MinimizeHoldTick(u64),
    WindowControlsHovered(bool),
    MaximizeWindow,
    ToggleFullscreenWindow,
    CloseWindow,
    DragWindow,
    ResizeRightPanel(f32),
    MenuSaveAndReloadConfig,
    PanelSetting(PanelSetting),
    ConnectServer(Server),
    EditServer(Server),
    DisconnectServer(Server),
    RemoveServerFromPanel(Server),
    AddServerMsg(crate::screen::dashboard::AddServerMsg),
    SelectPresetServer(usize),
    TogglePresets,
    AddServerCancel,
    ToggleAppLang,
    AiEntryChanged {
        index: usize,
        field: AiField,
        value: String,
    },
    AiEntryFocused {
        index: usize,
        field: AiField,
        focused: bool,
    },
    AiEntryAddAfter(usize),
    AiEntryRemove(usize),
    AiEntrySelectAll {
        index: usize,
        field: AiField,
    },
    AiEntryPaste {
        index: usize,
        field: AiField,
    },
    AiEntryPasted {
        index: usize,
        field: AiField,
        value: String,
    },
    AiEntryCopy {
        index: usize,
        field: AiField,
    },
}

#[derive(Debug, Clone)]
pub struct State {
    pub mode: Mode,
    pub prev_mode: Mode,
    pub emoji_category: crate::emoji::Category,
    pub scroll_id: iced::widget::Id,
    pub scroll_offset_y: f32,
    pub content_height: f32,
    pub viewport_known: bool,
    pub user_list_focused: bool,
    pub config_scroll_offset: scrollable::AbsoluteOffset,
    pub search_id: iced::widget::Id,
    pub search: String,
    pub search_focused: bool,
    pub viewport_height: f32,
    pub channel_list_server: Option<Server>,
    pub opened_by_wheel: bool,
    pub emoji_pinned: bool,
    pub show_recents_bar: bool,
    pub presets_collapsed: bool,
    pub ai_entries: Vec<crate::screen::dashboard::AiTranslateEntry>,
    pub ai_focused_input: Option<(usize, AiField)>,
    minimize_hold_gen: u64,
    pub(crate) add_server_form: crate::screen::dashboard::AddServerForm,
}

impl State {
    pub fn is_any_input_focused(&self) -> bool {
        self.search_focused || self.ai_focused_input.is_some()
    }

    pub fn handle_minimize_hold_action(
        &mut self,
        action: &Action,
    ) -> Option<iced::Task<Action>> {
        const HOLD_DURATION: std::time::Duration =
            std::time::Duration::from_millis(450);

        match action {
            Action::MinimizeHoldStart => {
                self.minimize_hold_gen =
                    self.minimize_hold_gen.wrapping_add(1);
                let generation = self.minimize_hold_gen;
                Some(iced::Task::perform(
                    tokio::time::sleep(HOLD_DURATION),
                    move |()| Action::MinimizeHoldTick(generation),
                ))
            }
            Action::MinimizeHoldCancel => {
                self.minimize_hold_gen =
                    self.minimize_hold_gen.wrapping_add(1);
                Some(iced::Task::none())
            }
            Action::MinimizeHoldTick(generation) => {
                if self.minimize_hold_gen == *generation {
                    self.minimize_hold_gen =
                        self.minimize_hold_gen.wrapping_add(1);
                    Some(iced::Task::done(Action::DragWindow))
                } else {
                    Some(iced::Task::none())
                }
            }
            _ => None,
        }
    }

    pub fn focused_input_id(&self) -> Option<iced::widget::Id> {
        if self.search_focused {
            Some(self.search_id.clone())
        } else {
            self.ai_focused_input
                .map(|(index, field)| ai_input_id(index, field))
        }
    }

    pub fn handle_ai_action(
        &mut self,
        action: &Action,
    ) -> Option<iced::Task<Action>> {
        use crate::screen::dashboard as dash;
        match action {
            Action::AiEntryChanged {
                index,
                field,
                value,
            } => {
                if let Some(entry) = self.ai_entries.get_mut(*index) {
                    match field {
                        AiField::ApiKey => entry.api_key = value.clone(),
                        AiField::Model => entry.model = value.clone(),
                        AiField::Url => entry.url = value.clone(),
                    }
                    entry.failed = false;
                    dash::mark_ai_entry_failed(*index, false);
                    dash::save_ai_translate_entries(&self.ai_entries);
                }
                None
            }
            Action::AiEntryFocused {
                index,
                field,
                focused,
            } => {
                if *focused {
                    self.ai_focused_input = Some((*index, *field));
                    Some(iced::widget::operation::focus(ai_input_id(
                        *index, *field,
                    )))
                } else {
                    if self.ai_focused_input == Some((*index, *field)) {
                        self.ai_focused_input = None;
                    }
                    None
                }
            }
            Action::AiEntrySelectAll { index, field } => {
                self.ai_focused_input = Some((*index, *field));
                let id = ai_input_id(*index, *field);
                Some(iced::Task::batch([
                    iced::widget::operation::focus(id.clone()),
                    iced::widget::operation::select_all(id),
                ]))
            }
            Action::AiEntryPaste { index, field } => {
                self.ai_focused_input = Some((*index, *field));
                let index = *index;
                let field = *field;
                let id = ai_input_id(index, field);
                let focus_task = iced::widget::operation::focus(id);
                let read_task = iced::clipboard::read(iced::clipboard::Kind::Text)
                    .then(move |result| {
                        let value = match result {
                            Ok(content) => match content.as_ref() {
                                iced::clipboard::Content::Text(text) => {
                                    Some(text.clone())
                                }
                                _ => None,
                            },
                            Err(_) => None,
                        };
                        if let Some(value) = value {
                            iced::Task::done(Action::AiEntryPasted {
                                index,
                                field,
                                value,
                            })
                        } else {
                            iced::Task::none()
                        }
                    });
                Some(iced::Task::batch([focus_task, read_task]))
            }
            Action::AiEntryPasted {
                index,
                field,
                value,
            } => {
                if let Some(entry) = self.ai_entries.get_mut(*index) {
                    match field {
                        AiField::ApiKey => entry.api_key = value.clone(),
                        AiField::Model => entry.model = value.clone(),
                        AiField::Url => entry.url = value.clone(),
                    }
                    entry.failed = false;
                    dash::mark_ai_entry_failed(*index, false);
                    dash::save_ai_translate_entries(&self.ai_entries);
                }
                self.ai_focused_input = Some((*index, *field));
                let id = ai_input_id(*index, *field);
                Some(iced::Task::batch([
                    iced::widget::operation::focus(id.clone()),
                    iced::widget::operation::move_cursor_to_end(id),
                ]))
            }
            Action::AiEntryCopy { index, field } => {
                let value = self
                    .ai_entries
                    .get(*index)
                    .map(|entry| match field {
                        AiField::ApiKey => entry.api_key.clone(),
                        AiField::Model => entry.model.clone(),
                        AiField::Url => entry.url.clone(),
                    })
                    .unwrap_or_default();
                Some(iced::Task::batch([
                    iced::clipboard::write(value.clone()).discard(),
                    iced::clipboard::write_primary(value).discard(),
                ]))
            }
            Action::AiEntryAddAfter(index) => {
                let insert_at = (*index).saturating_add(1).min(self.ai_entries.len());
                self.ai_entries
                    .insert(insert_at, dash::AiTranslateEntry::default());
                dash::save_ai_translate_entries(&self.ai_entries);
                None
            }
            Action::AiEntryRemove(index) => {
                if *index > 0 && self.ai_entries.len() > 1 {
                    let empty = self.ai_entries.get(*index).is_some_and(|entry| {
                        entry.api_key.trim().is_empty()
                            && entry.model.trim().is_empty()
                            && entry.url.trim().is_empty()
                    });
                    if empty {
                        self.ai_entries.remove(*index);
                        if let Some((focused_index, field)) =
                            self.ai_focused_input
                        {
                            if focused_index == *index {
                                self.ai_focused_input = None;
                            } else if focused_index > *index {
                                self.ai_focused_input =
                                    Some((focused_index - 1, field));
                            }
                        }
                        dash::save_ai_translate_entries(&self.ai_entries);
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn new(default_mode: Mode) -> Self {
        Self {
            mode: default_mode,
            prev_mode: default_mode,
            emoji_category: crate::emoji::Category::Recent,
            scroll_id: iced::widget::Id::unique(),
            scroll_offset_y: 0.0,
            content_height: 0.0,
            viewport_known: false,
            user_list_focused: false,
            config_scroll_offset: scrollable::AbsoluteOffset::default(),
            search_id: iced::widget::Id::unique(),
            search: String::new(),
            search_focused: false,
            viewport_height: 300.0,
            channel_list_server: None,
            opened_by_wheel: false,
            emoji_pinned: false,
            show_recents_bar: true,
            presets_collapsed: true,
            ai_entries:
                crate::screen::dashboard::load_ai_translate_entries(),
            ai_focused_input: None,
            minimize_hold_gen: 0,
            add_server_form: crate::screen::dashboard::AddServerForm::default(),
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
                    Mode::BuffersList
                    | Mode::ChannelList
                    | Mode::Config
                    | Mode::AddServer,
                    true,
                ) => Mode::Emojis,
                (Mode::Emojis, false) => Mode::BuffersList,
                (
                    Mode::BuffersList
                    | Mode::ChannelList
                    | Mode::Config
                    | Mode::AddServer,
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

    pub fn open_edit_server(&mut self, srv: &Server) {
        self.add_server_form =
            crate::screen::dashboard::load_server_form_from_config(
                srv.name.as_ref(),
            )
            .unwrap_or_else(|| crate::screen::dashboard::AddServerForm {
                name: srv.name.to_string(),
                ..Default::default()
            });
        self.search.clear();
        self.search_focused = false;
        self.mode = Mode::AddServer;
    }

    pub fn handle_add_server_action(&mut self, action: Action) -> Option<bool> {
        use crate::screen::dashboard::{self as dash, AddServerMsg};
        match action {
            Action::AddServerCancel => {
                self.add_server_form = dash::AddServerForm::default();
                self.search.clear();
                self.search_focused = false;
                self.mode = Mode::BuffersList;
                Some(false)
            }
            Action::AddServerMsg(AddServerMsg::Submit) => {
                let has_channels = self
                    .add_server_form
                    .channels
                    .split(',')
                    .any(|c| !c.trim().trim_start_matches(['#', '&']).is_empty());
                let valid_port =
                    self.add_server_form.port.trim().parse::<u16>().is_ok();
                if self.add_server_form.name.trim().is_empty()
                    || self.add_server_form.server.trim().is_empty()
                    || !valid_port
                    || self.add_server_form.nickname.trim().is_empty()
                    || !has_channels
                {
                    return Some(false);
                }
                let mut form = std::mem::take(&mut self.add_server_form);
                form.autoconnect = true;
                let saved = dash::append_server_to_config(&form).is_ok();
                self.search.clear();
                self.search_focused = false;
                self.mode = Mode::BuffersList;
                Some(saved)
            }
            Action::TogglePresets => {
                self.presets_collapsed = !self.presets_collapsed;
                Some(false)
            }
            Action::SelectPresetServer(idx) => {
                if let Some(preset) = dash::load_preset_servers().into_iter().nth(idx) {
                    self.add_server_form = preset;
                }
                self.presets_collapsed = true;
                Some(false)
            }
            Action::AddServerMsg(msg) => {
                self.add_server_form.apply_msg(msg);
                Some(false)
            }
            _ => None,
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
    sidebar: &'a Sidebar,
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
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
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
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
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
    let push_section =
        |out: &mut Vec<Element<'a, Action>>,
         title: &'static str,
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
            dash::tr("Nick", "Apodo"),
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
    push_section(&mut out, dash::tr("Appearance", "Apariencia"), app_items);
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

    let api_query_matches = query_lower.is_empty()
        || "translate".contains(query_lower)
        || "traducir".contains(query_lower)
        || "openrouter".contains(query_lower)
        || "groq".contains(query_lower)
        || "api".contains(query_lower)
        || "model".contains(query_lower)
        || "url".contains(query_lower);
    let api_bubble_style = move |theme: &Theme| {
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
            st.background = Some(theme.styles().general.background.into());
            st.border = Border {
                color: theme.styles().buffer.background_text_input,
                width: 1.5,
                radius: 10.0.into(),
            };
            st
        } else {
            theme::container::buffer_text_input(theme)
        }
    };
    let make_option_row =
        |label: &'static str,
         value: String,
         act: PanelSetting|
         -> Element<'a, Action> {
            let col = column![
                container(
                    text(label)
                        .size(font_size)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .style(theme::text::primary)
                        .font(font::PRIMARY.clone()),
                )
                .width(Length::Shrink.max(max_text_w))
                .clip(true),
                container(
                    text(value)
                        .size(status_font_size)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .style(move |_: &Theme| iced::widget::text::Style {
                            color: Some(yellow),
                        })
                        .font(font::PRIMARY.clone()),
                )
                .width(Length::Shrink.max(max_text_w))
                .clip(true),
            ]
            .spacing(2)
            .align_x(panel_align);
            mouse_area(
                container(col).width(Length::Fill).align_x(panel_align),
            )
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::PanelSetting(act))
            .into()
        };
    let make_value_row =
        |value: String, act: PanelSetting| -> Element<'a, Action> {
            mouse_area(
                container(
                    text(value)
                        .size(status_font_size)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .style(move |_: &Theme| iced::widget::text::Style {
                            color: Some(yellow),
                        })
                        .font(font::PRIMARY.clone()),
                )
                .width(Length::Shrink.max(max_text_w))
                .clip(true),
            )
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::PanelSetting(act))
            .into()
        };
    let make_plus_button = |index: usize| -> Element<'a, Action> {
        mouse_area(
            container(
                text("+")
                    .size(status_font_size + 2.0)
                    .font(font::PRIMARY.clone())
                    .style(theme::text::primary),
            )
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(30.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(|_| container::Style {
                background: None,
                border: Border {
                    color: iced::Color::TRANSPARENT,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            }),
        )
        .interaction(mouse::Interaction::Pointer)
        .on_press(Action::AiEntryAddAfter(index))
        .on_right_press(Action::AiEntryRemove(index))
        .into()
    };
    let make_ai_input =
        |index: usize,
         field: AiField,
         placeholder: &'static str,
         value: &'a str,
         focused: bool,
         invalid: bool|
         -> Element<'a, Action> {
            let id = ai_input_id(index, field);
            let placeholder_text = if value.is_empty() { placeholder } else { "" };
            let placeholder_layer = container(
                text(placeholder_text)
                    .size(status_font_size)
                    .style(theme::text::secondary)
                    .font(font::PRIMARY.clone()),
            )
            .width(Length::Fill)
            .padding([6, 10])
            .align_x(panel_align)
            .align_y(Alignment::Center);

            let input = text_input("", value)
                .id(id)
                .on_input(move |v| Action::AiEntryChanged {
                    index,
                    field,
                    value: v,
                })
                .size(status_font_size)
                .font(font::PRIMARY.clone().into())
                .padding([6, 10])
                .width(Length::Fill)
                .style(move |theme: &Theme, status| {
                    let mut st = theme::text_input::primary(theme, status);
                    st.background = iced::Color::TRANSPARENT.into();
                    st.border = Border {
                        color: iced::Color::TRANSPARENT,
                        width: 0.0,
                        radius: 0.0.into(),
                    };
                    st.value = if invalid {
                        theme.styles().text.error.color
                    } else {
                        theme.styles().text.primary.color
                    };
                    st
                });

            let boxed = container(iced::widget::stack![
                placeholder_layer,
                input
            ])
            .width(Length::Fill)
            .style(move |theme: &Theme| {
                let mut st = theme::container::buffer_text_input(theme);
                st.background =
                    Some(theme.styles().general.background.into());
                st.border = Border {
                    color: if focused {
                        iced::Color::WHITE
                    } else {
                        theme.styles().buffer.background_text_input
                    },
                    width: 1.5,
                    radius: 10.0.into(),
                };
                st
            });

            let input_el: Element<'a, Action> = decorate(boxed)
                .update(
                    move |state: &mut (bool, Option<std::time::Instant>),
                          inner: &mut Element<'a, Action>,
                          tree: &mut iced::advanced::widget::Tree,
                          event: &iced::Event,
                          layout: iced::advanced::Layout,
                          cursor: iced::mouse::Cursor,
                          renderer: &crate::widget::Renderer,
                          shell: &mut iced::advanced::Shell<'_, Action>,
                          viewport: &iced::Rectangle| {
                        inner.as_widget_mut().update(
                            tree, event, layout, cursor, renderer, shell,
                            viewport,
                        );
                        if let iced::Event::Mouse(
                            iced::mouse::Event::ButtonPressed {
                                button: iced::mouse::Button::Left,
                                ..
                            },
                        ) = event
                        {
                            let over = cursor.is_over(layout.bounds());
                            if over {
                                let now = std::time::Instant::now();
                                let is_double_click = state
                                    .1
                                    .is_some_and(|previous| {
                                        now.duration_since(previous)
                                            < std::time::Duration::from_millis(
                                                400,
                                            )
                                    });
                                state.1 = Some(now);
                                state.0 = true;
                                if is_double_click {
                                    state.1 = None;
                                    shell.publish(Action::AiEntrySelectAll {
                                        index,
                                        field,
                                    });
                                } else {
                                    shell.publish(Action::AiEntryFocused {
                                        index,
                                        field,
                                        focused: true,
                                    });
                                }
                            } else {
                                state.1 = None;
                                if state.0 {
                                    state.0 = false;
                                    shell.publish(Action::AiEntryFocused {
                                        index,
                                        field,
                                        focused: false,
                                    });
                                }
                            }
                        }
                    },
                )
                .draw(
                    |state: &(bool, Option<std::time::Instant>),
                     inner: &Element<'a, Action>,
                     tree: &iced::advanced::widget::Tree,
                     renderer: &mut crate::widget::Renderer,
                     theme: &Theme,
                     style: &iced::advanced::renderer::Style,
                     layout: iced::advanced::Layout,
                     cursor: iced::mouse::Cursor,
                     viewport: &iced::Rectangle| {
                        inner.as_widget().draw(
                            tree, renderer, theme, style, layout, cursor,
                            viewport,
                        );
                        if cursor.is_over(layout.bounds()) && !state.0 {
                            use iced::advanced::Renderer as _;
                            renderer.fill_quad(
                                iced::advanced::renderer::Quad {
                                    bounds: layout.bounds(),
                                    border: Border {
                                        color: iced::Color::WHITE,
                                        width: 1.5,
                                        radius: 10.0.into(),
                                    },
                                    ..Default::default()
                                },
                                iced::Color::TRANSPARENT,
                            );
                        }
                    },
                )
                .into();
            let index = index;
            let field = field;
            crate::widget::context_menu(
                crate::widget::context_menu::MouseButton::Right,
                crate::widget::context_menu::Anchor::Cursor,
                crate::widget::context_menu::ToggleBehavior::Close,
                Some(mouse::Interaction::Pointer),
                input_el,
                vec![AiInputMenuEntry::Paste, AiInputMenuEntry::Copy],
                move |entry, length| {
                    let (label, action) = match entry {
                        AiInputMenuEntry::Paste => (
                            dash::tr("Paste", "Pegar"),
                            Action::AiEntryPaste { index, field },
                        ),
                        AiInputMenuEntry::Copy => (
                            dash::tr("Copy", "Copiar"),
                            Action::AiEntryCopy { index, field },
                        ),
                    };
                    button(
                        text(label)
                            .font(font::PRIMARY.clone())
                            .size(status_font_size)
                            .style(theme::text::primary),
                    )
                    .width(length)
                    .padding(config.context_menu.padding.entry)
                    .on_press(action)
                    .into()
                },
            )
            .into()
        };

    let msg_title = dash::tr("Messages", "Mensajes");
    let msg_title_lower = msg_title.to_ascii_lowercase();
    for (n, v, a) in msg_items {
        let is_translate = matches!(a, PanelSetting::ToggleTranslate);
        let matches = query_lower.is_empty()
            || n.to_ascii_lowercase().contains(&query_lower)
            || msg_title_lower.contains(&query_lower)
            || (is_translate && api_query_matches);
        if !matches {
            continue;
        }
        if !out.is_empty() {
            out.push(Space::new().height(8).into());
        }
        if is_translate {
            let translate_value = v.unwrap_or_default();
            let mut translate_col = column![
                make_option_row(
                    n,
                    translate_value,
                    PanelSetting::ToggleTranslate,
                ),
                make_value_row(
                    dash::load_translate_behavior().label().to_string(),
                    PanelSetting::ToggleTranslateBehavior,
                ),
            ]
            .spacing(8)
            .align_x(panel_align)
            .width(Length::Fill);

            for (index, entry) in state.ai_entries.iter().enumerate() {
                let api_empty = entry.api_key.trim().is_empty();
                let model_empty = entry.model.trim().is_empty();
                let url_empty = entry.url.trim().is_empty();
                let any_filled = !api_empty || !model_empty || !url_empty;
                let incomplete =
                    any_filled && (api_empty || model_empty || url_empty);
                let failed =
                    entry.failed || dash::is_ai_entry_failed(index);
                let invalid = incomplete || failed;

                let api_row = row![
                    make_ai_input(
                        index,
                        AiField::ApiKey,
                        "API",
                        &entry.api_key,
                        state.ai_focused_input
                            == Some((index, AiField::ApiKey)),
                        invalid,
                    ),
                    make_plus_button(index),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                let model_row = row![
                    make_ai_input(
                        index,
                        AiField::Model,
                        "Model",
                        &entry.model,
                        state.ai_focused_input
                            == Some((index, AiField::Model)),
                        invalid,
                    ),
                    make_plus_button(index),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                let url_row = row![
                    make_ai_input(
                        index,
                        AiField::Url,
                        "URL",
                        &entry.url,
                        state.ai_focused_input
                            == Some((index, AiField::Url)),
                        invalid,
                    ),
                    make_plus_button(index),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);
                translate_col = translate_col.push(
                    column![api_row, model_row, url_row]
                        .spacing(6)
                        .width(Length::Fill)
                        .align_x(panel_align),
                );
            }

            out.push(
                container(translate_col)
                    .width(Length::Fixed(inner_max_w))
                    .padding(padding::vertical(8).horizontal(8))
                    .style(api_bubble_style)
                    .into(),
            );
        } else {
            out.push(make_bubble(n, v, a));
        }
    }

    let notif_title = dash::tr("Notifications", "Notificaciones");
    let notif_sub_items: [(&'static str, &'static str, PanelSetting); 3] = [
        (
            dash::tr("System", "Sistema"),
            dash::load_notificaciones_mode().label(),
            PanelSetting::ToggleServerMessages,
        ),
        (
            dash::tr("Private", "Privado"),
            if dash::load_dm_toast_enabled() { "On" } else { "Off" },
            PanelSetting::ToggleDmToast,
        ),
        (
            dash::tr("Mention", "Mención"),
            if dash::load_highlight_toast_enabled() { "On" } else { "Off" },
            PanelSetting::ToggleHighlightToast,
        ),
    ];
    let notif_matches = query_lower.is_empty()
        || notif_title.to_ascii_lowercase().contains(query_lower)
        || notif_sub_items
            .iter()
            .any(|(lbl, _, _)| lbl.to_ascii_lowercase().contains(query_lower));
    if notif_matches {
        if !out.is_empty() {
            out.push(Space::new().height(8).into());
        }
        let mut notif_col = column![
            container(
                text(notif_title)
                    .size(font_size)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .style(theme::text::primary)
                    .font(font::PRIMARY.clone()),
            )
            .width(Length::Shrink.max(max_text_w))
            .clip(true),
        ]
        .spacing(4)
        .align_x(panel_align);

        for (sub_lbl, sub_val, sub_act) in notif_sub_items {
            let sub_row = mouse_area(
                row![
                    text(sub_lbl)
                        .size(status_font_size)
                        .style(theme::text::secondary)
                        .font(font::PRIMARY.clone()),
                    text(sub_val)
                        .size(status_font_size)
                        .style(move |_: &Theme| iced::widget::text::Style {
                            color: Some(yellow),
                        })
                        .font(font::PRIMARY.clone()),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::PanelSetting(sub_act));
            notif_col = notif_col.push(sub_row);
        }

        let notif_bubble = container(notif_col)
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
        out.push(notif_bubble.into());
    }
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
            dash::tr("Emoji picker", "Selector de emojis"),
            Some(dash::load_emoji_picker_mode().label().into()),
            PanelSetting::CycleEmojiPickerMode,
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
            dash::tr("Add Server", "Agregar Servidor"),
            None,
            PanelSetting::OpenAddServers,
        ),
        (
            dash::tr("User Manual", "Manual de usuario"),
            None,
            PanelSetting::OpenUserManual,
        ),
    ];
    push_section(&mut out, dash::tr("Application", "Aplicación"), sys_items);

    let sb_title = dash::tr("Side bar", "Barra lateral");
    let sb_vis_lbl = if sidebar.hidden {
        dash::tr("Hide", "Oculta")
    } else {
        dash::tr("Show", "Visible")
    };
    let sb_pos_lbl = match config.sidebar.position {
        data::config::sidebar::Position::Left => dash::tr("Left", "Izquierda"),
        data::config::sidebar::Position::Bottom => dash::tr("Down", "Abajo"),
        data::config::sidebar::Position::Right => dash::tr("Right", "Derecha"),
        data::config::sidebar::Position::Top => dash::tr("Top", "Arriba"),
    };
    let sb_matches = query_lower.is_empty()
        || sb_title.to_ascii_lowercase().contains(query_lower)
        || sb_vis_lbl.to_ascii_lowercase().contains(query_lower)
        || sb_pos_lbl.to_ascii_lowercase().contains(query_lower);

    if sb_matches {
        if !out.is_empty() {
            out.push(Space::new().height(8).into());
        }
        let sb_vis_btn = mouse_area(
            text(sb_vis_lbl)
                .size(status_font_size)
                .style(move |_: &Theme| iced::widget::text::Style {
                    color: Some(yellow),
                })
                .font(font::PRIMARY.clone()),
        )
        .interaction(mouse::Interaction::Pointer)
        .on_press(Action::PanelSetting(PanelSetting::ToggleSidebarVisibility));

        let sb_pos_btn = mouse_area(
            text(sb_pos_lbl)
                .size(status_font_size)
                .style(move |_: &Theme| iced::widget::text::Style {
                    color: Some(yellow),
                })
                .font(font::PRIMARY.clone()),
        )
        .interaction(mouse::Interaction::Pointer)
        .on_press(Action::PanelSetting(PanelSetting::CycleSidebarOnlyPosition));

        let sb_col = column![
            container(
                text(sb_title)
                    .size(font_size)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .style(theme::text::primary)
                    .font(font::PRIMARY.clone()),
            )
            .width(Length::Shrink.max(max_text_w))
            .clip(true),
            sb_vis_btn,
            sb_pos_btn,
        ]
        .spacing(4)
        .align_x(panel_align);

        let sb_bubble = container(sb_col)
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
        out.push(sb_bubble.into());
    }

    out
}

fn build_add_server_rows<'a>(
    state: &'a State,
    clients: &'a data::client::Map,
    query_lower: &str,
    inner_max_w: f32,
    font_size: f32,
    status_font_size: f32,
    terminal: bool,
    line_skin: bool,
) -> Vec<Element<'a, Action>> {
    use crate::screen::dashboard::{self as dash, AddServerMsg};
    let form = &state.add_server_form;
    let yellow = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);
    let bubble_style = move |theme: &Theme| {
        if terminal {
            container::Style {
                border: Border {
                    color: dash::terminal_rule(),
                    width: 1.5,
                    radius: 0.0.into(),
                },
                ..Default::default()
            }
        } else if line_skin {
            let mut st = theme::container::buffer_text_input(theme);
            st.background = Some(theme.styles().general.background.into());
            st.border = Border {
                color: theme.styles().buffer.background_text_input,
                width: 1.5,
                radius: 10.0.into(),
            };
            st
        } else {
            theme::container::buffer_text_input(theme)
        }
    };
    let input_style =
        move |theme: &Theme, status: iced::widget::text_input::Status| {
            let active = matches!(
                status,
                iced::widget::text_input::Status::Hovered
                    | iced::widget::text_input::Status::Focused { .. }
            );
            let mut st = theme::text_input::primary(theme, status);
            st.background = theme.styles().general.background.into();
            st.border = if terminal {
                Border {
                    color: if active {
                        iced::Color::WHITE
                    } else {
                        dash::terminal_rule()
                    },
                    width: 1.5,
                    radius: 0.0.into(),
                }
            } else {
                Border {
                    color: if active {
                        iced::Color::WHITE
                    } else {
                        theme.styles().buffer.background_text_input
                    },
                    width: 1.5,
                    radius: 10.0.into(),
                }
            };
            st
        };
    let field_item = |id_key: &'static str, label: &'static str, val: &'a str, ph: &'static str, msg: fn(String) -> AddServerMsg| -> Element<'a, Action> {
        let inp = text_input(ph, val)
            .id(iced::widget::Id::new(id_key))
            .on_input(move |v| Action::AddServerMsg(msg(v)))
            .size(status_font_size)
            .font(font::PRIMARY.clone().into())
            .padding([6, 10])
            .align_x(Alignment::End)
            .width(Length::Fill)
            .style(input_style);
        let label_el = container(
            text(label)
                .size(font_size)
                .style(theme::text::primary)
                .font(font::PRIMARY.clone()),
        )
        .width(Length::Fill)
        .align_x(Alignment::Start);
        container(
            column![label_el, inp]
                .spacing(4)
                .width(Length::Fill)
                .align_x(Alignment::Start),
        )
        .width(Length::Fill)
        .padding(padding::vertical(6).horizontal(8))
        .align_x(Alignment::Start)
        .style(bubble_style)
        .into()
    };
    let toggle_item = |label: &'static str, on: bool, msg: AddServerMsg| -> Element<'a, Action> {
        let b = container(row![
            text(label)
                .size(font_size)
                .style(theme::text::primary)
                .font(font::PRIMARY.clone()),
            iced::widget::Space::new().width(Length::Fill),
            text(if on { "On" } else { "Off" })
                .size(status_font_size)
                .style(move |_: &Theme| iced::widget::text::Style {
                    color: Some(yellow),
                })
                .font(font::PRIMARY.clone()),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill))
        .width(Length::Fill)
        .padding(padding::vertical(6).horizontal(8))
        .align_x(Alignment::Start)
        .style(bubble_style);
        mouse_area(b)
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::AddServerMsg(msg))
            .into()
    };
    let lbl_name = dash::tr("Name", "Nombre");
    let lbl_addr = dash::tr("Address", "Dirección");
    let lbl_port = dash::tr("Port", "Puerto");
    let lbl_autoconnect = dash::tr("AutoConnect", "Autoconectar");
    let lbl_nick = dash::tr("Nick", "Apodo");
    let lbl_channel = dash::tr("Channel", "Sala");
    let lbl_delay = dash::tr("Delay", "Retraso");
    let lbl_onconnect = dash::tr("OnConnect", "Al conectar");
    let lbl_sasl_user = dash::tr("SASL Nick", "Usuario SASL");
    let lbl_sasl_pass = dash::tr("SASL Pass", "Contraseña SASL");
    let items: Vec<(&'static str, Element<'a, Action>)> = vec![
        (lbl_name, field_item("add_srv_name", lbl_name, &form.name, "", AddServerMsg::Name)),
        (lbl_addr, field_item("add_srv_addr", lbl_addr, &form.server, "", AddServerMsg::Server)),
        (lbl_port, field_item("add_srv_port", lbl_port, &form.port, "", AddServerMsg::Port)),
        (lbl_autoconnect, toggle_item(lbl_autoconnect, form.autoconnect, AddServerMsg::ToggleAutoconnect)),
        ("TLS", toggle_item("TLS", form.use_tls, AddServerMsg::ToggleTls)),
        ("WebSocket", toggle_item("WebSocket", form.websocket, AddServerMsg::ToggleWebsocket)),
        (lbl_nick, field_item("add_srv_nick", lbl_nick, &form.nickname, "", AddServerMsg::Nickname)),
        (lbl_channel, field_item("add_srv_chan", lbl_channel, &form.channels, "", AddServerMsg::Channels)),
        (lbl_delay, field_item("add_srv_delay", lbl_delay, &form.delay, "", AddServerMsg::Delay)),
        (lbl_onconnect, field_item("add_srv_onconn", lbl_onconnect, &form.post_command, "", AddServerMsg::PostCommand)),
        (lbl_sasl_user, field_item("add_srv_sasl_u", lbl_sasl_user, &form.sasl_user, "", AddServerMsg::SaslUser)),
        (lbl_sasl_pass, field_item("add_srv_sasl_p", lbl_sasl_pass, &form.sasl_pass, "", AddServerMsg::SaslPass)),
    ];
    let target_name = form.name.trim();
    let is_already_connected = !target_name.is_empty()
        && clients.servers().any(|s| {
            s.name.as_ref() == target_name
                && matches!(clients.status(s), data::client::Status::Connected)
        });
    let btn_label = if is_already_connected {
        dash::tr("Save", "Guardar")
    } else {
        dash::tr("Connect", "Conectar")
    };
    let mk_submit_btn = || -> Element<'a, Action> {
        let submit_bubble = container(
            text(btn_label)
                .size(font_size)
                .font(font::PRIMARY.clone())
                .style(theme::text::primary),
        )
        .width(Length::Fixed(inner_max_w))
        .padding(padding::vertical(6).horizontal(8))
        .align_x(Alignment::Center)
        .style(bubble_style);
        mouse_area(submit_bubble)
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::AddServerMsg(AddServerMsg::Submit))
            .into()
    };

    let presets = dash::load_preset_servers();
    let mut preset_rows: Vec<Element<'a, Action>> = Vec::new();
    for (idx, preset) in presets.into_iter().enumerate() {
        let row_el = container(
            text(preset.name)
                .size(font_size)
                .font(font::PRIMARY.clone())
                .style(theme::text::primary),
        )
        .width(Length::Fill)
        .padding(padding::vertical(3).horizontal(4))
        .align_x(Alignment::End);
        preset_rows.push(
            mouse_area(row_el)
                .interaction(mouse::Interaction::Pointer)
                .on_press(Action::SelectPresetServer(idx))
                .into(),
        );
    }
    let has_presets = !preset_rows.is_empty();
    let presets_bubble = container(
        Column::from_vec(preset_rows)
            .spacing(2)
            .width(Length::Fill)
            .align_x(Alignment::End),
    )
    .width(Length::Fixed(inner_max_w))
    .padding(padding::vertical(6).horizontal(8))
    .align_x(Alignment::End)
    .style(bubble_style);

    let mut out: Vec<Element<'a, Action>> = vec![
        Space::new().height(8).into(),
        mk_submit_btn(),
        Space::new().height(8).into(),
    ];
    if has_presets {
        out.push(presets_bubble.into());
        out.push(Space::new().height(8).into());
    }
    for (lbl, el) in items {
        if query_lower.is_empty() || lbl.to_ascii_lowercase().contains(query_lower) {
            out.push(Space::new().height(8).into());
            out.push(el);
        }
    }
    out.push(Space::new().height(8).into());
    out
}

pub fn sidebar_buttons_reserved_height() -> f32 {
    WINDOW_CONTROLS_TOP_PADDING * 2.0 + WINDOW_CONTROL_SIZE
}

pub fn window_controls_top_padding() -> f32 {
    WINDOW_CONTROLS_TOP_PADDING
}

pub fn window_controls_bubble_height(config: &Config) -> f32 {
    panel_search_box_height(config).max(WINDOW_CONTROL_SIZE)
}

pub fn window_controls_overlay_height(config: &Config) -> f32 {
    WINDOW_CONTROLS_TOP_PADDING + window_controls_bubble_height(config)
}

fn window_controls_bubble_style(
    theme: &Theme,
    line_skin: bool,
) -> container::Style {
    if line_skin {
        container::Style {
            background: None,
            border: Border {
                radius: 10.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        }
    } else {
        let mut style = theme::container::buffer_text_input(theme);
        style.background =
            Some(theme.styles().buffer.background_text_input.into());
        style
    }
}

pub fn window_controls_bubble<'a>(
    sidebar: &'a Sidebar,
    config: &'a Config,
    is_empty_header: bool,
) -> Element<'a, Action> {
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let (spacing, horizontal_padding) = if is_empty_header {
        (2.0, 2.0)
    } else {
        (6.0, 6.0)
    };
    let raw_header: Element<'a, Action> = container(
        build_window_header_row(
            sidebar,
            is_empty_header,
            line_skin,
            spacing,
        ),
    )
    .width(Length::Fill)
    .height(Length::Fixed(window_controls_bubble_height(config)))
    .padding(padding::horizontal(horizontal_padding))
    .align_y(Alignment::Center)
    .style(move |theme: &Theme| {
        window_controls_bubble_style(theme, line_skin)
    })
    .into();
    apply_buttons_visibility(
        raw_header,
        crate::screen::dashboard::load_graphical_buttons_mode(),
    )
}

fn build_window_header_row<'a>(
    sidebar: &'a Sidebar,
    is_empty_header: bool,
    line_skin: bool,
    spacing: f32,
) -> Element<'a, Action> {
    let circle_btn = |icon: WindowControlIcon,
                      color: Color,
                      icon_size: f32,
                      action: Action|
     -> Element<'a, Action> {
        button(
            container(window_control_icon(icon, color, icon_size))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(WINDOW_CONTROL_SIZE))
        .height(Length::Fixed(WINDOW_CONTROL_SIZE))
        .padding(0)
        .style(move |_theme: &Theme, status| {
            let highlighted = matches!(
                status,
                button::Status::Hovered | button::Status::Pressed
            );
            button::Style {
                background: Some(Color::TRANSPARENT.into()),
                text_color: WINDOW_TEXT_PRIMARY,
                border: Border {
                    radius: (WINDOW_CONTROL_SIZE / 2.0).into(),
                    width: 1.0,
                    color: if highlighted {
                        Color::WHITE
                    } else {
                        WINDOW_BORDER_SUBTLE
                    },
                },
                ..Default::default()
            }
        })
        .on_press(action)
        .into()
    };

    let drag_area = mouse_area(
        Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(WINDOW_CONTROL_SIZE)),
    )
    .interaction(mouse::Interaction::AllScroll)
    .on_press(Action::DragWindow);

    let make_hold_btn =
        |button_el: Element<'a, Action>,
         short_action: Action|
         -> Element<'a, Action> {
            decorate(button_el)
                .update(
                    move |pressed_at: &mut Option<(
                        std::time::Instant,
                        iced::Point,
                    )>,
                     inner: &mut Element<'a, Action>,
                     tree: &mut iced::advanced::widget::Tree,
                     event: &iced::Event,
                     layout: iced::advanced::Layout,
                     cursor: mouse::Cursor,
                     renderer: &crate::widget::Renderer,
                     shell: &mut iced::advanced::Shell<'_, Action>,
                     viewport: &iced::Rectangle| {
                        const HOLD_DURATION: std::time::Duration =
                            std::time::Duration::from_millis(450);
                        const DRAG_DISTANCE: f32 = 4.0;

                        match event {
                            iced::Event::Mouse(
                                mouse::Event::ButtonPressed {
                                    button: mouse::Button::Left,
                                    ..
                                },
                            ) if cursor.is_over(layout.bounds()) => {
                                if let Some(position) = cursor.position() {
                                    *pressed_at = Some((
                                        std::time::Instant::now(),
                                        position,
                                    ));
                                    shell.publish(Action::MinimizeHoldStart);
                                }
                                shell.capture_event();
                                return;
                            }
                            iced::Event::Mouse(
                                mouse::Event::CursorMoved { position },
                            ) => {
                                if let Some((_, start)) = *pressed_at {
                                    let dx = position.x - start.x;
                                    let dy = position.y - start.y;
                                    if dx * dx + dy * dy
                                        >= DRAG_DISTANCE * DRAG_DISTANCE
                                    {
                                        *pressed_at = None;
                                        shell.publish(
                                            Action::MinimizeHoldCancel,
                                        );
                                        shell.publish(Action::DragWindow);
                                        shell.capture_event();
                                        return;
                                    }
                                }
                            }
                            iced::Event::Mouse(
                                mouse::Event::ButtonReleased(
                                    mouse::Button::Left,
                                ),
                            ) => {
                                if let Some((pressed, _)) = pressed_at.take()
                                {
                                    if pressed.elapsed() < HOLD_DURATION {
                                        shell.publish(
                                            Action::MinimizeHoldCancel,
                                        );
                                        if cursor.is_over(layout.bounds()) {
                                            shell.publish(
                                                short_action.clone(),
                                            );
                                        }
                                    }
                                    shell.capture_event();
                                    return;
                                }
                            }
                            _ => {}
                        }

                        inner.as_widget_mut().update(
                            tree, event, layout, cursor, renderer, shell,
                            viewport,
                        );
                    },
                )
                .into()
        };

    let fixed_control = |el: Element<'a, Action>| -> Element<'a, Action> {
        container(el)
            .width(Length::Fixed(WINDOW_CONTROL_SIZE))
            .height(Length::Fixed(WINDOW_CONTROL_SIZE))
            .into()
    };

    let max_icon = if sidebar.is_fullscreen || sidebar.is_maximized {
        WindowControlIcon::Restore
    } else {
        WindowControlIcon::Maximize
    };
    let max_btn_base = circle_btn(
        max_icon,
        WINDOW_TEXT_SECONDARY,
        18.0,
        Action::MaximizeWindow,
    );
    let max_btn_with_hold =
        make_hold_btn(max_btn_base, Action::MaximizeWindow);
    let max_btn_inner: Element<'a, Action> = if sidebar.is_fullscreen {
        max_btn_with_hold
    } else {
        mouse_area(max_btn_with_hold)
            .on_right_press(Action::ToggleFullscreenWindow)
            .into()
    };
    let max_btn = fixed_control(max_btn_inner);
    let minimize_btn = || {
        fixed_control(make_hold_btn(
            circle_btn(
                WindowControlIcon::Minimize,
                WINDOW_TEXT_SECONDARY,
                20.0,
                Action::MinimizeWindow,
            ),
            Action::MinimizeWindow,
        ))
    };
    let close_btn = || {
        fixed_control(circle_btn(
            WindowControlIcon::Close,
            WINDOW_TEXT_PRIMARY,
            20.0,
            Action::CloseWindow,
        ))
    };

    let lang_label = match crate::screen::dashboard::load_app_lang() {
        crate::screen::dashboard::AppLang::Es => "ES",
        crate::screen::dashboard::AppLang::En => "EN",
    };
    let lang_btn: Element<'a, Action> = button(
        container(
            text(lang_label)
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
    .width(32)
    .height(32)
    .padding(0)
    .style(move |theme: &Theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let mut bg = theme.styles().general.background;
        if hovered && !line_skin {
            bg.a = 0.85;
        }
        button::Style {
            background: if line_skin {
                None
            } else {
                Some(bg.into())
            },
            text_color: theme.styles().text.primary.color,
            border: Border {
                radius: 16.0.into(),
                width: if hovered { 1.5 } else { 0.0 },
                color: if hovered {
                    iced::Color::WHITE
                } else {
                    iced::Color::TRANSPARENT
                },
            },
            ..Default::default()
        }
    })
    .on_press(Action::ToggleAppLang)
    .into();

    let buttons_side = crate::screen::dashboard::load_buttons_side();
    let header_row = if is_empty_header {
        match buttons_side {
            crate::screen::dashboard::ButtonsSide::Right => row![
                lang_btn,
                drag_area,
                minimize_btn(),
                max_btn,
                close_btn(),
            ],
            crate::screen::dashboard::ButtonsSide::Left => row![
                close_btn(),
                max_btn,
                minimize_btn(),
                drag_area,
                lang_btn,
            ],
        }
    } else {
        match buttons_side {
            crate::screen::dashboard::ButtonsSide::Right => row![
                drag_area,
                minimize_btn(),
                max_btn,
                close_btn(),
            ],
            crate::screen::dashboard::ButtonsSide::Left => row![
                close_btn(),
                max_btn,
                minimize_btn(),
                drag_area,
            ],
        }
    }
    .spacing(spacing)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    header_row.into()
}

fn apply_buttons_visibility<'a>(
    raw_header: Element<'a, Action>,
    graphical_buttons_mode: crate::screen::dashboard::ZoneMode,
) -> Element<'a, Action> {
    match graphical_buttons_mode {
        crate::screen::dashboard::ZoneMode::Off => container(
            Space::new().width(Length::Fill).height(Length::Fixed(0.0)),
        )
        .width(Length::Fill)
        .height(Length::Fixed(0.0))
        .into(),
        crate::screen::dashboard::ZoneMode::Auto => decorate(raw_header)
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
                    match event {
                        iced::Event::Mouse(
                            iced::mouse::Event::CursorMoved { .. },
                        ) => {
                            let now_over = cursor.is_over(layout.bounds());
                            if *hovered != now_over {
                                *hovered = now_over;
                                set_window_controls_hovered(now_over);
                                shell.publish(
                                    Action::WindowControlsHovered(now_over),
                                );
                                shell.request_redraw();
                            }
                        }
                        iced::Event::Mouse(
                            iced::mouse::Event::CursorLeft,
                        ) => {
                            if *hovered {
                                *hovered = false;
                                set_window_controls_hovered(false);
                                shell.publish(
                                    Action::WindowControlsHovered(false),
                                );
                                shell.request_redraw();
                            }
                        }
                        _ => {}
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
            .into(),
        crate::screen::dashboard::ZoneMode::On => raw_header,
    }
}

pub fn window_controls_header<'a>(
    sidebar: &'a Sidebar,
) -> Element<'a, Action> {
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let raw_header: Element<'a, Action> = container(
        build_window_header_row(sidebar, false, line_skin, 4.0),
    )
    .width(Length::Fill)
    .height(Length::Fixed(WINDOW_CONTROL_SIZE))
    .padding(padding::horizontal(4))
    .align_y(Alignment::Center)
    .style(move |theme: &Theme| window_controls_bubble_style(theme, line_skin))
    .into();
    apply_buttons_visibility(
        raw_header,
        crate::screen::dashboard::load_graphical_buttons_mode(),
    )
}

pub fn view<'a>(
    state: &'a State,
    force_header_only: bool,
    header_in_sidebar: bool,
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
    let base_width = base_panel_width(config);
    let width = sidebar.effective_right_panel_width(config);
    let panel_scale = (width / base_width).clamp(1.0, 1.5);
    let scale_t = (panel_scale - 1.0) / 0.5;
    let is_empty_header = matches!(context, ActiveContext::Empty);
    let buttons_side = crate::screen::dashboard::load_buttons_side();
    let graphical_buttons_mode =
        crate::screen::dashboard::load_graphical_buttons_mode();

    let header_height =
        panel_search_box_height(config).max(WINDOW_CONTROL_SIZE);
    let raw_header: Element<'a, Action> = container(
        build_window_header_row(
            sidebar,
            is_empty_header,
            line_skin,
            10.0,
        ),
    )
    .width(Length::Fill)
    .height(Length::Fixed(header_height))
    .padding(padding::horizontal(10))
    .align_y(Alignment::Center)
    .style(move |theme: &Theme| {
        window_controls_bubble_style(theme, line_skin)
    })
    .into();

    let header_box: Element<'a, Action> =
        apply_buttons_visibility(raw_header, graphical_buttons_mode);

    let buttons_off = matches!(
        graphical_buttons_mode,
        crate::screen::dashboard::ZoneMode
::Off
    );
    let panel_mode = state.mode;
    let opened_by_wheel = state.opened_by_wheel;
    if force_header_only {
        if buttons_off || header_in_sidebar {
            return Space::new().width(0).height(0).into();
        }
        let (h_align, pad) = match buttons_side {
            crate::screen::dashboard::ButtonsSide::Right => (
                Alignment::End,
                padding::top(WINDOW_CONTROLS_TOP_PADDING)
                    .bottom(0)
                    .left(8)
                    .right(8),
            ),
            crate::screen::dashboard::ButtonsSide::Left => (
                Alignment::Start,
                padding::top(WINDOW_CONTROLS_TOP_PADDING)
                    .bottom(0)
                    .left(8)
                    .right(8),
            ),
        };
        let header_width = sidebar.effective_right_panel_width(config);
        return container(
            container(header_box)
                .width(Length::Fixed(header_width))
                .height(Length::Shrink)
                .padding(pad),
        )
        .width(Length::Fill)
        .height(Length::Shrink)
        .align_x(h_align)
        .into();
    }
    if panel_mode == Mode::Hidden {
        return Space::new().width(0).height(0).into();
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

                        let nick_align =
                            match crate::screen::dashboard::load_panel_side() {
                                crate::screen::dashboard::ButtonsSide::Left => {
                                    Alignment::Start
                                }
                                crate::screen::dashboard::ButtonsSide::Right => {
                                    Alignment::End
                                }
                            };
                        let styled_box = container(
                            container(nick_el)
                                .width(Length::Fill)
                                .align_x(nick_align)
                                .clip(true),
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
                                        width: 1.5,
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
                        context_menu::user_selectable(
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
                    Edit,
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
                let srv_for_edit = srv.clone();
                let srv_for_disc = srv.clone();
                let srv_for_list = srv.clone();
                let srv_for_clear = srv_upstream.clone();
                let srv_for_remove = srv.clone();

                let srv_entries = if is_disconnected {
                    vec![
                        BufferEntryMenu::Connect,
                        BufferEntryMenu::Edit,
                        BufferEntryMenu::Clear,
                        BufferEntryMenu::Close,
                    ]
                } else {
                    vec![
                        BufferEntryMenu::Connect,
                        BufferEntryMenu::Edit,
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
                                BufferEntryMenu::Edit => (
                                    crate::screen::dashboard::tr(
                                        "Edit",
                                        "Editar",
                                    ),
                                    Action::EditServer(srv_for_edit.clone()),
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
                            | BufferEntryMenu::Edit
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
            sidebar,
            &query_lower,
            (width - 16.0).max(60.0),
            font_size,
            status_font_size,
            terminal,
            line_skin,
            config,
        ),
        Mode::AddServer => build_add_server_rows(
            state,
            clients,
            &query_lower,
            (width - 16.0).max(60.0),
            font_size,
            status_font_size,
            terminal,
            line_skin || matches!(context, ActiveContext::Empty),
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
            let scrollbar_reserve = nicklist_config
                .scrollbar
                .width
                .max(nicklist_config.scrollbar.scroller_width)
                as f32
                + 4.0;
            let available_base_width =
                (base_width - 16.0 - scrollbar_reserve).max(1.0);
            let available_max_width =
                (base_width * 1.5 - 16.0 - scrollbar_reserve).max(1.0);

            let (
                emoji_columns,
                emoji_button_width,
                emoji_button_height,
                emoji_text_size,
                emoji_padding_bottom,
            ) = if use_emoticons {
                const MAX_WIDTH: f32 = 68.0;
                const MAX_HEIGHT: f32 = 40.0;
                const SPACING: f32 = 4.0;
                const COLUMNS: f32 = 3.0;

                let min_width = ((available_base_width
                    - (COLUMNS - 1.0) * SPACING)
                    / COLUMNS)
                    .max(1.0);
                let max_width = ((available_max_width
                    - (COLUMNS - 1.0) * SPACING)
                    / COLUMNS)
                    .clamp(1.0, MAX_WIDTH);
                let min_width = min_width.min(max_width);
                let button_width =
                    min_width + (max_width - min_width) * scale_t;
                let scale = button_width / MAX_WIDTH;

                (
                    3,
                    button_width,
                    MAX_HEIGHT * scale,
                    font_size * scale,
                    0.0,
                )
            } else {
                const MAX_SIZE: f32 = 50.0;
                const MAX_TEXT_SIZE: f32 = 38.0;
                const SPACING: f32 = 4.0;
                const COLUMNS: f32 = 4.0;

                let min_size = ((available_base_width
                    - (COLUMNS - 1.0) * SPACING)
                    / COLUMNS)
                    .max(1.0);
                let max_size = ((available_max_width
                    - (COLUMNS - 1.0) * SPACING)
                    / COLUMNS)
                    .clamp(1.0, MAX_SIZE);
                let min_size = min_size.min(max_size);
                let button_size =
                    min_size + (max_size - min_size) * scale_t;
                let scale = button_size / MAX_SIZE;

                (
                    4,
                    button_size,
                    button_size,
                    MAX_TEXT_SIZE * scale,
                    4.0 * scale,
                )
            };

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
                .chunks(emoji_columns)
                .map(|chunk| {
                    row(chunk.iter().map(|(s, raw_key)| {
                        let emoji_str = s.clone();
                        let emoji_remove = raw_key.clone();

                        let item_text = if use_emoticons {
                            text(s.clone())
                                .line_height(LineHeight::Relative(1.0))
                                .size(emoji_text_size)
                                .font(font::PRIMARY.clone())
                        } else {
                            text(s.clone())
                                .line_height(LineHeight::Relative(1.0))
                                .size(emoji_text_size)
                        };

                        let cell = container(item_text)
                            .width(Length::Fixed(emoji_button_width))
                            .height(Length::Fixed(emoji_button_height))
                            .padding(padding::bottom(emoji_padding_bottom))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center);

                        let mut area = mouse_area(cell)
                            .interaction(mouse::Interaction::Pointer)
                            .on_press(Action::InsertEmoji(emoji_str))
                            .on_right_press(Action::PinEmojiPicker);
                        if in_recent {
                            area = area.on_middle_press(
                                Action::RemoveRecentEmoji(emoji_remove),
                            );
                        }
                        let area: Element<'a, Action> = area.into();

                        if is_emoji_pinned {
                            decorate(area)
                                .draw(
                                    |_: &(),
                                     inner: &Element<'a, Action>,
                                     tree: &iced::advanced::widget::Tree,
                                     renderer: &mut crate::widget::Renderer,
                                     theme: &Theme,
                                     style: &iced::advanced::renderer::Style,
                                     layout: iced::advanced::Layout,
                                     cursor: mouse::Cursor,
                                     viewport: &iced::Rectangle| {
                                        inner.as_widget().draw(
                                            tree, renderer, theme, style,
                                            layout, cursor, viewport,
                                        );
                                        if cursor.is_over(layout.bounds()) {
                                            use iced::advanced::Renderer as _;
                                            renderer.fill_quad(
                                                iced::advanced::renderer::Quad {
                                                    bounds: layout.bounds(),
                                                    border: Border {
                                                        color: iced::Color::from_rgb8(
                                                            0xa6, 0x8c, 0x44,
                                                        ),
                                                        width: 1.0,
                                                        radius: 10.0.into(),
                                                    },
                                                    ..Default::default()
                                                },
                                                iced::Color::TRANSPARENT,
                                            );
                                        }
                                    },
                                )
                                .into()
                        } else {
                            area
                        }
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
    .id(if is_config_mode {
        iced::widget::Id::new("right_panel_config_scroll")
    } else {
        state.scroll_id.clone()
    })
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

    let list_scroll = sensor(list_scroll).on_resize(|size| {
        Action::UserListViewportResized(size.height)
    });

    let use_emoticons_cat = crate::screen::dashboard::emoticons_enabled();

    let maybe_emoji_categories: Option<Element<'a, Action>> = (is_emojis_mode
        && query_lower.is_empty())
    .then(|| {
        let available_base_width = (base_width - 16.0).max(1.0);
        let available_max_width = (base_width * 1.5 - 16.0).max(1.0);
        let (
            category_button_width,
            category_button_height,
            category_text_size,
            category_padding_bottom,
        ) = if use_emoticons_cat {
            const MAX_WIDTH: f32 = 50.0;
            const MAX_HEIGHT: f32 = 36.0;
            const SPACING: f32 = 4.0;
            const COLUMNS: f32 = 4.0;

            let min_width = ((available_base_width
                - (COLUMNS - 1.0) * SPACING)
                / COLUMNS)
                .max(1.0);
            let max_width = ((available_max_width
                - (COLUMNS - 1.0) * SPACING)
                / COLUMNS)
                .clamp(1.0, MAX_WIDTH);
            let min_width = min_width.min(max_width);
            let width = min_width + (max_width - min_width) * scale_t;
            let scale = width / MAX_WIDTH;

            (width, MAX_HEIGHT * scale, font_size * scale, 0.0)
        } else {
            const MAX_SIZE: f32 = 50.0;
            const MAX_TEXT_SIZE: f32 = 38.0;
            const SPACING: f32 = 4.0;
            const COLUMNS: f32 = 4.0;

            let min_size = ((available_base_width
                - (COLUMNS - 1.0) * SPACING)
                / COLUMNS)
                .max(1.0);
            let max_size = ((available_max_width
                - (COLUMNS - 1.0) * SPACING)
                / COLUMNS)
                .clamp(1.0, MAX_SIZE);
            let min_size = min_size.min(max_size);
            let size = min_size + (max_size - min_size) * scale_t;
            let scale = size / MAX_SIZE;

            (size, size, MAX_TEXT_SIZE * scale, 4.0 * scale)
        };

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
                            .size(category_text_size)
                            .font(font::PRIMARY.clone())
                    } else {
                        text(cat_label)
                            .line_height(LineHeight::Relative(1.0))
                            .size(category_text_size)
                    };
                    let cat_cell = container(cat_text)
                        .width(Length::Fixed(category_button_width))
                        .height(Length::Fixed(category_button_height))
                        .padding(padding::bottom(category_padding_bottom))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_theme: &Theme| container::Style {
                            border: if is_selected {
                                Border {
                                    color: iced::Color::from_rgb8(
                                        0xa6, 0x8c, 0x44,
                                    ),
                                    width: 1.0,
                                    radius: if terminal {
                                        0.0.into()
                                    } else {
                                        10.0.into()
                                    },
                                }
                            } else {
                                Border {
                                    width: 0.0,
                                    color: iced::Color::TRANSPARENT,
                                    ..Default::default()
                                }
                            },
                            ..Default::default()
                        });
                    mouse_area(cat_cell)
                        .interaction(mouse::Interaction::Pointer)
                        .on_press(Action::SelectEmojiCategory(cat))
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
                .padding(padding::vertical(8).horizontal(8))
                .align_x(Alignment::Center),
            ]
            .width(Length::Fill)
            .spacing(0)
            .into()
        } else {
            container(column(cat_rows).spacing(4).align_x(Alignment::Center))
                .width(Length::Fill)
                .padding(padding::vertical(6).horizontal(8))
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

                    if shell.is_event_captured() {
                        return;
                    }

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
    let is_empty_ctx = matches!(context, ActiveContext::Empty);
    let empty_hide_list_bubble =
        is_empty_ctx && state.mode == Mode::BuffersList && clients.is_empty();
    let list_bubble: Element<'a, Action> = if empty_hide_list_bubble {
        Space::new().width(0).height(0).into()
    } else {
        container(list_scroll)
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
                } else if line_skin || is_empty_ctx {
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

    let search_icon_el: Element<'a, Action> = if state.search.is_empty() {
        Space::new().width(0).height(0).into()
    } else {
        button(
            container(
                text("←")
                    .size(13)
                    .line_height(LineHeight::Relative(1.0))
                    .style(theme::text::primary),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
        )
        .width(22)
        .height(22)
        .padding(0)
        .style(move |theme: &Theme, status| {
            let hovered = matches!(status, button::Status::Hovered);
            button::Style {
                background: Some(theme.styles().general.background.into()),
                text_color: theme.styles().text.primary.color,
                border: Border {
                    radius: 11.0.into(),
                    width: 1.5,
                    color: if hovered {
                        iced::Color::from_rgb8(0xa6, 0x8c, 0x44)
                    } else {
                        theme.styles().buffer.background_text_input
                    },
                },
                ..Default::default()
            }
        })
        .on_press(Action::SearchChanged(String::new()))
        .into()
    };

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
            .height(Length::Fixed(panel_search_box_height(config)))
            .padding(padding::top(4).bottom(4).left(8).right(8))
            .align_y(Alignment::Center)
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
        move |drag_start_y: &mut Option<f32>,
              inner: &mut Element<'a, Action>,
              tree: &mut iced::advanced::widget::Tree,
              event: &iced::Event,
              layout: iced::advanced::Layout,
              cursor: iced::mouse::Cursor,
              renderer: &crate::widget::Renderer,
              shell: &mut iced::advanced::Shell<'_, Action>,
              viewport: &iced::Rectangle| {
            match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed {
                    button: iced::mouse::Button::Left,
                    ..
                }) => {
                    if cursor.is_over(layout.bounds()) {
                        *drag_start_y = cursor.position().map(|p| p.y);
                        shell.publish(Action::FocusSearch);
                    } else if search_focused {
                        shell.publish(Action::BlurSearch);
                    }
                }
                iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                    position,
                }) => {
                    if let Some(start_y) = *drag_start_y
                        && position.y - start_y >= 28.0
                    {
                        *drag_start_y = None;
                        shell.publish(Action::SearchChanged(String::new()));
                    }
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => {
                    *drag_start_y = None;
                }
                iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                    delta,
                }) => {
                    let dy = match *delta {
                        mouse::ScrollDelta::Lines { y, .. }
                        | mouse::ScrollDelta::Pixels { y, .. } => y,
                    };
                    if dy < 0.0 && cursor.is_over(layout.bounds()) {
                        shell.publish(Action::SearchChanged(String::new()));
                    }
                }
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key:
                        iced::keyboard::Key::Named(
                            iced::keyboard::key::Named::ArrowDown,
                        ),
                    ..
                }) if search_focused || cursor.is_over(layout.bounds()) => {
                    shell.publish(Action::SearchChanged(String::new()));
                }
                _ => {}
            }
            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        },
    );


    let edge_on_right = matches!(
        crate::screen::dashboard::load_panel_side(),
        crate::screen::dashboard::ButtonsSide::Left
    );
    let with_resize_handle = move |panel: Element<'a, Action>| {
        let handle = panel_resize_handle(
            width,
            base_width,
            edge_on_right,
            Action::ResizeRightPanel,
        );
        let handle_layer = container(handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(if edge_on_right {
                Alignment::End
            } else {
                Alignment::Start
            });
        Element::from(iced::widget::stack![panel, handle_layer])
    };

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
        ) && !(matches!(&context, ActiveContext::Empty)
            && state.mode == Mode::BuffersList)
        {
            terminal_col = terminal_col.push(search_box);
        }

        return with_resize_handle(
            container(terminal_col)
                .width(Length::Fixed(width))
                .height(Length::Fill)
                .into(),
        );
    }

    let middle_bubbles = column![list_bubble]
        .extend(maybe_emoji_categories)
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill);

    let hide_search_box = matches!(&context, ActiveContext::Empty)
        && state.mode == Mode::BuffersList;
    let mut panel_col = column![middle_bubbles];
    if state.mode != Mode::AddServer && !hide_search_box {
        panel_col = panel_col.push(search_box);
    }

    let header_reserved_on_panel = !header_in_sidebar
        && !buttons_off
        && !matches!(context, ActiveContext::ConfigEditor)
        && buttons_side == crate::screen::dashboard::load_panel_side();
    let panel_top_padding = if matches!(context, ActiveContext::ConfigEditor) {
        0.0
    } else if header_reserved_on_panel && window_controls_visible() {
        window_controls_overlay_height(config) + 8.0
    } else {
        8.0
    };

    let panel: Element<'a, Action> = decorate(
        container(
            panel_col
                .spacing(8)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fixed(width))
        .height(Length::Fill)
        .padding(
            padding::top(panel_top_padding)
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
            let hide_on_outside_click =
                matches!(&context, ActiveContext::Empty)
                    && panel_mode != Mode::AddServer;
            if (panel_mode == Mode::Emojis
                || opened_by_wheel
                || hide_on_outside_click)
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
                let outside = if hide_on_outside_click {
                    !bounds.contains(pos)
                } else {
                    !bounds.contains(pos) && !in_emoji_button_zone
                };
                if outside {
                    shell.publish(Action::ClickedOutside);
                }
            }

            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        },
    )
    .into();

    with_resize_handle(panel)
}
