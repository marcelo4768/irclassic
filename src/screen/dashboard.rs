use std::collections::VecDeque;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{convert, slice};

use self::command_bar::CommandBar;
use self::modal::{reaction as reaction_modal, redaction as redaction_modal};
use self::pane::Pane;
use self::sidebar::Sidebar;
use self::theme_editor::ThemeEditor;
use crate::buffer::context_menu::ChannelsContext;
use crate::buffer::{self, Buffer, FocusDirection};
use crate::notification::{self, Notifications, toast};
use crate::widget::{
    Column, Element, Row, context_menu, selectable_text, shortcut,
};
use crate::window::Window;
use crate::{
    Theme, event, filehost, font, open_url, platform_specific, theme, window,
};
use data::buffer::{
    BufferContextSnapshot, BuffersContext, BuffersContextSnapshot,
};
use data::client::{self, ClientsContext};
use data::config::buffer::{ScrollPosition, UsernameFormat};
use data::dashboard::{self, BufferAction};
use data::environment::{RELEASE_WEBSITE, WIKI_WEBSITE};
use data::history::filter::FilterChain;
use data::history::{self, model, storage};
use data::isupport::{self};
use data::message::source::Status;
use data::rate_limit::TokenPriority;
use data::target::{self, Target};
use data::{
    Config, Image, Notification, Server, User, Version, cache, command, config,
    environment, file_transfer, message, preview, server, server_icon, stream,
};
use hashbrown::{HashMap, HashSet, hash_map};
use iced::widget::pane_grid::{self, PaneGrid};
use iced::widget::{center, column, container, row, stack, text, text_input};
use iced::{Length, Size, Task, Vector, clipboard, padding};
use jiff::Timestamp;

mod command_bar;
pub mod modal;
pub mod pane;
pub mod sidebar;
mod theme_editor;

const FOCUS_HISTORY_LEN: usize = 8;
const SAVE_AFTER: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub struct AddServerForm {
    pub editing_original_name: Option<String>,
    pub name: String,
    pub autoconnect: bool,
    pub server: String,
    pub port: String,
    pub use_tls: bool,
    pub websocket: bool,
    pub sasl_user: String,
    pub sasl_pass: String,
    pub nickname: String,
    pub delay: String,
    pub channels: String,
    pub post_command: String,
    pub error: Option<String>,
    pub field_ids: [iced::widget::Id; 9],
    pub focused_field: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WallpaperMode {
    None,
    Image(PathBuf, bool),
    Color(String, bool),
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperTab {
    Off,
    Color,
    Image,
}

impl WallpaperTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Color => "Color",
            Self::Image => "Imagen",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Color,
            Self::Color => Self::Image,
            Self::Image => Self::Off,
        }
    }
}

pub fn load_chat_border_line() -> bool {
    let path = mode_data_file("chat_border_line.txt");
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim() == "1")
}

fn save_chat_border_line(enabled: bool) {
    let path = mode_data_file("chat_border_line.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if enabled { "1" } else { "0" });
}

pub fn load_wallpaper_tab_label() -> &'static str {
    match load_wallpaper_mode() {
        WallpaperMode::Image(_, _) => "Imagen",
        WallpaperMode::Color(_, _) => "Color",
        _ => "Off",
    }
}

pub fn load_active_theme_label() -> &'static str {
    let (bg, bubble, accent) = load_custom_theme_hexes();
    match (
        bg.trim().to_ascii_lowercase().as_str(),
        bubble.trim().to_ascii_lowercase().as_str(),
        accent.trim().to_ascii_lowercase().as_str(),
    ) {
        ("#000000", "#000000", "#ffffff") => "Terminal Console",
        ("#1b1a1d", "#27252a", "#a68c44") => "Default Gold",
        ("#191e26", "#252d39", "#88c0d0") => "Nordic Ice",
        ("#131c19", "#1e2c27", "#52d19c") => "Emerald Night",
        ("#1d161c", "#2b2029", "#f28fb2") => "Sakura Dark",
        ("#171615", "#242220", "#f0a854") => "Amber Charcoal",
        ("#161421", "#232033", "#b48ef2") => "Midnight Violet",
        ("#131b24", "#1e2a37", "#63b3ed") => "Ocean Slate",
        ("#121416", "#1d2024", "#76e4c4") => "Obsidian Mint",
        _ => "Custom",
    }
}

pub fn load_wallpaper_mode() -> WallpaperMode {
    let path = mode_data_file("wallpaper.txt");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return WallpaperMode::None;
    };
    let trimmed = raw.trim();
    if trimmed == "line" {
        return WallpaperMode::Line;
    } else if let Some(rest) = trimmed.strip_prefix("image:") {
        let (chat_only, p_str) = if let Some(r) = rest.strip_prefix("chat:") {
            (true, r)
        } else if let Some(r) = rest.strip_prefix("all:") {
            (false, r)
        } else {
            (false, rest)
        };
        let pb = PathBuf::from(p_str.trim());
        if pb.exists() {
            return WallpaperMode::Image(pb, chat_only);
        }
    } else if let Some(rest) = trimmed.strip_prefix("color:") {
        if let Some(hex) = rest.strip_prefix("chat:") {
            let h = hex.trim().to_string();
            if !h.is_empty() {
                return WallpaperMode::Color(h, true);
            }
        } else if let Some(hex) = rest.strip_prefix("all:") {
            let h = hex.trim().to_string();
            if !h.is_empty() {
                return WallpaperMode::Color(h, false);
            }
        } else {
            let h = rest.trim().to_string();
            if !h.is_empty() {
                return WallpaperMode::Color(h, false);
            }
        }
    }
    WallpaperMode::None
}

fn save_wallpaper_mode(mode: &WallpaperMode) {
    let path = mode_data_file("wallpaper.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let content = match mode {
        WallpaperMode::None => String::new(),
        WallpaperMode::Image(p, chat_only) => {
            if *chat_only {
                format!("image:chat:{}", p.display())
            } else {
                format!("image:all:{}", p.display())
            }
        }
        WallpaperMode::Color(hex, chat_only) => {
            if *chat_only {
                format!("color:chat:{hex}")
            } else {
                format!("color:all:{hex}")
            }
        }
        WallpaperMode::Line => "line".to_string(),
    };
    let _ = std::fs::write(path, content);
}

pub fn apply_wallpaper_color_override(base: &Theme) -> Theme {
    if let WallpaperMode::Color(hex, chat_only) = load_wallpaper_mode()
        && let Some(c) = parse_hex_color(&hex)
    {
        let mut styles = base.styles().clone();
        styles.buffer.background = c;
        if !chat_only {
            styles.general.background = c;
        }
        return Theme::from(data::Theme::new(
            "Custom Wallpaper Color".into(),
            styles,
        ));
    }
    base.clone()
}

pub fn load_buttons_auto_hide() -> bool {
    let path = mode_data_file("buttons_auto_hide.txt");
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim() == "1")
}

fn save_buttons_auto_hide(enabled: bool) {
    let path = mode_data_file("buttons_auto_hide.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if enabled { "1" } else { "0" });
}

pub fn load_graphical_line_skin() -> bool {
    let path = environment::data_dir().join("graphical_line_skin.txt");
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim() == "1")
}

fn save_graphical_line_skin(enabled: bool) {
    let path = environment::data_dir().join("graphical_line_skin.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if enabled { "1" } else { "0" });
}

pub fn line_skin_enabled() -> bool {
    !terminal_skin_enabled() && load_graphical_line_skin()
}

// Terminal Skin -----------------------------------------------------------
//
// The skin is intentionally a rendering-only mode: it flattens colors,
// hides decorative widgets and asks the layout to use a terminal-like
// three column design. All stateful widgets (input, sidebars, nick list,
// context menus) are kept alive so every interaction keeps working.

static TERMINAL_SKIN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static TERMINAL_SKIN_INIT: std::sync::Once = std::sync::Once::new();

fn terminal_skin_path() -> PathBuf {
    environment::data_dir().join("terminal_skin.txt")
}

fn mode_data_file(base_name: &str) -> PathBuf {
    environment::data_dir().join(base_name)
}

pub fn terminal_skin_enabled() -> bool {
    TERMINAL_SKIN_INIT.call_once(|| {
        let enabled = std::fs::read_to_string(terminal_skin_path())
            .ok()
            .is_some_and(|s| s.trim() == "1");
        TERMINAL_SKIN.store(enabled, std::sync::atomic::Ordering::Relaxed);
    });
    TERMINAL_SKIN.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_terminal_skin(enabled: bool) {
    TERMINAL_SKIN.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

fn save_terminal_skin(enabled: bool) {
    let path = terminal_skin_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if enabled { "1" } else { "0" });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalZoneMode {
    On,
    Auto,
    Off,
}

impl TerminalZoneMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Auto => "Auto",
            Self::Off => "Off",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Auto,
            Self::Auto => Self::Off,
            Self::Off => Self::On,
        }
    }

    fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            "off" | "0" => Self::Off,
            _ => Self::On,
        }
    }

    fn to_code(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Auto => "auto",
            Self::Off => "off",
        }
    }
}

pub fn load_terminal_topic_mode() -> TerminalZoneMode {
    let path = environment::data_dir().join("terminal_zone_topic.txt");
    std::fs::read_to_string(path)
        .map_or(TerminalZoneMode::On, |s| TerminalZoneMode::from_code(&s))
}

fn save_terminal_topic_mode(mode: TerminalZoneMode) {
    let path = environment::data_dir().join("terminal_zone_topic.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn load_terminal_buttons_mode() -> TerminalZoneMode {
    let path = environment::data_dir().join("terminal_zone_buttons.txt");
    std::fs::read_to_string(path)
        .map_or(TerminalZoneMode::On, |s| TerminalZoneMode::from_code(&s))
}

fn save_terminal_buttons_mode(mode: TerminalZoneMode) {
    let path = environment::data_dir().join("terminal_zone_buttons.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn load_terminal_panel_mode() -> TerminalZoneMode {
    let path = environment::data_dir().join("terminal_zone_panel.txt");
    match std::fs::read_to_string(path)
        .map_or(TerminalZoneMode::On, |s| TerminalZoneMode::from_code(&s))
    {
        TerminalZoneMode::Auto => TerminalZoneMode::Auto,
        _ => TerminalZoneMode::On,
    }
}

fn save_terminal_panel_mode(mode: TerminalZoneMode) {
    let path = environment::data_dir().join("terminal_zone_panel.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalEmojisMode {
    All,
    On,
    Off,
}

impl TerminalEmojisMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::On => "On",
            Self::Off => "Off",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::All => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::All,
        }
    }

    fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "1" => Self::On,
            "off" | "0" => Self::Off,
            _ => Self::All,
        }
    }

    fn to_code(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

pub fn load_terminal_emojis_mode() -> TerminalEmojisMode {
    let path = environment::data_dir().join("terminal_emojis_mode.txt");
    std::fs::read_to_string(path).map_or(TerminalEmojisMode::All, |s| {
        TerminalEmojisMode::from_code(&s)
    })
}

fn save_terminal_emojis_mode(mode: TerminalEmojisMode) {
    let path = environment::data_dir().join("terminal_emojis_mode.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn emoticons_enabled() -> bool {
    let path = environment::data_dir().join("use_emoticons.txt");
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim() == "1")
}

pub fn toggle_emoticons_mode() {
    let next = !emoticons_enabled();
    let path = environment::data_dir().join("use_emoticons.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if next { "1" } else { "0" });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxMode {
    Always,
    Auto,
}

impl InboxMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::Auto => "Auto",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Always => Self::Auto,
            Self::Auto => Self::Always,
        }
    }

    fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            _ => Self::Always,
        }
    }

    fn to_code(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Auto => "auto",
        }
    }
}

pub fn load_terminal_inbox_mode() -> InboxMode {
    let path = environment::data_dir().join("terminal_zone_inbox.txt");
    std::fs::read_to_string(path)
        .map_or(InboxMode::Always, |s| InboxMode::from_code(&s))
}

fn save_terminal_inbox_mode(mode: InboxMode) {
    let path = environment::data_dir().join("terminal_zone_inbox.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn load_graphical_inbox_mode() -> InboxMode {
    let path = environment::data_dir().join("graphical_zone_inbox.txt");
    std::fs::read_to_string(path)
        .map_or(InboxMode::Always, |s| InboxMode::from_code(&s))
}

fn save_graphical_inbox_mode(mode: InboxMode) {
    let path = environment::data_dir().join("graphical_zone_inbox.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicalEmojisMode {
    Right,
    Middle,
    Left,
    Off,
}

impl GraphicalEmojisMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "Right",
            Self::Middle => "Middle",
            Self::Left => "Left",
            Self::Off => "Off",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Right => Self::Middle,
            Self::Middle => Self::Left,
            Self::Left => Self::Off,
            Self::Off => Self::Right,
        }
    }

    fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "middle" => Self::Middle,
            "left" => Self::Left,
            "off" | "0" => Self::Off,
            _ => Self::Right,
        }
    }

    fn to_code(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Middle => "middle",
            Self::Left => "left",
            Self::Off => "off",
        }
    }
}

pub fn load_graphical_emojis_mode() -> GraphicalEmojisMode {
    let path = environment::data_dir().join("graphical_emojis_enabled.txt");
    std::fs::read_to_string(path).map_or(GraphicalEmojisMode::Right, |s| {
        GraphicalEmojisMode::from_code(&s)
    })
}

fn save_graphical_emojis_mode(mode: GraphicalEmojisMode) {
    let path = environment::data_dir().join("graphical_emojis_enabled.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn load_graphical_nick_button() -> bool {
    let path = environment::data_dir().join("graphical_nick_button.txt");
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim() == "1")
}

fn save_graphical_nick_button(enabled: bool) {
    let path = environment::data_dir().join("graphical_nick_button.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if enabled { "1" } else { "0" });
}

pub fn load_graphical_topic_mode() -> TerminalZoneMode {
    let path = environment::data_dir().join("graphical_zone_topic.txt");
    std::fs::read_to_string(path)
        .map_or(TerminalZoneMode::Off, |s| TerminalZoneMode::from_code(&s))
}

fn save_graphical_topic_mode(mode: TerminalZoneMode) {
    let path = environment::data_dir().join("graphical_zone_topic.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn load_panel_side() -> ButtonsSide {
    let path = environment::data_dir().join("panel_side.txt");
    match std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "left" => ButtonsSide::Left,
        _ => ButtonsSide::Right,
    }
}

pub fn save_panel_side(side: ButtonsSide) {
    let path = environment::data_dir().join("panel_side.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(
        path,
        match side {
            ButtonsSide::Right => "right",
            ButtonsSide::Left => "left",
        },
    );
}

pub fn load_graphical_panel_mode() -> TerminalZoneMode {
    let path = environment::data_dir().join("graphical_zone_panel.txt");
    match std::fs::read_to_string(path)
        .map_or(TerminalZoneMode::On, |s| TerminalZoneMode::from_code(&s))
    {
        TerminalZoneMode::Auto => TerminalZoneMode::Auto,
        _ => TerminalZoneMode::On,
    }
}

fn save_graphical_panel_mode(mode: TerminalZoneMode) {
    let path = environment::data_dir().join("graphical_zone_panel.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonsSide {
    Right,
    Left,
}

impl ButtonsSide {
    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "Right",
            Self::Left => "Left",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }
}

pub fn load_buttons_side() -> ButtonsSide {
    let path = environment::data_dir().join("buttons_side.txt");
    match std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "left" => ButtonsSide::Left,
        _ => ButtonsSide::Right,
    }
}

pub fn save_buttons_side(side: ButtonsSide) {
    let path = environment::data_dir().join("buttons_side.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(
        path,
        match side {
            ButtonsSide::Right => "right",
            ButtonsSide::Left => "left",
        },
    );
}

pub fn load_graphical_buttons_mode() -> TerminalZoneMode {
    let path = environment::data_dir().join("graphical_zone_buttons.txt");
    std::fs::read_to_string(path)
        .map_or(TerminalZoneMode::On, |s| TerminalZoneMode::from_code(&s))
}

fn save_graphical_buttons_mode(mode: TerminalZoneMode) {
    let path = environment::data_dir().join("graphical_zone_buttons.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleBarMode {
    On,
    Off,
}

impl TitleBarMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Off => "Off",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
        }
    }

    fn from_code(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "1" => Self::On,
            _ => Self::Off,
        }
    }

    fn to_code(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

pub fn load_title_bar_mode() -> TitleBarMode {
    let path = mode_data_file("title_bar_mode.txt");
    std::fs::read_to_string(path)
        .map_or(TitleBarMode::Off, |s| TitleBarMode::from_code(&s))
}

fn save_title_bar_mode(mode: TitleBarMode) {
    let path = mode_data_file("title_bar_mode.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.to_code());
}

pub fn load_mode_font_family() -> String {
    let path = mode_data_file("font_family.txt");
    let default_family = if terminal_skin_enabled() {
        "Courier New"
    } else {
        "Cantarell"
    };
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_family.to_string())
}

fn save_mode_font_family(family: &str) {
    let path = mode_data_file("font_family.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, family.trim());
}

pub fn mode_font_config(base: &config::Font) -> config::Font {
    let mut cfg = base.clone();
    cfg.family = Some(load_mode_font_family());
    cfg
}

pub fn terminal_background() -> iced::Color {
    iced::Color::from_rgb8(0x00, 0x00, 0x00)
}

pub fn terminal_foreground() -> iced::Color {
    iced::Color::from_rgb8(0xff, 0xff, 0xff)
}

pub fn terminal_rule() -> iced::Color {
    iced::Color::from_rgb8(0x66, 0x66, 0x66)
}

fn terminal_vertical_divider<'a, M: 'a>() -> crate::widget::Element<'a, M> {
    iced::widget::container(
        iced::widget::Space::new()
            .width(iced::Length::Fixed(1.0))
            .height(iced::Length::Fill),
    )
    .width(iced::Length::Fixed(1.0))
    .height(iced::Length::Fill)
    .style(|_| iced::widget::container::Style {
        background: Some(terminal_rule().into()),
        ..Default::default()
    })
    .into()
}

fn white_text_style(
    style: &mut data::appearance::theme::TextStyle,
    color: iced::Color,
) {
    style.color = color;
    style.font_style = None;
}

fn white_optional_text_style(
    style: &mut data::appearance::theme::OptionalTextStyle,
    color: iced::Color,
) {
    style.color = Some(color);
    style.font_style = None;
}

pub fn build_terminal_theme(base: &Theme) -> Theme {
    let mut styles = base.styles().clone();
    let black = terminal_background();
    let white = terminal_foreground();
    let grey = terminal_rule();

    styles.general.background = black;
    styles.general.border = grey;
    styles.general.horizontal_rule = grey;
    styles.general.horizontal_rule_text = Some(white);
    styles.general.scrollbar = Some(grey);
    styles.general.unread_indicator = white;
    styles.general.highlight_indicator = Some(white);

    styles.buffer.background = black;
    styles.buffer.background_text_input = black;
    styles.buffer.background_title_bar = black;
    styles.buffer.border = grey;
    styles.buffer.border_selected = grey;
    styles.buffer.focus_border = Some(grey);
    styles.buffer.focus_background = Some(black);
    styles.buffer.highlight = iced::Color { a: 0.20, ..white };
    styles.buffer.selection = iced::Color { a: 0.30, ..white };

    white_text_style(&mut styles.buffer.nickname, white);
    white_text_style(&mut styles.buffer.timestamp, white);
    white_text_style(&mut styles.buffer.topic, white);
    white_text_style(&mut styles.buffer.url, white);
    white_text_style(&mut styles.buffer.action, white);
    white_text_style(&mut styles.buffer.code, white);
    white_optional_text_style(&mut styles.buffer.self_message, white);
    white_optional_text_style(&mut styles.buffer.nickname_offline, white);

    let server_messages = &mut styles.buffer.server_messages;
    white_text_style(&mut server_messages.default, white);
    white_optional_text_style(&mut server_messages.join, white);
    white_optional_text_style(&mut server_messages.part, white);
    white_optional_text_style(&mut server_messages.quit, white);
    white_optional_text_style(&mut server_messages.join_topic, white);
    white_optional_text_style(&mut server_messages.request_topic, white);
    white_optional_text_style(&mut server_messages.change_host, white);
    white_optional_text_style(&mut server_messages.change_mode, white);
    white_optional_text_style(&mut server_messages.change_nick, white);
    white_optional_text_style(&mut server_messages.change_topic, white);
    white_optional_text_style(&mut server_messages.monitored_online, white);
    white_optional_text_style(&mut server_messages.monitored_offline, white);
    white_optional_text_style(&mut server_messages.standard_reply_fail, white);
    white_optional_text_style(&mut server_messages.standard_reply_warn, white);
    white_optional_text_style(&mut server_messages.standard_reply_note, white);
    white_optional_text_style(&mut server_messages.wallops, white);
    white_optional_text_style(&mut server_messages.kick, white);
    white_optional_text_style(&mut server_messages.away, white);
    white_optional_text_style(&mut server_messages.invite, white);

    white_text_style(&mut styles.text.primary, white);
    white_text_style(&mut styles.text.secondary, white);
    white_text_style(&mut styles.text.tertiary, white);
    white_text_style(&mut styles.text.success, white);
    white_text_style(&mut styles.text.error, white);
    white_optional_text_style(&mut styles.text.warning, white);
    white_optional_text_style(&mut styles.text.info, white);
    white_optional_text_style(&mut styles.text.debug, white);
    white_optional_text_style(&mut styles.text.trace, white);

    for button in [&mut styles.buttons.primary, &mut styles.buttons.secondary] {
        button.background = iced::Color::TRANSPARENT;
        button.background_hover = iced::Color::TRANSPARENT;
        button.background_selected = iced::Color::TRANSPARENT;
        button.background_selected_hover = iced::Color::TRANSPARENT;
        button.border_active = Some(grey);
    }

    let formatting = &mut styles.formatting;
    formatting.white = Some(white);
    formatting.black = Some(white);
    formatting.blue = Some(white);
    formatting.green = Some(white);
    formatting.red = Some(white);
    formatting.brown = Some(white);
    formatting.magenta = Some(white);
    formatting.orange = Some(white);
    formatting.yellow = Some(white);
    formatting.lightgreen = Some(white);
    formatting.cyan = Some(white);
    formatting.lightcyan = Some(white);
    formatting.lightblue = Some(white);
    formatting.pink = Some(white);
    formatting.grey = Some(white);
    formatting.lightgrey = Some(white);

    Theme::from(data::Theme::new("Terminal Mode".into(), styles))
}

/// The theme that should actually be rendered. Keeps the original theme
/// untouched when the skin is off so restoring is just a flag flip.
static RIGHT_SUBVIEW_OPEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub fn is_right_subview_open() -> bool {
    RIGHT_SUBVIEW_OPEN.load(std::sync::atomic::Ordering::Relaxed)
}


pub fn display_theme(base: &Theme) -> Theme {
    if terminal_skin_enabled() {
        build_terminal_theme(base)
    } else {
        base.clone()
    }
}

fn build_three_color_theme(
    base: &Theme,
    bg: iced::Color,
    bubble: iced::Color,
    accent: iced::Color,
) -> data::Theme {
    let mut styles = base.styles().clone();
    styles.general.background = bg;
    styles.general.border = iced::Color::TRANSPARENT;
    styles.buffer.background = bg;
    styles.buffer.background_text_input = bubble;
    styles.buffer.border = iced::Color::TRANSPARENT;
    styles.buffer.border_selected = accent;
    styles.buffer.selection = iced::Color { a: 0.30, ..accent };
    styles.buffer.timestamp.color = iced::Color {
        a: 0.60,
        ..styles.text.secondary.color
    };

    styles.buttons.primary.background = bubble;
    styles.buttons.primary.background_hover = accent;
    styles.buttons.secondary.background = bubble;
    styles.buttons.secondary.border_active = Some(accent);
    styles.text.tertiary.color = accent;
    let [br, bg_g, bb, _] = bg.into_rgba8();
    let is_light =
        (0.299 * (br as f32) + 0.587 * (bg_g as f32) + 0.114 * (bb as f32))
            > 140.0;
    styles.text.primary.color = if is_light {
        iced::Color::from_rgb8(0x18, 0x18, 0x1b)
    } else {
        iced::Color::from_rgb8(0xe8, 0xe6, 0xe3)
    };
    styles.text.secondary.color = if is_light {
        iced::Color::from_rgb8(0x52, 0x52, 0x5b)
    } else {
        iced::Color::from_rgb8(0xa1, 0xa1, 0xaa)
    };
    if let Some((_, fc)) = load_custom_font_color() {
        styles.text.primary.color = fc;
        styles.buffer.timestamp.color = iced::Color { a: 0.60, ..fc };
    }
    let (mention_hex, self_hex, action_hex) = load_custom_chat_colors();
    if let Some(mc) = parse_hex_color(&mention_hex) {
        styles.buffer.highlight = mc;
    }
    if let Some(sc) = parse_hex_color(&self_hex) {
        styles.buffer.self_message.color = Some(sc);
    }

    if let Some(ac) = parse_hex_color(&action_hex) {
        styles.buffer.action.color = ac;
    }
    data::Theme::new("Custom 3-Color".into(), styles)
}

fn save_three_color_theme(
    bg: iced::Color,
    bubble: iced::Color,
    accent: iced::Color,
) {
    let path = mode_data_file("custom_theme.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let to_hex = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        format!("{r:02x}{g:02x}{b:02x}")
    };
    let content =
        format!("{},{},{}", to_hex(bg), to_hex(bubble), to_hex(accent));
    let _ = std::fs::write(path, content);
}

pub fn load_three_color_theme(base: &Theme) -> Option<Theme> {
    let path = mode_data_file("custom_theme.txt");
    let raw = std::fs::read_to_string(path).ok()?;
    let parts: Vec<&str> = raw.trim().split(',').collect();
    if parts.len() != 3 {
        return None;
    }
    let parse_hex = |s: &str| -> Option<iced::Color> {
        let v =
            u32::from_str_radix(s.trim().trim_start_matches('#'), 16).ok()?;
        Some(iced::Color::from_rgb8(
            ((v >> 16) & 0xff) as u8,
            ((v >> 8) & 0xff) as u8,
            (v & 0xff) as u8,
        ))
    };
    let bg = parse_hex(parts[0])?;
    let bubble = parse_hex(parts[1])?;
    let accent = parse_hex(parts[2])?;
    Some(Theme::from(build_three_color_theme(
        base, bg, bubble, accent,
    )))
}

pub fn apply_saved_custom_overrides(base: &Theme) -> Theme {
    let mut styles = base.styles().clone();
    let mut changed = false;

    if let Some((_, fc)) = load_custom_font_color() {
        styles.text.primary.color = fc;
        styles.buffer.timestamp.color = iced::Color { a: 0.60, ..fc };
        changed = true;
    }

    let path = mode_data_file("custom_chat_colors.txt");
    if path.exists() {
        let (mention_hex, self_hex, action_hex) = load_custom_chat_colors();
        if let Some(mc) = parse_hex_color(&mention_hex) {
            styles.buffer.highlight = mc;
            changed = true;
        }
        if let Some(sc) = parse_hex_color(&self_hex) {
            styles.buffer.self_message.color = Some(sc);
            changed = true;
        }
        if let Some(ac) = parse_hex_color(&action_hex) {
            styles.buffer.action.color = ac;
            changed = true;
        }
    }

    if changed {
        Theme::from(data::Theme::new("Custom Overrides".into(), styles))
    } else {
        base.clone()
    }
}

fn parse_hex_color(s: &str) -> Option<iced::Color> {
    let clean = s.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(clean, 16).ok()?;
    Some(iced::Color::from_rgb8(
        ((v >> 16) & 0xff) as u8,
        ((v >> 8) & 0xff) as u8,
        (v & 0xff) as u8,
    ))
}

fn load_custom_theme_hexes() -> (String, String, String) {
    let path = mode_data_file("custom_theme.txt");
    if let Ok(raw) = std::fs::read_to_string(path) {
        let parts: Vec<&str> = raw.trim().split(',').collect();
        if parts.len() == 3 {
            return (
                format!("#{}", parts[0].trim().trim_start_matches('#')),
                format!("#{}", parts[1].trim().trim_start_matches('#')),
                format!("#{}", parts[2].trim().trim_start_matches('#')),
            );
        }
    }
    (
        "#1b1a1d".to_string(),
        "#27252a".to_string(),
        "#a68c44".to_string(),
    )
}

fn save_custom_font_color(hex: &str) {
    let path = mode_data_file("custom_font_color.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let clean = hex.trim().trim_start_matches('#');
    if clean.is_empty() {
        let _ = std::fs::remove_file(path);
    } else {
        let _ = std::fs::write(path, format!("#{clean}"));
    }
}

pub fn load_custom_font_color() -> Option<(String, iced::Color)> {
    let path = mode_data_file("custom_font_color.txt");
    let raw = std::fs::read_to_string(path).ok()?;
    let color = parse_hex_color(&raw)?;
    Some((raw.trim().to_string(), color))
}

fn save_custom_chat_colors(mention: &str, self_msg: &str, action: &str) {
    let path = mode_data_file("custom_chat_colors.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let content =
        format!("{},{},{}", mention.trim(), self_msg.trim(), action.trim());
    let _ = std::fs::write(path, content);
}

pub fn load_custom_chat_colors() -> (String, String, String) {
    let path = mode_data_file("custom_chat_colors.txt");
    if let Ok(raw) = std::fs::read_to_string(path) {
        let parts: Vec<&str> = raw.trim().split(',').collect();
        if parts.len() == 3 {
            return (
                parts[0].trim().to_string(),
                parts[1].trim().to_string(),
                parts[2].trim().to_string(),
            );
        }
    }
    (
        "#a68c44".to_string(),
        "#a8d5ba".to_string(),
        "#d98245".to_string(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslateMode {
    On,
    Auto,
    Off,
}

impl TranslateMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Auto => "Auto",
            Self::Off => "Off",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Auto,
            Self::Auto => Self::Off,
            Self::Off => Self::On,
        }
    }
}

pub fn load_translate_mode() -> TranslateMode {
    let path = mode_data_file("feature_flags.txt");
    if let Ok(raw) = std::fs::read_to_string(path)
        && let Some(first) = raw.trim().split(',').next()
    {
        return match first.trim().to_ascii_lowercase().as_str() {
            "0" | "off" => TranslateMode::Off,
            "auto" | "2" => TranslateMode::Auto,
            _ => TranslateMode::On,
        };
    }
    TranslateMode::On
}

pub fn load_feature_flags() -> (bool, bool) {
    let translate_on = load_translate_mode() == TranslateMode::On;
    let path = mode_data_file("feature_flags.txt");
    let reactions_on = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| raw.trim().split(',').nth(1).map(|s| s.trim() != "0"))
        .unwrap_or(true);
    (translate_on, reactions_on)
}

fn save_translate_and_reactions(
    translate_mode: TranslateMode,
    reactions_enabled: bool,
) {
    let path = mode_data_file("feature_flags.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let t_code = match translate_mode {
        TranslateMode::On => "1",
        TranslateMode::Auto => "auto",
        TranslateMode::Off => "0",
    };
    let content =
        format!("{t_code},{}", if reactions_enabled { "1" } else { "0" });
    let _ = std::fs::write(path, content);
}

fn save_feature_flags(translate_enabled: bool, reactions_enabled: bool) {
    let mode = if translate_enabled {
        TranslateMode::On
    } else {
        TranslateMode::Off
    };
    save_translate_and_reactions(mode, reactions_enabled);
}

fn is_argos_translate_installed() -> bool {
    crate::buffer::input_view::resolve_argos_bin().is_some()
}

async fn install_argos_translate_background() -> Result<(), String> {
    let venv_dir = environment::data_dir().join("argos-venv");
    if let Some(parent) = venv_dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let venv_py = if cfg!(target_os = "windows") {
        venv_dir.join("Scripts").join("python.exe")
    } else {
        venv_dir.join("bin").join("python3")
    };

    if !venv_py.exists() {
        let python_candidates: &[&str] = if cfg!(target_os = "windows") {
            &["python", "py"]
        } else {
            &["python3", "python"]
        };

        let mut system_py = None;
        for cand in python_candidates {
            let ok = tokio::process::Command::new(cand)
                .arg("--version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await
                .is_ok_and(|s| s.success());
            if ok {
                system_py = Some(*cand);
                break;
            }
        }

        let created_with_system = if let Some(py) = system_py {
            tokio::process::Command::new(py)
                .args(["-m", "venv"])
                .arg(&venv_dir)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await
                .is_ok_and(|s| s.success())
                && venv_py.exists()
        } else {
            false
        };

        if !created_with_system {
            let _ = tokio::fs::remove_dir_all(&venv_dir).await;
            let client = reqwest::Client::new();

            if cfg!(target_os = "windows") {
                let scripts_dir = venv_dir.join("Scripts");
                tokio::fs::create_dir_all(&scripts_dir)
                    .await
                    .map_err(|e| e.to_string())?;

                let zip_url = "https://python.org";
                let bytes = client
                    .get(zip_url)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?
                    .bytes()
                    .await
                    .map_err(|e| e.to_string())?;

                let zip_path = venv_dir.join("py_embed.zip");
                tokio::fs::write(&zip_path, &bytes)
                    .await
                    .map_err(|e| e.to_string())?;

                let unzip_ok = tokio::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                            zip_path.display(),
                            scripts_dir.display()
                        ),
                    ])
                    .status()
                    .await
                    .is_ok_and(|s| s.success());
                let _ = tokio::fs::remove_file(&zip_path).await;
                if !unzip_ok {
                    return Err(
                        "Error extrayendo Python en Windows".to_string()
                    );
                }

                let pth_path = scripts_dir.join("python311._pth");
                if let Ok(pth) = tokio::fs::read_to_string(&pth_path).await {
                    let enabled = pth.replace("#import site", "import site");
                    let _ = tokio::fs::write(&pth_path, enabled).await;
                }

                let get_pip_bytes = client
                    .get("https://pypa.io")
                    .send()
                    .await
                    .map_err(|e| e.to_string())?
                    .bytes()
                    .await
                    .map_err(|e| e.to_string())?;
                let get_pip_path = venv_dir.join("get-pip.py");
                tokio::fs::write(&get_pip_path, &get_pip_bytes)
                    .await
                    .map_err(|e| e.to_string())?;

                let pip_ok = tokio::process::Command::new(&venv_py)
                    .arg(&get_pip_path)
                    .arg("--quiet")
                    .status()
                    .await
                    .is_ok_and(|s| s.success());
                let _ = tokio::fs::remove_file(&get_pip_path).await;
                if !pip_ok {
                    return Err("Error configurando pip en Windows".to_string());
                }
            } else {
                let arch = if cfg!(target_arch = "aarch64") {
                    "aarch64-unknown-linux-gnu"
                } else {
                    "x86_64-unknown-linux-gnu"
                };
                let tar_url = format!(
                    "https://github.com{arch}-install_only_stripped.tar.gz"
                );
                let bytes = client
                    .get(&tar_url)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?
                    .bytes()
                    .await
                    .map_err(|e| e.to_string())?;

                let tmp_extract = environment::data_dir().join("argos-py-tmp");
                let _ = tokio::fs::remove_dir_all(&tmp_extract).await;
                tokio::fs::create_dir_all(&tmp_extract)
                    .await
                    .map_err(|e| e.to_string())?;

                let tar_path = tmp_extract.join("python.tar.gz");
                tokio::fs::write(&tar_path, &bytes)
                    .await
                    .map_err(|e| e.to_string())?;

                let tar_ok = tokio::process::Command::new("tar")
                    .args(["-xzf"])
                    .arg(&tar_path)
                    .arg("-C")
                    .arg(&tmp_extract)
                    .status()
                    .await
                    .is_ok_and(|s| s.success());

                if !tar_ok {
                    let _ = tokio::fs::remove_dir_all(&tmp_extract).await;
                    return Err("Error extrayendo Python en Linux".to_string());
                }

                let extracted_python = tmp_extract.join("python");
                tokio::fs::rename(&extracted_python, &venv_dir)
                    .await
                    .map_err(|e| e.to_string())?;
                let _ = tokio::fs::remove_dir_all(&tmp_extract).await;
            }
        }
    }

    let install_script = r#"
import subprocess, sys
subprocess.check_call([sys.executable, "-m", "pip", "install", "--quiet", "--upgrade", "pip", "argostranslate"])
import argostranslate.package
argostranslate.package.update_package_index()
available = argostranslate.package.get_available_packages()
for from_c, to_c in [("en", "es"), ("es", "en")]:
    pkg = next((p for p in available if p.from_code == from_c and p.to_code == to_c), None)
    if pkg is not None:
        argostranslate.package.install_from_path(pkg.download())
"#;

    let output = tokio::process::Command::new(&venv_py)
        .args(["-c", install_script])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .await
        .map_err(|e| e.to_string())?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Error instalando Argos: {}", err.trim()));
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowMessagesMode {
    On,
    Off,
    Block,
}
impl AllowMessagesMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Allow",
            Self::On => "Ask",
            Self::Block => "Block",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Block,
            Self::Block => Self::Off,
        }
    }
}

pub fn load_allow_messages_mode() -> AllowMessagesMode {
    let path = mode_data_file("allow_messages_filter.txt");
    match std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase()
        .as_str()
    {
        "1" | "ON" | "ASK" => AllowMessagesMode::On,
        "BLOCK" => AllowMessagesMode::Block,
        _ => AllowMessagesMode::Off,
    }
}
fn save_allow_messages_mode(mode: AllowMessagesMode) {
    let path = mode_data_file("allow_messages_filter.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, mode.label());
}

fn accepted_pms_store() -> &'static std::sync::Mutex<HashSet<String>> {
    static ACCEPTED_PMS: std::sync::OnceLock<
        std::sync::Mutex<HashSet<String>>,
    > = std::sync::OnceLock::new();
    ACCEPTED_PMS.get_or_init(|| {
        let _ = std::fs::remove_file(
            environment::data_dir().join("accepted_pms.txt"),
        );
        std::sync::Mutex::new(HashSet::new())
    })
}

fn pm_session_key(server: &Server, nick: &str) -> String {
    format!(
        "{}:{}",
        server.name.as_ref().to_ascii_lowercase(),
        nick.to_ascii_lowercase()
    )
}

pub fn is_pm_accepted(server: &Server, nick: &str) -> bool {
    let key = pm_session_key(server, nick);
    accepted_pms_store()
        .lock()
        .map_or(false, |set| set.contains(&key))
}

pub fn mark_pm_accepted(server: &Server, nick: &str) {
    let key = pm_session_key(server, nick);
    if let Ok(mut set) = accepted_pms_store().lock() {
        set.insert(key);
    }
}

pub fn unmark_pm_accepted(server: &Server, nick: &str) {
    let key = pm_session_key(server, nick);
    if let Ok(mut set) = accepted_pms_store().lock() {
        set.remove(&key);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreAutoClear {
    OneDay,
    OneWeek,
    OneMonth,
    Never,
}

impl IgnoreAutoClear {
    pub fn label(self) -> &'static str {
        match self {
            Self::OneDay => "1 Day",
            Self::OneWeek => "1 Week",
            Self::OneMonth => "1 Month",
            Self::Never => "Never",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Never => Self::OneDay,
            Self::OneDay => Self::OneWeek,
            Self::OneWeek => Self::OneMonth,
            Self::OneMonth => Self::Never,
        }
    }

    pub fn max_age_secs(self) -> Option<u64> {
        match self {
            Self::OneDay => Some(86_400),
            Self::OneWeek => Some(7 * 86_400),
            Self::OneMonth => Some(30 * 86_400),
            Self::Never => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IgnoredEntry {
    pub server: String,
    pub channel: Option<String>,
    pub user: String,
    pub added_at: u64,
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn load_ignore_auto_clear() -> IgnoreAutoClear {
    let path = mode_data_file("ignore_auto_clear.txt");
    match std::fs::read_to_string(path).unwrap_or_default().trim() {
        "1d" => IgnoreAutoClear::OneDay,
        "1w" => IgnoreAutoClear::OneWeek,
        "1m" => IgnoreAutoClear::OneMonth,
        _ => IgnoreAutoClear::Never,
    }
}

fn save_ignore_auto_clear(mode: IgnoreAutoClear) {
    let path = mode_data_file("ignore_auto_clear.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let code = match mode {
        IgnoreAutoClear::OneDay => "1d",
        IgnoreAutoClear::OneWeek => "1w",
        IgnoreAutoClear::OneMonth => "1m",
        IgnoreAutoClear::Never => "never",
    };
    let _ = std::fs::write(path, code);
}

fn record_ignored_user_timestamp(
    server: &str,
    channel: Option<&str>,
    user: &str,
) {
    let path = environment::data_dir().join("ignored_users_meta.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ch_str = channel.unwrap_or("*");
    let key = format!("{server}|{ch_str}|{user}");
    let now = now_unix_secs();

    let mut entries: Vec<(String, u64)> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (k, ts) = line.rsplit_once('|')?;
            let parsed = ts.trim().parse::<u64>().ok()?;
            (k != key).then(|| (k.to_string(), parsed))
        })
        .collect();

    entries.push((key, now));
    let out: String = entries
        .into_iter()
        .map(|(k, ts)| format!("{k}|{ts}\n"))
        .collect();
    let _ = std::fs::write(path, out);
}

fn remove_ignored_user_timestamp(
    server: &str,
    channel: Option<&str>,
    user: &str,
) {
    let path = environment::data_dir().join("ignored_users_meta.txt");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let ch_str = channel.unwrap_or("*");
    let key = format!("{server}|{ch_str}|{user}");
    let out: String = raw
        .lines()
        .filter(|line| line.rsplit_once('|').is_none_or(|(k, _)| k != key))
        .map(|l| format!("{l}\n"))
        .collect();
    let _ = std::fs::write(path, out);
}

pub fn load_ignored_entries_from_config() -> Vec<IgnoredEntry> {
    let meta_path = environment::data_dir().join("ignored_users_meta.txt");
    let mut timestamps: HashMap<String, u64> = HashMap::new();
    if let Ok(raw) = std::fs::read_to_string(meta_path) {
        for line in raw.lines() {
            if let Some((k, ts)) = line.rsplit_once('|')
                && let Ok(parsed) = ts.trim().parse::<u64>()
            {
                timestamps.insert(k.to_string(), parsed);
            }
        }
    }

    let Ok(content) = std::fs::read_to_string(Config::path()) else {
        return Vec::new();
    };

    let mut result = Vec::new();
    let mut current_server: Option<String> = None;
    let mut in_ignore = false;

    for (line_idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_ignore = false;
            current_server = trimmed
                .strip_prefix("[servers.")
                .and_then(|s| s.strip_suffix(".filters]"))
                .map(ToString::to_string);
            continue;
        }

        let Some(srv) = current_server.as_ref() else {
            continue;
        };

        if trimmed.starts_with("ignore") && trimmed.contains('[') {
            in_ignore = true;
        }

        if in_ignore {
            for chunk in trimmed.split('{').skip(1) {
                let body = chunk.split('}').next().unwrap_or("");
                let mut user_val = None;
                let mut chan_val = None;

                for pair in body.split(',') {
                    if let Some((k, v)) = pair.split_once('=') {
                        let key = k.trim();
                        let val = v.trim().trim_matches('"').to_string();
                        if key == "user" && !val.is_empty() {
                            user_val = Some(val);
                        } else if key == "channel" && !val.is_empty() {
                            chan_val = Some(val);
                        }
                    }
                }

                if let Some(u) = user_val {
                    let normalized_ch = chan_val.filter(|c| c != "*");
                    let ch_key = normalized_ch.as_deref().unwrap_or("*");
                    let meta_key = format!("{srv}|{ch_key}|{u}");
                    let added_at = timestamps
                        .get(&meta_key)
                        .copied()
                        .unwrap_or(line_idx as u64);

                    result.push(IgnoredEntry {
                        server: srv.clone(),
                        channel: normalized_ch,
                        user: u,
                        added_at,
                    });
                }
            }

            if trimmed.contains(']') {
                in_ignore = false;
            }
        }
    }

    // Ordenados desde el más reciente al más antiguo
    result.sort_by(|a, b| b.added_at.cmp(&a.added_at));
    result
}

fn clear_all_ignored_from_config() -> std::io::Result<()> {
    let entries = load_ignored_entries_from_config();
    for entry in entries {
        remove_ignore_rule_from_config(
            &entry.server,
            entry.channel.as_deref(),
            &entry.user,
        )?;
    }
    let _ = std::fs::remove_file(
        environment::data_dir().join("ignored_users_meta.txt"),
    );
    Ok(())
}

fn purge_expired_ignores() -> bool {
    let mode = load_ignore_auto_clear();
    let Some(max_age) = mode.max_age_secs() else {
        return false;
    };
    let now = now_unix_secs();
    let entries = load_ignored_entries_from_config();
    let mut changed = false;

    for entry in entries {
        if entry.added_at > 1_000_000_000
            && now.saturating_sub(entry.added_at) >= max_age
            && remove_ignore_rule_from_config(
                &entry.server,
                entry.channel.as_deref(),
                &entry.user,
            )
            .is_ok()
        {
            remove_ignored_user_timestamp(
                &entry.server,
                entry.channel.as_deref(),
                &entry.user,
            );
            changed = true;
        }
    }
    changed
}

impl Default for AddServerForm {
    fn default() -> Self {
        Self {
            editing_original_name: None,
            name: String::new(),
            autoconnect: false,
            server: String::new(),
            port: String::new(),
            use_tls: false,
            websocket: false,
            sasl_user: String::new(),
            sasl_pass: String::new(),
            nickname: String::new(),
            delay: String::new(),
            channels: String::new(),
            post_command: String::new(),
            error: None,
            field_ids: std::array::from_fn(|_| iced::widget::Id::unique()),
            focused_field: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum AddServerMsg {
    Name(String),
    ToggleAutoconnect,
    Server(String),
    Port(String),
    ToggleTls,
    ToggleWebsocket,
    SaslUser(String),
    SaslPass(String),
    Nickname(String),
    Delay(String),
    Channels(String),
    PostCommand(String),
    Submit,
}

pub struct Dashboard {
    panes: Panes,
    pub side_menu: Sidebar,
    models: model::Manager,
    last_changed: Option<Instant>,
    command_bar: Option<CommandBar>,
    command_bar_window: Option<window::Id>,
    file_transfers: file_transfer::Manager,
    theme_editor: Option<ThemeEditor>,
    previews: preview::Collection,
    previews_cache: Arc<cache::FileCache>,
    server_icons: server_icon::Manager,
    typing_animation: Option<buffer::typing::Animation>,
    http_client: Option<Arc<reqwest::Client>>,
    buffer_settings: dashboard::BufferSettings,
    pub filehost: filehost::Manager,
    reloading_config: bool,
    pending_navigation: Option<Arc<()>>,
    last_activity: Option<Instant>,
    last_channel: Option<buffer::Upstream>,
    pending_focus_frames: u8,
    nicklist_auto_hide: bool,
    auto_focused_initial_channel: bool,
    buffer_history: VecDeque<buffer::Upstream>,
    font_picker_families: Option<Vec<String>>,
    font_picker_prev: Option<(String, u8, String)>,
    add_server_form: Option<AddServerForm>,
    is_fullscreen: bool,
    show_recents_bar: bool,
    imgur_client_id_input: String,
    pub wallpaper_mode: WallpaperMode,
    pub wallpaper_tab: WallpaperTab,
    pub wallpaper_color_panel_open: bool,
    pub wallpaper_color_input: String,
    pub wallpaper_color_target_chat: bool,
    pub wallpaper_color_brightness: f32,
    pub chat_border_line: bool,
    pub buttons_auto_hide: bool,
    pub terminal_skin: bool,
    pub terminal_topic_mode: TerminalZoneMode,
    pub terminal_buttons_mode: TerminalZoneMode,
    pub terminal_panel_mode: TerminalZoneMode,
    pub terminal_inbox_mode: InboxMode,
    pub terminal_emojis_mode: TerminalEmojisMode,
    pub graphical_topic_mode: TerminalZoneMode,
    pub graphical_panel_mode: TerminalZoneMode,
    pub graphical_buttons_mode: TerminalZoneMode,
    pub graphical_inbox_mode: InboxMode,
    pub graphical_emojis_mode: GraphicalEmojisMode,
    pub graphical_nick_button: bool,
    pub graphical_line_skin: bool,
    pub title_bar_mode: TitleBarMode,
    pub theme_picker_open: bool,
    pub theme_picker_selected_slot: usize,
    pub size_app_menu_open: bool,
    pub size_app_custom_mode: bool,
    pub size_app_custom_input: String,
    pub font_size_menu_open: bool,
    pub font_size_custom_mode: bool,
    pub font_size_custom_input: String,
    pub custom_theme_bg_input: String,
    pub custom_theme_bubble_input: String,
    pub custom_theme_accent_input: String,
    pub font_color_menu_open: bool,
    pub font_color_custom_mode: bool,
    pub font_color_custom_input: String,
    pub custom_mention_color_input: String,
    pub custom_self_msg_color_input: String,
    pub custom_action_color_input: String,
    pub change_nick_mode: bool,
    pub change_nick_input: String,
    pub translate_enabled: bool,
    pub translate_installing: bool,
    pub reactions_enabled: bool,
    pub allow_messages_mode: AllowMessagesMode,
    pub allow_messages_menu_open: bool,
    pub ignored_users_open: bool,
    pub ignore_auto_clear_menu_open: bool,
    pub ignore_auto_clear: IgnoreAutoClear,
    pub ignored_search_query: String,
    pub ignored_search_focused: bool,
    pub ignored_selected_server: Option<String>,
    pub ignored_draft_nicks: Vec<String>,
    pub ignored_selected_nick: Option<String>,
    pub url_preview_modal: Option<(url::Url, UrlPreviewModalState)>,
    pub add_server_panel_search: String,
    pub font_picker_search: String,
    pub theme_picker_search: String,
}

#[derive(Debug, Clone)]
pub enum UrlPreviewModalState {
    Loading,
    Loaded(data::Preview),
    Error(String),
}

#[derive(Debug)]
pub enum Message {
    Pane(window::Id, pane::Message),
    Sidebar(sidebar::Message),
    SelectedText(Vec<(RangeInclusive<f32>, String)>, clipboard::ClipboardKind),
    DashboardSaved(Result<(), data::dashboard::Error>),
    Task(command_bar::Message),
    Shortcut(shortcut::Command, bool),
    FileTransfer(file_transfer::task::Update),
    SendFileSelected(Server, User, Option<PathBuf>),
    CloseContextMenu(window::Id, bool),
    ThemeEditor(theme_editor::Message),
    ConfigReloaded(Result<Config, config::Error>),
    ConfigEditorReloaded(Result<Config, config::Error>),
    ServerIcon(server_icon::Message),
    LoadPreview((url::Url, Result<data::Preview, data::preview::LoadError>)),
    NewWindow(window::Id, Pane),
    Filehost(filehost::Message),
    ProceedWithFilehostUpload,
    CancelFilehostUpload,
    ConfigReloadComplete,
    Model(model::Message),
    MediaUploaded(Result<String, String>),
    Indexed,
    AutoFocusInitialChannel(buffer::Upstream),
    SelectFontFamily(String),
    SaveFontPicker,
    DiscardFontPicker,
    CloseFontPicker,
    AddServerNameChanged(String),
    AddServerAutoconnectToggled(bool),
    AddServerHostChanged(String),
    AddServerPortChanged(String),
    AddServerTlsToggled(bool),
    AddServerWebsocketToggled(bool),
    AddServerSaslUserChanged(String),
    AddServerSaslPassChanged(String),
    AddServerNicknameChanged(String),
    AddServerDelayChanged(String),
    AddServerChannelsChanged(String),
    AddServerPostCmdChanged(String),
    AddServerFocusField(usize),
    AddServerSelectExisting(String),
    AddServerPanelSearchChanged(String),
    AddServerSubmit,
    AddServerCancel,
    ImgurClientIdChanged(String),
    ToggleRecentsBar
,
    RightSubviewDragWindow
,
    RightSubviewMinimizeWindow
,
    RightSubviewMaximizeWindow
,
    RightSubviewToggleFullscreenWindow
,
    WallpaperCycle,
    WallpaperOpenAction,
    WallpaperSelectImage,
    WallpaperImagePicked(Option<PathBuf>),
    WallpaperToggleColor,
    WallpaperColorChanged(String),
    WallpaperColorBrightnessChanged(f32),
    WallpaperColorTargetChanged(bool),
    WallpaperColorClearInput,
    WallpaperColorSave,
    WallpaperColorClose,
    ToggleChatBorderLine,
    WallpaperToggleLine,
    ToggleButtonsAutoHide,
    ToggleTerminalSkin,
    CycleTerminalTopicMode,
    CycleTerminalButtonsMode,
    CycleTerminalPanelMode,
    CycleTerminalInboxMode,
    CycleTerminalEmojisMode,
    CycleGraphicalTopicMode,
    CycleGraphicalPanelMode,
    CycleGraphicalButtonsMode,
    CycleGraphicalInboxMode,
    CycleGraphicalEmojisMode,
    ToggleGraphicalNickButton,
    ToggleGraphicalLineSkin,
    CycleTitleBarMode,
    OpenThemePicker,
    CloseThemePicker,
    SaveThemePicker,
    DiscardThemePicker,
    ThemePickerSearchChanged(String),
    SelectThemePickerSlot(usize),
    ApplyThreeColorTheme(iced::Color, iced::Color, iced::Color),
    RandomThreeColorTheme,
    ToggleSizeAppMenu,
    SetScaleFactor(f32),
    EnableCustomScaleFactor,
    CustomScaleFactorChanged(String),
    SubmitCustomScaleFactor,
    TogglePreviewEnabled,
    ToggleTopicBannerEnabled,
    ToggleInputNicknameEnabled,
    ToggleTypingShowEnabled,
    ToggleNicknameBadgesEnabled,
    ToggleServerMessagesEnabled,
    SetTilingMode(bool),
    ToggleFontSizeMenu,
    SetFontSize(u8),
    EnableCustomFontSize,
    CustomFontSizeChanged(String),
    SubmitCustomFontSize,
    CancelCustomFontSize,
    CustomThemeBgChanged(String),
    CustomThemeBubbleChanged(String),
    CustomThemeAccentChanged(String),
    ToggleFontColorMenu,
    SetFontColor(String),
    CycleFontColor,
    EnableCustomFontColor,
    CustomFontColorChanged(String),
    SubmitCustomFontColor,
    CancelCustomFontColor,
    CustomMentionColorChanged(String),
    CustomSelfMsgColorChanged(String),
    CustomActionColorChanged(String),
    ResetAllCustomColors,
    ToggleChangeNickMode,
    ChangeNickInputChanged(String),
    SubmitChangeNick,
    ToggleTranslateFeature,
    ArgosInstallFinished(Result<(), String>),
    ToggleReactionsFeature,
    ToggleAllowMessagesMenu,
    SetAllowMessagesMode(AllowMessagesMode),
    OpenIgnoredUsers,
    CloseIgnoredUsers,
    UnignoreEntry(String, Option<String>, String),
    ClearAllIgnoredUsers,
    ToggleIgnoreAutoClearMenu,
    SetIgnoreAutoClear(IgnoreAutoClear),
    IgnoredSearchChanged(String),
    IgnoredSearchFocused(bool),
    SelectIgnoredServer(String),
    SelectIgnoredNick(String),
    IgnoredDraftUnignore,
    IgnoredDraftClear,
    SaveIgnoredUsers,
    DiscardIgnoredUsers,
    FontPickerSearchChanged(String),
    UrlModalLoaded((url::Url, Result<data::Preview, data::preview::LoadError>)),
    CloseUrlPreviewModal,
    OpenUrlExternal(String),
}

#[derive(Debug)]
pub enum Event {
    ConfigReloaded(Result<Config, config::Error>),
    ReloadThemes,
    QuitServer(Server, Option<String>),
    IrcError(anyhow::Error),
    Exit,
    OpenUrl(String, bool),
    OpenAbout {
        version: String,
        commit: String,
        system_information: Option<iced::system::Information>,
    },
    OpenServer(String),
    ImagePreview(Image),
    ToggleFullscreen,
    Remove(Server),
    PromptBeforeFileUpload {
        upload_url: String,
        has_credentials: bool,
        window: window::Id,
    },
}

impl Dashboard {
    fn close_all_right_subviews(&mut self) {
        self.theme_picker_open = false;
        self.font_picker_families = None;
        self.font_picker_prev = None;
        self.wallpaper_color_panel_open = false;
        self.ignored_users_open = false;
    }
    fn set_focused_right_panel_mode(
        &mut self,
        mode: crate::buffer::right_panel::Mode,
    ) {
        if let Some((_, _, pane)) = self.panes.get_focused_mut() {
            match &mut pane.buffer {
                Buffer::Channel(ch) => {
                    ch.right_panel.mode = mode;
                    ch.nicklist_pinned =
                        mode != crate::buffer::right_panel::Mode::Hidden;
                }
                Buffer::Query(q) => {
                    q.right_panel.mode = mode;
                    q.right_panel_pinned =
                        mode != crate::buffer::right_panel::Mode::Hidden;
                }
                Buffer::Server(srv) => {
                    srv.right_panel.mode = mode;
                }
                _ => {}
            }
        }
    }
    pub fn empty(
        main_window: &Window,
        config: &Config,
    ) -> (Self, Task<Message>) {
        let (main_panes, pane) =
            pane_grid::State::new(Pane::new(Buffer::empty()));

        let (sidebar, sidebar_task) = Sidebar::new(true);

        let dashboard = Dashboard {
            panes: Panes {
                main_window: main_window.id,
                main: main_panes,
                popout: HashMap::new(),
                focus: Focus {
                    window: main_window.id,
                    pane,
                },
                focus_history: VecDeque::new(),
            },
            side_menu: sidebar,
            models: model::Manager::default(),
            last_changed: None,
            command_bar: None,
            command_bar_window: None,
            file_transfers: file_transfer::Manager::default(),
            theme_editor: None,
            previews: preview::Collection::default(),
            previews_cache: Arc::new(preview_cache(&config.preview)),
            server_icons: server_icon::Manager::default(),
            typing_animation: None,
            http_client: http_client_from_config(config).map(Arc::new),
            buffer_settings: dashboard::BufferSettings::default(),
            filehost: filehost::Manager::new(),
            reloading_config: false,
            pending_navigation: None,
            last_activity: Some(Instant::now()),
            last_channel: None,
            pending_focus_frames: 2,
            nicklist_auto_hide: matches!(
                load_graphical_panel_mode(),
                TerminalZoneMode::Auto
            ),
            auto_focused_initial_channel: false,
            buffer_history: VecDeque::new(),
            font_picker_families: None,
            font_picker_prev: None,
            add_server_form: None,
            is_fullscreen: false,
            show_recents_bar: true,
            imgur_client_id_input: load_imgur_client_id(),
            wallpaper_mode: load_wallpaper_mode(),
            wallpaper_color_panel_open: false,
            wallpaper_tab: match load_wallpaper_mode() {
                WallpaperMode::None | WallpaperMode::Line => WallpaperTab::Off,
                WallpaperMode::Image(_, _) => WallpaperTab::Image,
                WallpaperMode::Color(_, _) => WallpaperTab::Color,
            },
            wallpaper_color_input: match load_wallpaper_mode() {
                WallpaperMode::Color(c, _) => c,
                _ => "#121A24".to_string(),
            },
            wallpaper_color_target_chat: match load_wallpaper_mode() {
                WallpaperMode::Color(_, chat_only)
                | WallpaperMode::Image(_, chat_only) => chat_only,
                _ => false,
            },
            wallpaper_color_brightness: 0.5,
            chat_border_line: load_chat_border_line(),
            buttons_auto_hide: matches!(
                load_graphical_buttons_mode(),
                TerminalZoneMode::Auto
            ),
            terminal_skin: terminal_skin_enabled(),
            terminal_topic_mode: load_terminal_topic_mode(),
            terminal_buttons_mode: load_terminal_buttons_mode(),
            terminal_panel_mode: load_terminal_panel_mode(),
            terminal_inbox_mode: load_terminal_inbox_mode(),
            terminal_emojis_mode: load_terminal_emojis_mode(),
            graphical_topic_mode: load_graphical_topic_mode(),
            graphical_panel_mode: load_graphical_panel_mode(),
            graphical_buttons_mode: load_graphical_buttons_mode(),
            graphical_inbox_mode: load_graphical_inbox_mode(),
            graphical_emojis_mode: load_graphical_emojis_mode(),
            graphical_nick_button: load_graphical_nick_button(),
            graphical_line_skin: load_graphical_line_skin(),
            title_bar_mode: load_title_bar_mode(),
            theme_picker_open: false,
            theme_picker_selected_slot: 2,
            size_app_menu_open: false,
            size_app_custom_mode: false,
            size_app_custom_input: format!(
                "{}",
                f32::from(config.scale_factor)
            ),
            font_size_menu_open: false,
            font_size_custom_mode: false,
            font_size_custom_input: format!(
                "{}",
                config.font.size.map_or(19, u8::from)
            ),
            custom_theme_bg_input: load_custom_theme_hexes().0,
            custom_theme_bubble_input: load_custom_theme_hexes().1,
            custom_theme_accent_input: load_custom_theme_hexes().2,
            font_color_menu_open: false,
            font_color_custom_mode: false,
            font_color_custom_input: load_custom_font_color()
                .map_or_else(|| "#e8e6e3".to_string(), |(h, _)| h),
            custom_mention_color_input: load_custom_chat_colors().0,
            custom_self_msg_color_input: load_custom_chat_colors().1,
            custom_action_color_input: load_custom_chat_colors().2,
            change_nick_mode: false,
            change_nick_input: String::new(),
            translate_enabled: load_feature_flags().0,
            translate_installing: false,
            reactions_enabled: load_feature_flags().1,
            allow_messages_mode: load_allow_messages_mode(),
            allow_messages_menu_open: false,
            ignored_users_open: false,
            ignore_auto_clear_menu_open: false,
            ignore_auto_clear: load_ignore_auto_clear(),
            ignored_search_query: String::new(),
            ignored_search_focused: false,
            ignored_selected_server: None,
            ignored_draft_nicks: Vec::new(),
            ignored_selected_nick: None,
            url_preview_modal: None,
            add_server_panel_search: String::new(),
            font_picker_search: String::new(),
            theme_picker_search: String::new(),
        };

        let sidebar_task = sidebar_task.map(Message::Sidebar);
        (dashboard, sidebar_task)
    }
    pub fn restore(
        mut dashboard: data::Dashboard,
        storage: &mut storage::Manager,
        config: &Config,
        main_window: &Window,
    ) -> (Self, Task<Message>) {
        if !config.pane.restore_on_launch {
            dashboard.pane = data::Pane::Empty;
            dashboard.popout_panes.clear();
            dashboard.focus_buffer = None;
        }

        Dashboard::from_data(dashboard, storage, config, main_window)
    }
    pub fn buffers_context(&self) -> &dyn BuffersContext {
        &self.panes
    }

    pub fn buffers_context_snapshot(&self) -> BuffersContextSnapshot {
        self.panes.buffers_context_snapshot()
    }

    pub fn get_focused(&self) -> Option<(window::Id, pane_grid::Pane, &Pane)> {
        self.panes.get_focused()
    }

    pub fn get_focused_mut(
        &mut self,
    ) -> Option<(window::Id, pane_grid::Pane, &mut Pane)> {
        self.panes.get_focused_mut()
    }

    pub fn update_channel_discoveries(
        &self,
        clients: &mut client::Map,
        server: &data::Server,
    ) {
        if let Some(pane) = self.panes.iter().find_map(|(_, _, pane)| {
            if let Some(data::Buffer::Internal(
                buffer::Internal::ChannelDiscovery(Some(pane_server)),
            )) = pane.buffer.data()
                && pane_server == *server
            {
                Some(pane)
            } else {
                None
            }
        }) {
            Self::send_list_command_if_needed(server, pane, clients);
        }
    }

    pub fn refresh_cache_limits(&mut self, config: &Config) {
        self.previews_cache = Arc::new(preview_cache(&config.preview));
    }

    fn cleanup_preview_state(
        &mut self,
        url: &url::Url,
        modal_state: Option<UrlPreviewModalState>,
    ) -> Task<Message> {
        let from_collection = match self.previews.remove(url) {
            Some(preview::State::Loaded(preview)) => Some(preview),
            _ => None,
        };

        let from_modal = match modal_state {
            Some(UrlPreviewModalState::Loaded(preview)) => Some(preview),
            _ => None,
        };

        let preview = from_collection.or(from_modal);
        let url_owned = url.clone();
        let cache = self.previews_cache.clone();

        Task::perform(
            data::preview::cleanup_preview_files(preview, url_owned, cache),
            |()| {
                Message::SelectedText(
                    vec![],
                    clipboard::ClipboardKind::Standard,
                )
            },
        )
    }

    pub fn reload_visible_previews(
        &mut self,
        clients: &client::Map,
        config: &Config,
    ) -> Task<Message> {
        Task::batch(
            self.visible_preview_urls_with_preview_clients(
                clients,
                &config.preview,
            )
            .into_iter()
            .map(|(url, client)| {
                Task::perform(
                    data::preview::load(
                        url.clone(),
                        client.clone(),
                        config.preview.clone(),
                        self.previews_cache.clone(),
                    ),
                    move |result| Message::LoadPreview((url.clone(), result)),
                )
            }),
        )
    }

    pub fn update(
        &mut self,
        message: Message,
        clients: &mut client::Map,
        controllers: &mut stream::Map,
        servers: &server::Map,
        storage: &mut storage::Manager,
        theme: &mut Theme,
        version: &Version,
        config: &Config,
        main_window: &Window,
        focused_window: &Option<iced::window::Id>,
    ) -> (Task<Message>, Option<Event>) {
        self.last_activity = Some(Instant::now());

        match message {
            Message::Pane(window, message) => {
                match message {
                    pane::Message::PaneClicked(pane) => {
                        return (self.focus_pane(window, pane), None);
                    }
                    pane::Message::PaneResized(pane_grid::ResizeEvent {
                        split,
                        ratio,
                    }) => {
                        // Pane grid interactions only enabled for main window panegrid
                        self.panes.main.resize(split, ratio);
                        self.last_changed = Some(Instant::now());
                    }
                    pane::Message::PaneDragged(
                        pane_grid::DragEvent::Dropped { pane, target },
                    ) => {
                        // Pane grid interactions only enabled for main window panegrid
                        self.panes.main.drop(pane, target);
                        self.last_changed = Some(Instant::now());
                    }
                    pane::Message::PaneDragged(_) => {}
                    pane::Message::ClosePane => {
                        return (
                            self.close_pane(
                                clients,
                                storage,
                                config,
                                self.panes.focus.window,
                                self.panes.focus.pane,
                            ),
                            None,
                        );
                    }
                    pane::Message::SplitPane(axis) => {
                        return (self.split_pane(axis), None);
                    }
                    pane::Message::Buffer(id, message) => {
                        let buffers_context_snapshot =
                            self.panes.buffers_context_snapshot();

                        if let Some(pane) = self.panes.get_mut(window, id) {
                            let (command, event) = pane.buffer.update(
                                message,
                                clients,
                                &buffers_context_snapshot,
                                focused_window,
                                &self.models,
                                storage,
                                &self.previews,
                                &mut self.file_transfers,
                                config,
                            );

                            let task = command.map(move |message| {
                                Message::Pane(
                                    window,
                                    pane::Message::Buffer(id, message),
                                )
                            });

                            let Some(event) = event else {
                                return (task, None);
                            };

                            let (buffer_task, buffer_event) = self
                                .handle_buffer_event(
                                    window,
                                    id,
                                    event,
                                    clients,
                                    controllers,
                                    storage,
                                    config,
                                    focused_window,
                                );

                            return (
                                Task::batch(vec![task, buffer_task]),
                                buffer_event,
                            );
                        }
                    }
                    pane::Message::ToggleShowUserList => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                        {
                            if let Some(buffer) = pane.buffer.data() {
                                let settings = self.buffer_settings.entry(
                                    &buffer,
                                    Some(config.buffer.clone().into()),
                                );
                                settings.channel.nicklist.toggle_visibility();
                            }

                            self.last_changed = Some(Instant::now());
                            return (Task::none(), None);
                        }
                    }
                    pane::Message::ToggleShowTopic => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                        {
                            if let Some(buffer) = pane.buffer.data() {
                                let settings = self.buffer_settings.entry(
                                    &buffer,
                                    Some(config.buffer.clone().into()),
                                );
                                settings
                                    .channel
                                    .topic_banner
                                    .toggle_visibility();
                            }

                            self.last_changed = Some(Instant::now());
                            return (Task::none(), None);
                        }
                    }
                    pane::Message::MaximizePane => self.maximize_pane(),
                    pane::Message::Popout => {
                        return (
                            self.popout_pane(clients, storage, config),
                            None,
                        );
                    }
                    pane::Message::Merge => {
                        return (
                            self.merge_pane(clients, storage, config),
                            None,
                        );
                    }
                    pane::Message::ScrollToBottom => {
                        let Focus { window, pane } = self.panes.focus;

                        if let Some(state) = self.panes.get_mut(window, pane) {
                            let task = state
                                .buffer
                                .scroll_to_end(storage, config)
                                .map(move |message| {
                                    Message::Pane(
                                        window,
                                        pane::Message::Buffer(pane, message),
                                    )
                                });

                            if config.buffer.mark_as_read.on_scroll_to_bottom
                                && let Some(kind) = state
                                    .buffer
                                    .data()
                                    .and_then(history::Kind::from_buffer)
                            {
                                storage.mark_as_read(kind);
                            }

                            return (task, None);
                        }
                    }
                    pane::Message::ScrollToBacklog => {
                        let Focus { window, pane } = self.panes.focus;

                        if let Some(state) = self.panes.get_mut(window, pane) {
                            let task = state
                                .buffer
                                .scroll_to_backlog(
                                    &self.models,
                                    storage,
                                    config,
                                    true,
                                )
                                .map(move |message| {
                                    Message::Pane(
                                        window,
                                        pane::Message::Buffer(pane, message),
                                    )
                                });

                            return (task, None);
                        }
                    }
                    pane::Message::MarkAsRead => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                            && let Some(kind) = pane
                                .buffer
                                .data()
                                .and_then(history::Kind::from_buffer)
                        {
                            storage.mark_as_read(kind);
                        }
                    }
                    pane::Message::ClearBuffer => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                            && let Some(kind) = pane
                                .buffer
                                .data()
                                .and_then(history::Kind::from_buffer)
                        {
                            storage.clear_model(kind);

                            return (Task::none(), None);
                        }
                    }
                    pane::Message::ContentResized(id, size) => {
                        if let Some(state) = self.panes.get_mut(window, id) {
                            state.size = size;
                            state.buffer.update_pane_size(
                                size,
                                &self.models,
                                storage,
                                config,
                            );
                        }
                    }
                    pane::Message::Modal(id, message) => {
                        let (task, buffer_event) = {
                            let buffers_context_snapshot =
                                self.panes.buffers_context_snapshot();

                            let Some(pane) = self.panes.get_mut(window, id)
                            else {
                                return (Task::none(), None);
                            };

                            let Some(event) = pane
                                .modal
                                .as_mut()
                                .and_then(|modal| modal.update(message))
                            else {
                                return (Task::none(), None);
                            };

                            match event {
                                modal::Event::ToggleReaction {
                                    msgid,
                                    text,
                                    unreact,
                                } => {
                                    pane.close_buffer_modal();

                                    let Some(buffer_message) = pane
                                        .buffer
                                        .reaction_message(msgid, text, unreact)
                                    else {
                                        return (self.refocus_pane(), None);
                                    };

                                    let (command, event) = pane.buffer.update(
                                        buffer_message,
                                        clients,
                                        &buffers_context_snapshot,
                                        focused_window,
                                        &self.models,
                                        storage,
                                        &self.previews,
                                        &mut self.file_transfers,
                                        config,
                                    );

                                    let task = self.refocus_pane().chain(
                                        command.map(move |message| {
                                            Message::Pane(
                                                window,
                                                pane::Message::Buffer(
                                                    id, message,
                                                ),
                                            )
                                        }),
                                    );

                                    (task, event)
                                }
                                modal::Event::RedactReason {
                                    msgid,
                                    reason,
                                } => {
                                    pane.close_buffer_modal();

                                    if let Some(buffer) = pane.buffer.upstream()
                                        && let Some(target) = buffer.target()
                                    {
                                        let command = command::Irc::Redact {
                                            target: target.to_string(),
                                            msgid: msgid.clone(),
                                            reason: if reason.is_empty() {
                                                None
                                            } else {
                                                Some(reason.clone())
                                            },
                                        };

                                        let input: data::Input =
                                            data::Input::from_command(
                                                buffer.clone(),
                                                command,
                                            );

                                        if let Some(encoded) = input.encoded() {
                                            clients.send_from_buffer(
                                                &input.buffer,
                                                encoded,
                                                TokenPriority::User,
                                            );
                                        }
                                    }

                                    (self.refocus_pane(), None)
                                }
                            }
                        };

                        let Some(event) = buffer_event else {
                            return (task, None);
                        };

                        let (buffer_task, buffer_event) = self
                            .handle_buffer_event(
                                window,
                                id,
                                event,
                                clients,
                                controllers,
                                storage,
                                config,
                                focused_window,
                            );

                        return (
                            Task::batch(vec![task, buffer_task]),
                            buffer_event,
                        );
                    }
                    pane::Message::CloseBufferModal(id) => {
                        if let Some(state) = self.panes.get_mut(window, id) {
                            state.close_buffer_modal();
                        }
                        return (self.refocus_pane(), None);
                    }
                }
            }
            Message::Sidebar(message) => {
                let (command, event) = self.side_menu.update(message);

                let Some(event) = event else {
                    return (command.map(Message::Sidebar), None);
                };

                let (event_task, events) = match event {
                    sidebar::Event::OpenEmptyBuffer => {
                                        self.add_server_form = None;
                        self.font_picker_families = None;
                                        self.theme_picker_open = false;
                                        self.ignored_users_open = false;
                                        self.auto_focused_initial_channel = true;
                        let Focus { window, pane } = self.panes.focus;
                        if let Some(state) = self.panes.get_mut(window, pane) {
                            Dashboard::close_buffer(
                                &state.buffer,
                                clients,
                                storage,
                                config,
                                true,
                            );
                            state.buffer = Buffer::Empty(
                                crate::buffer::empty::Empty::manual(),
                            );
                        }
                        (Task::none(), None)
                    }
                    sidebar::Event::OpenAddServer => {
                        if self.add_server_form.is_some() {
                            self.add_server_form = None;
                            (Task::none(), None)
                        } else {
                            let form = AddServerForm::default();
                            let first_id = form.field_ids[0].clone();
                            self.add_server_form = Some(form);
                            (iced::widget::operation::focus(first_id), None)
                        }
                    }
                    sidebar::Event::RemoveServer(srv) => {
                        let name = srv.name.to_string();
                        let _ = remove_server_from_config(&name);
                        (
                            self.reload_config(),
                            Some(Event::QuitServer(
                                srv,
                                config
                                    .buffer
                                    .commands
                                    .quit
                                    .default_reason
                                    .clone(),
                            )),
                        )
                    }
                    sidebar::Event::OpenFontPicker => {
                        self.font_picker_search.clear();
                        if self.font_picker_families.is_some()
                            || self.ignored_users_open
                        {
                            self.font_picker_families = None;
                                                self.font_picker_prev = None;
                        } else {
                            let cur_fam = load_mode_font_family();
                            let cur_size =
                                config.font.size.map_or(19, u8::from);
                            let cur_col =
                                self.font_color_custom_input.trim().to_string();
                            self.font_picker_prev =
                                Some((cur_fam, cur_size, cur_col));
                            self.font_picker_families =
                                Some(filter_unique_regular_families(
                                    crate::font::available_system_families(
                                        1000,
                                    ),
                                ));
                        }
                        (Task::none(), None)
                    }
                    sidebar::Event::CloseAllQueries(server, queries) => (
                        self.leave_all_queries(
                            clients, storage, config, server, queries,
                        ),
                        None,
                    ),
                    sidebar::Event::QuitApplication => {
                        (Task::none(), Some(Event::Exit))
                    }
                    sidebar::Event::New(buffer) => (
                        self.open_buffer(
                            buffer,
                            BufferAction::NewPane,
                            clients,
                            storage,
                            config,
                        ),
                        None,
                    ),
                    sidebar::Event::Popout(buffer) => (
                        self.open_buffer(
                            buffer,
                            BufferAction::NewWindow,
                            clients,
                            storage,
                            config,
                        ),
                        None,
                    ),
                    sidebar::Event::Focus(window, pane) => {
                        (self.focus_pane(window, pane), None)
                    }
                    sidebar::Event::Close(window, pane) => {
                        if let Some(state) = self.panes.get(window, pane)
                            && let Some(buffer::Upstream::Server(srv)) =
                                state.buffer.upstream()
                        {
                            self.side_menu.show_server_tabs.remove(srv);
                        }
                        (
                            self.close_pane(
                                clients, storage, config, window, pane,
                            ),
                            None,
                        )
                    }
                    sidebar::Event::Swap(window, pane) => {
                        (self.swap_pane_with_focus(window, pane), None)
                    }
                    sidebar::Event::Detach(buffer) => {
                        if let Some((server, target)) =
                            buffer.into_server_target()
                        {
                            (
                                self.leave_server_target(
                                    clients,
                                    storage,
                                    config,
                                    server,
                                    target,
                                    Some("detach".to_string()),
                                ),
                                None,
                            )
                        } else {
                            (Task::none(), None)
                        }
                    }
                    sidebar::Event::Leave(buffer) => {
                        self.leave_buffer(clients, storage, config, buffer)
                    }
                    sidebar::Event::ToggleCommandBar => (
                        self.toggle_command_bar(
                            servers,
                            clients,
                            &closed_upstream_buffers(self, clients),
                            version,
                            config,
                            theme,
                        ),
                        None,
                    ),
                    sidebar::Event::ReloadConfigFile => {
                        (self.save_config_editor_or_reload_config(), None)
                    }
                    sidebar::Event::OpenDocumentation => {
                        let _ = open_url::open(WIKI_WEBSITE);
                        (Task::none(), None)
                    }
                    sidebar::Event::OpenAbout {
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
                    sidebar::Event::OpenChannelDiscovery(server) => {
                        if let Some(pane) = self
                            .panes
                            .get(self.panes.focus.window, self.panes.focus.pane)
                        {
                            Self::send_list_command_if_needed(
                                &server, pane, clients,
                            );
                        }

                        (
                            self.open_buffer(
                                buffer::Internal::ChannelDiscovery(Some(
                                    server,
                                ))
                                .into(),
                                config.actions.buffer.open_internal,
                                clients,
                                storage,
                                config,
                            ),
                            None,
                        )
                    }
                    sidebar::Event::OpenServerStatus(server) => (
                        self.open_buffer(
                            buffer::Upstream::Server(server).into(),
                            BufferAction::ReplacePane,
                            clients,
                            storage,
                            config,
                        ),
                        None,
                    ),
                    sidebar::Event::PaneSaveConfig => {
                        if let Some(task) = self.save_config_editor(false) {
                            (task, None)
                        } else {
                            (Task::none(), None)
                        }
                    }
                    sidebar::Event::CycleSidebarPosition => {
                        if self.side_menu.hidden {
                            self.side_menu.hidden = false;
                            self.side_menu.has_unread_pm = false;
                            self.last_changed = Some(Instant::now());

                            let _ = set_sidebar_hidden_in_config(false);
                            if let Err(err) =
                                set_sidebar_position_in_config("left")
                            {
                                log::error!(
                                    "Failed to update sidebar position in config.toml: {err}"
                                );
                                (Task::none(), None)
                            } else {
                                (self.reload_config(), None)
                            }
                        } else {
                            match config.sidebar.position {
                                data::config::sidebar::Position::Left => {
                                    if let Err(err) =
                                        set_sidebar_position_in_config("bottom")
                                    {
                                        log::error!(
                                            "Failed to update sidebar position in config.toml: {err}"
                                        );
                                        (Task::none(), None)
                                    } else {
                                        (self.reload_config(), None)
                                    }
                                }
                                data::config::sidebar::Position::Bottom => {
                                    if let Err(err) =
                                        set_sidebar_position_in_config("right")
                                    {
                                        log::error!(
                                            "Failed to update sidebar position in config.toml: {err}"
                                        );
                                        (Task::none(), None)
                                    } else {
                                        (self.reload_config(), None)
                                    }
                                }
                                data::config::sidebar::Position::Right
                                | data::config::sidebar::Position::Top => {
                                    self.side_menu.hidden = true;
                                    self.last_changed = Some(Instant::now());
                                    let _ = set_sidebar_hidden_in_config(true);
                                    (Task::none(), None)
                                }
                            }
                        }
                    }

                    sidebar::Event::CycleMessageStyle => {
                        let to_bubble = !matches!(
                            config.buffer.nickname.alignment,
                            data::buffer::Alignment::Top
                        );

                        if let Err(err) = set_message_style_in_config(to_bubble)
                        {
                            log::error!(
                                "Failed to update message style in config.toml: {err}"
                            );
                            (Task::none(), None)
                        } else {
                            (self.reload_config(), None)
                        }
                    }
                    sidebar::Event::ClearBuffer(buffer) => {
                        let kind = history::Kind::from_upstream_buffer(buffer);
                        storage.clear_model(kind);

                        (Task::none(), None)
                    }
                    sidebar::Event::Connect(server) => {
                        connect_server(server, controllers, servers);

                        (Task::none(), None)
                    }
                    sidebar::Event::DisableAutoconnect(server) => {
                        controllers.disable_autoconnect(&server);

                        (Task::none(), None)
                    }
                    sidebar::Event::Remove(server) => {
                        (Task::none(), Some(Event::Remove(server)))
                    }
                    sidebar::Event::Replace(buffer) => {
                                        if !matches!(
                            buffer,
                            data::Buffer::Upstream(buffer::Upstream::Server(_))
                        ) && let Some(srv) =
                            buffer.upstream().map(|u| u.as_server())
                        {
                            self.side_menu.show_server_tabs.remove(srv);
                        }
                        (
                            self.open_buffer(
                                buffer,
                                BufferAction::ReplacePane,
                                clients,
                                storage,
                                config,
                            ),
                            None,
                        )
                    }
                    sidebar::Event::PaneClearBuffer => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                            && let Some(kind) = pane
                                .buffer
                                .data()
                                .and_then(history::Kind::from_buffer)
                        {
                            storage.clear_model(kind);
                        }
                        (Task::none(), None)
                    }
                    sidebar::Event::PaneToggleNicklistAutoHide => {
                        self.nicklist_auto_hide = !self.nicklist_auto_hide;

                        for (_, _, pane) in self.panes.iter_mut() {
                            match &mut pane.buffer {
                                Buffer::Channel(channel) => {
                                    channel.reset_nicklist_auto_hide();
                                }
                                Buffer::Query(query) => {
                                    query.reset_panel_auto_hide();
                                }
                                _ => {}
                            }
                        }

                        (self.refocus_pane(), None)
                    }

                    sidebar::Event::PaneToggleUserList => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                        {
                            if let Some(buffer) = pane.buffer.data() {
                                let settings = self.buffer_settings.entry(
                                    &buffer,
                                    Some(config.buffer.clone().into()),
                                );
                                settings.channel.nicklist.toggle_visibility();
                            }
                            self.last_changed = Some(Instant::now());
                        }
                        (Task::none(), None)
                    }
                    sidebar::Event::UploadFile => {
                                        let key = self.imgur_client_id_input.trim().to_string();
                        let client_id = if key.is_empty() {
                            load_imgur_client_id()
                        } else {
                            key
                        };
                        (
                            Task::perform(
                                crate::buffer::pick_and_upload_smart_with_client_id(
                                    client_id,
                                ),
                                Message::MediaUploaded,
                            ),
                            None,
                        )
                    }

                    sidebar::Event::SendTranslatedEnglish => {
                        if let Some((window, pane, _)) = self.get_focused() {
                            (
                                Task::done(Message::Pane(
                                    window,
                                    pane::Message::Buffer(
                                        pane,
                                        buffer::Message::SendTranslatedEnglish,
                                    ),
                                )),
                                None,
                            )
                        } else {
                            (Task::none(), None)
                        }
                    }
                };

                let window = main_window.id;

                return (
                    Task::batch(vec![
                        context_menu::close(convert::identity).map(
                            move |any_closed| {
                                Message::CloseContextMenu(window, any_closed)
                            },
                        ),
                        event_task,
                        command.map(Message::Sidebar),
                    ]),
                    events,
                );
            }
            Message::SelectedText(contents, clipboard_kind) => {
                let mut last_y_range: Option<RangeInclusive<f32>> = None;
                let contents = contents.into_iter().fold(
                    String::new(),
                    |acc, (y_range, content)| {
                        let content = if let Some(last_y_range) = &last_y_range
                        {
                            // If the widget's y ranges do not overlap, then add
                            // a new line before appending the selected content.
                            let new_line = if y_range.start()
                                < last_y_range.end()
                                && last_y_range.start() < y_range.end()
                            {
                                ""
                            } else {
                                "\n"
                            };

                            format!("{acc}{new_line}{content}")
                        } else {
                            content
                        };

                        last_y_range = Some(y_range);

                        content
                    },
                );

                let _ = clipboard_kind;
                if !contents.is_empty() {
                    return (
                        Task::batch([
                            clipboard::write(contents.clone()).discard(),
                            clipboard::write_primary(contents).discard(),
                        ]),
                        None,
                    );
                }
            }
            Message::DashboardSaved(Ok(())) => {
                log::debug!("dashboard saved");
            }
            Message::DashboardSaved(Err(error)) => {
                log::warn!("error saving dashboard: {error}");
            }
            Message::MediaUploaded(Ok(url)) => {
                if let Some((_, _, pane)) = self.panes.get_focused_mut() {
                    match &mut pane.buffer {
                        crate::buffer::Buffer::Channel(channel) => {
                            channel.input_view.insert_text(&url);
                        }
                        crate::buffer::Buffer::Query(query) => {
                            query.input_view.insert_text(&url);
                        }
                        crate::buffer::Buffer::Server(server) => {
                            server.input_view.insert_text(&url);
                        }
                        _ => {}
                    }
                }
                return (self.refocus_pane(), None);
            }
            Message::MediaUploaded(Err(err)) => {
                log::error!("Error subiendo archivo: {err}");
                if err != "Selección cancelada"
                    && let Some((_, _, pane)) = self.panes.get_focused_mut()
                {
                    let msg = format!("[Error upload: {err}]");
                    match &mut pane.buffer {
                        crate::buffer::Buffer::Channel(channel) => {
                            channel.input_view.insert_text(&msg);
                        }
                        crate::buffer::Buffer::Query(query) => {
                            query.input_view.insert_text(&msg);
                        }
                        crate::buffer::Buffer::Server(server) => {
                            server.input_view.insert_text(&msg);
                        }
                        _ => {}
                    }
                }
                return (self.refocus_pane(), None);
            }

            Message::AutoFocusInitialChannel(channel) => {
                if self.panes.get_focused().is_some_and(|(_, _, pane)| {
                    matches!(pane.buffer, Buffer::Empty(_))
                }) {
                    let task = self.open_buffer(
                        data::Buffer::Upstream(channel),
                        BufferAction::ReplacePane,
                        clients,
                        storage,
                        config,
                    );

                    return (task, None);
                }
                return (Task::none(), None);
            }
            Message::CloseFontPicker | Message::DiscardFontPicker => {
                if let Some((prev_fam, prev_size, prev_col)) =
                    self.font_picker_prev.take()
                {
                    save_mode_font_family(&prev_fam);
                    let mut cfg = config.font.clone();
                    cfg.family = Some(prev_fam.clone());
                    font::set(&cfg);
                    let _ = set_font_family_in_config(&prev_fam);
                    let _ = set_font_size_in_config(prev_size);
                    self.font_color_custom_input = prev_col.clone();
                    if prev_col.eq_ignore_ascii_case("#e8e6e3") {
                        save_custom_font_color("");
                    } else {
                        save_custom_font_color(&prev_col);
                    }
                }
                self.font_picker_families = None;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.font_picker_search.clear();
                return (self.reload_config(), None);
            }
            Message::SaveFontPicker => {
                let current_fam = load_mode_font_family();
                let _ = set_font_family_in_config(&current_fam);
                self.font_picker_families = None;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.font_picker_prev = None;
                self.font_picker_search.clear();
                return (self.reload_config(), None);
            }
            Message::SelectFontFamily(family) => {
                save_mode_font_family(&family);
                let mut preview_cfg = config.font.clone();
                preview_cfg.family = Some(family);
                font::set(&preview_cfg);
                return (Task::none(), None);
            }
            Message::Task(message) => {
                let Some(command_bar) = &mut self.command_bar else {
                    return (Task::none(), None);
                };

                match command_bar.update(message) {
                    Some(command_bar::Event::ThemePreview(preview)) => {
                        match preview {
                            Some(preview) => *theme = theme.preview(preview),
                            None => *theme = theme.selected(),
                        }
                    }
                    Some(command_bar::Event::Command(command)) => {
                        let (command, event) = self.handle_command_bar_command(
                            command,
                            clients,
                            controllers,
                            servers,
                            storage,
                            theme,
                            config,
                            main_window,
                        );

                        return (
                            Task::batch(vec![
                                command,
                                self.toggle_command_bar(
                                    servers,
                                    clients,
                                    &closed_upstream_buffers(self, clients),
                                    version,
                                    config,
                                    theme,
                                ),
                            ]),
                            event,
                        );
                    }
                    Some(command_bar::Event::Unfocused) => {
                        return (
                            self.toggle_command_bar(
                                servers,
                                clients,
                                &closed_upstream_buffers(self, clients),
                                version,
                                config,
                                theme,
                            ),
                            None,
                        );
                    }
                    None => {}
                }
            }
            Message::Shortcut(shortcut, repeat) => {
                use shortcut::Command::*;

                // Only works on main window / pane_grid
                let mut move_focus = |direction: pane_grid::Direction| {
                    let Focus { window, pane } = self.panes.focus;

                    if window == self.main_window()
                        && let Some(adjacent) =
                            self.panes.main.adjacent(pane, direction)
                    {
                        return self.focus_pane(window, adjacent);
                    }

                    Task::none()
                };

                match shortcut {
                    MoveUp => {
                        return (move_focus(pane_grid::Direction::Up), None);
                    }
                    MoveDown => {
                        return (move_focus(pane_grid::Direction::Down), None);
                    }
                    MoveLeft => {
                        return (move_focus(pane_grid::Direction::Left), None);
                    }
                    MoveRight => {
                        return (move_focus(pane_grid::Direction::Right), None);
                    }
                    NewHorizontalBuffer => {
                        return (
                            self.new_pane(pane_grid::Axis::Horizontal),
                            None,
                        );
                    }
                    NewVerticalBuffer => {
                        return (
                            self.new_pane(pane_grid::Axis::Vertical),
                            None,
                        );
                    }
                    CloseBuffer => {
                        let Focus { window, pane } = self.panes.focus;

                        return (
                            self.close_pane(
                                clients, storage, config, window, pane,
                            ),
                            None,
                        );
                    }
                    MaximizeBuffer => {
                        let Focus { window, pane } = self.panes.focus;
                        // Only main window has >1 pane to maximize
                        if window == self.main_window() {
                            self.panes.main.maximize(pane);
                        }
                    }
                    RestoreBuffer => {
                        self.panes.main.restore();
                    }
                    CycleNextBuffer => {
                        let cycle_buffers = self.side_menu.visible_buffers(
                            servers,
                            clients,
                            &self.models,
                            &self.panes,
                            config,
                            self.buffer_settings.show_muted,
                            config.actions.sidebar.cycle.include_collapsed(),
                        );

                        let open_buffers = open_buffers(self);

                        if let Some((_, _, state)) =
                            self.panes.get_focused_mut()
                            && let Some(buffer) = cycle_next_buffer(
                                state.buffer.data().as_ref(),
                                cycle_buffers,
                                &open_buffers,
                            )
                        {
                            return (
                                self.open_buffer(
                                    buffer,
                                    BufferAction::ReplacePane,
                                    clients,
                                    storage,
                                    config,
                                ),
                                None,
                            );
                        }
                    }
                    CyclePreviousBuffer => {
                        let cycle_buffers = self.side_menu.visible_buffers(
                            servers,
                            clients,
                            &self.models,
                            &self.panes,
                            config,
                            self.buffer_settings.show_muted,
                            config.actions.sidebar.cycle.include_collapsed(),
                        );

                        let open_buffers = open_buffers(self);

                        if let Some((_, _, state)) =
                            self.panes.get_focused_mut()
                            && let Some(buffer) = cycle_previous_buffer(
                                state.buffer.data().as_ref(),
                                cycle_buffers,
                                &open_buffers,
                            )
                        {
                            return (
                                self.open_buffer(
                                    buffer,
                                    BufferAction::ReplacePane,
                                    clients,
                                    storage,
                                    config,
                                ),
                                None,
                            );
                        }
                    }
                    LeaveBuffer => {
                        if let Some((_, _, state)) =
                            self.panes.get_focused_mut()
                            && let Some(buffer) =
                                state.buffer.upstream().cloned()
                        {
                            return self.leave_buffer(
                                clients, storage, config, buffer,
                            );
                        }
                    }
                    ToggleNicklist => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                        {
                            if let Some(buffer) = pane.buffer.data() {
                                let settings = self.buffer_settings.entry(
                                    &buffer,
                                    Some(config.buffer.clone().into()),
                                );
                                settings.channel.nicklist.toggle_visibility();
                            }

                            self.last_changed = Some(Instant::now());
                            return (Task::none(), None);
                        }
                    }
                    ToggleTopic => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                        {
                            if let Some(buffer) = pane.buffer.data() {
                                let settings = self.buffer_settings.entry(
                                    &buffer,
                                    Some(config.buffer.clone().into()),
                                );
                                settings
                                    .channel
                                    .topic_banner
                                    .toggle_visibility();
                            }

                            self.last_changed = Some(Instant::now());
                            return (Task::none(), None);
                        }
                    }
                    ToggleSidebar => {
                        self.toggle_sidebar();
                    }
                    CommandBar => {
                        return (
                            self.toggle_command_bar(
                                servers,
                                clients,
                                &closed_upstream_buffers(self, clients),
                                version,
                                config,
                                theme,
                            ),
                            None,
                        );
                    }
                    ReloadConfiguration => {
                        return (
                            self.save_config_editor_or_reload_config(),
                            None,
                        );
                    }
                    FileTransfers => {
                        if config.file_transfer.enabled {
                            return (
                                self.toggle_internal_buffer(
                                    clients,
                                    storage,
                                    config,
                                    buffer::Internal::FileTransfers,
                                ),
                                None,
                            );
                        }
                    }
                    Logs => {
                        return (
                            self.toggle_internal_buffer(
                                clients,
                                storage,
                                config,
                                buffer::Internal::Logs,
                            ),
                            None,
                        );
                    }
                    ThemeEditor => {
                        return (
                            self.toggle_theme_editor(main_window, config),
                            None,
                        );
                    }
                    Highlights => {
                        return (
                            self.toggle_internal_buffer(
                                clients,
                                storage,
                                config,
                                buffer::Internal::Highlights,
                            ),
                            None,
                        );
                    }
                    Search => {
                        return (
                            self.toggle_internal_buffer(
                                clients,
                                storage,
                                config,
                                buffer::Internal::Search(None),
                            ),
                            None,
                        );
                    }
                    ToggleFullscreen => {
                        self.is_fullscreen = !self.is_fullscreen;
                        return (
                            window::toggle_fullscreen(),
                            Some(Event::ToggleFullscreen),
                        );
                    }
                    QuitApplication => {
                        return (Task::none(), Some(Event::Exit));
                    }
                    ScrollUpPage => {
                        return (
                            self.panes.get_focused_mut().map_or_else(
                                Task::none,
                                |(window, pane, state)| {
                                    state.buffer.scroll_up_page().map(
                                        move |message| {
                                            Message::Pane(
                                                window,
                                                pane::Message::Buffer(
                                                    pane, message,
                                                ),
                                            )
                                        },
                                    )
                                },
                            ),
                            None,
                        );
                    }
                    ScrollDownPage => {
                        return (
                            self.panes.get_focused_mut().map_or_else(
                                Task::none,
                                |(window, pane, state)| {
                                    state.buffer.scroll_down_page().map(
                                        move |message| {
                                            Message::Pane(
                                                window,
                                                pane::Message::Buffer(
                                                    pane, message,
                                                ),
                                            )
                                        },
                                    )
                                },
                            ),
                            None,
                        );
                    }
                    ScrollToTop => {
                        if config.buffer.chathistory.infinite_scroll
                            && let Some((_, _, state)) =
                                self.panes.get_focused()
                            && let Some(buffer) = state.buffer.data()
                            && let Some(upstream) = buffer.upstream()
                            && let Some(target) = upstream.target()
                        {
                            clients.request_older_chathistory(
                                upstream.as_server(),
                                target,
                                TokenPriority::User,
                                storage,
                            );
                        }

                        return (
                            self.panes.get_focused_mut().map_or_else(
                                Task::none,
                                |(window, id, pane)| {
                                    pane.buffer
                                        .scroll_to_start(storage, config)
                                        .map(move |message| {
                                            Message::Pane(
                                                window,
                                                pane::Message::Buffer(
                                                    id, message,
                                                ),
                                            )
                                        })
                                },
                            ),
                            None,
                        );
                    }
                    ScrollToBottom => {
                        let task = self.panes.get_focused_mut().map_or(
                            Task::none(),
                            |(window, pane, state)| {
                                let task = state
                                    .buffer
                                    .scroll_to_end(storage, config)
                                    .map(move |message| {
                                        Message::Pane(
                                            window,
                                            pane::Message::Buffer(
                                                pane, message,
                                            ),
                                        )
                                    });

                                if config
                                    .buffer
                                    .mark_as_read
                                    .on_scroll_to_bottom
                                    && let Some(kind) = state
                                        .buffer
                                        .data()
                                        .and_then(history::Kind::from_buffer)
                                {
                                    storage.mark_as_read(kind);
                                }

                                task
                            },
                        );

                        return (task, None);
                    }
                    ScrollToBacklog => {
                        let task = self.panes.get_focused_mut().map_or(
                            Task::none(),
                            |(window, pane, state)| {
                                state
                                    .buffer
                                    .scroll_to_backlog(
                                        &self.models,
                                        storage,
                                        config,
                                        true,
                                    )
                                    .map(move |message| {
                                        Message::Pane(
                                            window,
                                            pane::Message::Buffer(
                                                pane, message,
                                            ),
                                        )
                                    })
                            },
                        );

                        return (task, None);
                    }
                    CycleNextUnreadBuffer => {
                        let cycle_buffers =
                            self.side_menu.visible_buffers_with_has_unread(
                                servers,
                                clients,
                                &self.models,
                                &self.panes,
                                config,
                                self.buffer_settings.show_muted,
                                config
                                    .actions
                                    .sidebar
                                    .cycle
                                    .include_collapsed(),
                            );

                        let open_buffers = open_buffers(self);

                        if let Some((_, _, state)) =
                            self.panes.get_focused_mut()
                            && let Some(buffer) = cycle_next_unread_buffer(
                                state.buffer.data().as_ref(),
                                cycle_buffers,
                                &open_buffers,
                            )
                        {
                            return (
                                self.open_buffer(
                                    buffer.clone(),
                                    BufferAction::ReplacePane,
                                    clients,
                                    storage,
                                    config,
                                ),
                                None,
                            );
                        }
                    }
                    CyclePreviousUnreadBuffer => {
                        let cycle_buffers =
                            self.side_menu.visible_buffers_with_has_unread(
                                servers,
                                clients,
                                &self.models,
                                &self.panes,
                                config,
                                self.buffer_settings.show_muted,
                                config
                                    .actions
                                    .sidebar
                                    .cycle
                                    .include_collapsed(),
                            );

                        let open_buffers = open_buffers(self);

                        if let Some((_, _, state)) =
                            self.panes.get_focused_mut()
                            && let Some(buffer) = cycle_previous_unread_buffer(
                                state.buffer.data().as_ref(),
                                cycle_buffers,
                                &open_buffers,
                            )
                        {
                            return (
                                self.open_buffer(
                                    buffer.clone(),
                                    BufferAction::ReplacePane,
                                    clients,
                                    storage,
                                    config,
                                ),
                                None,
                            );
                        }
                    }
                    MarkAsRead => {
                        if let Some((_, _, pane)) = self.panes.get_focused_mut()
                            && let Some(kind) = pane
                                .buffer
                                .data()
                                .and_then(history::Kind::from_buffer)
                        {
                            storage.mark_as_read(kind);
                        }
                    }
                    ConfigEditorSave => {
                        if let Some(task) = self.save_config_editor(true) {
                            return (task, None);
                        }
                    }
                    OpenConfigEditor => {
                        return (
                            self.toggle_internal_buffer(
                                clients,
                                storage,
                                config,
                                buffer::Internal::ConfigEditor,
                            ),
                            None,
                        );
                    }
                    OpenConfigFile => {
                        let _ = open_url::open(Config::path());
                    }
                    ShowMutedBuffers => {
                        self.buffer_settings.show_muted = true;
                    }
                    HideMutedBuffers => {
                        self.buffer_settings.show_muted = false;
                    }
                    FocusUp | FocusDown | FocusLeft | FocusRight => {
                        if let Some((window, pane, state)) =
                            self.panes.get_focused()
                        {
                            let direction = match shortcut {
                                FocusUp => FocusDirection::Up,
                                FocusDown => FocusDirection::Down,
                                FocusLeft => FocusDirection::Left,
                                FocusRight => FocusDirection::Right,
                                _ => unreachable!(),
                            };

                            if let Some(message) = state
                                .buffer
                                .focus_navigate_message(direction, repeat)
                            {
                                return (
                                    Task::done(message).map(move |message| {
                                        Message::Pane(
                                            window,
                                            pane::Message::Buffer(
                                                pane, message,
                                            ),
                                        )
                                    }),
                                    None,
                                );
                            }
                        }
                    }
                }
            }
            Message::FileTransfer(update) => {
                self.file_transfers.update(update, config);
            }
            Message::SendFileSelected(server, to, path) => {
                if let Some(server_handle) = clients.get_server_handle(&server)
                {
                    let query = target::Query::from(&to);

                    if let Some(path) = path
                        && let Some(event) = self.file_transfers.send(
                            file_transfer::SendRequest {
                                to,
                                path,
                                server: server.clone(),
                                server_handle: server_handle.clone(),
                            },
                            config,
                        )
                    {
                        return (
                            self.handle_file_transfer_event(
                                &server,
                                &query,
                                event,
                                clients,
                                storage,
                                config,
                                focused_window,
                            ),
                            None,
                        );
                    }
                }
            }
            Message::CloseContextMenu(window, any_closed) => {
                if !any_closed {
                    if let Some((window, pane, state)) = self.get_focused_mut()
                    {
                        if state.buffer.in_focus_mode()
                            && let Some(msg) =
                                state.buffer.exit_focus_mode_message()
                        {
                            return (
                                Task::done(Message::Pane(
                                    window,
                                    pane::Message::Buffer(pane, msg),
                                )),
                                None,
                            );
                        }
                        if state.buffer.close_picker() {
                            return (Task::none(), None);
                        // We only want to call clear_draft_reply if
                        // close_picker does not return true.
                        } else if state
                            .buffer
                            .clear_draft_reply(storage, config)
                        {
                            return (Task::none(), None);
                        }
                    }

                    if self.is_pane_maximized() && window == self.main_window()
                    {
                        self.panes.main.restore();
                    }
                }
            }
            Message::ThemeEditor(message) => {
                let mut tasks = vec![];
                let mut event = None;

                if let Some(editor) = self.theme_editor.as_mut() {
                    let (editor_task, editor_event) =
                        editor.update(message, theme);

                    tasks.push(editor_task.map(Message::ThemeEditor));

                    match editor_event {
                        Some(theme_editor::Event::Close) => {
                            tasks.push(self.close_theme_editor());
                        }
                        Some(theme_editor::Event::ReloadThemes) => {
                            event = Some(Event::ReloadThemes);
                        }
                        None => (),
                    }
                }

                return (Task::batch(tasks), event);
            }
            Message::ConfigReloaded(config_result) => {
                for (_, _, state) in self.panes.iter_mut() {
                    if let Buffer::ConfigEditor(editor) = &mut state.buffer {
                        editor.config_reloaded(config_result.as_ref().err());
                    }
                }

                return (
                    Task::none(),
                    Some(Event::ConfigReloaded(config_result)),
                );
            }
            Message::ConfigEditorReloaded(config_result) => {
                for (_, _, state) in self.panes.iter_mut() {
                    if let Buffer::ConfigEditor(editor) = &mut state.buffer {
                        editor.config_reloaded(config_result.as_ref().err());
                    }
                }

                // Errors are surfaced within the config editor instead of
                // the reload error modal.
                if config_result.is_ok() {
                    return (
                        Task::none(),
                        Some(Event::ConfigReloaded(config_result)),
                    );
                } else {
                    self.reloading_config = false;
                }
            }
            Message::LoadPreview((url, Ok(preview))) => {
                log::trace!("Preview loaded for {url}");
                if let Some((modal_url, modal_state)) =
                    &mut self.url_preview_modal
                    && *modal_url == url
                {
                    *modal_state =
                        UrlPreviewModalState::Loaded(preview.clone());
                }
                if let hash_map::Entry::Occupied(mut entry) =
                    self.previews.entry(url)
                {
                    *entry.get_mut() = preview::State::Loaded(preview);
                }
            }
            Message::ServerIcon(message) => {
                self.server_icons.update(message);
            }
            Message::LoadPreview((url, Err(error))) => {
                if matches!(error, preview::LoadError::Disabled) {
                    log::trace!("Failed to load preview for {url}: {error}");
                } else {
                    log::debug!("Failed to load preview for {url}: {error}");
                }
                if let Some((modal_url, modal_state)) =
                    &mut self.url_preview_modal
                    && *modal_url == url
                {
                    *modal_state =
                        UrlPreviewModalState::Error(error.to_string());
                }
                if self.previews.contains_key(&url) {
                    self.previews.insert(url, preview::State::Error(error));
                }
            }
            Message::UrlModalLoaded((url, Ok(preview))) => {
                if let Some((modal_url, modal_state)) =
                    &mut self.url_preview_modal
                    && *modal_url == url
                {
                    *modal_state =
                        UrlPreviewModalState::Loaded(preview.clone());
                }
                self.previews.insert(url, preview::State::Loaded(preview));
            }
            Message::UrlModalLoaded((url, Err(error))) => {
                if let Some((modal_url, modal_state)) =
                    &mut self.url_preview_modal
                    && *modal_url == url
                {
                    *modal_state =
                        UrlPreviewModalState::Error(error.to_string());
                }
            }
            Message::CloseUrlPreviewModal => {
                let cleanup_task = if let Some((modal_url, modal_state)) =
                    self.url_preview_modal.take()
                {
                    self.cleanup_preview_state(&modal_url, Some(modal_state))
                } else {
                    Task::none()
                };
                return (
                    Task::batch([cleanup_task, self.refocus_pane()]),
                    None,
                );
            }
            Message::OpenUrlExternal(url) => {
                let modal_taken = self.url_preview_modal.take();
                let _ = open_url::open(&url);
                let cleanup_task = if let Some((modal_url, modal_state)) =
                    modal_taken
                {
                    self.cleanup_preview_state(&modal_url, Some(modal_state))
                } else if let Ok(parsed) = url::Url::parse(&url) {
                    self.cleanup_preview_state(&parsed, None)
                } else {
                    Task::none()
                };
                return (
                    Task::batch([cleanup_task, self.refocus_pane()]),
                    None,
                );
            }
            Message::NewWindow(window, pane) => {
                let (state, pane) = pane_grid::State::new(pane);
                self.panes.popout.insert(window, state);

                return (self.focus_pane(window, pane), None);
            }
            Message::Filehost(message) => {
                return self.handle_filehost_message(
                    message,
                    clients,
                    storage,
                    config,
                    focused_window,
                );
            }
            Message::ProceedWithFilehostUpload => {
                let task = self
                    .filehost
                    .proceed(clients, self.http_client.clone(), &config.proxy)
                    .map(Message::Filehost);
                return (task, None);
            }
            Message::CancelFilehostUpload => {
                let task = self.filehost.cancel().map(Message::Filehost);
                return (task, None);
            }
            Message::ConfigReloadComplete => {
                self.reloading_config = false;
            }
            Message::Indexed => {
                let tasks = self
                    .panes
                    .iter_mut()
                    .filter_map(|(window, pane, state)| {
                        let Buffer::Search(search) = &mut state.buffer else {
                            return None;
                        };
                        Some(search.indexed(storage).map(move |message| {
                            Message::Pane(
                                window,
                                pane::Message::Buffer(
                                    pane,
                                    buffer::Message::Search(message),
                                ),
                            )
                        }))
                    })
                    .collect::<Vec<_>>();

                return (Task::batch(tasks), None);
            }
            Message::Model(message) => {
                let event = self
                    .models
                    .update(message, &config.buffer.server_messages.condense);

                match event {
                    Some(model::Event::Opened(kind)) => {
                        if matches!(
                            config.buffer.scroll_position_on_open,
                            ScrollPosition::OldestUnread
                        ) && let Some((window, pane, state)) =
                            self.panes.get_mut_by_history_kind(&kind)
                        {
                            return (
                                state
                                    .buffer
                                    .scroll_to_backlog(
                                        &self.models,
                                        storage,
                                        config,
                                        false,
                                    )
                                    .map(move |message| {
                                        Message::Pane(
                                            window,
                                            pane::Message::Buffer(
                                                pane, message,
                                            ),
                                        )
                                    }),
                                None,
                            );
                        }
                    }
                    Some(model::Event::GoToMessage(navigation))
                        if navigation.token.strong_count() != 0 =>
                    {
                        self.pending_navigation = None;
                        return (
                            self.go_to_message(
                                navigation, clients, storage, config,
                            ),
                            None,
                        );
                    }
                    Some(model::Event::GoToMessage(_)) | None => (),
                }
            }
            Message::AddServerNameChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.name = v;
                }
            }
            Message::AddServerAutoconnectToggled(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.autoconnect = v;
                }
            }
            Message::AddServerHostChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.server = v;
                }
            }
            Message::AddServerPortChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.port = v;
                }
            }
            Message::AddServerTlsToggled(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.use_tls = v;
                }
            }
            Message::AddServerWebsocketToggled(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.websocket = v;
                }
            }
            Message::AddServerSaslUserChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.sasl_user = v;
                }
            }
            Message::AddServerSaslPassChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.sasl_pass = v;
                }
            }
            Message::AddServerNicknameChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.nickname = v;
                }
            }
            Message::AddServerDelayChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.delay = v;
                }
            }
            Message::AddServerChannelsChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.channels = v;
                }
            }
            Message::AddServerPostCmdChanged(v) => {
                if let Some(form) = &mut self.add_server_form {
                    form.post_command = v;
                }
            }
            Message::AddServerFocusField(idx) => {
                if let Some(form) = &mut self.add_server_form {
                    form.focused_field = idx % 12;
                    return (add_server_focus_task(form), None);
                }
            }
            Message::AddServerPanelSearchChanged(q) => {
                self.add_server_panel_search = q;
                return (Task::none(), None);
            }
            Message::AddServerSelectExisting(srv_name) => {
                if let Some(loaded_form) =
                    load_server_form_from_config(&srv_name)
                {
                    let first_id = loaded_form.field_ids[0].clone();
                    self.add_server_form = Some(loaded_form);
                    return (iced::widget::operation::focus(first_id), None);
                }
                return (Task::none(), None);
            }
            Message::AddServerCancel => {
                self.add_server_form = None;
                self.add_server_panel_search.clear();
                return (self.refocus_pane(), None);
            }
            Message::AddServerSubmit => {
                if let Some(form) = self.add_server_form.take() {
                    self.add_server_panel_search.clear();
                    if let Some(orig) = &form.editing_original_name {
                        let _ = remove_server_from_config(orig);
                    }
                    if let Err(err) = append_server_to_config(&form) {
                        log::error!(
                            "Failed to append server to config.toml: {err}"
                        );
                    } else {
                        return (
                            Task::batch([
                                self.reload_config(),
                                self.refocus_pane(),
                            ]),
                            None,
                        );
                    }
                }
                return (self.refocus_pane(), None);
            }
            Message::ImgurClientIdChanged(val) => {
                self.imgur_client_id_input = val;
            }
            Message::ToggleRecentsBar
 => {
                self.show_recents_bar = !self.show_recents_bar;
                for (_, _, pane) in self.panes.iter_mut() {
                    if let Buffer::Channel(ch) = &mut pane.buffer {
                        ch.right_panel.show_recents_bar = self.show_recents_bar;
                    }
                }
            }
            Message::WallpaperCycle => {
                self.wallpaper_tab = self.wallpaper_tab.next();
                self.wallpaper_color_panel_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                match self.wallpaper_tab {
                    WallpaperTab::Off => {
                        self.wallpaper_mode = WallpaperMode::None;
                        save_wallpaper_mode(&self.wallpaper_mode);
                        return (self.reload_config(), None);
                    }
                    WallpaperTab::Color => {
                        let hex =
                            if self.wallpaper_color_input.trim().is_empty()
                                || self.wallpaper_color_input.trim()
                                    == "#1b1d23"
                            {
                                "#121A24".to_string()
                            } else {
                                self.wallpaper_color_input.trim().to_string()
                            };
                        self.wallpaper_color_input = hex.clone();
                        self.wallpaper_mode = WallpaperMode::Color(
                            hex,
                            self.wallpaper_color_target_chat,
                        );
                        save_wallpaper_mode(&self.wallpaper_mode);
                        return (self.reload_config(), None);
                    }
                    WallpaperTab::Image => {
                        return (Task::none(), None);
                    }
                }
            }
            Message::WallpaperOpenAction => match self.wallpaper_tab {
                WallpaperTab::Color => {
                    self.wallpaper_color_panel_open =
                        !self.wallpaper_color_panel_open;
                    return (Task::none(), None);
                }
                WallpaperTab::Image => {
                    return (
                        Task::perform(
                            async move {
                                rfd::AsyncFileDialog::new()
                                    .add_filter(
                                        "Imágenes",
                                        &["png", "jpg", "jpeg", "webp", "bmp"],
                                    )
                                    .pick_file()
                                    .await
                                    .map(|f| f.path().to_path_buf())
                            },
                            Message::WallpaperImagePicked,
                        ),
                        None,
                    );
                }
                WallpaperTab::Off => return (Task::none(), None),
            },
            Message::WallpaperColorBrightnessChanged(val) => {
                self.wallpaper_color_brightness = val.clamp(0.1, 1.5);
                if let Some(c) = parse_hex_color(&self.wallpaper_color_input) {
                    let [r, g, b, _] = c.into_rgba8();
                    let factor = self.wallpaper_color_brightness / 0.5;
                    let nr =
                        ((r as f32 * factor).round()).clamp(0.0, 255.0) as u8;
                    let ng =
                        ((g as f32 * factor).round()).clamp(0.0, 255.0) as u8;
                    let nb =
                        ((b as f32 * factor).round()).clamp(0.0, 255.0) as u8;
                    let hex = format!("#{nr:02X}{ng:02X}{nb:02X}");
                    self.wallpaper_color_input = hex;
                    if let Some(nc) =
                        parse_hex_color(&self.wallpaper_color_input)
                    {
                        let mut styles = theme.styles().clone();
                        styles.buffer.background = nc;
                        if !self.wallpaper_color_target_chat {
                            styles.general.background = nc;
                        }
                        *theme = Theme::from(data::Theme::new(
                            "Preview Wallpaper Color".into(),
                            styles,
                        ));
                    }
                }
                return (Task::none(), None);
            }
            Message::WallpaperColorTargetChanged(chat_only) => {
                self.wallpaper_color_target_chat = chat_only;
                if let WallpaperMode::Image(path, _) = &self.wallpaper_mode {
                    self.wallpaper_mode =
                        WallpaperMode::Image(path.clone(), chat_only);
                    save_wallpaper_mode(&self.wallpaper_mode);
                    return (Task::none(), None);
                }
                if let Some(c) = parse_hex_color(&self.wallpaper_color_input) {
                    let hex = self.wallpaper_color_input.trim().to_string();
                    self.wallpaper_mode = WallpaperMode::Color(hex, chat_only);
                    save_wallpaper_mode(&self.wallpaper_mode);
                    return (self.reload_config(), None);
                }
                return (Task::none(), None);
            }
            Message::WallpaperColorClearInput => {
                self.wallpaper_color_input.clear();
                return (Task::none(), None);
            }
            Message::WallpaperColorSave => {
                if let WallpaperMode::Image(path, _) = &self.wallpaper_mode {
                    self.wallpaper_mode = WallpaperMode::Image(
                        path.clone(),
                        self.wallpaper_color_target_chat,
                    );
                    save_wallpaper_mode(&self.wallpaper_mode);
                } else {
                    let hex = self.wallpaper_color_input.trim().to_string();
                    if parse_hex_color(&hex).is_some() {
                        self.wallpaper_mode = WallpaperMode::Color(
                            hex,
                            self.wallpaper_color_target_chat,
                        );
                        save_wallpaper_mode(&self.wallpaper_mode);
                    }
                }
                self.wallpaper_color_panel_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                return (self.reload_config(), None);
            }
            Message::WallpaperColorClose => {
                self.wallpaper_mode = load_wallpaper_mode();
                self.wallpaper_color_input = match &self.wallpaper_mode {
                    WallpaperMode::Color(c, _) => c.clone(),
                    _ => "#121A24".to_string(),
                };
                self.wallpaper_color_target_chat = match &self.wallpaper_mode {
                    WallpaperMode::Color(_, chat_only) => *chat_only,
                    _ => false,
                };
                self.wallpaper_color_panel_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                return (self.reload_config(), None);
            }
            Message::ToggleChatBorderLine => {
                self.chat_border_line = !self.chat_border_line;
                save_chat_border_line(self.chat_border_line);
                return (Task::none(), None);
            }
            Message::WallpaperSelectImage => {
                if matches!(self.wallpaper_mode, WallpaperMode::Image(_, _)) {
                    let hex = if parse_hex_color(&self.wallpaper_color_input)
                        .is_some()
                    {
                        self.wallpaper_color_input.trim().to_string()
                    } else {
                        "#121A24".to_string()
                    };
                    self.wallpaper_color_input = hex.clone();
                    self.wallpaper_tab = WallpaperTab::Color;
                    self.wallpaper_mode = WallpaperMode::Color(
                        hex,
                        self.wallpaper_color_target_chat,
                    );
                    save_wallpaper_mode(&self.wallpaper_mode);
                    return (self.reload_config(), None);
                }
                return (
                    Task::perform(
                        async move {
                            rfd::AsyncFileDialog::new()
                                .add_filter(
                                    "Imágenes",
                                    &["png", "jpg", "jpeg", "webp", "bmp"],
                                )
                                .pick_file()
                                .await
                                .map(|f| f.path().to_path_buf())
                        },
                        Message::WallpaperImagePicked,
                    ),
                    None,
                );
            }
            Message::WallpaperImagePicked(Some(path)) => {
                self.wallpaper_tab = WallpaperTab::Image;
                self.wallpaper_mode = WallpaperMode::Image(
                    path,
                    self.wallpaper_color_target_chat,
                );
                save_wallpaper_mode(&self.wallpaper_mode);
                return (self.reload_config(), None);
            }
            Message::WallpaperImagePicked(None) => {
                return (Task::none(), None);
            }
            Message::WallpaperToggleColor => {
                self.wallpaper_tab = WallpaperTab::Color;
                if matches!(self.wallpaper_mode, WallpaperMode::Color(_, _)) {
                    self.wallpaper_mode = WallpaperMode::None;
                } else {
                    let hex = if self.wallpaper_color_input.trim().is_empty()
                        || self.wallpaper_color_input.trim() == "#1b1d23"
                    {
                        "#121A24".to_string()
                    } else {
                        self.wallpaper_color_input.trim().to_string()
                    };
                    self.wallpaper_color_input = hex.clone();
                    self.wallpaper_mode = WallpaperMode::Color(
                        hex,
                        self.wallpaper_color_target_chat,
                    );
                }
                save_wallpaper_mode(&self.wallpaper_mode);
                return (self.reload_config(), None);
            }

            Message::WallpaperColorChanged(val) => {
                self.wallpaper_tab = WallpaperTab::Color;
                self.wallpaper_color_input = val.clone();
                if let Some(c) = parse_hex_color(val.trim()) {
                    let mut styles = theme.styles().clone();
                    styles.buffer.background = c;
                    if !self.wallpaper_color_target_chat {
                        styles.general.background = c;
                    }
                    *theme = Theme::from(data::Theme::new(
                        "Preview Wallpaper Color".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::WallpaperToggleLine => {
                self.chat_border_line = !self.chat_border_line;
                save_chat_border_line(self.chat_border_line);
                return (Task::none(), None);
            }
            Message::ToggleButtonsAutoHide => {
                self.buttons_auto_hide = !self.buttons_auto_hide;
                save_buttons_auto_hide(self.buttons_auto_hide);
                return (Task::none(), None);
            }
            Message::CycleTerminalTopicMode => {
                self.terminal_topic_mode = self.terminal_topic_mode.next();
                save_terminal_topic_mode(self.terminal_topic_mode);
                return (Task::none(), None);
            }
            Message::CycleTerminalButtonsMode => {
                let mut side = load_buttons_side();
                self.terminal_buttons_mode = match self.title_bar_mode {
                    TitleBarMode::On => {
                        if self.terminal_buttons_mode == TerminalZoneMode::Off {
                            side = side.next();
                            save_buttons_side(side);
                        }
                        self.terminal_buttons_mode.next()
                    }
                    TitleBarMode::Off => match self.terminal_buttons_mode {
                        TerminalZoneMode::On => TerminalZoneMode::Auto,
                        _ => {
                            side = side.next();
                            save_buttons_side(side);
                            TerminalZoneMode::On
                        }
                    },
                };
                save_terminal_buttons_mode(self.terminal_buttons_mode);
                return (Task::none(), None);
            }
            Message::CycleTerminalPanelMode => {
                let mut side = load_panel_side();
                self.terminal_panel_mode = match self.terminal_panel_mode {
                    TerminalZoneMode::On => TerminalZoneMode::Auto,
                    _ => {
                        side = side.next();
                        save_panel_side(side);
                        TerminalZoneMode::On
                    }
                };
                save_terminal_panel_mode(self.terminal_panel_mode);
                return (Task::none(), None);
            }
            Message::CycleTerminalInboxMode => {
                self.terminal_inbox_mode = self.terminal_inbox_mode.next();
                save_terminal_inbox_mode(self.terminal_inbox_mode);
                return (Task::none(), None);
            }
            Message::CycleTerminalEmojisMode => {
                self.terminal_emojis_mode = self.terminal_emojis_mode.next();
                save_terminal_emojis_mode(self.terminal_emojis_mode);
                return (Task::none(), None);
            }
            Message::CycleGraphicalTopicMode => {
                self.graphical_topic_mode = self.graphical_topic_mode.next();
                save_graphical_topic_mode(self.graphical_topic_mode);
                let enabled =
                    !matches!(self.graphical_topic_mode, TerminalZoneMode::Off);
                let show_muted = self.buffer_settings.show_muted;
                self.buffer_settings = dashboard::BufferSettings::default();
                self.buffer_settings.show_muted = show_muted;
                self.last_changed = Some(Instant::now());
                if let Err(err) = set_topic_banner_enabled_in_config(enabled) {
                    log::error!(
                        "Failed to update topic_banner.enabled in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::CycleGraphicalPanelMode => {
                let mut side = load_panel_side();
                self.graphical_panel_mode = match self.graphical_panel_mode {
                    TerminalZoneMode::On => TerminalZoneMode::Auto,
                    _ => {
                        side = side.next();
                        save_panel_side(side);
                        TerminalZoneMode::On
                    }
                };
                save_graphical_panel_mode(self.graphical_panel_mode);
                self.nicklist_auto_hide =
                    matches!(self.graphical_panel_mode, TerminalZoneMode::Auto);
                for (_, _, pane) in self.panes.iter_mut() {
                    match &mut pane.buffer {
                        Buffer::Channel(channel) => {
                            channel.reset_nicklist_auto_hide();
                        }
                        Buffer::Query(query) => {
                            query.reset_panel_auto_hide();
                        }
                        _ => {}
                    }
                }
                return (self.refocus_pane(), None);
            }
            Message::CycleGraphicalButtonsMode => {
                let mut side = load_buttons_side();
                self.graphical_buttons_mode = match self.title_bar_mode {
                    TitleBarMode::On => {
                        if self.graphical_buttons_mode == TerminalZoneMode::Off
                        {
                            side = side.next();
                            save_buttons_side(side);
                        }
                        self.graphical_buttons_mode.next()
                    }
                    TitleBarMode::Off => match self.graphical_buttons_mode {
                        TerminalZoneMode::On => TerminalZoneMode::Auto,
                        _ => {
                            side = side.next();
                            save_buttons_side(side);
                            TerminalZoneMode::On
                        }
                    },
                };
                save_graphical_buttons_mode(self.graphical_buttons_mode);
                self.buttons_auto_hide = matches!(
                    self.graphical_buttons_mode,
                    TerminalZoneMode::Auto
                );
                save_buttons_auto_hide(self.buttons_auto_hide);
                return (Task::none(), None);
            }
            Message::CycleGraphicalInboxMode => {
                self.graphical_inbox_mode = self.graphical_inbox_mode.next();
                save_graphical_inbox_mode(self.graphical_inbox_mode);
                return (Task::none(), None);
            }
            Message::CycleGraphicalEmojisMode => {
                self.graphical_emojis_mode = self.graphical_emojis_mode.next();
                save_graphical_emojis_mode(self.graphical_emojis_mode);
                return (Task::none(), None);
            }
            Message::ToggleGraphicalNickButton => {
                self.graphical_nick_button = !self.graphical_nick_button;
                save_graphical_nick_button(self.graphical_nick_button);
                return (Task::none(), None);
            }
            Message::ToggleGraphicalLineSkin => {
                self.graphical_line_skin = !self.graphical_line_skin;
                save_graphical_line_skin(self.graphical_line_skin);
                return (Task::none(), None);
            }
            Message::CycleTitleBarMode => {
                self.title_bar_mode = self.title_bar_mode.next();
                save_title_bar_mode(self.title_bar_mode);
                if self.title_bar_mode == TitleBarMode::Off {
                    if self.graphical_buttons_mode == TerminalZoneMode::Off {
                        self.graphical_buttons_mode = TerminalZoneMode::Auto;
                        save_graphical_buttons_mode(
                            self.graphical_buttons_mode,
                        );
                        self.buttons_auto_hide = true;
                        save_buttons_auto_hide(true);
                    }
                    if self.terminal_buttons_mode == TerminalZoneMode::Off {
                        self.terminal_buttons_mode = TerminalZoneMode::Auto;
                        save_terminal_buttons_mode(self.terminal_buttons_mode);
                    }
                }
                return (Task::none(), None);
            }
            Message::ToggleTerminalSkin => {
                self.terminal_skin = !self.terminal_skin;
                set_terminal_skin(self.terminal_skin);
                save_terminal_skin(self.terminal_skin);
                let mode_family = load_mode_font_family();
                font::set(&mode_font_config(&config.font));
                let _ = set_font_family_in_config(&mode_family);

                self.imgur_client_id_input = load_imgur_client_id();
                self.wallpaper_mode = load_wallpaper_mode();
                self.wallpaper_tab = match self.wallpaper_mode {
                    WallpaperMode::None | WallpaperMode::Line => {
                        WallpaperTab::Off
                    }
                    WallpaperMode::Image(_, _) => WallpaperTab::Image,
                    WallpaperMode::Color(_, _) => WallpaperTab::Color,
                };
                self.chat_border_line = load_chat_border_line();
                self.wallpaper_color_input = match &self.wallpaper_mode {
                    WallpaperMode::Color(c, _) => c.clone(),
                    _ => "#121A24".to_string(),
                };
                self.wallpaper_color_target_chat = match &self.wallpaper_mode {
                    WallpaperMode::Color(_, chat_only) => *chat_only,
                    _ => false,
                };
                self.buttons_auto_hide = matches!(
                    load_graphical_buttons_mode(),
                    TerminalZoneMode::Auto
                );
                self.title_bar_mode = load_title_bar_mode();
                self.custom_theme_bg_input = load_custom_theme_hexes().0;
                self.custom_theme_bubble_input = load_custom_theme_hexes().1;
                self.custom_theme_accent_input = load_custom_theme_hexes().2;
                self.font_color_custom_input = load_custom_font_color()
                    .map_or_else(|| "#e8e6e3".to_string(), |(h, _)| h);
                self.custom_mention_color_input = load_custom_chat_colors().0;
                self.custom_self_msg_color_input = load_custom_chat_colors().1;
                self.custom_action_color_input = load_custom_chat_colors().2;
                self.translate_enabled = load_feature_flags().0;
                self.reactions_enabled = load_feature_flags().1;
                self.allow_messages_mode = load_allow_messages_mode();
                self.ignore_auto_clear = load_ignore_auto_clear();

                let show_muted = self.buffer_settings.show_muted;
                self.buffer_settings = dashboard::BufferSettings::default();
                self.buffer_settings.show_muted = show_muted;
                self.last_changed = Some(Instant::now());

                return (self.reload_config(), None);
            }
            Message::OpenThemePicker => {
                self.theme_picker_open = !self.theme_picker_open;
                self.theme_picker_search.clear();
                return (Task::none(), None);
            }
            Message::CloseThemePicker => {
                self.theme_picker_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.theme_picker_search.clear();
                return (Task::none(), None);
            }
            Message::ThemePickerSearchChanged(q) => {
                self.theme_picker_search = q;
                return (Task::none(), None);
            }
            Message::SelectThemePickerSlot(slot) => {
                self.theme_picker_selected_slot = slot % 6;
                return (Task::none(), None);
            }
            Message::SaveThemePicker => {
                if let (Some(bg), Some(bubble), Some(accent)) = (
                    parse_hex_color(&self.custom_theme_bg_input),
                    parse_hex_color(&self.custom_theme_bubble_input),
                    parse_hex_color(&self.custom_theme_accent_input),
                ) {
                    save_three_color_theme(bg, bubble, accent);
                    let is_terminal = bg == terminal_background()
                        && bubble == terminal_background()
                        && accent == terminal_foreground();
                    self.terminal_skin = is_terminal;
                    set_terminal_skin(is_terminal);
                    save_terminal_skin(is_terminal);
                }
                save_custom_chat_colors(
                    &self.custom_mention_color_input,
                    &self.custom_self_msg_color_input,
                    &self.custom_action_color_input,
                );
                self.theme_picker_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.theme_picker_search.clear();
                return (self.reload_config(), None);
            }
            Message::DiscardThemePicker => {
                let saved_bg = load_custom_theme_hexes().0;
                let saved_bubble = load_custom_theme_hexes().1;
                let saved_accent = load_custom_theme_hexes().2;
                let is_terminal = saved_bg.eq_ignore_ascii_case("#000000")
                    && saved_bubble.eq_ignore_ascii_case("#000000")
                    && saved_accent.eq_ignore_ascii_case("#ffffff");
                self.terminal_skin = is_terminal;
                set_terminal_skin(is_terminal);
                self.custom_theme_bg_input = saved_bg;
                self.custom_theme_bubble_input = saved_bubble;
                self.custom_theme_accent_input = saved_accent;
                self.custom_mention_color_input = load_custom_chat_colors().0;
                self.custom_self_msg_color_input = load_custom_chat_colors().1;
                self.custom_action_color_input = load_custom_chat_colors().2;
                self.theme_picker_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.theme_picker_search.clear();
                return (self.reload_config(), None);
            }
            Message::ApplyThreeColorTheme(bg, bubble, accent) => {
                let to_hex = |c: iced::Color| {
                    let [r, g, b, _] = c.into_rgba8();
                    format!("#{r:02x}{g:02x}{b:02x}")
                };
                self.custom_theme_bg_input = to_hex(bg);
                self.custom_theme_bubble_input = to_hex(bubble);
                self.custom_theme_accent_input = to_hex(accent);

                let is_terminal = bg == terminal_background()
                    && bubble == terminal_background()
                    && accent == terminal_foreground();
                self.terminal_skin = is_terminal;
                set_terminal_skin(is_terminal);

                let custom = build_three_color_theme(theme, bg, bubble, accent);
                *theme = Theme::from(custom);
                return (Task::none(), None);
            }
            Message::RandomThreeColorTheme => {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1234567, |d| d.subsec_nanos() as u64);
                let h1 =
                    ((nanos.wrapping_mul(6364136223846793005)) >> 32) as u8;
                let h2 =
                    ((nanos.wrapping_mul(1442695040888963407)) >> 32) as u8;
                let h3 =
                    ((nanos.wrapping_mul(2685821657736338717)) >> 32) as u8;

                let base_r = 16 + (h1 % 18);
                let base_g = 16 + (h2 % 18);
                let base_b = 20 + (h3 % 22);
                let bg = iced::Color::from_rgb8(base_r, base_g, base_b);
                let bubble = iced::Color::from_rgb8(
                    base_r + 14,
                    base_g + 14,
                    base_b + 16,
                );
                let accent = iced::Color::from_rgb8(
                    160 + (h3 % 90),
                    150 + (h1 % 95),
                    90 + (h2 % 140),
                );

                let to_hex = |c: iced::Color| {
                    let [r, g, b, _] = c.into_rgba8();
                    format!("#{r:02x}{g:02x}{b:02x}")
                };
                self.custom_theme_bg_input = to_hex(bg);
                self.custom_theme_bubble_input = to_hex(bubble);
                self.custom_theme_accent_input = to_hex(accent);

                let custom = build_three_color_theme(theme, bg, bubble, accent);
                *theme = Theme::from(custom);
                return (Task::none(), None);
            }
            Message::CustomThemeBgChanged(val) => {
                self.custom_theme_bg_input = val;
                if let (Some(bg), Some(bubble), Some(accent)) = (
                    parse_hex_color(&self.custom_theme_bg_input),
                    parse_hex_color(&self.custom_theme_bubble_input),
                    parse_hex_color(&self.custom_theme_accent_input),
                ) {
                    let custom =
                        build_three_color_theme(theme, bg, bubble, accent);
                    *theme = Theme::from(custom);
                }
                return (Task::none(), None);
            }
            Message::CustomThemeBubbleChanged(val) => {
                self.custom_theme_bubble_input = val;
                if let (Some(bg), Some(bubble), Some(accent)) = (
                    parse_hex_color(&self.custom_theme_bg_input),
                    parse_hex_color(&self.custom_theme_bubble_input),
                    parse_hex_color(&self.custom_theme_accent_input),
                ) {
                    let custom =
                        build_three_color_theme(theme, bg, bubble, accent);
                    *theme = Theme::from(custom);
                }
                return (Task::none(), None);
            }
            Message::CustomThemeAccentChanged(val) => {
                self.custom_theme_accent_input = val;
                if let (Some(bg), Some(bubble), Some(accent)) = (
                    parse_hex_color(&self.custom_theme_bg_input),
                    parse_hex_color(&self.custom_theme_bubble_input),
                    parse_hex_color(&self.custom_theme_accent_input),
                ) {
                    let custom =
                        build_three_color_theme(theme, bg, bubble, accent);
                    *theme = Theme::from(custom);
                }
                return (Task::none(), None);
            }
            Message::ToggleSizeAppMenu => {
                self.size_app_menu_open = !self.size_app_menu_open;
                return (Task::none(), None);
            }
            Message::SetScaleFactor(factor) => {
                self.size_app_menu_open = false;
                self.size_app_custom_mode = false;
                let clamped = factor.clamp(0.4, 3.0);
                self.size_app_custom_input = format!("{clamped}");
                if let Err(err) = set_scale_factor_in_config(clamped) {
                    log::error!(
                        "Failed to update scale_factor in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::EnableCustomScaleFactor => {
                self.size_app_menu_open = false;
                self.size_app_custom_mode = true;
                self.size_app_custom_input =
                    format!("{}", f32::from(config.scale_factor));
                return (Task::none(), None);
            }
            Message::CustomScaleFactorChanged(val) => {
                self.size_app_custom_input = val;
                return (Task::none(), None);
            }
            Message::SubmitCustomScaleFactor => {
                self.size_app_custom_mode = false;
                if let Ok(parsed) = self
                    .size_app_custom_input
                    .trim()
                    .replace(',', ".")
                    .parse::<f32>()
                {
                    let clamped = parsed.clamp(0.4, 3.0);
                    self.size_app_custom_input = format!("{clamped}");
                    if let Err(err) = set_scale_factor_in_config(clamped) {
                        log::error!(
                            "Failed to update scale_factor in config.toml: {err}"
                        );
                        return (Task::none(), None);
                    }
                    return (self.reload_config(), None);
                }
                return (Task::none(), None);
            }
            Message::TogglePreviewEnabled => {
                let next_enabled = !is_preview_enabled_in_config();
                if let Err(err) = set_preview_enabled_in_config(next_enabled) {
                    log::error!(
                        "Failed to update preview.enabled in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                if !next_enabled {
                    self.previews = preview::Collection::default();
                    return (self.reload_config(), None);
                }
                return (
                    Task::batch([
                        self.reload_config(),
                        self.reload_visible_previews(clients, config),
                    ]),
                    None,
                );
            }
            Message::ToggleTopicBannerEnabled => {
                let next_enabled = !config.buffer.channel.topic_banner.enabled;
                let show_muted = self.buffer_settings.show_muted;
                self.buffer_settings = dashboard::BufferSettings::default();
                self.buffer_settings.show_muted = show_muted;
                self.last_changed = Some(Instant::now());

                if let Err(err) =
                    set_topic_banner_enabled_in_config(next_enabled)
                {
                    log::error!(
                        "Failed to update topic_banner.enabled in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::ToggleInputNicknameEnabled => {
                let next_enabled = !config.buffer.text_input.nickname.enabled;
                if let Err(err) =
                    set_input_nickname_enabled_in_config(next_enabled)
                {
                    log::error!(
                        "Failed to update text_input.nickname.enabled in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::ToggleTypingShowEnabled => {
                let next_enabled = !config.buffer.typing.show;
                if let Err(err) = set_typing_show_in_config(next_enabled) {
                    log::error!(
                        "Failed to update buffer.typing.show in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::ToggleNicknameBadgesEnabled => {
                let currently_on = config.buffer.nickname.show_bot_icon
                    || !matches!(
                        config.buffer.nickname.show_access_levels,
                        data::config::buffer::AccessLevelFormat::None
                    );
                let next_enabled = !currently_on;
                if let Err(err) = set_nickname_badges_in_config(next_enabled) {
                    log::error!(
                        "Failed to update nickname badges in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::ToggleServerMessagesEnabled => {
                let next_mode = load_notificaciones_mode().next();
                save_notificaciones_mode(next_mode);
                let _ = set_server_messages_enabled_in_config(true);
                return (self.reload_config(), None);
            }

            Message::SetTilingMode(tiling) => {
                if !tiling {
                    let focused = self.panes.focus;
                    let others: Vec<_> = self
                        .panes
                        .main
                        .panes
                        .keys()
                        .copied()
                        .filter(|p| *p != focused.pane)
                        .collect();
                    for p in others {
                        let _ = self.panes.main.close(p);
                    }
                }
                if let Err(err) = set_tiling_actions_in_config(tiling) {
                    log::error!(
                        "Failed to update tiling actions in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::ToggleFontSizeMenu => {
                self.font_size_menu_open = !self.font_size_menu_open;
                return (Task::none(), None);
            }
            Message::SetFontSize(size) => {
                self.font_size_menu_open = false;
                self.font_size_custom_mode = false;
                let clamped = size.clamp(8, 64);
                self.font_size_custom_input = format!("{clamped}");
                if let Err(err) = set_font_size_in_config(clamped) {
                    log::error!(
                        "Failed to update font.size in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }
                return (self.reload_config(), None);
            }
            Message::EnableCustomFontSize => {
                self.font_size_menu_open = false;
                self.font_size_custom_mode = true;
                self.font_size_custom_input =
                    format!("{}", config.font.size.map_or(19, u8::from));
                return (Task::none(), None);
            }
            Message::CustomFontSizeChanged(val) => {
                self.font_size_custom_input = val.clone();
                if let Ok(parsed) = val.trim().parse::<u8>()
                    && (8..=64).contains(&parsed)
                    && set_font_size_in_config(parsed).is_ok()
                {
                    return (self.reload_config(), None);
                }
                return (Task::none(), None);
            }
            Message::SubmitCustomFontSize => {
                self.font_size_custom_mode = false;
                if let Ok(parsed) =
                    self.font_size_custom_input.trim().parse::<u8>()
                {
                    let clamped = parsed.clamp(8, 64);
                    self.font_size_custom_input = format!("{clamped}");
                    if let Err(err) = set_font_size_in_config(clamped) {
                        log::error!(
                            "Failed to update font.size in config.toml: {err}"
                        );
                        return (Task::none(), None);
                    }
                    return (self.reload_config(), None);
                }
                return (Task::none(), None);
            }
            Message::CancelCustomFontSize => {
                self.font_size_custom_mode = false;
                return (Task::none(), None);
            }
            Message::ToggleFontColorMenu => {
                self.font_color_menu_open = !self.font_color_menu_open;
                if self.font_color_menu_open {
                    self.font_size_menu_open = false;
                }
                return (Task::none(), None);
            }
            Message::SetFontColor(hex) => {
                self.font_color_menu_open = false;
                self.font_color_custom_mode = false;
                self.font_color_custom_input = hex.clone();
                save_custom_font_color(&hex);
                if let Some(fc) = parse_hex_color(&hex) {
                    let mut styles = theme.styles().clone();
                    styles.text.primary.color = fc;
                    styles.buffer.timestamp.color =
                        iced::Color { a: 0.60, ..fc };
                    *theme = Theme::from(data::Theme::new(
                        "Custom Font Color".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::CycleFontColor => {
                let cur = self.font_color_custom_input.trim();
                if cur.eq_ignore_ascii_case("#e8e6e3") {
                    return self.update(
                        Message::SetFontColor("#f3e5ab".to_string()),
                        clients,
                        controllers,
                        servers,
                        storage,
                        theme,
                        version,
                        config,
                        main_window,
                        focused_window,
                    );
                } else if cur.eq_ignore_ascii_case("#f3e5ab") {
                    return self.update(
                        Message::SetFontColor("#a8e6cf".to_string()),
                        clients,
                        controllers,
                        servers,
                        storage,
                        theme,
                        version,
                        config,
                        main_window,
                        focused_window,
                    );
                } else if cur.eq_ignore_ascii_case("#a8e6cf") {
                    self.font_color_menu_open = false;
                    self.font_color_custom_mode = true;
                    return (Task::none(), None);
                } else {
                    return self.update(
                        Message::SetFontColor("#e8e6e3".to_string()),
                        clients,
                        controllers,
                        servers,
                        storage,
                        theme,
                        version,
                        config,
                        main_window,
                        focused_window,
                    );
                }
            }
            Message::EnableCustomFontColor => {
                self.font_color_menu_open = false;
                self.font_color_custom_mode = true;
                return (Task::none(), None);
            }

            Message::CustomFontColorChanged(val) => {
                self.font_color_custom_input = val.clone();
                if let Some(fc) = parse_hex_color(&val) {
                    save_custom_font_color(&val);
                    let mut styles = theme.styles().clone();
                    styles.text.primary.color = fc;
                    styles.buffer.timestamp.color =
                        iced::Color { a: 0.60, ..fc };
                    *theme = Theme::from(data::Theme::new(
                        "Custom Font Color".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::SubmitCustomFontColor => {
                self.font_color_custom_mode = false;
                if let Some(fc) = parse_hex_color(&self.font_color_custom_input)
                {
                    save_custom_font_color(&self.font_color_custom_input);
                    let mut styles = theme.styles().clone();
                    styles.text.primary.color = fc;
                    styles.buffer.timestamp.color =
                        iced::Color { a: 0.60, ..fc };
                    *theme = Theme::from(data::Theme::new(
                        "Custom Font Color".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::CancelCustomFontColor => {
                self.font_color_custom_mode = false;
                return self.update(
                    Message::SetFontColor("#e8e6e3".to_string()),
                    clients,
                    controllers,
                    servers,
                    storage,
                    theme,
                    version,
                    config,
                    main_window,
                    focused_window,
                );
            }
            Message::CustomMentionColorChanged(val) => {
                self.custom_mention_color_input = val.clone();
                if let Some(mc) = parse_hex_color(&val) {
                    let mut styles = theme.styles().clone();
                    styles.buffer.highlight = mc;
                    *theme = Theme::from(data::Theme::new(
                        "Custom Chat Colors".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::CustomSelfMsgColorChanged(val) => {
                self.custom_self_msg_color_input = val.clone();
                if let Some(sc) = parse_hex_color(&val) {
                    let mut styles = theme.styles().clone();
                    styles.buffer.self_message.color = Some(sc);

                    *theme = Theme::from(data::Theme::new(
                        "Custom Chat Colors".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::CustomActionColorChanged(val) => {
                self.custom_action_color_input = val.clone();
                if let Some(ac) = parse_hex_color(&val) {
                    let mut styles = theme.styles().clone();
                    styles.buffer.action.color = ac;
                    *theme = Theme::from(data::Theme::new(
                        "Custom Chat Colors".into(),
                        styles,
                    ));
                }
                return (Task::none(), None);
            }
            Message::ResetAllCustomColors => {
                let _ =
                    std::fs::remove_file(mode_data_file("custom_theme.txt"));
                let _ = std::fs::remove_file(mode_data_file(
                    "custom_font_color.txt",
                ));
                let _ = std::fs::remove_file(mode_data_file(
                    "custom_chat_colors.txt",
                ));

                self.custom_theme_bg_input = "#1b1a1d".to_string();
                self.custom_theme_bubble_input = "#27252a".to_string();
                self.custom_theme_accent_input = "#a68c44".to_string();
                self.font_color_custom_input = "#e8e6e3".to_string();
                self.custom_mention_color_input = "#a68c44".to_string();
                self.custom_self_msg_color_input = "#a8d5ba".to_string();
                self.custom_action_color_input = "#d98245".to_string();

                let bg = iced::Color::from_rgb8(0x1b, 0x1a, 0x1d);
                let bubble = iced::Color::from_rgb8(0x27, 0x25, 0x2a);
                let accent = iced::Color::from_rgb8(0xa6, 0x8c, 0x44);
                let custom = build_three_color_theme(theme, bg, bubble, accent);
                *theme = Theme::from(custom);
                return (Task::none(), None);
            }
            Message::ToggleChangeNickMode => {
                self.change_nick_mode = !self.change_nick_mode;
                if self.change_nick_mode
                    && let Some((_, _, pane)) = self.panes.get_focused()
                    && let Some(srv) = pane.buffer.server()
                    && let Some(nick) = clients.nickname(&srv)
                {
                    self.change_nick_input = nick.to_string();
                }
                return (Task::none(), None);
            }
            Message::ChangeNickInputChanged(val) => {
                self.change_nick_input = val;
                return (Task::none(), None);
            }
            Message::SubmitChangeNick => {
                self.change_nick_mode = false;
                let new_nick = self.change_nick_input.trim().to_string();
                if !new_nick.is_empty() {
                    let target_server = self
                        .panes
                        .get_focused()
                        .and_then(|(_, _, p)| p.buffer.server())
                        .or_else(|| {
                            self.last_channel
                                .as_ref()
                                .map(|u| u.as_server().clone())
                        })
                        .or_else(|| {
                            clients.connected_servers().next().cloned()
                        });
                    if let Some(srv) = target_server {
                        let cmd = command::Irc::Nick(new_nick.clone());
                        let input = data::Input::from_command(
                            buffer::Upstream::Server(srv),
                            cmd,
                        );
                        if let Some(encoded) = input.encoded() {
                            clients.send_from_buffer(
                                &input.buffer,
                                encoded,
                                TokenPriority::User,
                            );
                        }
                    }
                }
                return (Task::none(), None);
            }
            Message::ToggleTranslateFeature => {
                if self.translate_installing {
                    return (Task::none(), None);
                }
                let next_mode = load_translate_mode().next();
                if matches!(next_mode, TranslateMode::On | TranslateMode::Auto)
                    && !is_argos_translate_installed()
                {
                    self.translate_installing = true;
                    return (
                        Task::perform(
                            install_argos_translate_background(),
                            Message::ArgosInstallFinished,
                        ),
                        None,
                    );
                }
                self.translate_enabled = next_mode == TranslateMode::On;
                save_translate_and_reactions(next_mode, self.reactions_enabled);
                return (Task::none(), None);
            }
            Message::ArgosInstallFinished(result) => {
                self.translate_installing = false;
                let notice_text = match result {
                    Ok(()) => {
                        self.translate_enabled = true;
                        save_feature_flags(
                            self.translate_enabled,
                            self.reactions_enabled,
                        );
                        "Traduccion disponible".to_string()
                    }
                    Err(err) => {
                        log::error!("Fallo instalación de traductor: {err}");
                        format!("No se pudo instalar traductor: {err}")
                    }
                };

                let target_upstream = self
                    .panes
                    .get_focused()
                    .and_then(|(_, _, p)| p.buffer.upstream().cloned())
                    .or_else(|| self.last_channel.clone());

                if let Some(upstream) = target_upstream {
                    let server = upstream.as_server().clone();
                    let msg_target = match &upstream {
                        buffer::Upstream::Channel(_, ch) => {
                            message::Target::Channel {
                                channel: ch.clone(),
                            }
                        }
                        buffer::Upstream::Query(_, q) => {
                            message::Target::Query { query: q.clone() }
                        }
                        buffer::Upstream::Server(_) => message::Target::Server,
                    };

                    let action_msg = message::Message {
                        history_id: history::Id::default(),
                        time: message::Time::client(Timestamp::now()),
                        direction: message::Direction::Received {
                            is_echo: false,
                        },
                        source: message::Source::Action(None),
                        target: msg_target,
                        content: message::plain(notice_text),
                        id: None,
                        hidden_urls: HashSet::default(),
                        reactions: vec![],
                        relayed_by: None,
                        rerouted_from: None,
                        redaction: None,
                        reply_to: None,
                    };

                    let msg_with_ctx = message::MessageWithContext {
                        inner: action_msg,
                        highlight: None,
                        historical: false,
                        labeled_response_context: None,
                        notification_allowed: false,
                    };

                    storage.write(
                        vec![storage::Update::Message(
                            Some(server),
                            msg_with_ctx,
                        )],
                        clients,
                        &self.panes,
                        focused_window,
                        config,
                    );
                }
                return (Task::none(), None);
            }
            Message::ToggleReactionsFeature => {
                self.reactions_enabled = !self.reactions_enabled;
                save_feature_flags(
                    self.translate_enabled,
                    self.reactions_enabled,
                );
                return (Task::none(), None);
            }
            Message::ToggleAllowMessagesMenu => {
                self.allow_messages_menu_open = !self.allow_messages_menu_open;
                if self.allow_messages_menu_open {
                    self.size_app_menu_open = false;
                }
                return (Task::none(), None);
            }
            Message::SetAllowMessagesMode(mode) => {
                self.allow_messages_menu_open = false;
                self.allow_messages_mode = mode;
                save_allow_messages_mode(mode);

                if matches!(mode, AllowMessagesMode::Block) {
                    let open_queries: Vec<(Server, target::Query)> = self
                        .panes
                        .iter()
                        .filter_map(|(_, _, state)| {
                            match state.buffer.upstream() {
                                Some(buffer::Upstream::Query(srv, q)) => {
                                    Some((srv.clone(), q.clone()))
                                }
                                _ => None,
                            }
                        })
                        .collect();

                    let mut tasks = Vec::new();
                    for (srv, q) in open_queries {
                        let kind = history::Kind::Query(srv.clone(), q.clone());
                        storage.clear_model(kind.clone());
                        storage.show_in_sidebar(kind, false);
                        tasks.push(self.leave_server_target(
                            clients,
                            storage,
                            config,
                            srv,
                            Target::Query(q),
                            None,
                        ));
                    }
                    return (Task::batch(tasks), None);
                }

                return (Task::none(), None);
            }
            Message::OpenIgnoredUsers => {
                self.ignored_users_open = true;
                self.ignored_search_query.clear();
                self.ignored_selected_nick = None;
                let mut nicks = Vec::new();
                for e in load_ignored_entries_from_config() {
                    if !nicks
                        .iter()
                        .any(|n: &String| n.eq_ignore_ascii_case(&e.user))
                    {
                        nicks.push(e.user);
                    }
                }
                self.ignored_draft_nicks = nicks;
                return (Task::none(), None);
            }
            Message::CloseIgnoredUsers | Message::DiscardIgnoredUsers => {
                self.ignored_users_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.ignored_search_query.clear();
                self.ignored_selected_nick = None;
                self.ignored_draft_nicks.clear();
                return (Task::none(), None);
            }
            Message::SelectIgnoredNick(nick) => {
                self.ignored_selected_nick = Some(nick);
                return (Task::none(), None);
            }
            Message::IgnoredDraftUnignore => {
                if let Some(sel) = self.ignored_selected_nick.take() {
                    self.ignored_draft_nicks
                        .retain(|n| !n.eq_ignore_ascii_case(&sel));
                }
                return (Task::none(), None);
            }
            Message::IgnoredDraftClear => {
                self.ignored_draft_nicks.clear();
                self.ignored_selected_nick = None;
                return (Task::none(), None);
            }
            Message::SaveIgnoredUsers => {
                let keep = self.ignored_draft_nicks.clone();
                for e in load_ignored_entries_from_config() {
                    if !keep.iter().any(|k| k.eq_ignore_ascii_case(&e.user)) {
                        let _ = remove_ignore_rule_from_config(
                            &e.server,
                            e.channel.as_deref(),
                            &e.user,
                        );
                        remove_ignored_user_timestamp(
                            &e.server,
                            e.channel.as_deref(),
                            &e.user,
                        );
                    }
                }
                self.ignored_users_open = false;
                        self.set_focused_right_panel_mode(
                    crate::buffer::right_panel::Mode::Config,
                );
                self.ignored_search_query.clear();
                self.ignored_selected_nick = None;
                self.ignored_draft_nicks.clear();
                return (self.reload_config(), None);
            }
            Message::IgnoredSearchChanged(q) => {
                self.ignored_search_query = q;
                return (Task::none(), None);
            }
            Message::IgnoredSearchFocused(focused) => {
                self.ignored_search_focused = focused;
                return (Task::none(), None);
            }
            Message::SelectIgnoredServer(srv) => {
                self.ignored_selected_server = Some(srv);
                return (Task::none(), None);
            }
            Message::UnignoreEntry(srv, ch, user) => {
                let _ =
                    remove_ignore_rule_from_config(&srv, ch.as_deref(), &user);
                remove_ignored_user_timestamp(&srv, ch.as_deref(), &user);
                return (self.reload_config(), None);
            }
            Message::ClearAllIgnoredUsers => {
                let _ = clear_all_ignored_from_config();
                return (self.reload_config(), None);
            }
            Message::ToggleIgnoreAutoClearMenu => {
                self.ignore_auto_clear_menu_open =
                    !self.ignore_auto_clear_menu_open;
                return (Task::none(), None);
            }
            Message::SetIgnoreAutoClear(mode) => {
                self.ignore_auto_clear_menu_open = false;
                self.ignore_auto_clear = mode;
                save_ignore_auto_clear(mode);
                if purge_expired_ignores() {
                    return (self.reload_config(), None);
                }
                return (Task::none(), None);
            }
            Message::FontPickerSearchChanged(q) => {
                self.font_picker_search = q;
                return (Task::none(), None);
            }
            Message::RightSubviewDragWindow
 => {
                return (iced::window::drag(self.main_window()), None);
            }
            Message::RightSubviewMinimizeWindow
 => {
                return (
                    iced::window::minimize(self.main_window(), true),
                    None,
                );
            }
            Message::RightSubviewMaximizeWindow
 => {
                if self.is_fullscreen {
                    self.is_fullscreen = false;
                    return (
                        window::toggle_fullscreen(),
                        Some(Event::ToggleFullscreen),
                    );
                }
                return (
                    iced::window::toggle_maximize(self.main_window()),
                    None,
                );
            }
            Message::RightSubviewToggleFullscreenWindow
 => {
                self.is_fullscreen = !self.is_fullscreen;
                return (
                    window::toggle_fullscreen(),
                    Some(Event::ToggleFullscreen),
                );
            }
        }

        (Task::none(), None)
    }

    pub fn view_window<'a>(
        &'a self,
        window: window::Id,
        servers: &'a server::Map,
        clients: &'a client::Map,
        version: &'a Version,
        filter_chain: FilterChain,
        config: &'a Config,
        theme: &'a Theme,
    ) -> Element<'a, Message> {
        if let Some(state) = self.panes.popout.get(&window) {
            let pane_gap = config.pane.gap.outer;
            let top_padding =
                platform_specific::popped_out_window_padding(config) + pane_gap;
            let padding = padding::all(pane_gap).top(top_padding as f32);

            let content = container(
                PaneGrid::new(state, |id, pane, _maximized| {
                    let is_focused =
                        self.panes.focus == Focus { window, pane: id };
                    let buffer = pane.buffer.data();
                    let settings = buffer
                        .as_ref()
                        .and_then(|b| self.buffer_settings.get(b));

                    pane.view(
                        id,
                        1,
                        is_focused,
                        false,
                        self.typing_animation.as_ref(),
                        clients,
                        &self.file_transfers,
                        &self.models,
                        &self.previews,
                        &self.side_menu,
                        filter_chain,
                        config,
                        theme,
                        settings,
                        window != self.main_window(),
                        self,
                        self.nicklist_auto_hide,
                        &self.buffer_history,
                    )
                })
                .spacing(config.pane.gap.inner)
                .on_click(pane::Message::PaneClicked),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding);

            let base = Element::new(content)
                .map(move |message| Message::Pane(window, message));
            let base = self.with_command_bar_overlay(
                base, window, servers, clients, version, config,
            );

            return self.with_keyboard_shortcuts(base, config);
        } else if let Some(editor) = self.theme_editor.as_ref()
            && editor.window == window
        {
            return editor.view(config, theme).map(Message::ThemeEditor);
        }

        column![].into()
    }

    pub fn view<'a>(
        &'a self,
        servers: &'a server::Map,
        clients: &'a client::Map,
        version: &'a Version,
        filter_chain: FilterChain,
        config: &'a Config,
        theme: &'a Theme,
    ) -> Element<'a, Message> {
        let right_subview_open = self.font_picker_families.is_some()
            || self.theme_picker_open
            || self.wallpaper_color_panel_open
            || self.ignored_users_open;
        RIGHT_SUBVIEW_OPEN
            .store(right_subview_open, std::sync::atomic::Ordering::Relaxed);

        let pane_grid: Element<_> =
            PaneGrid::new(&self.panes.main, |id, pane, maximized| {
                let is_focused = self.panes.focus
                    == Focus {
                        window: self.main_window(),
                        pane: id,
                    };
                let panes = self.panes.main.panes.len();
                let buffer = pane.buffer.data();
                let settings =
                    buffer.as_ref().and_then(|b| self.buffer_settings.get(b));

                pane.view(
                    id,
                    panes,
                    is_focused,
                    maximized,
                    self.typing_animation.as_ref(),
                    clients,
                    &self.file_transfers,
                    &self.models,
                    &self.previews,
                    &self.side_menu,
                    filter_chain,
                    config,
                    theme,
                    settings,
                    false,
                    self,
                    self.nicklist_auto_hide,
                    &self.buffer_history,
                )
            })
            .on_click(pane::Message::PaneClicked)
            .on_resize(6, pane::Message::PaneResized)
            .on_drag(pane::Message::PaneDragged)
            .spacing(config.pane.gap.inner)
            .into();

        let outer_gap = 0.0;
        let pane_padding = if self.side_menu.hidden {
            padding::all(outer_gap)
        } else {
            match config.sidebar.position {
                data::config::sidebar::Position::Left => {
                    padding::all(outer_gap).left(config.pane.gap.inner)
                }
                data::config::sidebar::Position::Top => {
                    padding::all(outer_gap).top(config.pane.gap.inner)
                }
                data::config::sidebar::Position::Right => {
                    padding::all(outer_gap).right(config.pane.gap.inner)
                }
                data::config::sidebar::Position::Bottom => {
                    padding::all(outer_gap).bottom(config.pane.gap.inner)
                }
            }
        };

        let pane_grid =
            container(pane_grid.map(move |message| {
                Message::Pane(self.main_window(), message)
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(pane_padding);

        let base: Element<Message> = if self.side_menu.hidden {
            pane_grid.into()
        } else {
            let side_menu = self
                .side_menu
                .view(
                    servers,
                    clients,
                    &self.models,
                    &self.panes,
                    &self.server_icons,
                    config,
                    &self.file_transfers,
                    version,
                    theme,
                    self.buffer_settings.show_muted,
                    self.typing_animation.as_ref(),
                )
                .map(|e| e.map(Message::Sidebar));

            let terminal = terminal_skin_enabled();
            let content = match config.sidebar.position {
                data::config::sidebar::Position::Left
                | data::config::sidebar::Position::Top => {
                    let mut content =
                        vec![side_menu.unwrap_or_else(|| row![].into())];
                    if terminal
                        && config.sidebar.position
                            == data::config::sidebar::Position::Left
                    {
                        content.push(terminal_vertical_divider());
                    }
                    content.push(pane_grid.into());
                    content
                }
                data::config::sidebar::Position::Right
                | data::config::sidebar::Position::Bottom => {
                    let mut content = vec![pane_grid.into()];
                    if terminal
                        && config.sidebar.position
                            == data::config::sidebar::Position::Right
                    {
                        content.push(terminal_vertical_divider());
                    }
                    content.push(side_menu.unwrap_or_else(|| row![].into()));
                    content
                }
            };

            if config.sidebar.position.is_horizontal() {
                Column::with_children(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                Row::with_children(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
        };

        let base = self.with_command_bar_overlay(
            base,
            self.main_window(),
            servers,
            clients,
            version,
            config,
        );

        // El preview se muestra inline debajo de cada URL en el chat

        let base: Element<Message> = if right_subview_open {
            let pw = config
                .buffer
                .channel
                .nicklist
                .width
                .unwrap_or(228.0)
                .max(228.0);
            let sub_col =
                container(self.view_right_subview
(clients, config, theme))
                    .width(Length::Fixed(pw + 8.0))
                    .height(Length::Fill)
                    .style(|t: &Theme| {
                        let r =
                            if terminal_skin_enabled() { 0.0 } else { 24.0 };
                        container::Style {
                            background: Some(
                                t.styles().general.background.into(),
                            ),
                            border: iced::Border {
                                radius: iced::border::Radius {
                                    top_left: 0.0,
                                    top_right: r,
                                    bottom_right: r,
                                    bottom_left: 0.0,
                                },
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    });
            let right_overlay = container(sub_col)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::Alignment::End);
            stack![base, right_overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            base
        };
        let base: Element<Message> = match &self.wallpaper_mode {
            WallpaperMode::Image(path, false) if !terminal_skin_enabled() => {
                let bg_img = iced::widget::image(
                    iced::widget::image::Handle::from_path(path),
                )
                .content_fit(iced::ContentFit::Cover)
                .width(Length::Fill)
                .height(Length::Fill);
                stack![bg_img, base]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            _ => base,
        };
        self.with_keyboard_shortcuts(base, config)
    }

    fn with_command_bar_overlay<'a>(
        &'a self,
        base: Element<'a, Message>,
        window: window::Id,
        servers: &'a server::Map,
        clients: &'a client::Map,
        version: &'a Version,
        config: &'a Config,
    ) -> Element<'a, Message> {
        let command_bar = self
            .command_bar
            .as_ref()
            .filter(|_| self.command_bar_window == Some(window))
            .map(|command_bar| {
                container(
                    command_bar
                        .view(
                            servers,
                            clients,
                            &all_upstream_buffers(clients, &self.models),
                            self.panes.focus,
                            self.buffer_resize_action(),
                            version,
                            config,
                            self.main_window(),
                            self.buffer_settings.show_muted,
                        )
                        .map(Message::Task),
                )
                .padding(10.0)
                .width(Length::Fill)
                .align_x(iced::Alignment::Center)
                .into()
            });

        let base = crate::widget::modal::top(
            base,
            command_bar,
            || Message::Task(command_bar::Message::Unfocused),
            0.7,
        );

        let focused_target_info = self
            .panes
            .get(self.panes.focus.window, self.panes.focus.pane)
            .and_then(|pane| {
                let target = pane.buffer.target()?;
                let server = pane.buffer.server()?;
                Some((target, server))
            });

        if self.filehost.file_being_hovered {
            let (overlay_text, is_error) = if !config.filehost.file_drop() {
                (String::from("File drop is disabled here"), true)
            } else if let Some((target, server)) = focused_target_info {
                (
                    format!(
                        "Drop to upload & send link to {target} @ {server}"
                    ),
                    false,
                )
            } else {
                (String::from("Upload is not valid here"), true)
            };

            let text_style: fn(&Theme) -> iced::widget::text::Style =
                if is_error {
                    theme::text::error
                } else {
                    theme::text::primary
                };

            stack![
                base,
                container(
                    center(
                        container(text(overlay_text).style(text_style))
                            .style(theme::container::tooltip)
                            .padding(8),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::container::transparent_overlay),
            ]
            .into()
        } else {
            // Wrap in stack so iced can track base properly
            stack![base].into()
        }
    }

    fn with_keyboard_shortcuts<'a>(
        &'a self,
        base: Element<'a, Message>,
        config: &'a Config,
    ) -> Element<'a, Message> {
        shortcut(base, config.keyboard.shortcuts(), Message::Shortcut)
    }

    pub fn handle_buffer_event(
        &mut self,
        window: window::Id,
        id: pane_grid::Pane,
        event: buffer::Event,
        clients: &mut client::Map,
        controllers: &mut stream::Map,
        storage: &mut storage::Manager,
        config: &Config,
        focused_window: &Option<iced::window::Id>,
    ) -> (Task<Message>, Option<Event>) {
        let Some(pane) = self.panes.get_mut(window, id) else {
            return (Task::none(), None);
        };

        match event {
            buffer::Event::OpenInternalBuffer(buffer) => {
                // If opening channel discovery with a server, send LIST command if needed
                if let buffer::Internal::ChannelDiscovery(Some(server)) =
                    &buffer
                {
                    Self::send_list_command_if_needed(server, pane, clients);
                }

                return (
                    self.open_buffer(
                        data::Buffer::Internal(buffer),
                        config.actions.buffer.open_internal,
                        clients,
                        storage,
                        config,
                    ),
                    None,
                );
            }
            buffer::Event::ToggleSidebar => {
                self.toggle_sidebar();
                return (Task::none(), None);
            }
            buffer::Event::ToggleUserList => {
                let currently_visible = pane
                    .buffer
                    .data()
                    .as_ref()
                    .and_then(|b| self.buffer_settings.get(b))
                    .map_or(config.buffer.channel.nicklist.enabled, |s| {
                        s.channel.nicklist.enabled
                    });

                let next_visible = !currently_visible;

                // Limpia configuraciones individuales previas de cualquier sala
                // para que todas hereden el nuevo estado global de config.toml
                let show_muted = self.buffer_settings.show_muted;
                self.buffer_settings = dashboard::BufferSettings::default();
                self.buffer_settings.show_muted = show_muted;
                self.last_changed = Some(Instant::now());

                if let Err(err) = set_nicklist_enabled_in_config(next_visible) {
                    log::error!(
                        "Failed to update nicklist visibility in config.toml: {err}"
                    );
                    return (Task::none(), None);
                }

                return (self.reload_config(), None);
            }

            buffer::Event::OpenQuery(server, query) => {
                let query_buffer = data::Buffer::Upstream(
                    buffer::Upstream::Query(server, query),
                );

                return (
                    Task::batch(vec![
                        context_menu::close(convert::identity).map(
                            move |any_closed| {
                                Message::CloseContextMenu(window, any_closed)
                            },
                        ),
                        self.open_buffer(
                            query_buffer,
                            config.actions.buffer.message_user,
                            clients,
                            storage,
                            config,
                        ),
                    ]),
                    None,
                );
            }
            buffer::Event::CloseQuery(server, query) => {
                return (
                    Task::batch(vec![
                        context_menu::close(convert::identity).map(
                            move |any_closed| {
                                Message::CloseContextMenu(window, any_closed)
                            },
                        ),
                        self.leave_server_target(
                            clients,
                            storage,
                            config,
                            server,
                            Target::Query(query),
                            None,
                        ),
                    ]),
                    None,
                );
            }
            buffer::Event::IgnorePrivateMessage(server, query) => {
                let srv_name = server.name.to_string();
                let nick_str = query.as_str().to_string();
                if append_ignore_rule_to_config(&srv_name, None, &nick_str)
                    .is_ok()
                {
                    record_ignored_user_timestamp(&srv_name, None, &nick_str);
                }
                return (
                    Task::batch(vec![
                        self.leave_server_target(
                            clients,
                            storage,
                            config,
                            server,
                            Target::Query(query),
                            None,
                        ),
                        self.reload_config(),
                    ]),
                    None,
                );
            }
            buffer::Event::CloseChannel(server, channel) => {
                return (
                    self.leave_server_target(
                        clients,
                        storage,
                        config,
                        server,
                        Target::Channel(channel),
                        None,
                    ),
                    None,
                );
            }
            buffer::Event::ContextMenu(event) => {
                let mut tasks = if matches!(
                    event,
                    buffer::context_menu::Event::LoadUserAvatar(..)
                ) {
                    vec![]
                } else {
                    vec![context_menu::close(convert::identity).map(
                        move |any_closed| {
                            Message::CloseContextMenu(window, any_closed)
                        },
                    )]
                };

                let event = match event {
                    buffer::context_menu::Event::LoadUserAvatar(
                        server,
                        url,
                    ) => {
                        let client = if clients
                            .get_server_proxy_config(&server)
                            .is_some()
                        {
                            clients.get_server_http_client(&server)
                        } else {
                            self.http_client.clone()
                        };

                        if let Some(client) = client
                            && !self.previews.contains_key(&url)
                        {
                            self.previews
                                .insert(url.clone(), preview::State::Loading);
                            tasks.push(Task::perform(
                                data::preview::load_avatar(
                                    url.clone(),
                                    client,
                                    config.metadata.avatar.clone(),
                                    config.preview.clone(),
                                    self.previews_cache.clone(),
                                ),
                                move |result| {
                                    Message::LoadPreview((url.clone(), result))
                                },
                            ));
                        }

                        None
                    }
                    buffer::context_menu::Event::CopyText(text) => {
                        tasks.push(clipboard::write(text.clone()).discard());
                        tasks.push(clipboard::write_primary(text).discard());
                        None
                    }
                    buffer::context_menu::Event::CopySelection => None,
                    buffer::context_menu::Event::OpenUrl(url) => {
                        Some(Event::OpenUrl(
                            url,
                            config.buffer.url.prompt_before_open,
                        ))
                    }
                    buffer::context_menu::Event::HidePreview(
                        origin,
                        history_id,
                        time,
                        url,
                    ) => {
                        let kind = origin.or_else(|| {
                            pane.buffer
                                .data()
                                .and_then(history::Kind::from_buffer)
                        });
                        let parsed = url::Url::parse(&url).ok();

                        if let (Some(kind), Some(url)) = (kind, parsed) {
                            let history_update = storage::Update::HidePreview(
                                kind, history_id, time, url,
                            );

                            storage.write(
                                vec![history_update],
                                clients,
                                &self.panes,
                                focused_window,
                                config,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::ShowPreview(
                        origin,
                        history_id,
                        time,
                        url,
                    ) => {
                        let kind = origin.or_else(|| {
                            pane.buffer
                                .data()
                                .and_then(history::Kind::from_buffer)
                        });
                        let parsed = url::Url::parse(&url).ok();

                        if let (Some(kind), Some(url)) = (kind, parsed) {
                            let history_update = storage::Update::ShowPreview(
                                kind, history_id, time, url,
                            );

                            storage.write(
                                vec![history_update],
                                clients,
                                &self.panes,
                                focused_window,
                                config,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::ToggleAccessLevel(
                        server,
                        channel,
                        nick,
                        mode,
                    ) => {
                        let buffer = buffer::Upstream::Channel(
                            server.clone(),
                            channel.clone(),
                        );

                        let command = command::Irc::Mode(
                            channel.to_string(),
                            Some(mode),
                            Some(vec![nick.to_string()]),
                        );
                        let input = data::Input::from_command(buffer, command);

                        if let Some(encoded) = input.encoded() {
                            clients.send_from_buffer(
                                &input.buffer,
                                encoded,
                                TokenPriority::User,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::SendWhois(server, nick) => {
                        let buffer =
                            pane.buffer.upstream().cloned().unwrap_or_else(
                                || buffer::Upstream::Server(server.clone()),
                            );

                        let command =
                            command::Irc::Whois(None, nick.to_string());

                        let input =
                            data::Input::from_command(buffer.clone(), command);

                        if let Some(encoded) = input.encoded() {
                            clients.send_from_buffer(
                                &input.buffer,
                                encoded,
                                TokenPriority::User,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::SendWhowas(server, nick) => {
                        let buffer =
                            pane.buffer.upstream().cloned().unwrap_or_else(
                                || buffer::Upstream::Server(server.clone()),
                            );

                        let command =
                            command::Irc::Whowas(nick.to_string(), None);

                        let input =
                            data::Input::from_command(buffer.clone(), command);

                        if let Some(encoded) = input.encoded() {
                            clients.send_from_buffer(
                                &input.buffer,
                                encoded,
                                TokenPriority::User,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::SearchMessages(nick) => {
                        tasks.push(
                            self.open_buffer(
                                buffer::Internal::Search(Some(format!(
                                    "from:{nick} "
                                )))
                                .into(),
                                config.actions.buffer.open_internal,
                                clients,
                                storage,
                                config,
                            ),
                        );

                        None
                    }
                    buffer::context_menu::Event::IgnoreUser(
                        server,
                        channel,
                        nick,
                    ) => {
                        let server_name = server.name.to_string();
                        let channel_name =
                            channel.map(|c| c.as_str().to_string());
                        let nick_str = nick.as_str().to_string();

                        if let Err(err) = append_ignore_rule_to_config(
                            &server_name,
                            channel_name.as_deref(),
                            &nick_str,
                        ) {
                            log::error!(
                                "Failed to update config.toml with ignore rule: {err}"
                            );
                        } else {
                            record_ignored_user_timestamp(
                                &server_name,
                                channel_name.as_deref(),
                                &nick_str,
                            );
                            tasks.push(self.reload_config());
                        }

                        None
                    }
                    buffer::context_menu::Event::UnignoreUser(
                        server,
                        channel,
                        nick,
                    ) => {
                        let server_name = server.name.to_string();
                        let channel_name =
                            channel.map(|c| c.as_str().to_string());
                        let nick_str = nick.as_str().to_string();

                        if let Err(err) = remove_ignore_rule_from_config(
                            &server_name,
                            channel_name.as_deref(),
                            &nick_str,
                        ) {
                            log::error!(
                                "Failed to remove ignore rule from config.toml: {err}"
                            );
                        } else {
                            remove_ignored_user_timestamp(
                                &server_name,
                                channel_name.as_deref(),
                                &nick_str,
                            );
                            tasks.push(self.reload_config());
                        }
                        None
                    }
                    buffer::context_menu::Event::OpenTarget(
                        server,
                        target,
                        buffer_action,
                    ) => {
                        tasks.push(self.open_target(
                            server,
                            target,
                            clients,
                            storage,
                            buffer_action,
                            config,
                            true,
                        ));

                        None
                    }
                    buffer::context_menu::Event::InsertNickname(nick)
                    | buffer::context_menu::Event::PrependNickname(nick) => {
                        if let Some((_, _, pane)) = self.get_focused_mut() {
                            pane.buffer.insert_user_to_input(
                                nick,
                                storage,
                                &config.buffer.text_input.autocomplete,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::SendFile(_server, _nick) => {
                        let _ = open_url::open("https://swisstransfer.com");

                        None
                    }
                    buffer::context_menu::Event::CtcpRequest(
                        command,
                        server,
                        nick,
                        params,
                    ) => {
                        let buffer =
                            pane.buffer.upstream().cloned().unwrap_or_else(
                                || buffer::Upstream::Server(server.clone()),
                            );

                        let command = command::Irc::Ctcp(
                            command,
                            nick.to_string(),
                            params,
                        );

                        let input =
                            data::Input::from_command(buffer.clone(), command);

                        if let Some(encoded) = input.encoded() {
                            clients.send_from_buffer(
                                &input.buffer,
                                encoded,
                                TokenPriority::High,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::CopyTimestamp(date_time) => {
                        let date_time =
                            config.buffer.format_copy_timestamp(&date_time);

                        tasks.push(clipboard::write(date_time).discard());

                        None
                    }
                    buffer::context_menu::Event::DeleteMessage(
                        time,
                        history_id,
                    ) => {
                        if let Some(buffer) = pane.buffer.upstream() {
                            let kind = history::Kind::from(buffer.clone());

                            let history_update =
                                storage::Update::Remove(kind, history_id, time);

                            storage.write(
                                vec![history_update],
                                clients,
                                &self.panes,
                                focused_window,
                                config,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::ResendMessage(
                        time,
                        history_id,
                    ) => {
                        if let Some(buffer) = pane.buffer.upstream() {
                            clients.request_resend_message(
                                buffer.clone(),
                                history_id,
                                time,
                                storage,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::OpenReactionModal(
                        msgid,
                        server_time,
                    ) => {
                        if let Some(kind_ref) =
                            pane.buffer.upstream().map(history::KindRef::from)
                            && let Some(server) = kind_ref.as_server()
                            && let Some(message) =
                                self.models.find_message_by_id(
                                    &msgid,
                                    kind_ref,
                                    &server_time,
                                )
                        {
                            let selected_reactions = message
                                .inner
                                .selected_reactions(clients.nickname(server));

                            tasks.push(
                                pane.open_modal(
                                    id,
                                    modal::Modal::AddReaction(
                                        reaction_modal::State::new(
                                            msgid,
                                            selected_reactions,
                                        ),
                                    ),
                                )
                                .map(
                                    move |message| {
                                        Message::Pane(window, message)
                                    },
                                ),
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::RedactMessage(msgid) => {
                        tasks.push(
                            pane.open_modal(
                                id,
                                modal::Modal::RedactReason(
                                    redaction_modal::State::new(msgid),
                                ),
                            )
                            .map(move |message| Message::Pane(window, message)),
                        );

                        None
                    }
                    buffer::context_menu::Event::RedactMessageDirect(msgid) => {
                        if let Some(buffer) = pane.buffer.upstream()
                            && let Some(target) = buffer.target()
                        {
                            let command = command::Irc::Redact {
                                target: target.to_string(),
                                msgid,
                                reason: None,
                            };

                            let input = data::Input::from_command(
                                buffer.clone(),
                                command,
                            );

                            if let Some(encoded) = input.encoded() {
                                clients.send_from_buffer(
                                    &input.buffer,
                                    encoded,
                                    TokenPriority::User,
                                );
                            }
                        }

                        None
                    }

                    buffer::context_menu::Event::Reply { .. } => {
                        tasks.push(self.focus_pane(window, id));

                        None
                    }
                    buffer::context_menu::Event::ExpandMessage(
                        time,
                        history_id,
                    ) => {
                        if let Some(kind) = pane
                            .buffer
                            .upstream()
                            .map(|buffer| history::Kind::from(buffer.clone()))
                        {
                            self.models.expand_message(
                                &kind,
                                &history_id,
                                &time,
                                &config.buffer.server_messages.condense,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::ContractMessage(
                        time,
                        history_id,
                    ) => {
                        if let Some(kind) = pane
                            .buffer
                            .upstream()
                            .map(|buffer| history::Kind::from(buffer.clone()))
                        {
                            self.models.contract_message(
                                &kind,
                                &history_id,
                                &time,
                                &config.buffer.server_messages.condense,
                            );
                        }

                        None
                    }
                    buffer::context_menu::Event::TranslateMessage(_, _) => None,
                    buffer::context_menu::Event::SelectNick(_)
                    | buffer::context_menu::Event::SelectNickOnly(_) => None,
                    buffer::context_menu::Event::SelectAndMentionNick(_) => {
                        None
                    }
                };

                return (Task::batch(tasks), event);
            }
            buffer::Event::OpenBuffers(server, targets) => {
                let mut tasks = vec![];

                for (target, buffer_action) in targets {
                    tasks.push(self.open_target(
                        server.clone(),
                        target,
                        clients,
                        storage,
                        buffer_action,
                        config,
                        true,
                    ));
                }

                return (Task::batch(tasks), None);
            }
            buffer::Event::LeaveBuffers(targets, reason) => {
                if let Some(server) = pane
                    .buffer
                    .upstream()
                    .map(buffer::Upstream::as_server)
                    .cloned()
                {
                    let mut tasks = vec![];

                    for target in targets {
                        tasks.push(self.leave_server_target(
                            clients,
                            storage,
                            config,
                            server.clone(),
                            target,
                            reason.clone(),
                        ));
                    }

                    return (Task::batch(tasks), None);
                }
            }
            buffer::Event::GoToMessage(
                upstream,
                destination,
                buffer_action,
            ) => {
                self.pending_navigation = None;
                let mut navigation = model::Navigation {
                    buffer: upstream,
                    message: None,
                    buffer_action,
                    token: std::sync::Weak::new(),
                };
                match destination {
                    message::MessageLink::Message(history_id, time) => {
                        navigation.message = Some((history_id, time));
                        return (
                            self.go_to_message(
                                navigation, clients, storage, config,
                            ),
                            None,
                        );
                    }
                    message::MessageLink::Highlight(highlight) => {
                        let token = Arc::new(());
                        navigation.token = Arc::downgrade(&token);
                        self.pending_navigation = Some(token);
                        storage.request_highlight_source(navigation, highlight);
                    }
                }
            }
            buffer::Event::RequestOlderChathistory => {
                if let Some((server, target)) =
                    pane.buffer.upstream().and_then(|upstream| {
                        upstream
                            .target()
                            .map(|target| (upstream.as_server(), target))
                    })
                {
                    clients.request_older_chathistory(
                        server,
                        target,
                        TokenPriority::User,
                        storage,
                    );

                    return (Task::none(), None);
                }
            }
            buffer::Event::PreviewChanged => {
                let visible = self.visible_preview_urls_with_preview_clients(
                    clients,
                    &config.preview,
                );
                let tracking =
                    self.previews.keys().cloned().collect::<HashSet<_>>();
                let missing = visible
                    .iter()
                    .filter_map(|(url, preview_client)| {
                        (!tracking.contains(url))
                            .then_some((url.clone(), preview_client.clone()))
                    })
                    .collect::<Vec<_>>();
                let removed = tracking
                    .into_iter()
                    .filter(|url| !visible.contains_key(url))
                    .collect::<HashSet<_>>();

                for (url, _) in &missing {
                    self.previews.insert(url.clone(), preview::State::Loading);
                }

                for url in removed {
                    self.previews.remove(&url);
                }

                return (
                    Task::batch(missing.into_iter().map(
                        |(url, preview_client)| {
                            Task::perform(
                                data::preview::load(
                                    url.clone(),
                                    preview_client.clone(),
                                    config.preview.clone(),
                                    self.previews_cache.clone(),
                                ),
                                move |result| {
                                    Message::LoadPreview((url.clone(), result))
                                },
                            )
                        },
                    )),
                    None,
                );
            }
            buffer::Event::HidePreview(kind, history_id, time, url) => {
                let cleanup_task = self.cleanup_preview_state(&url, None);
                let history_update =
                    storage::Update::HidePreview(kind, history_id, time, url);

                storage.write(
                    vec![history_update],
                    clients,
                    &self.panes,
                    focused_window,
                    config,
                );

                return (cleanup_task, None);
            }
            buffer::Event::MarkAsRead(kind) => {
                storage.mark_as_read(kind);
            }
            buffer::Event::OpenUrl(url) => {
                return (
                    Task::none(),
                    Some(Event::OpenUrl(
                        url,
                        config.buffer.url.prompt_before_open,
                    )),
                );
            }

            buffer::Event::ImagePreview(image) => {
                return (Task::none(), Some(Event::ImagePreview(image)));
            }
            buffer::Event::ExpandMessage(time, history_id) => {
                if let Some(kind) =
                    pane.buffer.data().and_then(history::Kind::from_buffer)
                {
                    self.models.expand_message(
                        &kind,
                        &history_id,
                        &time,
                        &config.buffer.server_messages.condense,
                    );
                }
            }
            buffer::Event::ContractMessage(time, history_id) => {
                if let Some(kind) =
                    pane.buffer.data().and_then(history::Kind::from_buffer)
                {
                    self.models.contract_message(
                        &kind,
                        &history_id,
                        &time,
                        &config.buffer.server_messages.condense,
                    );
                }
            }
            buffer::Event::InputSent {
                open_buffers,
                was_join_command,
            } => {
                let mut tasks = vec![];

                if !was_join_command
                    && let Some(server) = pane
                        .buffer
                        .upstream()
                        .map(buffer::Upstream::as_server)
                        .cloned()
                {
                    for (target, buffer_action) in open_buffers {
                        tasks.push(self.open_target(
                            server.clone(),
                            target,
                            clients,
                            storage,
                            buffer_action,
                            config,
                            true,
                        ));
                    }
                }

                return (Task::batch(tasks), None);
            }
            buffer::Event::SelectedServer(server) => {
                Self::send_list_command_if_needed(&server, pane, clients);

                self.last_changed = Some(Instant::now());

                return (Task::none(), None);
            }
            buffer::Event::SendUnsafeList(server) => {
                Self::send_list_command(&server, pane, clients);

                return (Task::none(), None);
            }
            buffer::Event::CloseChannelDiscovery => {
                if self.panes.len() == 1 {
                    if let Some(last_channel) = self.last_channel.clone() {
                        return (
                            self.open_buffer(
                                data::Buffer::Upstream(last_channel),
                                BufferAction::ReplacePane,
                                clients,
                                storage,
                                config,
                            ),
                            None,
                        );
                    }
                }

                return (
                    self.close_pane(clients, storage, config, window, id),
                    None,
                );
            }
            buffer::Event::OpenAndCloseChannel(server, channel) => {
                let target_buffer = data::Buffer::Upstream(
                    buffer::Upstream::Channel(server.clone(), channel.clone()),
                );

                if !clients.contains_channel(&server, &channel) {
                    clients.join(&server, slice::from_ref(&channel));
                }

                if self.panes.len() == 1 {
                    return (
                        self.open_buffer(
                            target_buffer,
                            BufferAction::ReplacePane,
                            clients,
                            storage,
                            config,
                        ),
                        None,
                    );
                } else {
                    let close_task =
                        self.close_pane(clients, storage, config, window, id);
                    let open_task = self.open_buffer(
                        target_buffer,
                        BufferAction::ReplacePane,
                        clients,
                        storage,
                        config,
                    );
                    return (close_task.chain(open_task), None);
                }
            }
            buffer::Event::ConfigSaved => {
                return (self.reload_config(), None);
            }
            buffer::Event::PanelSetting(ps) => {
                use crate::buffer::right_panel::PanelSetting as PS;
                let msg = match ps {
                    PS::ToggleMode => Message::ToggleTerminalSkin,
                    PS::ToggleLineSkin => Message::ToggleGraphicalLineSkin,
                    PS::ToggleRecentChannels => {
                        Message::ToggleRecentsBar

                    }
                    PS::ToggleLayoutTiling => {
                        Message::SetTilingMode(!matches!(
                            config.actions.sidebar.buffer,
                            BufferAction::NewPane
                        ))
                    }
                    PS::ToggleInputNick => Message::ToggleGraphicalNickButton,
                    PS::CycleSizeApp => {
                        let sc = f32::from(config.scale_factor);
                        if (sc - 0.5).abs() < 0.01 {
                            Message::SetScaleFactor(0.8)
                        } else if (sc - 0.8).abs() < 0.01 {
                            Message::SetScaleFactor(1.0)
                        } else if (sc - 1.0).abs() < 0.01 {
                            Message::SetScaleFactor(1.5)
                        } else if (sc - 1.5).abs() < 0.01 {
                            Message::SetScaleFactor(2.0)
                        } else {
                            Message::SetScaleFactor(0.5)
                        }
                    }
                    PS::OpenThemes => {
                        self.close_all_right_subviews();
                        self.set_focused_right_panel_mode(
                            crate::buffer::right_panel::Mode::Hidden,
                        );
                                        Message::OpenThemePicker
                    }
                    PS::CycleWallpaper => {
                        let is_on =
                            !matches!(self.wallpaper_mode, WallpaperMode::None)
                                || self.chat_border_line;
                        if is_on {
                            self.wallpaper_mode = WallpaperMode::None;
                            self.wallpaper_tab = WallpaperTab::Off;
                            self.chat_border_line = false;
                            save_wallpaper_mode(&self.wallpaper_mode);
                            save_chat_border_line(false);
                            return (self.reload_config(), None);
                        } else {
                            self.close_all_right_subviews();
                            self.wallpaper_color_panel_open = true;
                            self.set_focused_right_panel_mode(
                                crate::buffer::right_panel::Mode::Hidden,
                            );
                            let hex = if self
                                .wallpaper_color_input
                                .trim()
                                .is_empty()
                            {
                                "#121A24".to_string()
                            } else {
                                self.wallpaper_color_input.trim().to_string()
                            };
                            self.wallpaper_color_input = hex.clone();
                            self.wallpaper_mode = WallpaperMode::Color(
                                hex,
                                self.wallpaper_color_target_chat,
                            );
                            save_wallpaper_mode(&self.wallpaper_mode);
                            return (self.reload_config(), None);
                        }
                    }
                    PS::OpenFonts => {
                        self.close_all_right_subviews();
                        self.set_focused_right_panel_mode(
                            crate::buffer::right_panel::Mode::Hidden,
                        );
                                        Message::Sidebar(sidebar::Message::OpenFontPicker)
                    }
                    PS::OpenIgnored => {
                        self.close_all_right_subviews();
                        self.set_focused_right_panel_mode(
                            crate::buffer::right_panel::Mode::Hidden,
                        );
                                        Message::OpenIgnoredUsers
                    }
                    PS::TogglePreviews => Message::TogglePreviewEnabled,
                    PS::ToggleTyping => Message::ToggleTypingShowEnabled,
                    PS::ToggleBadges => Message::ToggleNicknameBadgesEnabled,
                    PS::ToggleReactions => Message::ToggleReactionsFeature,
                    PS::ToggleTranslate => Message::ToggleTranslateFeature,
                    PS::ToggleServerMessages => {
                        Message::ToggleServerMessagesEnabled
                    }
                    PS::ToggleBubbleStyle => {
                        Message::Sidebar(sidebar::Message::CycleMessageStyle)
                    }
                    PS::CyclePrivateMessages => Message::SetAllowMessagesMode(
                        self.allow_messages_mode.next(),
                    ),
                    PS::OpenConfigEditor => {
                        Message::Sidebar(sidebar::Message::Replace(
                            buffer::Internal::ConfigEditor.into(),
                        ))
                    }
                    PS::OpenLogs => {
                        Message::Sidebar(sidebar::Message::Replace(
                            buffer::Internal::Logs.into(),
                        ))
                    }
                    PS::CycleTopic => Message::CycleGraphicalTopicMode,
                    PS::CycleButtons => Message::CycleGraphicalButtonsMode,
                    PS::CyclePanel => Message::CycleGraphicalPanelMode,
                    PS::CycleInbox => Message::CycleGraphicalInboxMode,
                    PS::CycleTitleBar => Message::CycleTitleBarMode,
                    PS::CycleEmojis => Message::CycleGraphicalEmojisMode,
                    PS::OpenAddServers => {
                        Message::Sidebar(sidebar::Message::OpenAddServer)
                    }
                    PS::OpenUserManual => {
                        Message::Sidebar(sidebar::Message::OpenEmptyBuffer)
                    }
                };
                return (Task::done(msg), None);
            }
            buffer::Event::Close => {
                        return (self.refocus_pane(), None);
            }
            buffer::Event::SaveAndReloadConfig => {
                return (self.save_config_editor_or_reload_config(), None);
            }
            buffer::Event::OpenServer(server) => {
                return (Task::none(), Some(Event::OpenServer(server)));
            }
            buffer::Event::Reconnect(server) => {
                controllers.connect(&server);
            }
            buffer::Event::FilehostUpload {
                server,
                target,
                file_paths,
                upload_ids,
                abort_registrations,
            } => {
                let Some(upload_url) =
                    clients.get_filehost(&server).map(String::from)
                else {
                    let history_update = storage::Update::Message(
                        Some(server),
                        message::Message::status(
                            Status::Error,
                            target.into(),
                            "no filehost configured for server {server}"
                                .to_string(),
                            Timestamp::now(),
                        ),
                    );

                    storage.write(
                        vec![history_update],
                        clients,
                        &self.panes,
                        focused_window,
                        config,
                    );

                    return (Task::none(), None);
                };

                let pending = filehost::PendingUpload {
                    window,
                    pane_id: id,
                    is_override_url: clients.get_filehost_is_override(&server),
                    has_credentials: clients
                        .get_filehost_auth(&server)
                        .is_some(),
                    server,
                    target,
                    upload_url,
                    file_paths,
                    upload_ids,
                    abort_registrations,
                };

                let (task, event) = self.filehost.upload(
                    pending,
                    clients,
                    self.http_client.clone(),
                    &config.proxy,
                );

                let task = task.map(Message::Filehost);

                if let Some(filehost::Event::PromptBeforeUpload {
                    upload_url,
                    has_credentials,
                    window,
                }) = event
                {
                    return (
                        task,
                        Some(Event::PromptBeforeFileUpload {
                            upload_url,
                            has_credentials,
                            window,
                        }),
                    );
                }

                return (task, None);
            }
            buffer::Event::SidebarAction(msg) => {
                return (Task::done(Message::Sidebar(msg)), None);
            }
            buffer::Event::OpenServerStatus(server) => {
                self.side_menu.show_server_tabs.insert(server.clone());
                return (
                    self.open_buffer(
                        buffer::Upstream::Server(server).into(),
                        BufferAction::ReplacePane,
                        clients,
                        storage,
                        config,
                    ),
                    None,
                );
            }
            buffer::Event::DisconnectServer(server) => {
                controllers.disable_autoconnect(&server);
                self.buffer_history.retain(|b| b.as_server() != &server);

                let mut tasks = vec![];
                let focused_is_this_server =
                    self.panes.get_focused().is_some_and(|(_, _, p)| {
                        p.buffer.server().as_ref() == Some(&server)
                    });

                if focused_is_this_server {
                    let next_buf = self
                        .buffer_history
                        .iter()
                        .find(|b| match b {
                            buffer::Upstream::Channel(srv, ch) => {
                                srv != &server
                                    && clients.contains_channel(srv, ch)
                            }
                            buffer::Upstream::Query(srv, q) => {
                                srv != &server && clients.contains_query(srv, q)
                            }
                            buffer::Upstream::Server(srv) => srv != &server,
                        })
                        .cloned()
                        .or_else(|| {
                            clients
                                .connected_servers()
                                .filter(|srv| *srv != &server)
                                .find_map(|srv| {
                                    clients.get_channels(srv).next().map(|ch| {
                                        buffer::Upstream::Channel(
                                            srv.clone(),
                                            ch.clone(),
                                        )
                                    })
                                })
                        });

                    if let Some(prev_buf) = next_buf {
                        tasks.push(self.open_buffer(
                            prev_buf.into(),
                            BufferAction::ReplacePane,
                            clients,
                            storage,
                            config,
                        ));
                    }
                }

                return (
                    Task::batch(tasks),
                    Some(Event::QuitServer(
                        server,
                        config.buffer.commands.quit.default_reason.clone(),
                    )),
                );
            }
            buffer::Event::MinimizeWindow => {
                return (iced::window::minimize(window, true), None);
            }
            buffer::Event::MaximizeWindow => {
                if self.is_fullscreen && window == self.main_window() {
                    self.is_fullscreen = false;
                    return (
                        window::toggle_fullscreen(),
                        Some(Event::ToggleFullscreen),
                    );
                }
                return (iced::window::toggle_maximize(window), None);
            }
            buffer::Event::ToggleFullscreenWindow => {
                if window == self.main_window() {
                    self.is_fullscreen = !self.is_fullscreen;
                    return (
                        window::toggle_fullscreen(),
                        Some(Event::ToggleFullscreen),
                    );
                }
                return (iced::window::toggle_maximize(window), None);
            }
            buffer::Event::CloseWindow => {
                if window == self.main_window() {
                    return (Task::none(), Some(Event::Exit));
                } else {
                    return (
                        self.close_pane(clients, storage, config, window, id),
                        None,
                    );
                }
            }
            buffer::Event::DragWindow => {
                return (iced::window::drag(window), None);
            }
        }

        (Task::none(), None)
    }

    fn handle_filehost_message(
        &mut self,
        msg: filehost::Message,
        clients: &client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        focused_window: &Option<iced::window::Id>,
    ) -> (Task<Message>, Option<Event>) {
        match msg {
            filehost::Message::UploadDone {
                window,
                pane_id,
                target,
                id,
                url,
            } => {
                let buf_msg = match &target {
                    Some(Target::Channel(_)) => buffer::Message::Channel(
                        buffer::channel::Message::FilehostUploadDone {
                            id,
                            url,
                        },
                    ),
                    Some(Target::Query(_)) => buffer::Message::Query(
                        buffer::query::Message::FilehostUploadDone { id, url },
                    ),
                    None => buffer::Message::Server(
                        buffer::server::Message::FilehostUploadDone { id, url },
                    ),
                };
                (
                    Task::done(Message::Pane(
                        window,
                        pane::Message::Buffer(pane_id, buf_msg),
                    )),
                    None,
                )
            }
            filehost::Message::UploadFailed {
                window,
                pane_id,
                server,
                target,
                id,
                error,
            } => {
                let decrement_msg = match &target {
                    Some(Target::Channel(_)) => buffer::Message::Channel(
                        buffer::channel::Message::FilehostUploadDone {
                            id,
                            url: None,
                        },
                    ),
                    Some(Target::Query(_)) => buffer::Message::Query(
                        buffer::query::Message::FilehostUploadDone {
                            id,
                            url: None,
                        },
                    ),
                    None => buffer::Message::Server(
                        buffer::server::Message::FilehostUploadDone {
                            id,
                            url: None,
                        },
                    ),
                };

                let decrement_task = Task::done(Message::Pane(
                    window,
                    pane::Message::Buffer(pane_id, decrement_msg),
                ));

                let history_update = storage::Update::Message(
                    Some(server),
                    message::Message::status(
                        Status::Error,
                        target.into(),
                        format!("Upload failed: {error}"),
                        Timestamp::now(),
                    ),
                );

                storage.write(
                    vec![history_update],
                    clients,
                    &self.panes,
                    focused_window,
                    config,
                );

                (decrement_task, None)
            }
            filehost::Message::KnownSaved(Err(error)) => {
                log::error!("failed to save known filehost URLs: {error}");

                (Task::none(), None)
            }
            filehost::Message::KnownSaved(Ok(())) => (Task::none(), None),
        }
    }

    pub fn handle_event(
        &mut self,
        window: window::Id,
        event: event::Event,
        servers: &server::Map,
        clients: &mut client::Map,
        version: &Version,
        config: &Config,
        theme: &mut Theme,
    ) -> Task<Message> {
        self.last_activity = Some(Instant::now());

        use event::Event::*;
        match event {
            Escape => {
                if self.url_preview_modal.is_some() {
                    self.url_preview_modal = None;
                    return self.refocus_pane();
                }

                if let Some((window, pane, state)) = self.get_focused() {
                    if state.buffer.has_selected_nick() {
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(
                                pane,
                                buffer::Message::Channel(
                                    buffer::channel::Message::ClearNickSelection,
                                ),
                            ),
                        ));
                    }

                    // A focus menu swallows Escape to close itself, leaving
                    // the message focused
                    if state.buffer.in_focus_menu()
                        && let Some(msg) =
                            state.buffer.close_focus_menu_message()
                    {
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(pane, msg),
                        ));
                    }

                    if state.buffer.in_focus_mode()
                        && let Some(msg) =
                            state.buffer.exit_focus_mode_message()
                    {
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(pane, msg),
                        ));
                    }
                }

                if self.command_bar_window == Some(window) {
                    self.toggle_command_bar(
                        servers,
                        clients,
                        &closed_upstream_buffers(self, clients),
                        version,
                        config,
                        theme,
                    )
                } else if self.theme_editor.as_ref().map(|e| e.window)
                    == Some(window)
                {
                    // Remove preview to discard it
                    *theme = theme.selected();

                    self.close_theme_editor()
                } else {
                    context_menu::close(convert::identity).map(
                        move |any_closed| {
                            Message::CloseContextMenu(window, any_closed)
                        },
                    )
                }
            }
            Copy => {
                if let Some((window, pane, state)) = self.get_focused()
                    && state.buffer.in_focus_mode()
                    && let Some(msg) = state.buffer.focus_action_message(
                        buffer::FocusAction::CopyText,
                        clients,
                    )
                {
                    return Task::done(Message::Pane(
                        window,
                        pane::Message::Buffer(pane, msg),
                    ));
                }

                selectable_text::selected(|selected_text| {
                    Message::SelectedText(
                        selected_text,
                        clipboard::ClipboardKind::Standard,
                    )
                })
            }
            LeftClick => self.exit_focus_mode_task().unwrap_or_else(Task::none),
            ResetFocus => {
                // While the action menu is open, its overlay handles clicks
                if self
                    .get_focused()
                    .is_some_and(|(_, _, state)| state.buffer.in_focus_menu())
                {
                    return Task::none();
                }
                self.pending_focus_frames = 1;
                self.exit_focus_mode_task().unwrap_or_else(Task::none)
            }
            UpdatePrimaryClipboard => {
                selectable_text::selected(|selected_text| {
                    Message::SelectedText(
                        selected_text,
                        clipboard::ClipboardKind::Primary,
                    )
                })
            }
            Char(ch) => {
                if let Some((window, pane, state)) = self.get_focused() {
                    if state.buffer.has_selected_nick() && ch.is_alphanumeric()
                    {
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(
                                pane,
                                buffer::Message::Channel(
                                    buffer::channel::Message::NickListJumpChar(
                                        ch,
                                    ),
                                ),
                            ),
                        ));
                    }

                    let inbox_is_auto =
                        self.graphical_inbox_mode == InboxMode::Auto;

                    if inbox_is_auto
                        && !self.ignored_users_open
                        && self.command_bar.is_none()
                        && self.font_picker_families.is_none()
                        && self.add_server_form.is_none()
                        && self.theme_editor.is_none()
                        && !state.buffer.in_focus_mode()
                        && !state.buffer.in_focus_menu()
                        && !state.buffer.is_nicklist_search_focused()
                        && !ch.is_control()
                    {
                        let copy_char = ch.is_alphanumeric().then_some(ch);
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(
                                pane,
                                buffer::Message::WakeGraphicalInbox(copy_char),
                            ),
                        ));
                    }
                }

                Task::none()
            }
            Key(key_bind, repeat) => {
                use data::shortcut::FocusCommand;

                if let Some(form) = &mut self.add_server_form {
                    use data::shortcut::KeyBind;
                    use iced::keyboard::{Key, Modifiers, key::Named};

                    let is_next = key_bind
                        == KeyBind::from((
                            Key::Named(Named::Tab),
                            Modifiers::empty(),
                        ))
                        || key_bind
                            == KeyBind::from((
                                Key::Named(Named::ArrowDown),
                                Modifiers::empty(),
                            ));
                    let is_prev = key_bind
                        == KeyBind::from((
                            Key::Named(Named::Tab),
                            Modifiers::SHIFT,
                        ))
                        || key_bind
                            == KeyBind::from((
                                Key::Named(Named::ArrowUp),
                                Modifiers::empty(),
                            ));
                    let is_space = key_bind
                        == KeyBind::from((
                            Key::Named(Named::Space),
                            Modifiers::empty(),
                        ));

                    if is_next || is_prev {
                        let len = 12;
                        let cur = form.focused_field % len;
                        let next = if is_prev {
                            (cur + len - 1) % len
                        } else {
                            (cur + 1) % len
                        };
                        form.focused_field = next;
                        return add_server_focus_task(form);
                    }

                    if is_space {
                        match form.focused_field {
                            5 => {
                                form.autoconnect = !form.autoconnect;
                                return Task::none();
                            }
                            6 => {
                                form.use_tls = !form.use_tls;
                                return Task::none();
                            }
                            7 => {
                                form.websocket = !form.websocket;
                                return Task::none();
                            }
                            _ => {}
                        }
                    }
                }

                let Some((window, pane, state)) = self.get_focused() else {
                    return Task::none();
                };

                {
                    use data::shortcut::KeyBind;
                    use iced::keyboard::{Key, Modifiers, key::Named};

                    if key_bind
                        == KeyBind::from((
                            Key::Named(Named::Tab),
                            Modifiers::empty(),
                        ))
                    {
                        if state.buffer.is_nicklist_search_focused() {
                            if let Some(msg) =
                                state.buffer.right_panel_search_tab_message()
                            {
                                return Task::done(Message::Pane(
                                    window,
                                    pane::Message::Buffer(pane, msg),
                                ));
                            }
                        } else if state
                            .buffer
                            .can_tab_to_nicklist_search(config)
                            && let Some(msg) =
                                state.buffer.focus_right_panel_search_message()
                        {
                            return Task::done(Message::Pane(
                                window,
                                pane::Message::Buffer(pane, msg),
                            ));
                        }
                    }
                }

                if state.buffer.is_nicklist_search_focused() {
                    return Task::none();
                }

                if state.buffer.has_selected_nick() {
                    use data::shortcut::KeyBind;
                    use iced::keyboard::{Key, Modifiers, key::Named};

                    let nick_msg = if key_bind
                        == KeyBind::from((
                            Key::Named(Named::ArrowUp),
                            Modifiers::empty(),
                        )) {
                        Some(buffer::channel::Message::NickListMove(-1))
                    } else if key_bind
                        == KeyBind::from((
                            Key::Named(Named::ArrowDown),
                            Modifiers::empty(),
                        ))
                    {
                        Some(buffer::channel::Message::NickListMove(1))
                    } else if key_bind
                        == KeyBind::from((
                            Key::Named(Named::Enter),
                            Modifiers::empty(),
                        ))
                    {
                        Some(buffer::channel::Message::NickListOpenSelected)
                    } else {
                        None
                    };

                    if let Some(msg) = nick_msg {
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(
                                pane,
                                buffer::Message::Channel(msg),
                            ),
                        ));
                    } // <-- Cierra `if let Some(msg) = nick_msg`
                } // <-- Cierra `if state.buffer.has_selected_nick()`

                if state.buffer.in_focus_menu() {
                    return Task::none();
                } // <-- Cierra `if state.buffer.in_focus_menu()`

                let in_focus = state.buffer.in_focus_mode();

                let Some(command) =
                    config.keyboard.focus_command(&key_bind, in_focus)
                else {
                    let inbox_is_auto =
                        self.graphical_inbox_mode == InboxMode::Auto;

                    if inbox_is_auto
                        && !in_focus
                        && !self.ignored_users_open
                        && self.command_bar.is_none()
                        && self.font_picker_families.is_none()
                        && self.add_server_form.is_none()
                        && self.theme_editor.is_none()
                    {
                        return Task::done(Message::Pane(
                            window,
                            pane::Message::Buffer(
                                pane,
                                buffer::Message::WakeGraphicalInbox(None),
                            ),
                        ));
                    }
                    return Task::none();
                };

                let msg = match command {
                    FocusCommand::Up
                    | FocusCommand::Down
                    | FocusCommand::Left
                    | FocusCommand::Right => {
                        let direction = match command {
                            FocusCommand::Up => FocusDirection::Up,
                            FocusCommand::Down => FocusDirection::Down,
                            FocusCommand::Left => FocusDirection::Left,
                            FocusCommand::Right => FocusDirection::Right,
                            _ => unreachable!(),
                        };

                        state.buffer.focus_navigate_message(direction, repeat)
                    }
                    FocusCommand::Activate | FocusCommand::ActivateAlt
                        if !in_focus =>
                    {
                        None
                    }
                    FocusCommand::Activate
                        if state.buffer.has_focused_component() =>
                    {
                        state.buffer.focus_action_message(
                            buffer::FocusAction::OpenLink,
                            clients,
                        )
                    }
                    FocusCommand::Activate => {
                        state.buffer.activate_focused_message_message()
                    }
                    FocusCommand::ActivateAlt => {
                        state.buffer.open_focus_menu_message()
                    }
                    FocusCommand::Reply => in_focus
                        .then_some(state.buffer.focus_action_message(
                            buffer::FocusAction::Reply,
                            clients,
                        ))
                        .flatten(),
                    FocusCommand::React => in_focus
                        .then_some(state.buffer.focus_action_message(
                            buffer::FocusAction::OpenReactionModal,
                            clients,
                        ))
                        .flatten(),
                    FocusCommand::Redact => in_focus
                        .then_some(state.buffer.focus_action_message(
                            buffer::FocusAction::Redact,
                            clients,
                        ))
                        .flatten(),
                };

                msg.map_or_else(Task::none, |msg| {
                    Task::done(Message::Pane(
                        window,
                        pane::Message::Buffer(pane, msg),
                    ))
                })
            }
        }
    }

    fn handle_command_bar_command(
        &mut self,
        command: command_bar::Command,
        clients: &mut client::Map,
        controllers: &mut stream::Map,
        servers: &server::Map,
        storage: &mut storage::Manager,
        theme: &mut Theme,
        config: &Config,
        main_window: &Window,
    ) -> (Task<Message>, Option<Event>) {
        match command {
            command_bar::Command::Version(command) => match command {
                command_bar::Version::Application(_) => {
                    let _ = open_url::open(RELEASE_WEBSITE);
                    (Task::none(), None)
                }
            },
            command_bar::Command::Buffer(command) => match command {
                command_bar::Buffer::Maximize(_) => {
                    self.maximize_pane();
                    (Task::none(), None)
                }
                command_bar::Buffer::NewHorizontal => {
                    (self.new_pane(pane_grid::Axis::Horizontal), None)
                }
                command_bar::Buffer::NewVertical => {
                    (self.new_pane(pane_grid::Axis::Vertical), None)
                }
                command_bar::Buffer::Close => {
                    let Focus { window, pane } = self.panes.focus;
                    (
                        self.close_pane(clients, storage, config, window, pane),
                        None,
                    )
                }
                command_bar::Buffer::Replace(buffer) => (
                    self.open_buffer(
                        buffer,
                        BufferAction::ReplacePane,
                        clients,
                        storage,
                        config,
                    ),
                    None,
                ),
                command_bar::Buffer::Popout => {
                    (self.popout_pane(clients, storage, config), None)
                }
                command_bar::Buffer::Merge => {
                    (self.merge_pane(clients, storage, config), None)
                }
                command_bar::Buffer::ShowMutedBuffers(show_muted_buffers) => {
                    self.buffer_settings.show_muted = show_muted_buffers;
                    (Task::none(), None)
                }
            },
            command_bar::Command::Configuration(command) => match command {
                command_bar::Configuration::OpenConfigDirectory => {
                    let _ = open_url::open(Config::config_dir());
                    (Task::none(), None)
                }
                command_bar::Configuration::OpenCacheDirectory => {
                    let _ = open_url::open(environment::cache_dir());
                    (Task::none(), None)
                }
                command_bar::Configuration::OpenDataDirectory => {
                    let _ = open_url::open(environment::data_dir());
                    (Task::none(), None)
                }
                command_bar::Configuration::OpenWebsite => {
                    let _ = open_url::open(environment::WIKI_WEBSITE);
                    (Task::none(), None)
                }
                command_bar::Configuration::Reload => {
                    (self.save_config_editor_or_reload_config(), None)
                }
                command_bar::Configuration::OpenConfigFile => {
                    let _ = open_url::open(Config::path());
                    (Task::none(), None)
                }
            },
            command_bar::Command::Theme(command) => match command {
                command_bar::Theme::Switch(new) => {
                    *theme = Theme::from(new);
                    (Task::none(), None)
                }
                command_bar::Theme::OpenEditor => {
                    if let Some(editor) = &self.theme_editor {
                        (window::gain_focus(editor.window), None)
                    } else {
                        let (editor, task) =
                            ThemeEditor::open(main_window, config);

                        self.theme_editor = Some(editor);

                        (task.then(|_| Task::none()), None)
                    }
                }
                command_bar::Theme::OpenThemesWebsite => {
                    let _ = open_url::open(environment::THEME_WEBSITE);
                    (Task::none(), None)
                }
            },
            command_bar::Command::Application(application) => match application
            {
                command_bar::Application::Quit => {
                    (Task::none(), Some(Event::Exit))
                }
                command_bar::Application::ToggleFullscreen => {
                    (window::toggle_fullscreen(), Some(Event::ToggleFullscreen))
                }
                command_bar::Application::ToggleSidebarVisibility => {
                    self.toggle_sidebar();
                    (Task::none(), None)
                }
            },
            command_bar::Command::Server(server) => match server {
                command_bar::Server::Connect(server) => {
                    connect_server(server, controllers, servers);
                    (Task::none(), None)
                }
                command_bar::Server::Disconnect(server) => (
                    Task::none(),
                    Some(Event::QuitServer(
                        server,
                        config.buffer.commands.quit.default_reason.clone(),
                    )),
                ),
                command_bar::Server::ReloadIcon(server) => (
                    self.remove_server_icon(clients, &server)
                        .chain(self.request_server_icon(clients, &server)),
                    None,
                ),
            },
        }
    }

    fn close_theme_editor(&mut self) -> Task<Message> {
        if let Some(editor) = self.theme_editor.take() {
            window::close(editor.window)
        } else {
            Task::none()
        }
    }

    fn toggle_theme_editor(
        &mut self,
        main_window: &Window,
        config: &Config,
    ) -> Task<Message> {
        if self.theme_editor.is_some() {
            self.close_theme_editor()
        } else {
            let (editor, task) = ThemeEditor::open(main_window, config);

            self.theme_editor = Some(editor);

            task.then(|_| Task::none())
        }
    }

    fn toggle_internal_buffer(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        buffer: buffer::Internal,
    ) -> Task<Message> {
        let open = self.panes.iter().find_map(|(window_id, pane, state)| {
            (state.buffer.internal().as_ref() == Some(&buffer))
                .then_some((window_id, pane))
        });

        if let Some((window, pane)) = open {
            self.close_pane(clients, storage, config, window, pane)
        } else {
            self.open_buffer(
                buffer.into(),
                config.actions.buffer.open_internal,
                clients,
                storage,
                config,
            )
        }
    }

    fn send_list_command_if_needed(
        server: &data::Server,
        pane: &Pane,
        clients: &mut client::Map,
    ) {
        let is_needed = if clients.get_server_supports_list(server) {
            clients.get_channel_discovery_manager(server).is_none_or(
                data::channel_discovery::Manager::needs_fetch_or_refetch,
            )
        } else {
            clients
                .get_channel_discovery_manager(server)
                .is_some_and(data::channel_discovery::Manager::needs_refetch)
        };

        if is_needed {
            Self::send_list_command(server, pane, clients);
        }
    }

    fn send_list_command(
        server: &data::Server,
        pane: &Pane,
        clients: &mut client::Map,
    ) {
        let buffer = pane
            .buffer
            .upstream()
            .cloned()
            .unwrap_or_else(|| buffer::Upstream::Server(server.clone()));

        let command = command::Irc::List(None, None);
        let input = data::Input::from_command(buffer, command);

        if let Some(encoded) = input.encoded() {
            clients.send_from_buffer(
                &input.buffer,
                encoded,
                TokenPriority::User,
            );
        }
    }

    fn go_to_message(
        &mut self,
        navigation: model::Navigation,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        let buffer = data::Buffer::Upstream(navigation.buffer);

        let mut tasks = vec![];

        if self.panes.get_mut_by_buffer(&buffer).is_none() {
            tasks.push(self.open_buffer(
                buffer.clone(),
                navigation.buffer_action,
                clients,
                storage,
                config,
            ));
        }

        if let Some((history_id, time)) = navigation.message
            && history_id != history::Id::Undetermined
            && let Some((window, pane, state)) =
                self.panes.get_mut_by_buffer(&buffer)
        {
            tasks.push(
                state
                    .buffer
                    .scroll_to_message(
                        history_id,
                        time,
                        &self.models,
                        storage,
                        config,
                    )
                    .map(move |message| {
                        Message::Pane(
                            window,
                            pane::Message::Buffer(pane, message),
                        )
                    }),
            );
        }

        Task::batch(tasks)
    }

    fn open_buffer(
        &mut self,
        buffer: data::Buffer,
        buffer_action: BufferAction,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        self.pending_navigation = None;

        if let data::Buffer::Internal(buffer::Internal::Search(Some(query))) =
            &buffer
        {
            let open =
                self.panes.iter_mut().find_map(|(window, pane, state)| {
                    let Buffer::Search(search) = &mut state.buffer else {
                        return None;
                    };
                    search.set_query(query.clone());
                    Some((window, pane))
                });

            if let Some((window, pane)) = open {
                return self.focus_pane(window, pane);
            }
        }

        let open_in = self.panes.iter().find_map(|(window, pane, state)| {
            (state.buffer.data().as_ref() == Some(&buffer))
                .then_some((window, pane))
        });

        self.last_changed = Some(Instant::now());
        self.pending_focus_frames = 2;

        if let Some(upstream) = buffer.upstream() {
            self.buffer_history.retain(|b| b != upstream);
            self.buffer_history.push_front(upstream.clone());
            self.buffer_history.truncate(20);

            let kind = history::Kind::from(upstream.clone());
            self.side_menu.unread_buffers.remove(&kind);
            self.side_menu.highlight_buffers.remove(&kind);

            match upstream {
                buffer::Upstream::Channel(server, channel) => {
                    self.last_channel = Some(upstream.clone());
                    clients.prioritize_who_poll(server, channel);
                }
                buffer::Upstream::Query(server, query) => {
                    let kind =
                        history::Kind::Query(server.clone(), query.clone());
                    self.side_menu.has_unread_pm = false;
                    storage.mark_as_read(kind.clone());
                    storage.show_in_sidebar(kind, true);

                    clients.add_query(server, query.clone());
                }
                buffer::Upstream::Server(..) => (),
            }
        } else if let Some(internal) = buffer.internal() {
            match internal {
                buffer::Internal::ChannelMonitor => {
                    if open_in.is_none() {
                        storage.reload_channel_monitor(
                            clients,
                            &config.channel_monitor,
                        );
                    }
                }
                buffer::Internal::FileTransfers
                | buffer::Internal::Logs
                | buffer::Internal::Highlights
                | buffer::Internal::ChannelDiscovery(_)
                | buffer::Internal::ConfigEditor
                | buffer::Internal::Search(_) => (),
            }
        }

        match buffer_action {
            BufferAction::ReplacePane => {
                // If buffer already is open, we swap it with focused pane.
                if let Some((window, pane)) = open_in {
                    if window != self.panes.focus.window
                        || pane != self.panes.focus.pane
                    {
                        return self.swap_pane_with_focus(window, pane);
                    } else {
                        return self.refocus_pane();
                    }
                }

                let Focus { window, pane } = self.panes.focus;

                if let Some(state) = self.panes.get_mut(window, pane) {
                    if config.buffer.mark_as_read.on_buffer_close.mark_as_read(
                        state.buffer.is_scrolled_to_bottom().is_some_and(
                            |is_scrolled_to_bottom| is_scrolled_to_bottom,
                        ),
                    ) && let Some(kind) =
                        state.buffer.data().and_then(history::Kind::from_buffer)
                    {
                        storage.mark_as_read(kind);
                    }

                    if let Some(buffer::Upstream::Channel(server, channel)) =
                        state.buffer.upstream()
                    {
                        clients.deprioritize_who_poll(server, channel);
                    }

                    Dashboard::close_buffer(
                        &state.buffer,
                        clients,
                        storage,
                        config,
                        true,
                    );

                    let prev_panel = match &state.buffer {
                        Buffer::Channel(ch) => Some(ch.right_panel.clone()),
                        Buffer::Query(q) => Some(q.right_panel.clone()),
                        Buffer::Server(s) => Some(s.right_panel.clone()),
                        _ => None,
                    };

                    state.buffer = Buffer::from_data(
                        buffer, clients, storage, state.size, config,
                    );
                    if let Buffer::Channel(ch) = &mut state.buffer {
                        ch.right_panel.show_recents_bar = self.show_recents_bar;
                    }

                    if let Some(mut panel) = prev_panel {
                        panel.search.clear();
                        panel.search_focused = false;
                        match &mut state.buffer {
                            Buffer::Channel(ch) => {
                                ch.right_panel = panel;
                            }
                            Buffer::Query(q) => {
                                if panel.mode
                                    == crate::buffer::right_panel::Mode::NickList
                                {
                                    panel.mode = crate::buffer::right_panel::Mode::BuffersList;
                                }
                                q.right_panel = panel;
                            }
                            Buffer::Server(s) => {
                                if panel.mode
                                    == crate::buffer::right_panel::Mode::NickList
                                {
                                    panel.mode = crate::buffer::right_panel::Mode::BuffersList;
                                }
                                s.right_panel = panel;
                            }
                            _ => {}
                        }
                    }

                    self.last_changed = Some(Instant::now());

                    Task::batch(vec![
                        self.reset_pane(window, pane),
                        self.focus_pane(window, pane),
                    ])
                } else {
                    log::error!("Didn't find any panes to replace");
                    Task::none()
                }
            }
            BufferAction::NewPane => {
                // If buffer already is open, we focus it.
                if let Some((window, pane)) = open_in {
                    self.panes.focus = Focus { window, pane };

                    return self.focus_pane(window, pane);
                }

                // If we only have one pane, and its empty, we replace it.
                if self.panes.len() == 1 {
                    let pane = self
                        .panes
                        .main
                        .iter()
                        .next()
                        .and_then(|(pane, state)| {
                            matches!(state.buffer, Buffer::Empty(_))
                                .then_some(pane)
                        })
                        .copied();

                    if let Some(pane) = pane {
                        self.panes.main.panes.entry(pane).and_modify(|p| {
                            p.buffer = Buffer::from_data(
                                buffer.clone(),
                                clients,
                                storage,
                                p.size,
                                config,
                            );
                        });
                        self.last_changed = Some(Instant::now());

                        return self.focus_pane(self.main_window(), pane);
                    }
                }

                let (pane_to_split, pane_to_split_state) = {
                    if matches!(
                        config.pane.split_axis,
                        config::pane::SplitAxis::LargestShorter
                    ) && let Some((pane, pane_state)) =
                        self.panes.main.panes.iter().reduce(
                            |(acc_pane, acc_pane_state), (pane, pane_state)| {
                                let pane_area = pane_state.size.width
                                    * pane_state.size.height;
                                let acc_pane_area = acc_pane_state.size.width
                                    * acc_pane_state.size.height;

                                if pane_area > acc_pane_area {
                                    (pane, pane_state)
                                } else {
                                    (acc_pane, acc_pane_state)
                                }
                            },
                        )
                    {
                        (*pane, pane_state)
                    } else if self.panes.focus.window == self.main_window()
                        && let Some(pane_state) =
                            self.panes.main.panes.get(&self.panes.focus.pane)
                    {
                        (self.panes.focus.pane, pane_state)
                    } else if let Some((pane, pane_state)) =
                        self.panes.main.panes.iter().last()
                    {
                        (*pane, pane_state)
                    } else {
                        log::error!("Didn't find any panes to split");
                        return Task::none();
                    }
                };

                let split_axis = match config.pane.split_axis {
                    config::pane::SplitAxis::Horizontal => {
                        pane_grid::Axis::Horizontal
                    }
                    config::pane::SplitAxis::Vertical => {
                        pane_grid::Axis::Vertical
                    }
                    config::pane::SplitAxis::Shorter
                    | config::pane::SplitAxis::LargestShorter => {
                        if pane_to_split_state.size.height
                            < pane_to_split_state.size.width
                        {
                            pane_grid::Axis::Vertical
                        } else {
                            pane_grid::Axis::Horizontal
                        }
                    }
                };

                let result = self.panes.main.split(
                    split_axis,
                    pane_to_split,
                    Pane::new(Buffer::from_data(
                        buffer,
                        clients,
                        storage,
                        pane_to_split_state.size,
                        config,
                    )),
                );

                if let Some((pane, _)) = result {
                    return self.focus_pane(self.main_window(), pane);
                }

                Task::none()
            }
            BufferAction::NewWindow => {
                iced::window::position(self.main_window()).then({
                    let pane = Pane::new(Buffer::from_data(
                        buffer.clone(),
                        clients,
                        storage,
                        Size::default(),
                        config,
                    ));

                    let config = config.clone();
                    move |main_window_position| {
                        let (_, task) = window::open(window::Settings {
                            // Just big enough to show all components in combobox
                            position: main_window_position
                                .map(|point| {
                                    window::Position::Specific(
                                        point + Vector::new(20.0, 20.0),
                                    )
                                })
                                .unwrap_or_default(),
                            exit_on_close_request: false,
                            ..window::settings(&config)
                        });

                        task.map({
                            let pane = pane.clone();
                            move |id| Message::NewWindow(id, pane.clone())
                        })
                    }
                })
            }
        }
    }

    pub fn leave_all_queries(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        server: Server,
        queries: Vec<target::Query>,
    ) -> Task<Message> {
        let tasks: Vec<Task<Message>> = queries
            .into_iter()
            .map(|query| {
                self.leave_server_target(
                    clients,
                    storage,
                    config,
                    server.clone(),
                    query.clone().into_target(),
                    None,
                )
            })
            .collect();

        Task::batch(tasks)
    }

    pub fn leave_buffer(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        buffer: buffer::Upstream,
    ) -> (Task<Message>, Option<Event>) {
        match buffer {
            buffer::Upstream::Server(server) => {
                let open =
                    self.panes.iter().find_map(|(window, pane, state)| {
                        state
                            .buffer
                            .upstream()
                            .is_some_and(|buffer| {
                                if let buffer::Upstream::Server(buffer_server) =
                                    buffer
                                {
                                    *buffer_server == server
                                } else {
                                    false
                                }
                            })
                            .then_some((window, pane))
                    });

                // Close pane
                let task = if let Some((window, pane)) = open {
                    self.close_pane(clients, storage, config, window, pane)
                } else {
                    Task::none()
                };

                let event = Some(Event::QuitServer(
                    server,
                    config.buffer.commands.quit.default_reason.clone(),
                ));

                (task, event)
            }
            buffer::Upstream::Channel(server, channel) => (
                self.leave_server_target(
                    clients,
                    storage,
                    config,
                    server,
                    Target::Channel(channel),
                    None,
                ),
                None,
            ),
            buffer::Upstream::Query(server, query) => (
                self.leave_server_target(
                    clients,
                    storage,
                    config,
                    server,
                    Target::Query(query),
                    None,
                ),
                None,
            ),
        }
    }

    pub fn leave_server_target(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        server: Server,
        target: Target,
        reason: Option<String>,
    ) -> Task<Message> {
        let open = self.panes.iter().find_map(|(window, pane, state)| {
            (state.buffer.server().as_ref() == Some(&server)
                && state.buffer.target().as_ref() == Some(&target))
            .then_some((window, pane))
        });

        let kind = match target {
            Target::Channel(channel) => {
                // Send part & close history file
                let command = command::Irc::Part(
                    channel.to_string(),
                    reason.or(config
                        .buffer
                        .commands
                        .part
                        .default_reason
                        .clone()),
                );

                let buffer =
                    buffer::Upstream::Channel(server.clone(), channel.clone());

                let input = data::Input::from_command(buffer, command);

                if let Some(encoded) = input.encoded() {
                    clients.send_from_buffer(
                        &input.buffer,
                        encoded,
                        TokenPriority::High,
                    );
                }

                history::Kind::Channel(server, channel)
            }
            Target::Query(query) => {
                // No PART to send, just remove query.
                unmark_pm_accepted(&server, query.as_str());
                clients.remove_query(&server, &query);

                history::Kind::Query(server.clone(), query)
            }
        };

        let _is_query = matches!(kind, history::Kind::Query(..));
        let query_server = kind.as_server().cloned();
        self.side_menu.unread_buffers.remove(&kind);
        self.side_menu.highlight_buffers.remove(&kind);
        let close_task = if let Some((window, pane)) = open {
            self.close_pane(clients, storage, config, window, pane)
        } else {
            storage.show_in_sidebar(kind.clone(), false);

            Task::none()
        };

        self.buffer_history
            .retain(|b| history::Kind::from(b.clone()) != kind);

        if let Some((_, _, focused)) = self.panes.get_focused()
            && matches!(focused.buffer, Buffer::Empty(_))
        {
            let target_buffer = self
                .buffer_history
                .iter()
                .find(|b| match b {
                    buffer::Upstream::Channel(srv, ch) => {
                        clients.contains_channel(srv, ch)
                    }
                    buffer::Upstream::Query(srv, q) => {
                        clients.contains_query(srv, q)
                    }
                    buffer::Upstream::Server(_) => true,
                })
                .cloned()
                .or_else(|| {
                    query_server.as_ref().and_then(|srv| {
                        clients.get_channels(srv).next().map(|ch| {
                            buffer::Upstream::Channel(srv.clone(), ch.clone())
                        })
                    })
                })
                .or_else(|| {
                    clients.connected_servers().find_map(|srv| {
                        clients.get_channels(srv).next().map(|ch| {
                            buffer::Upstream::Channel(srv.clone(), ch.clone())
                        })
                    })
                });

            if let Some(prev_buffer) = target_buffer {
                return close_task.chain(self.open_buffer(
                    prev_buffer.into(),
                    BufferAction::ReplacePane,
                    clients,
                    storage,
                    config,
                ));
            }
        }

        close_task
    }

    pub fn remove_server_icon(
        &mut self,
        clients: &mut client::Map,
        server: &Server,
    ) -> Task<Message> {
        let icon_url = clients.get_icon_url(server);

        self.server_icons
            .remove(server, icon_url)
            .map(Message::ServerIcon)
    }

    pub fn request_server_icon(
        &mut self,
        clients: &mut client::Map,
        server: &Server,
    ) -> Task<Message> {
        let icon_url = clients.get_icon_url(server);

        let http_client = if clients.get_server_proxy_config(server).is_some() {
            clients.get_server_http_client(server)
        } else {
            self.http_client.clone()
        };

        self.server_icons
            .request(server, icon_url, http_client)
            .map(Message::ServerIcon)
    }

    pub fn request_override_server_icons(
        &mut self,
        servers: &server::Map,
    ) -> Task<Message> {
        Task::batch(servers.entries().filter_map(|entry| {
            if entry.config.icon.enabled
                && let Some(override_url) = &entry.config.icon.override_url
            {
                let http_client =
                    if let Some(proxy_config) = &entry.config.proxy {
                        config::proxy::build_client(Some(proxy_config), None)
                            .ok()
                            .map(Arc::from)
                    } else {
                        self.http_client.clone()
                    };

                Some(
                    self.server_icons
                        .request(&entry.server, Some(override_url), http_client)
                        .map(Message::ServerIcon),
                )
            } else {
                None
            }
        }))
    }

    fn exit_focus_mode_task(&self) -> Option<Task<Message>> {
        let (window, pane, state) = self.panes.get_focused()?;

        if !state.buffer.in_focus_mode() {
            return None;
        }

        let msg = state.buffer.exit_focus_mode_message()?;

        Some(Task::done(Message::Pane(
            window,
            pane::Message::Buffer(pane, msg),
        )))
    }

    pub fn refocus_pane(&mut self) -> Task<Message> {
        if self.ignored_users_open
            || self.command_bar.is_some()
            || self.font_picker_families.is_some()
            || self.add_server_form.is_some()
            || self.theme_editor.is_some()
            || self.panes.get_focused().is_some_and(|(_, _, p)| {
                p.modal.is_some()
                    || p.buffer.has_selected_nick()
                    || p.buffer.is_nicklist_search_focused()
                    || p.buffer.is_emoji_picker_open()
                    || p.buffer.in_focus_mode()
                    || p.buffer.in_focus_menu()
            })
        {
            return Task::none();
        }

        let Focus { window, pane } = self.panes.focus;

        return self
            .panes
            .iter()
            .find_map(|(w, p, state)| {
                (w == window && p == pane).then(|| {
                    state.buffer.focus().map(move |message| {
                        Message::Pane(
                            window,
                            pane::Message::Buffer(pane, message),
                        )
                    })
                })
            })
            .unwrap_or_else(Task::none);
    }

    fn focus_pane(
        &mut self,
        window: window::Id,
        pane: pane_grid::Pane,
    ) -> Task<Message> {
        self.pending_navigation = None;
        if let Some(state) = self.panes.get(window, pane)
            && let Some(upstream) = state.buffer.upstream()
        {
            if matches!(upstream, buffer::Upstream::Channel(..)) {
                self.last_channel = Some(upstream.clone());
            } else if matches!(upstream, buffer::Upstream::Query(..)) {
                self.side_menu.has_unread_pm = false;
            }
            let kind = history::Kind::from(upstream.clone());
            self.side_menu.unread_buffers.remove(&kind);
            self.side_menu.highlight_buffers.remove(&kind);
        }

        if (self.panes.focus != Focus { window, pane })
            || self.panes.focus_history.is_empty()
        {
            // Clear focus mode on the buffer losing focus
            let old_focus = self.panes.focus;
            if let Some(state) =
                self.panes.get_mut(old_focus.window, old_focus.pane)
            {
                state.buffer.clear_focus_mode();
            }

            self.panes.focus = Focus { window, pane };
            self.pending_focus_frames = 2;

            self.last_changed = Some(Instant::now());

            if window == self.main_window() {
                self.panes.focus_history.push_front(pane);

                self.panes.focus_history.truncate(FOCUS_HISTORY_LEN);

                if self.is_pane_maximized() {
                    self.panes.main.restore();
                    self.panes.main.maximize(pane);
                }
            }

            return self.refocus_pane();
        }

        Task::none()
    }

    fn focus_first_pane(&mut self, window: window::Id) -> Task<Message> {
        let pane = self
            .panes
            .iter()
            .find_map(|(w, pane, _)| (w == window).then_some(pane));

        pane.map_or(Task::none(), |pane| self.focus_pane(window, pane))
    }

    pub fn focus_window_pane(&mut self, window: window::Id) -> Task<Message> {
        if self.panes.focus.window == window {
            self.refocus_pane()
        } else if let Some(pane) = self.panes.focus_history.front()
            && window == self.main_window()
        {
            self.focus_pane(window, *pane)
        } else {
            self.focus_first_pane(window)
        }
    }

    pub fn focus_window(&mut self, window: window::Id) -> Task<Message> {
        let task = self.focus_window_pane(window);

        window::gain_focus(window).chain(task)
    }

    fn maximize_pane(&mut self) {
        if self.is_pane_maximized() {
            self.panes.main.restore();
        } else if self.panes.focus.window == self.main_window() {
            self.panes.main.maximize(self.panes.focus.pane);
        }
    }

    fn is_pane_maximized(&self) -> bool {
        self.panes.main.maximized().is_some()
    }

    fn new_pane(&mut self, axis: pane_grid::Axis) -> Task<Message> {
        if self.panes.focus.window == self.main_window() {
            // If there is any focused pane on main window, split it
            return self.split_pane(axis);
        } else {
            // If there is no focused pane, split the last pane or create a new empty grid
            let pane =
                self.panes.main.iter().last().map(|(pane, _)| pane).copied();

            if let Some(pane) = pane {
                let result = self.panes.main.split(
                    axis,
                    pane,
                    Pane::new(Buffer::empty()),
                );
                self.last_changed = Some(Instant::now());

                if let Some((pane, _)) = result {
                    return self.focus_pane(self.main_window(), pane);
                }
            } else {
                let (state, pane) =
                    pane_grid::State::new(Pane::new(Buffer::empty()));
                self.panes.main = state;
                self.last_changed = Some(Instant::now());
                return self.focus_pane(self.main_window(), pane);
            }
        }

        Task::none()
    }

    fn split_pane(&mut self, axis: pane_grid::Axis) -> Task<Message> {
        if self.panes.focus.window == self.main_window() {
            let result = self.panes.main.split(
                axis,
                self.panes.focus.pane,
                Pane::new(Buffer::empty()),
            );
            self.last_changed = Some(Instant::now());
            if let Some((pane, _)) = result {
                return self.focus_pane(self.main_window(), pane);
            }
        }

        Task::none()
    }

    fn reset_pane(
        &mut self,
        window: window::Id,
        pane: pane_grid::Pane,
    ) -> Task<Message> {
        if let Some(state) = self.panes.get_mut(window, pane) {
            state.buffer.reset();
        }

        Task::none()
    }

    fn close_pane(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        window: window::Id,
        pane: pane_grid::Pane,
    ) -> Task<Message> {
        let mut tasks = vec![];

        if let Some(state) = self.panes.get(window, pane) {
            Dashboard::close_buffer(
                &state.buffer,
                clients,
                storage,
                config,
                false,
            );
        }

        self.last_changed = Some(Instant::now());

        if window == self.main_window() {
            self.panes.focus_history.retain(|p| *p != pane);

            if let Some((_, sibling)) = self.panes.main.close(pane) {
                if (Focus { window, pane } == self.panes.focus) {
                    tasks.push(self.focus_pane(self.main_window(), sibling));
                }
            } else if let Some(pane) = self.panes.main.get_mut(pane) {
                pane.buffer = Buffer::empty();
            }
        } else if self.panes.popout.remove(&window).is_some() {
            if self.command_bar_window == Some(window) {
                self.close_command_bar();
            }

            tasks.push(
                window::close(window)
                    .chain(self.focus_window(self.main_window())),
            );
        }

        Task::batch(tasks)
    }

    fn close_buffer(
        buffer: &Buffer,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
        replaced: bool,
    ) {
        if let Some(kind) = buffer.data().and_then(history::Kind::from_buffer) {
            let is_scrolled_to_bottom = buffer
                .is_scrolled_to_bottom()
                .is_some_and(|is_scrolled_to_bottom| is_scrolled_to_bottom);

            let hide_in_sidebar = match &kind {
                history::Kind::Query(server, query) => {
                    if config.buffer.close.query.close(replaced) {
                        clients.remove_query(server, query);
                        true
                    } else {
                        !clients.contains_query(server, query)
                    }
                }
                history::Kind::Channel(server, channel) => {
                    !clients.contains_channel(server, channel)
                }
                _ => false,
            };

            storage.close_model(
                kind,
                is_scrolled_to_bottom,
                hide_in_sidebar,
                config,
            );
        }

        if let Some(buffer::Upstream::Channel(server, channel)) =
            buffer.upstream()
        {
            clients.deprioritize_who_poll(server, channel);
        }
    }

    fn popout_pane(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        let Focus { pane, .. } = self.panes.focus;

        self.panes.focus_history.retain(|p| *p != pane);

        if let Some((pane, _)) = self.panes.main.close(pane)
            && let Some(buffer) = pane.buffer.data()
        {
            return self.open_buffer(
                buffer,
                BufferAction::NewWindow,
                clients,
                storage,
                config,
            );
        }

        Task::none()
    }

    fn merge_pane(
        &mut self,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        let Focus { window, pane } = self.panes.focus;

        if let Some(pane) = self
            .panes
            .popout
            .remove(&window)
            .and_then(|panes| panes.get(pane).cloned())
        {
            let task = match pane.buffer.data() {
                Some(buffer) => self.open_buffer(
                    buffer,
                    BufferAction::NewPane,
                    clients,
                    storage,
                    config,
                ),
                None => self.new_pane(pane_grid::Axis::Horizontal),
            };

            return Task::batch(vec![
                window::close(window),
                window::gain_focus(self.main_window()).chain(task),
            ]);
        }

        Task::none()
    }

    fn swap_pane_with_focus(
        &mut self,
        from_window: window::Id,
        from_pane: pane_grid::Pane,
    ) -> Task<Message> {
        self.last_changed = Some(Instant::now());

        let Focus {
            window: to_window,
            pane: to_pane,
        } = self.panes.focus;

        if from_window == self.main_window() && to_window == self.main_window()
        {
            self.panes.main.swap(from_pane, to_pane);

            self.focus_pane(from_window, from_pane)
        } else {
            if let Some((from_state, to_state)) = self
                .panes
                .get(from_window, from_pane)
                .cloned()
                .zip(self.panes.get(to_window, to_pane).cloned())
            {
                if let Some(state) = self.panes.get_mut(from_window, from_pane)
                {
                    *state = to_state;
                }
                if let Some(state) = self.panes.get_mut(to_window, to_pane) {
                    *state = from_state;
                }
            }

            Task::none()
        }
    }

    pub fn tick(
        &mut self,
        now: Instant,
        clients: &client::Map,
        config: &Config,
        is_focused: bool,
    ) -> Task<Message> {
        if !self.has_typing_activity(clients, config) {
            self.typing_animation = None;
        }

        let mut tasks = vec![];

        if purge_expired_ignores() {
            tasks.push(self.reload_config());
        }

        if let Some(last_changed) = self.last_changed
            && now.duration_since(last_changed) >= SAVE_AFTER
        {
            let dashboard = data::Dashboard::from(&*self);

            self.last_changed = None;

            tasks
                .push(Task::perform(dashboard.save(), Message::DashboardSaved));
        }

        // Si el panel enfocado está vacío al arrancar y ya hay una sala conectada, enfocarla una vez
        if !self.auto_focused_initial_channel
            && self.panes.get_focused().is_some_and(|(_, _, pane)| {
                matches!(pane.buffer, Buffer::Empty(_))
            })
            && let Some(first_channel) =
                clients.connected_servers().find_map(|srv| {
                    clients.get_channels(srv).next().map(|ch| {
                        buffer::Upstream::Channel(srv.clone(), ch.clone())
                    })
                })
        {
            self.auto_focused_initial_channel = true;
            tasks.push(Task::done(Message::AutoFocusInitialChannel(
                first_channel,
            )));
        }
        let overlay_open = self.command_bar.is_some()
            || self.font_picker_families.is_some()
            || self.add_server_form.is_some()
            || self.theme_editor.is_some()
            || self.theme_picker_open
            || self.ignored_users_open
            || self.size_app_custom_mode
            || self.font_size_custom_mode
            || self.panes.get_focused().is_some_and(|(_, _, pane)| {
                pane.modal.is_some()
                    || pane.buffer.in_focus_mode()
                    || pane.buffer.in_focus_menu()
                    || pane.buffer.is_emoji_picker_open()
                    || pane.buffer.has_selected_nick()
                    || pane.buffer.is_nicklist_search_focused()
            });

        if is_focused && !overlay_open && self.pending_focus_frames > 0 {
            self.pending_focus_frames -= 1;
            tasks.push(self.refocus_pane());
        }
        Task::batch(tasks)
    }
    pub fn animation_tick(
        &mut self,
        now: Instant,
        clients: &client::Map,
        config: &Config,
    ) -> Task<Message> {
        if self.has_typing_activity(clients, config) {
            buffer::typing::advance(&mut self.typing_animation, now);
        } else {
            self.typing_animation = None;
        }

        Task::none()
    }

    pub fn toggle_command_bar(
        &mut self,
        servers: &server::Map,
        clients: &client::Map,
        buffers: &[buffer::Upstream],
        version: &Version,
        config: &Config,
        theme: &mut Theme,
    ) -> Task<Message> {
        match self.command_bar_window {
            Some(window) if window == self.panes.focus.window => {
                // Remove theme preview
                *theme = theme.selected();

                self.close_command_bar();
                // Refocus the pane so text input gets refocused
                let Focus { window, pane } = self.panes.focus;
                self.focus_pane(window, pane)
            }
            Some(_) => {
                *theme = theme.selected();

                self.close_command_bar();
                self.open_command_bar(
                    servers, clients, buffers, version, config,
                )
            }
            None => self
                .open_command_bar(servers, clients, buffers, version, config),
        }
    }

    fn toggle_sidebar(&mut self) {
        self.side_menu.toggle_visibility();
        self.last_changed = Some(Instant::now());
    }

    fn open_command_bar(
        &mut self,
        servers: &server::Map,
        clients: &client::Map,
        buffers: &[buffer::Upstream],
        version: &Version,
        config: &Config,
    ) -> Task<Message> {
        self.command_bar_window = Some(self.panes.focus.window);

        let command_bar = CommandBar::new(
            servers,
            clients,
            buffers,
            version,
            config,
            self.panes.focus,
            self.buffer_resize_action(),
            self.main_window(),
            self.buffer_settings.show_muted,
        );

        let focus_task = command_bar.focus();

        self.command_bar = Some(command_bar);

        focus_task.map(Message::Task)
    }

    fn close_command_bar(&mut self) {
        self.command_bar = None;
        self.command_bar_window = None;
    }

    fn buffer_resize_action(&self) -> data::buffer::Resize {
        let can_resize_buffer = self.panes.focus.window == self.main_window()
            && self.panes.len() > 1;
        data::buffer::Resize::action(
            can_resize_buffer,
            self.is_pane_maximized(),
        )
    }

    pub fn receive_file_transfer(
        &mut self,
        server: &Server,
        casemapping: isupport::CaseMap,
        request: file_transfer::ReceiveRequest,
        clients: &dyn ClientsContext,
        storage: &mut storage::Manager,
        config: &Config,
        notifications: &mut Notifications,
        focused_window: &Option<iced::window::Id>,
    ) -> Option<Task<Message>> {
        if !config.file_transfer.enabled {
            log::info!(
                "file transfer request from {} ignored",
                request.from.formatted(UsernameFormat::Full)
            );

            return None;
        }

        let event = self.file_transfers.receive(request.clone(), config)?;

        notifications.notify(
            config,
            &Notification::FileTransferRequest {
                nick: request.from.nickname().to_owned(),
                casemapping,
                filename: match event {
                    file_transfer::manager::Event::NewTransfer(
                        ref transfer,
                        _,
                    ) => transfer.filename.clone(),
                },
            },
            server,
        );

        let query = target::Query::from(request.from);

        let task = self.handle_file_transfer_event(
            server,
            &query,
            event,
            clients,
            storage,
            config,
            focused_window,
        );

        Some(task)
    }

    pub fn handle_file_transfer_event(
        &mut self,
        server: &Server,
        query: &target::Query,
        event: file_transfer::manager::Event,
        clients: &dyn ClientsContext,
        storage: &mut storage::Manager,
        config: &Config,
        focused_window: &Option<iced::window::Id>,
    ) -> Task<Message> {
        match event {
            file_transfer::manager::Event::NewTransfer(transfer, task) => {
                let message_with_context = match transfer.direction {
                    file_transfer::Direction::Received => {
                        data::Message::file_transfer_request_received(
                            &transfer.remote_user,
                            query,
                            &transfer.filename,
                        )
                    }
                    file_transfer::Direction::Sent => {
                        data::Message::file_transfer_request_sent(
                            &transfer.remote_user,
                            query,
                            &transfer.filename,
                        )
                    }
                };

                let history_update = storage::Update::Message(
                    Some(server.clone()),
                    message_with_context,
                );

                storage.write(
                    vec![history_update],
                    clients,
                    &self.panes,
                    focused_window,
                    config,
                );

                Task::run(task, Message::FileTransfer)
            }
        }
    }

    fn from_data(
        data: data::Dashboard,
        storage: &mut storage::Manager,
        config: &Config,
        main_window: &Window,
    ) -> (Self, Task<Message>) {
        let panes = Panes::new(
            Panes::configuration(
                data.pane,
                &client::Map::default(),
                storage,
                config,
            ),
            &data.focus_buffer,
            main_window,
        );

        for (_, _, pane) in panes.iter() {
            if let Some(buffer::Upstream::Query(server, query)) = pane
                .buffer
                .data()
                .as_ref()
                .and_then(|buffer| buffer.upstream())
            {
                storage.show_in_sidebar(
                    history::Kind::Query(server.clone(), query.clone()),
                    true,
                );
            }
        }

        let (sidebar, sidebar_task) =
            Sidebar::new(data.sidebar.is_hidden() || config.sidebar.hidden);

        let mut dashboard = Self {
            panes,
            side_menu: sidebar,
            models: model::Manager::default(),
            last_changed: None,
            command_bar: None,
            command_bar_window: None,
            file_transfers: file_transfer::Manager::default(),
            theme_editor: None,
            previews: preview::Collection::default(),
            previews_cache: Arc::new(preview_cache(&config.preview)),
            server_icons: server_icon::Manager::default(),
            typing_animation: None,
            http_client: http_client_from_config(config).map(Arc::new),
            buffer_settings: data.buffer_settings.clone(),
            filehost: filehost::Manager::new(),
            reloading_config: false,
            pending_navigation: None,
            last_activity: Some(Instant::now()),
            last_channel: None,
            pending_focus_frames: 2,
            nicklist_auto_hide: matches!(
                load_graphical_panel_mode(),
                TerminalZoneMode::Auto
            ),
            auto_focused_initial_channel: false,
            buffer_history: VecDeque::new(),
            font_picker_families: None,
            font_picker_prev: None,
            add_server_form: None,
            is_fullscreen: false,
            show_recents_bar: true,
            imgur_client_id_input: load_imgur_client_id(),
            wallpaper_mode: load_wallpaper_mode(),
            wallpaper_color_panel_open: false,
            wallpaper_tab: match load_wallpaper_mode() {
                WallpaperMode::None | WallpaperMode::Line => WallpaperTab::Off,
                WallpaperMode::Image(_, _) => WallpaperTab::Image,
                WallpaperMode::Color(_, _) => WallpaperTab::Color,
            },
            wallpaper_color_input: match load_wallpaper_mode() {
                WallpaperMode::Color(c, _) => c,
                _ => "#121A24".to_string(),
            },
            wallpaper_color_target_chat: match load_wallpaper_mode() {
                WallpaperMode::Color(_, chat_only)
                | WallpaperMode::Image(_, chat_only) => chat_only,
                _ => false,
            },
            wallpaper_color_brightness: 0.5,
            chat_border_line: load_chat_border_line(),
            buttons_auto_hide: matches!(
                load_graphical_buttons_mode(),
                TerminalZoneMode::Auto
            ),
            terminal_skin: terminal_skin_enabled(),
            terminal_topic_mode: load_terminal_topic_mode(),
            terminal_buttons_mode: load_terminal_buttons_mode(),
            terminal_panel_mode: load_terminal_panel_mode(),
            terminal_inbox_mode: load_terminal_inbox_mode(),
            terminal_emojis_mode: load_terminal_emojis_mode(),
            graphical_topic_mode: load_graphical_topic_mode(),
            graphical_panel_mode: load_graphical_panel_mode(),
            graphical_buttons_mode: load_graphical_buttons_mode(),
            graphical_inbox_mode: load_graphical_inbox_mode(),
            graphical_emojis_mode: load_graphical_emojis_mode(),
            graphical_nick_button: load_graphical_nick_button(),
            graphical_line_skin: load_graphical_line_skin(),
            title_bar_mode: load_title_bar_mode(),
            theme_picker_open: false,
            theme_picker_selected_slot: 2,
            size_app_menu_open: false,
            size_app_custom_mode: false,
            size_app_custom_input: format!(
                "{}",
                f32::from(config.scale_factor)
            ),
            font_size_menu_open: false,
            font_size_custom_mode: false,
            font_size_custom_input: format!(
                "{}",
                config.font.size.map_or(19, u8::from)
            ),
            custom_theme_bg_input: load_custom_theme_hexes().0,
            custom_theme_bubble_input: load_custom_theme_hexes().1,
            custom_theme_accent_input: load_custom_theme_hexes().2,
            font_color_menu_open: false,
            font_color_custom_mode: false,
            font_color_custom_input: load_custom_font_color()
                .map_or_else(|| "#e8e6e3".to_string(), |(h, _)| h),
            custom_mention_color_input: load_custom_chat_colors().0,
            custom_self_msg_color_input: load_custom_chat_colors().1,
            custom_action_color_input: load_custom_chat_colors().2,
            change_nick_mode: false,
            change_nick_input: String::new(),
            translate_enabled: load_feature_flags().0,
            translate_installing: false,
            reactions_enabled: load_feature_flags().1,
            allow_messages_mode: load_allow_messages_mode(),
            allow_messages_menu_open: false,
            ignored_users_open: false,
            ignore_auto_clear_menu_open: false,
            ignore_auto_clear: load_ignore_auto_clear(),
            ignored_search_query: String::new(),
            ignored_search_focused: false,
            ignored_selected_server: None,
            ignored_draft_nicks: Vec::new(),
            ignored_selected_nick: None,
            url_preview_modal: None,
            add_server_panel_search: String::new(),
            font_picker_search: String::new(),
            theme_picker_search: String::new(),
        };
        let mut tasks = vec![sidebar_task.map(Message::Sidebar)];

        for pane in data.popout_panes {
            // Popouts are only a single pane
            let pane_grid::Configuration::Pane(pane) = Panes::configuration(
                pane,
                &client::Map::default(),
                storage,
                config,
            ) else {
                continue;
            };
            if let Some(buffer) = pane.buffer.data() {
                tasks.push(dashboard.open_buffer(
                    buffer,
                    BufferAction::NewWindow,
                    &mut client::Map::default(),
                    storage,
                    config,
                ));
            }
        }
        let first_channel_pane =
            dashboard.panes.iter().find_map(|(window, pane, state)| {
                matches!(
                    state.buffer.data(),
                    Some(data::Buffer::Upstream(buffer::Upstream::Channel(..)))
                )
                .then_some((window, pane))
            });
        if let Some((window, pane)) = first_channel_pane {
            dashboard.panes.focus = Focus { window, pane };
            dashboard.panes.focus_history = VecDeque::from([pane]);
        }

        dashboard.pending_focus_frames = 3;

        let tasks = Task::batch(tasks).chain(dashboard.refocus_pane());

        (dashboard, tasks)
    }

    pub fn handle_file_drop(&mut self, path: PathBuf) -> Task<Message> {

        let Focus { window, pane } = self.panes.focus;

        let Some(pane_state) = self.panes.get(window, pane) else {
            return Task::none();
        };

        let msg = match &pane_state.buffer {
            Buffer::Channel(_) => Some(buffer::Message::Channel(
                buffer::channel::Message::FilesDropped(vec![path]),
            )),
            Buffer::Query(_) => Some(buffer::Message::Query(
                buffer::query::Message::FilesDropped(vec![path]),
            )),
            Buffer::Server(_) => Some(buffer::Message::Server(
                buffer::server::Message::FilesDropped(vec![path]),
            )),
            _ => None,
        };

        if let Some(msg) = msg {
            Task::done(Message::Pane(window, pane::Message::Buffer(pane, msg)))
        } else {
            Task::none()
        }
    }

    pub fn handle_notification_event(
        &mut self,
        event: notification::Event,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        match event {
            notification::Event::NotificationResponse { action, buffer } => {
                // When an notification action is performed in Wayland the
                // application is not automatically brought forward.  Since
                // there is currently no interface to ensure the application is
                // activated with non-dismissal notification interactions,
                // request attention in order to do so (should be a noop in
                // other environments).

                let window_id = if let Some(buffer) = &buffer
                    && let Some((window, _, _)) =
                        self.panes.get_by_buffer(buffer)
                {
                    window
                } else {
                    self.panes.focus.window
                };

                let activate_application = iced::window::request_user_attention(
                    window_id,
                    Some(iced::window::UserAttention::Informational),
                );

                match action {
                    toast::Action::Dismiss => Task::none(),
                    toast::Action::ActivateApplication => activate_application,
                    toast::Action::OpenBuffer => {
                        if let Some(buffer) = buffer {
                            activate_application.chain(self.open_buffer(
                                buffer,
                                config.actions.notification.open_buffer,
                                clients,
                                storage,
                                config,
                            ))
                        } else {
                            activate_application
                        }
                    }
                }
            }
            notification::Event::RequestAttention { buffer } => {
                let window_id = if let Some(buffer) = buffer
                    && let Some((window, _, _)) =
                        self.panes.get_by_buffer(&buffer)
                {
                    window
                } else {
                    self.panes.focus.window
                };

                iced::window::request_user_attention(
                    window_id,
                    Some(iced::window::UserAttention::Informational),
                )
            }
        }
    }

    pub fn handle_window_event(
        &mut self,
        id: window::Id,
        event: window::Event,
        theme: &mut Theme,
        config: &Config,
    ) -> Task<Message> {
        if id == self.main_window() {
            match event {
                window::Event::Focused => {
                    self.pending_focus_frames = 2;
                    return self.focus_window_pane(id);
                }
                window::Event::FileDropped(path) => {
                    return self.handle_file_drop(path);
                }
                _ => {}
            }
        } else if self.panes.popout.contains_key(&id) {
            match event {
                window::Event::CloseRequested => {
                    if self.command_bar_window == Some(id) {
                        *theme = theme.selected();
                        self.close_command_bar();
                    }

                    self.panes.popout.remove(&id);
                    return window::close(id);
                }
                window::Event::Focused => {
                    return self.focus_window_pane(id);
                }
                window::Event::Moved(_)
                | window::Event::Resized(_)
                | window::Event::Unfocused
                | window::Event::CursorEntered
                | window::Event::CursorLeft
                | window::Event::Opened { .. } => {}
                window::Event::FileHovered => {
                    self.filehost.file_being_hovered = true;
                }
                window::Event::FilesHoveredLeft => {
                    self.filehost.file_being_hovered = false;
                }
                window::Event::FileDropped(path) => {
                    self.filehost.file_being_hovered = false;
                    if config.filehost.file_drop() {
                        return self.handle_file_drop(path);
                    }
                }
            }
        } else if self.theme_editor.as_ref().is_some_and(|e| e.window == id) {
            match event {
                window::Event::CloseRequested => {
                    // Remove preview to discard it
                    *theme = theme.selected();

                    return self.close_theme_editor();
                }
                window::Event::Moved(_)
                | window::Event::Resized(_)
                | window::Event::Focused
                | window::Event::Unfocused
                | window::Event::CursorEntered
                | window::Event::CursorLeft
                | window::Event::Opened { .. }
                | window::Event::FileHovered
                | window::Event::FilesHoveredLeft
                | window::Event::FileDropped(_) => {}
            }
        }

        Task::none()
    }

    pub fn preview_theme_in_editor(
        &mut self,
        styles: theme::Styles,
        main_window: &Window,
        theme: &mut Theme,
        config: &Config,
    ) -> Task<Message> {
        *theme = theme.preview(data::Theme::new("Custom Theme".into(), styles));

        if let Some(editor) = &self.theme_editor {
            window::gain_focus(editor.window)
        } else {
            let (editor, task) = ThemeEditor::open(main_window, config);

            self.theme_editor = Some(editor);

            task.then(|_| Task::none())
        }
    }

    pub fn exit(&mut self) -> Option<Task<Message>> {
        let last_changed = self.last_changed.take();
        let dashboard = data::Dashboard::from(&*self);

        last_changed
            .is_some()
            .then_some(Task::perform(dashboard.save(), Message::DashboardSaved))
    }

    pub fn open_target(
        &mut self,
        server: Server,
        target: Target,
        clients: &mut client::Map,
        storage: &mut storage::Manager,
        buffer_action: BufferAction,
        config: &Config,
        join_channel_if_not_joined: bool,
    ) -> Task<Message> {
        match target {
            Target::Channel(channel) => {
                if join_channel_if_not_joined
                    && !clients.contains_channel(&server, &channel)
                {
                    clients.join(&server, slice::from_ref(&channel));
                }

                let buffer = data::Buffer::Upstream(buffer::Upstream::Channel(
                    server, channel,
                ));

                self.open_buffer(
                    buffer,
                    buffer_action,
                    clients,
                    storage,
                    config,
                )
            }
            Target::Query(query) => {
                mark_pm_accepted(&server, query.as_str());

                let buffer = data::Buffer::Upstream(buffer::Upstream::Query(
                    server, query,
                ));

                self.open_buffer(
                    buffer,
                    buffer_action,
                    clients,
                    storage,
                    config,
                )
            }
        }
    }

    pub fn find_window_with_file_transfers(&mut self) -> Option<window::Id> {
        self.panes.iter().find_map(|(window_id, _, state)| {
            matches!(state.buffer, Buffer::FileTransfers(_))
                .then_some(window_id)
        })
    }

    pub fn has_typing_activity(
        &self,
        clients: &client::Map,
        config: &Config,
    ) -> bool {
        self.panes
            .iter()
            .any(|(_, _, pane)| pane.buffer.has_typing_activity(clients))
            || (config.can_show_any_typing()
                && config.sidebar.can_show_typing()
                && clients.has_any_query_typing())
    }

    pub fn has_typing_activity_in_focused_window(
        &self,
        clients: &client::Map,
        focused_window: Option<window::Id>,
    ) -> bool {
        focused_window.is_some_and(|focused_window| {
            self.panes.iter().any(|(window, _, pane)| {
                pane.buffer.has_typing_activity(clients)
                    && focused_window == window
            })
        })
    }

    pub fn find_window_with_history(
        &mut self,
        kind: &history::Kind,
    ) -> Option<window::Id> {
        self.panes.find_window_with(kind)
    }

    pub fn find_window_with_server(
        &mut self,
        server: &Server,
    ) -> Option<window::Id> {
        self.panes.iter().find_map(|(window_id, _, state)| {
            state
                .buffer
                .server()
                .is_some_and(|pane_server| pane_server == *server)
                .then_some(window_id)
        })
    }

    pub fn is_theme_editor_window(&self, window_id: window::Id) -> bool {
        self.theme_editor
            .as_ref()
            .is_some_and(|theme_editor| theme_editor.window == window_id)
    }

    pub fn process_server_inputs_completion_and_notice(
        &mut self,
        server: &Server,
        clients: &client::Map,
        storage: &storage::Manager,
        config: &Config,
    ) {
        for buffer in self.panes.iter_mut().filter_map(|(_, _, state)| {
            state
                .buffer
                .server()
                .is_some_and(|pane_server| pane_server == *server)
                .then_some(&mut state.buffer)
        }) {
            buffer
                .process_input_completion_and_notice(clients, storage, config);
        }
    }

    fn main_window(&self) -> window::Id {
        self.panes.main_window
    }

    // URLs are filtered if there is no available preview client (an error) or
    // previews are disabled for the buffer (configuration)
    fn visible_preview_urls_with_preview_clients(
        &self,
        clients: &client::Map,
        config: &config::preview::Preview,
    ) -> HashMap<url::Url, Arc<reqwest::Client>> {
        if !is_preview_enabled_in_config() {
            return HashMap::new();
        }

        let pane_map = |pane: &Pane| -> Vec<(url::Url, Arc<reqwest::Client>)> {
            let server = pane.buffer.server();

            let preview_client = if let Some(server) = server.as_ref()
                && clients.get_server_proxy_config(server).is_some()
            {
                clients.get_server_http_client(server)
            } else {
                self.http_client.clone()
            };

            let Some(preview_client) = preview_client else {
                return vec![];
            };

            if let Some(server) = server.as_ref()
                && let Some(target_ref) = pane.buffer.target_ref()
            {
                let casemapping =
                    clients.get_server_casemapping_or_default(server);

                if matches!(
                    config.card.visible(target_ref, server, casemapping),
                    config::preview::Visibility::None
                ) && matches!(
                    config.image.visible(target_ref, server, casemapping),
                    config::preview::Visibility::None
                ) {
                    return vec![];
                }
            }

            pane.visible_urls()
                .into_iter()
                .map(move |url| (url.clone(), preview_client.clone()))
                .collect()
        };

        self.panes
            .main
            .panes
            .values()
            .flat_map(pane_map)
            .chain(
                self.panes
                    .popout
                    .values()
                    .flat_map(|state| state.panes.values().flat_map(pane_map)),
            )
            .collect()
    }

    pub fn focused_buffer_name(&self, w: window::Id) -> Option<String> {
        if w == self.main_window() {
            self.panes
                .focus_history
                .front()
                .and_then(|pane| self.panes.get(w, *pane))
                .filter(|pane| !matches!(pane.buffer, Buffer::Empty(_)))
                .map(|pane| pane.buffer.to_string())
        } else {
            self.panes.iter().find_map(|(win, _, pane)| {
                (win == w && !matches!(pane.buffer, Buffer::Empty(_)))
                    .then_some(pane.buffer.to_string())
            })
        }
    }

    fn has_focused_pane_channel(
        &self,
        server: &Server,
        channel: &target::Channel,
    ) -> bool {
        self.panes
            .iter()
            .find(|(window, pane, _)| {
                self.panes.focus
                    == Focus {
                        window: *window,
                        pane: *pane,
                    }
            })
            .and_then(|(_, _, pane)| match pane.buffer.upstream() {
                Some(buffer::Upstream::Channel(
                    focused_server,
                    focused_channel,
                )) => Some((focused_server, focused_channel)),
                _ => None,
            })
            .is_some_and(|(focused_server, focused_channel)| {
                focused_server == server && focused_channel == channel
            })
    }

    pub fn open_pane_channels(&self) -> Vec<(&Server, &target::Channel)> {
        self.panes
            .iter()
            .filter_map(|(_, _, pane)| match pane.buffer.upstream() {
                Some(buffer::Upstream::Channel(server, channel)) => {
                    Some((server, channel))
                }
                _ => None,
            })
            .collect()
    }

    pub fn has_open_pane_channel(
        &self,
        server: &Server,
        channel: &target::Channel,
    ) -> bool {
        self.open_pane_channels()
            .iter()
            .any(|(open_server, open_channel)| {
                *open_server == server && *open_channel == channel
            })
    }

    fn save_config_editor(
        &self,
        only_if_focused: bool,
    ) -> Option<Task<Message>> {
        let config_editor = if only_if_focused {
            let Focus { window, pane } = self.panes.focus;

            self.panes
                .get(window, pane)
                .map(|state| (window, pane, state))
        } else {
            self.panes.get_by_buffer(&data::Buffer::Internal(
                data::buffer::Internal::ConfigEditor,
            ))
        };

        if let Some((window, pane, state)) = config_editor
            && matches!(
                &state.buffer,
                Buffer::ConfigEditor(editor)
                    if editor.has_unsaved_changes())
        {
            return Some(Task::done(Message::Pane(
                window,
                pane::Message::Buffer(
                    pane,
                    buffer::Message::ConfigEditor(
                        buffer::config_editor::Message::Save,
                    ),
                ),
            )));
        }

        None
    }

    fn save_config_editor_or_reload_config(&mut self) -> Task<Message> {
        if let Some(task) = self.save_config_editor(false) {
            task
        } else {
            self.reload_config()
        }
    }

    pub fn reload_config(&mut self) -> Task<Message> {
        if !self.reloading_config {
            self.reloading_config = true;

            Task::perform(Config::load(), Message::ConfigReloaded)
        } else {
            Task::none()
        }
    }

    pub fn unread_pm_count(&self) -> i64 {
        self.side_menu
            .highlight_buffers
            .iter()
            .chain(self.side_menu.unread_buffers.iter())
            .filter(|kind| matches!(kind, history::Kind::Query(..)))
            .collect::<HashSet<_>>()
            .len() as i64
    }
}

impl ChannelsContext for Dashboard {
    fn is_focused(
        &self,
        server: &data::Server,
        channel: &target::Channel,
    ) -> bool {
        self.has_focused_pane_channel(server, channel)
    }

    fn is_open(
        &self,
        server: &data::Server,
        channel: &target::Channel,
    ) -> bool {
        self.has_open_pane_channel(server, channel)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub window: window::Id,
    pub pane: pane_grid::Pane,
}

impl<'a> From<&'a Dashboard> for data::Dashboard {
    fn from(dashboard: &'a Dashboard) -> Self {
        use pane_grid::Node;

        fn from_layout(
            panes: &pane_grid::State<Pane>,
            node: pane_grid::Node,
        ) -> data::Pane {
            match node {
                Node::Split {
                    axis, ratio, a, b, ..
                } => data::Pane::Split {
                    axis: match axis {
                        pane_grid::Axis::Horizontal => {
                            data::pane::Axis::Horizontal
                        }
                        pane_grid::Axis::Vertical => data::pane::Axis::Vertical,
                    },
                    ratio,
                    a: Box::new(from_layout(panes, *a)),
                    b: Box::new(from_layout(panes, *b)),
                },
                Node::Pane(pane) => panes
                    .get(pane)
                    .cloned()
                    .map_or(data::Pane::Empty, data::Pane::from),
            }
        }

        let layout = dashboard.panes.main.layout().clone();
        let focus = dashboard.panes.focus;

        data::Dashboard {
            pane: from_layout(&dashboard.panes.main, layout),
            popout_panes: dashboard
                .panes
                .popout
                .values()
                .map(|state| from_layout(state, state.layout().clone()))
                .collect(),
            buffer_settings: dashboard.buffer_settings.clone(),
            focus_buffer: dashboard.panes.iter().find_map(|(w, p, state)| {
                (w == focus.window && p == focus.pane)
                    .then_some(state.buffer.data())
                    .flatten()
            }),
            sidebar: if dashboard.side_menu.hidden {
                data::dashboard::Sidebar::Hidden
            } else {
                data::dashboard::Sidebar::Visible
            },
        }
    }
}

#[derive(Clone)]
pub struct Panes {
    main_window: window::Id,
    main: pane_grid::State<Pane>,
    popout: HashMap<window::Id, pane_grid::State<Pane>>,
    focus: Focus,
    focus_history: VecDeque<pane_grid::Pane>,
}

impl Panes {
    fn new(
        configuration: pane_grid::Configuration<Pane>,
        focus_buffer: &Option<data::Buffer>,
        main_window: &Window,
    ) -> Self {
        let main = pane_grid::State::with_configuration(configuration);

        let focus = main
            .iter()
            // This should never fail
            .find_map(|(pane, state)| {
                (state.buffer.data() == *focus_buffer).then_some(Focus {
                    window: main_window.id,
                    pane: *pane,
                })
            })
            // But if somehow it does, we just focus the "first" pane from the main window
            .unwrap_or_else(|| {
                let (_, pane) = pane_grid::State::new(());

                Focus {
                    window: main_window.id,
                    pane,
                }
            });

        Self {
            main_window: main_window.id,
            main,
            // Pop-outs are handled after the Dashboard is created, in order to utilize
            popout: HashMap::new(),
            focus,
            focus_history: VecDeque::from([focus.pane]),
        }
    }

    fn configuration(
        pane: data::Pane,
        clients: &client::Map,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> pane_grid::Configuration<Pane> {
        match pane {
            data::Pane::Split { axis, ratio, a, b } => {
                pane_grid::Configuration::Split {
                    axis: match axis {
                        data::pane::Axis::Horizontal => {
                            pane_grid::Axis::Horizontal
                        }
                        data::pane::Axis::Vertical => pane_grid::Axis::Vertical,
                    },
                    ratio,
                    a: Box::new(Panes::configuration(
                        *a, clients, storage, config,
                    )),
                    b: Box::new(Panes::configuration(
                        *b, clients, storage, config,
                    )),
                }
            }
            data::Pane::Buffer { buffer } => {
                pane_grid::Configuration::Pane(Pane::new(Buffer::from_data(
                    buffer,
                    clients,
                    storage,
                    Size::default(),
                    config,
                )))
            }
            data::Pane::Empty => {
                pane_grid::Configuration::Pane(Pane::new(Buffer::empty()))
            }
        }
    }

    fn len(&self) -> usize {
        self.main.panes.len() + self.popout.len()
    }

    fn get(&self, window: window::Id, pane: pane_grid::Pane) -> Option<&Pane> {
        if self.main_window == window {
            self.main.get(pane)
        } else {
            self.popout.get(&window).and_then(|panes| panes.get(pane))
        }
    }

    fn get_focused(&self) -> Option<(window::Id, pane_grid::Pane, &Pane)> {
        let Focus { window, pane } = self.focus;
        self.get(window, pane).map(|state| (window, pane, state))
    }

    fn get_focused_mut(
        &mut self,
    ) -> Option<(window::Id, pane_grid::Pane, &mut Pane)> {
        let Focus { window, pane } = self.focus;
        self.get_mut(window, pane)
            .map(|state| (window, pane, state))
    }

    fn get_mut(
        &mut self,
        window: window::Id,
        pane: pane_grid::Pane,
    ) -> Option<&mut Pane> {
        if self.main_window == window {
            self.main.get_mut(pane)
        } else {
            self.popout
                .get_mut(&window)
                .and_then(|panes| panes.get_mut(pane))
        }
    }

    fn get_by_buffer(
        &self,
        buffer: &data::Buffer,
    ) -> Option<(window::Id, pane_grid::Pane, &Pane)> {
        self.iter().find(|(_, _, state)| {
            state.buffer.data().is_some_and(|b| b == *buffer)
        })
    }

    fn get_mut_by_buffer(
        &mut self,
        buffer: &data::Buffer,
    ) -> Option<(window::Id, pane_grid::Pane, &mut Pane)> {
        self.iter_mut().find(|(_, _, state)| {
            state.buffer.data().is_some_and(|b| b == *buffer)
        })
    }

    fn get_mut_by_history_kind(
        &mut self,
        kind: &history::Kind,
    ) -> Option<(window::Id, pane_grid::Pane, &mut Pane)> {
        self.iter_mut().find(|(_, _, state)| {
            state
                .buffer
                .data()
                .and_then(history::Kind::from_buffer)
                .is_some_and(|pane_kind| pane_kind == *kind)
        })
    }

    fn iter(
        &self,
    ) -> impl Iterator<Item = (window::Id, pane_grid::Pane, &Pane)> {
        self.main
            .iter()
            .map(move |(pane, state)| (self.main_window, *pane, state))
            .chain(self.popout.iter().flat_map(|(window_id, panes)| {
                panes.iter().map(|(pane, state)| (*window_id, *pane, state))
            }))
    }

    fn iter_visible(
        &self,
    ) -> impl Iterator<Item = (window::Id, pane_grid::Pane, &Pane)> {
        let maximized = self.main.maximized();

        self.main
            .iter()
            .filter_map(move |(pane, state)| {
                maximized
                    .is_none_or(|maximized| *pane == maximized)
                    .then_some((self.main_window, *pane, state))
            })
            .chain(self.popout.iter().flat_map(|(window_id, panes)| {
                panes.iter().map(|(pane, state)| (*window_id, *pane, state))
            }))
    }

    fn iter_mut(
        &mut self,
    ) -> impl Iterator<Item = (window::Id, pane_grid::Pane, &mut Pane)> {
        let main_window = self.main_window;

        self.main
            .iter_mut()
            .map(move |(pane, state)| (main_window, *pane, state))
            .chain(self.popout.iter_mut().flat_map(|(window_id, panes)| {
                panes
                    .iter_mut()
                    .map(|(pane, state)| (*window_id, *pane, state))
            }))
    }

    fn buffers_context_snapshot(&self) -> BuffersContextSnapshot {
        let Focus {
            window: focus_window,
            pane: focus_pane,
        } = self.focus;

        BuffersContextSnapshot {
            buffers: self
                .iter_visible()
                .filter_map(|(window, pane, state)| {
                    if let Some(kind) =
                        state.buffer.data().and_then(history::Kind::from_buffer)
                    {
                        let is_scrolled_to_bottom =
                            state.buffer.is_scrolled_to_bottom().is_some_and(
                                |is_scrolled_to_bottom| is_scrolled_to_bottom,
                            );

                        let buffer_context_snapshot =
                            if window == focus_window && pane == focus_pane {
                                let upstream = state
                                    .buffer
                                    .data()
                                    .and_then(data::Buffer::into_upstream);

                                BufferContextSnapshot::Focused {
                                    is_scrolled_to_bottom,
                                    upstream,
                                    window,
                                }
                            } else {
                                let in_focused_window = window == focus_window;

                                BufferContextSnapshot::Open {
                                    in_focused_window,
                                    is_scrolled_to_bottom,
                                    window,
                                }
                            };

                        Some((kind, buffer_context_snapshot))
                    } else {
                        None
                    }
                })
                .collect(),
        }
    }
}

fn all_upstream_buffers(
    clients: &client::Map,
    models: &model::Manager,
) -> Vec<buffer::Upstream> {
    clients
        .connected_servers()
        .flat_map(|server| {
            std::iter::once(buffer::Upstream::Server(server.clone()))
                .chain(clients.get_channels(server).map(|channel| {
                    buffer::Upstream::Channel(server.clone(), channel.clone())
                }))
                .chain(models.visible_server_queries(server).into_iter().map(
                    |nick| {
                        buffer::Upstream::Query(server.clone(), nick.clone())
                    },
                ))
        })
        .collect()
}

fn open_buffers(dashboard: &Dashboard) -> Vec<data::Buffer> {
    dashboard
        .panes
        .iter()
        .filter_map(|(_, _, pane)| pane.buffer.data())
        .collect()
}

fn open_upstream_buffers(dashboard: &Dashboard) -> Vec<buffer::Upstream> {
    dashboard
        .panes
        .iter()
        .filter_map(|(_, _, pane)| pane.buffer.upstream())
        .cloned()
        .collect()
}

fn closed_upstream_buffers(
    dashboard: &Dashboard,
    clients: &client::Map,
) -> Vec<buffer::Upstream> {
    let open_buffers = open_upstream_buffers(dashboard);

    all_upstream_buffers(clients, &dashboard.models)
        .into_iter()
        .filter(|buffer| !open_buffers.contains(buffer))
        .collect()
}

fn cycle_next_buffer(
    current: Option<&data::Buffer>,
    mut all: Vec<data::Buffer>,
    opened: &[data::Buffer],
) -> Option<data::Buffer> {
    all.retain(|buffer| Some(buffer) == current || !opened.contains(buffer));

    let next = || {
        let buffer = current?;
        let index = all.iter().position(|b| b == buffer)?;
        all.get(index + 1)
    };

    next().or_else(|| all.first()).cloned()
}

fn cycle_previous_buffer(
    current: Option<&data::Buffer>,
    mut all: Vec<data::Buffer>,
    opened: &[data::Buffer],
) -> Option<data::Buffer> {
    all.retain(|buffer| Some(buffer) == current || !opened.contains(buffer));

    let previous = || {
        let buffer = current?;
        let index = all.iter().position(|b| b == buffer).filter(|i| *i > 0)?;

        all.get(index - 1)
    };

    previous().or_else(|| all.last()).cloned()
}

fn cycle_next_unread_buffer(
    current: Option<&data::Buffer>,
    mut all: Vec<(data::Buffer, bool)>,
    opened: &[data::Buffer],
) -> Option<data::Buffer> {
    all.retain(|(buffer, _)| {
        Some(buffer) == current || !opened.contains(buffer)
    });

    let index = current
        .and_then(|buffer| all.iter().position(|(b, _)| b == buffer))
        .unwrap_or(all.len());

    let next_after = || {
        all.iter()
            .skip(index + 1)
            .find_map(|(b, has_unread)| has_unread.then_some(b))
    };

    let next_before = || {
        all.iter()
            .take(index)
            .find_map(|(b, has_unread)| has_unread.then_some(b))
    };

    next_after().or_else(|| next_before().or(None)).cloned()
}

fn cycle_previous_unread_buffer(
    current: Option<&data::Buffer>,
    mut all: Vec<(data::Buffer, bool)>,
    opened: &[data::Buffer],
) -> Option<data::Buffer> {
    all.retain(|(buffer, _)| {
        Some(buffer) == current || !opened.contains(buffer)
    });

    let index = current
        .and_then(|buffer| all.iter().rev().position(|(b, _)| b == buffer))
        .unwrap_or(all.len());

    let previous_before = || {
        all.iter()
            .rev()
            .skip(index + 1)
            .find_map(|(b, has_unread)| has_unread.then_some(b))
    };

    let previous_after = || {
        all.iter()
            .rev()
            .take(index)
            .find_map(|(b, has_unread)| has_unread.then_some(b))
    };

    previous_before()
        .or_else(|| previous_after().or(None))
        .cloned()
}

fn connect_server(
    server: Server,
    controllers: &mut stream::Map,
    servers: &server::Map,
) {
    if let Some(parent) = server.parent() {
        controllers.connect(&parent);
    }

    controllers.connect(&server);

    for bouncer_network in servers.get_bouncer_networks(&server) {
        controllers.connect(bouncer_network);
    }
}

fn http_client_from_config(config: &Config) -> Option<reqwest::Client> {
    let http_client = config::proxy::build_client(config.proxy.as_ref(), None);

    match http_client {
        Ok(http_client) => Some(http_client),
        Err(error) => {
            log::warn!(
                "Unable to build HTTP client, preview fetching and file upload disabled by default: {error}"
            );

            None
        }
    }
}

fn preview_cache(config: &config::Preview) -> cache::FileCache {
    let root = environment::cache_dir().join("previews");

    cache::FileCache::new(
        root,
        config.request.image_cache.max_size_bytes(),
        config.request.image_cache.trim_interval,
    )
}

impl BuffersContext for Panes {
    fn is_focused(&self, kind: &history::Kind) -> bool {
        let Some((kind_window, _)) =
            self.iter().find_map(|(window, _, state)| {
                state
                    .buffer
                    .data()
                    .and_then(history::Kind::from_buffer)
                    .is_some_and(|pane_kind| pane_kind == *kind)
                    .then_some((window, state))
            })
        else {
            return false;
        };

        self.get_focused()
            .is_some_and(|(focused_window, _, focused_pane)| {
                let is_focused_window = kind_window == focused_window;

                let focused_kind = focused_pane
                    .buffer
                    .data()
                    .and_then(history::Kind::from_buffer);
                let is_focused_pane = focused_kind.as_ref() == Some(kind);

                is_focused_window && is_focused_pane
            })
    }

    fn is_focused_and_at_bottom(&self, kind: &history::Kind) -> bool {
        let Some((kind_window, kind_pane)) =
            self.iter().find_map(|(window, _, state)| {
                state
                    .buffer
                    .data()
                    .and_then(history::Kind::from_buffer)
                    .is_some_and(|pane_kind| pane_kind == *kind)
                    .then_some((window, state))
            })
        else {
            return false;
        };

        if kind_pane
            .buffer
            .is_scrolled_to_bottom()
            .is_none_or(|is_scrolled_to_bottom| !is_scrolled_to_bottom)
        {
            return false;
        }

        self.get_focused()
            .is_some_and(|(focused_window, _, focused_pane)| {
                let is_focused_window = kind_window == focused_window;

                let focused_kind = focused_pane
                    .buffer
                    .data()
                    .and_then(history::Kind::from_buffer);
                let is_focused_pane = focused_kind.as_ref() == Some(kind);

                is_focused_window && is_focused_pane
            })
    }

    fn is_open_in_focused_window(&self, kind: &history::Kind) -> bool {
        let Some(kind_window) =
            self.iter_visible().find_map(|(window, _, state)| {
                state
                    .buffer
                    .data()
                    .and_then(history::Kind::from_buffer)
                    .is_some_and(|pane_kind| pane_kind == *kind)
                    .then_some(window)
            })
        else {
            return false;
        };

        self.get_focused()
            .is_some_and(|(focused_window, _, _)| kind_window == focused_window)
    }

    fn is_open_and_at_bottom_in_focused_window(
        &self,
        kind: &history::Kind,
    ) -> bool {
        let Some((kind_window, kind_pane)) =
            self.iter_visible().find_map(|(window, _, state)| {
                state
                    .buffer
                    .data()
                    .and_then(history::Kind::from_buffer)
                    .is_some_and(|pane_kind| pane_kind == *kind)
                    .then_some((window, state))
            })
        else {
            return false;
        };

        if kind_pane
            .buffer
            .is_scrolled_to_bottom()
            .is_none_or(|is_scrolled_to_bottom| !is_scrolled_to_bottom)
        {
            return false;
        }

        self.get_focused()
            .is_some_and(|(focused_window, _, _)| kind_window == focused_window)
    }

    fn is_open(&self, kind: &history::Kind) -> bool {
        self.iter_visible().any(|(_, _, state)| {
            state
                .buffer
                .data()
                .and_then(history::Kind::from_buffer)
                .is_some_and(|pane_kind| pane_kind == *kind)
        })
    }

    fn is_open_and_at_bottom(&self, kind: &history::Kind) -> bool {
        let Some(kind_pane) = self.iter_visible().find_map(|(_, _, state)| {
            state
                .buffer
                .data()
                .and_then(history::Kind::from_buffer)
                .is_some_and(|pane_kind| pane_kind == *kind)
                .then_some(state)
        }) else {
            return false;
        };

        kind_pane
            .buffer
            .is_scrolled_to_bottom()
            .is_some_and(|is_scrolled_to_bottom| is_scrolled_to_bottom)
    }

    fn focused_upstream_buffer(&self) -> Option<&data::buffer::Upstream> {
        self.get_focused()
            .and_then(|(_, _, pane)| pane.buffer.upstream())
    }

    fn find_window_with(
        &self,
        kind: &history::Kind,
    ) -> Option<iced::window::Id> {
        self.iter().find_map(|(window_id, _, state)| {
            state
                .buffer
                .data()
                .and_then(history::Kind::from_buffer)
                .is_some_and(|pane_kind| pane_kind == *kind)
                .then_some(window_id)
        })
    }

    fn open_pane_server_queries(&self, server: &Server) -> Vec<&target::Query> {
        self.iter()
            .filter_map(|(_, _, pane)| match pane.buffer.upstream() {
                Some(buffer::Upstream::Query(buffer_server, query))
                    if buffer_server == server =>
                {
                    Some(query)
                }
                _ => None,
            })
            .collect()
    }
}

fn append_ignore_rule_to_config(
    server_name: &str,
    channel: Option<&str>,
    user: &str,
) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let new_entry = match channel {
        Some(ch) => format!("{{ user = \"{user}\", channel = \"{ch}\" }}"),
        None => format!("{{ user = \"{user}\", channel = \"*\" }}"),
    };

    let section_header = format!("[servers.{server_name}.filters]");
    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == section_header)
    {
        let next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        if lines[sec_idx + 1..next_sec_idx]
            .iter()
            .any(|line| line.contains(&new_entry))
        {
            return Ok(());
        }

        if let Some(ignore_idx) = (sec_idx + 1..next_sec_idx)
            .find(|&i| lines[i].trim_start().starts_with("ignore"))
        {
            if let Some(close_idx) =
                (ignore_idx..next_sec_idx).find(|&i| lines[i].contains(']'))
            {
                if close_idx == ignore_idx {
                    // Estaba en una sola línea: convertir a multilínea
                    let line = &lines[ignore_idx];
                    let start = line.find('[').unwrap_or(0) + 1;
                    let end = line.rfind(']').unwrap_or(line.len());
                    let inner = line[start..end].trim().to_string();

                    lines.remove(ignore_idx);
                    lines.insert(ignore_idx, "ignore = [".to_string());
                    let mut insert_at = ignore_idx + 1;
                    if !inner.is_empty() {
                        lines.insert(insert_at, format!(" {inner},"));
                        insert_at += 1;
                    }
                    lines.insert(insert_at, format!(" {new_entry}"));
                    lines.insert(insert_at + 1, "]".to_string());
                } else {
                    // Ya es multilínea: asegurar coma en el último ítem antes de ']'
                    if let Some(prev_idx) = (ignore_idx + 1..close_idx)
                        .rev()
                        .find(|&i| !lines[i].trim().is_empty())
                    {
                        let trimmed = lines[prev_idx].trim_end();
                        if !trimmed.ends_with(',') && !trimmed.ends_with('[') {
                            lines[prev_idx] = format!("{trimmed},");
                        }
                    }
                    lines.insert(close_idx, format!(" {new_entry}"));
                }
            }
        } else {
            lines.insert(sec_idx + 1, "ignore = [".to_string());
            lines.insert(sec_idx + 2, format!(" {new_entry}"));
            lines.insert(sec_idx + 3, "]".to_string());
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push(section_header);
        lines.push("ignore = [".to_string());
        lines.push(format!(" {new_entry}"));
        lines.push("]".to_string());
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn remove_ignore_rule_from_config(
    server_name: &str,
    channel: Option<&str>,
    user: &str,
) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let matches_target = |fragment: &str| -> bool {
        let body = fragment
            .trim()
            .trim_start_matches('{')
            .trim_end_matches('}');
        let mut parsed_user = None;
        let mut parsed_chan = None;
        for pair in body.split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"');
                if key == "user" {
                    parsed_user = Some(val);
                } else if key == "channel" {
                    parsed_chan = Some(val);
                }
            }
        }
        let user_ok = parsed_user.is_some_and(|u| u.eq_ignore_ascii_case(user));
        let chan_ok = match channel {
            Some(ch) => parsed_chan.is_some_and(|c| c.eq_ignore_ascii_case(ch)),
            None => parsed_chan.is_none() || parsed_chan == Some("*"),
        };
        user_ok && chan_ok
    };

    let section_header = format!("[servers.{server_name}.filters]");
    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == section_header)
    else {
        return Ok(());
    };

    let next_sec_idx = lines
        .iter()
        .enumerate()
        .skip(sec_idx + 1)
        .find(|(_, line)| line.trim().starts_with('['))
        .map(|(i, _)| i)
        .unwrap_or(lines.len());

    let Some(ignore_idx) = (sec_idx + 1..next_sec_idx)
        .find(|&i| lines[i].trim_start().starts_with("ignore"))
    else {
        return Ok(());
    };

    let Some(close_idx) =
        (ignore_idx..next_sec_idx).find(|&i| lines[i].contains(']'))
    else {
        return Ok(());
    };

    if close_idx == ignore_idx {
        // Caso en una sola línea: ignore = [ ... ]
        let line = &lines[ignore_idx];
        let start = line.find('[').unwrap_or(0) + 1;
        let end = line.rfind(']').unwrap_or(line.len());
        let inner = &line[start..end];

        let remaining: Vec<String> = inner
            .split('}')
            .filter_map(|part| {
                let p = part.trim().trim_start_matches(',').trim();
                if p.is_empty() {
                    None
                } else {
                    let item = format!("{p} }}");
                    (!matches_target(&item)).then_some(item)
                }
            })
            .collect();

        if remaining.is_empty() {
            lines.remove(ignore_idx);
        } else {
            lines[ignore_idx] =
                format!("ignore = [ {} ]", remaining.join(", "));
        }
    } else {
        // Caso multilínea
        let mut removed = false;
        for i in (ignore_idx + 1..close_idx).rev() {
            if matches_target(&lines[i]) {
                lines.remove(i);
                removed = true;
            }
        }
        if removed {
            let new_close_idx = (ignore_idx..lines.len())
                .find(|&i| lines[i].contains(']'))
                .unwrap_or(ignore_idx);

            let items_left: Vec<usize> = (ignore_idx + 1..new_close_idx)
                .filter(|&i| !lines[i].trim().is_empty())
                .collect();

            if items_left.is_empty() {
                lines.drain(ignore_idx..=new_close_idx);
            } else if let Some(&last_item_idx) = items_left.last() {
                let trimmed = lines[last_item_idx].trim_end();
                if let Some(without_comma) = trimmed.strip_suffix(',') {
                    lines[last_item_idx] = without_comma.to_string();
                }
            }
        }
    }

    // Si la sección [servers.<Servidor>.filters] quedó vacía, eliminar también su cabecera
    let new_next_sec = lines
        .iter()
        .enumerate()
        .skip(sec_idx + 1)
        .find(|(_, line)| line.trim().starts_with('['))
        .map(|(i, _)| i)
        .unwrap_or(lines.len());

    let section_empty = lines[sec_idx + 1..new_next_sec]
        .iter()
        .all(|line| line.trim().is_empty());

    if section_empty {
        lines.drain(sec_idx..new_next_sec);
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_sidebar_position_in_config(position: &str) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == "[sidebar]")
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("position")
                && uncommented[8..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("position = \"{position}\"");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("position = \"{position}\""));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push("[sidebar]".to_string());
        lines.push(format!("position = \"{position}\""));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_sidebar_hidden_in_config(hidden: bool) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == "[sidebar]")
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("hidden")
                && uncommented[6..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("hidden = {hidden}");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("hidden = {hidden}"));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push("[sidebar]".to_string());
        lines.push(format!("hidden = {hidden}"));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_message_style_in_config(bubble_style: bool) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    let new_alignment = if bubble_style { "top" } else { "right" };
    let new_line_spacing = if bubble_style { "12" } else { "4" };

    // 1. Actualizar o crear `alignment` dentro de `[buffer.nickname]`
    if let Some(sec_idx) = lines
        .iter()
        .position(|line| line.trim() == "[buffer.nickname]")
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("alignment")
                && uncommented[9..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("alignment = \"{new_alignment}\"");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(
                sec_idx + 1,
                format!("alignment = \"{new_alignment}\""),
            );
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push("[buffer.nickname]".to_string());
        lines.push(format!("alignment = \"{new_alignment}\""));
    }

    // 2. Actualizar o crear `line_spacing` dentro de `[buffer]`
    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == "[buffer]")
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("line_spacing")
                && uncommented[12..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("line_spacing = {new_line_spacing}");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(
                sec_idx + 1,
                format!("line_spacing = {new_line_spacing}"),
            );
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push("[buffer]".to_string());
        lines.push(format!("line_spacing = {new_line_spacing}"));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

pub fn load_imgur_client_id() -> String {
    let path = mode_data_file("imgur_client_id.txt");
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("IMGUR_CLIENT_ID")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default()
}

fn filter_unique_regular_families(families: Vec<String>) -> Vec<String> {
    let excluded_tokens = [
        "bold",
        "italic",
        "oblique",
        "light",
        "thin",
        "medium",
        "semibold",
        "extrabold",
        "black",
        "heavy",
        "condensed",
        "narrow",
        "extended",
        "display",
        "caption",
        "math",
        "symbols",
        "emoji",
        "book",
        "demi",
        "ultra",
        "extra",
    ];

    let mut seen_bases: Vec<String> = Vec::new();
    let mut result = Vec::new();

    for fam in families {
        let lower = fam.to_ascii_lowercase();
        let words: Vec<&str> = lower.split_whitespace().collect();

        if words.iter().any(|w| excluded_tokens.contains(w)) {
            continue;
        }

        let base_key = if words.len() >= 2 {
            format!("{} {}", words[0], words[1])
        } else {
            words.first().copied().unwrap_or("").to_string()
        };

        if base_key.is_empty() || seen_bases.contains(&base_key) {
            continue;
        }

        seen_bases.push(base_key);
        result.push(fam);

        if result.len() >= 80 {
            break;
        }
    }

    result
}

impl Dashboard {
    fn view_right_subview
<'a>(
        &'a self,
        clients: &'a client::Map,
        config: &'a Config,
        _theme: &'a Theme,
    ) -> Element<'a, Message> {
        #[derive(Debug, Clone)]
        enum RightSubviewMsg
 {
            SelectFont(String),
            FontPickerSave,
            FontPickerDiscard,
            CloseSubView,
            AddServerMsg(AddServerMsg),
            AddServerTab(usize),
            AddServerSelectServer(String),
            AddServerPanelSearch(String),
            DragWindow,
            MinimizeWindow,
            MaximizeWindow,
            ToggleFullscreenWindow,
            CloseWindow,
            WallpaperImage,
            WallpaperColorInput(String),
            WallpaperColorPicked(iced::Color),
            WallpaperColorTarget(bool),
            WallpaperColorSave,
            WallpaperColorClose,
            ToggleChatBorderLine,
            ThemePickerSave,
            ThemePickerDiscard,
            ThemePickerSearch(String),
            SelectThemeSlot(usize),
            ThemePickerColorPicked(iced::Color),
            ApplyTheme(iced::Color, iced::Color, iced::Color),
            RandomTheme,
            FontSizeCustomInput(String),
            FontSizeCustomSubmit,
            CustomThemeBg(String),
            CustomThemeBubble(String),
            CustomThemeAccent(String),
            FontColorCustomInput(String),
            FontColorPicked(iced::Color),
            FontColorCustomSubmit,
            CustomMentionColor(String),
            CustomSelfMsgColor(String),
            CustomActionColor(String),
            IgnoredSearch(String),
            IgnoredSelectNick(String),
            IgnoredDraftUnignore,
            IgnoredDraftClear,
            IgnoredSave,
            IgnoredDiscard,
            FontSearchChanged(String),
        }

        let qs_terminal = self.terminal_skin;
        let qs_line_skin = !qs_terminal && self.graphical_line_skin;
        let qs_font: iced::Font = font::PRIMARY.clone().into();
        let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from);
        let yellow = if qs_terminal {
            iced::Color::from_rgb8(0xb8, 0x86, 0x0b)
        } else {
            iced::Color::from_rgb8(0xa6, 0x8c, 0x44)
        };
        let panel_width = config
            .buffer
            .channel
            .nicklist
            .width
            .unwrap_or(228.0)
            .max(228.0);

        let qs_box_style = move |theme: &Theme| -> container::Style {
            if qs_terminal {
                container::Style {
                    background: Some(iced::Color::BLACK.into()),
                    border: iced::Border {
                        radius: 0.0.into(),
                        width: 1.5,
                        color: iced::Color::WHITE,
                    },
                    ..Default::default()
                }
            } else if qs_line_skin {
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
        };

        let qs_btn_style = move |theme: &Theme,
                                 status: iced::widget::button::Status,
                                 selected: bool|
              -> iced::widget::button::Style {
            let base = theme::container::buffer_text_input(theme);
            let hovered =
                matches!(status, iced::widget::button::Status::Hovered);
            let bubble_color = theme.styles().buffer.background_text_input;
            if qs_terminal {
                iced::widget::button::Style {
                    background: Some(iced::Color::BLACK.into()),
                    text_color: iced::Color::WHITE,
                    border: iced::Border {
                        radius: 0.0.into(),
                        width: 1.5,
                        color: if selected || hovered {
                            yellow
                        } else {
                            iced::Color::WHITE
                        },
                    },
                    ..Default::default()
                }
            } else {
                iced::widget::button::Style {
                    background: if qs_line_skin {
                        Some(theme.styles().general.background.into())
                    } else {
                        base.background
                    },
                    text_color: theme.styles().text.primary.color,
                    border: iced::Border {
                        radius: if qs_line_skin {
                            10.0.into()
                        } else {
                            base.border.radius
                        },
                        width: if selected || hovered || qs_line_skin {
                            1.5
                        } else {
                            0.0
                        },
                        color: if selected || hovered {
                            yellow
                        } else if qs_line_skin {
                            bubble_color
                        } else {
                            iced::Color::TRANSPARENT
                        },
                    },
                    ..Default::default()
                }
            }
        };

        let circle_btn = |glyph: &'static str,
                          action: RightSubviewMsg
|
         -> Element<'a, RightSubviewMsg
> {
            iced::widget::button(
                container(
                    text(glyph)
                        .size(13)
                        .line_height(iced::widget::text::LineHeight::Relative(
                            1.0,
                        ))
                        .style(theme::text::primary),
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
                    text_color: theme.styles().text.primary.color,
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
        .on_press(RightSubviewMsg
::DragWindow);

        let max_btn = iced::widget::mouse_area(circle_btn(
            "□",
            RightSubviewMsg
::MaximizeWindow,
        ))
        .on_right_press(RightSubviewMsg
::ToggleFullscreenWindow);

        let buttons_side = load_buttons_side();
        let header_row = match buttons_side {
            ButtonsSide::Right => row![
                drag_area,
                circle_btn("─", RightSubviewMsg
::MinimizeWindow),
                max_btn,
                circle_btn("✕", RightSubviewMsg
::CloseWindow),
            ],
            ButtonsSide::Left => row![
                circle_btn("✕", RightSubviewMsg
::CloseWindow),
                max_btn,
                circle_btn("─", RightSubviewMsg
::MinimizeWindow),
                drag_area,
            ],
        }
        .spacing(5)
        .width(Length::Fill)
        .align_y(iced::Alignment::Center);

        let header_box = container(header_row)
            .width(Length::Fixed(panel_width))
            .padding(5)
            .style(qs_box_style);

        let qs_buttons_off =
            self.graphical_buttons_mode == TerminalZoneMode::Off;

        let top_bar: Element<'a, RightSubviewMsg
> = if qs_buttons_off {
            iced::widget::Space::new().width(0).height(0).into()
        } else {
            let h_align = match buttons_side {
                ButtonsSide::Right => iced::alignment::Horizontal::Right,
                ButtonsSide::Left => iced::alignment::Horizontal::Left,
            };
            iced::widget::mouse_area(
                container(header_box)
                    .width(Length::Fill)
                    .padding(padding::top(8).right(8).left(8).bottom(0))
                    .align_x(h_align),
            )
            .on_press(RightSubviewMsg
::DragWindow)
            .into()
        };

        let body: Element<'a, RightSubviewMsg
> = if let Some(form) =
            self.add_server_form.as_ref()
        {
            let field_bubble = |row_idx: usize,
                                text_idx: usize,
                                label: &'static str,
                                value: &'a str,
                                placeholder: &'static str,
                                on_change: fn(String) -> AddServerMsg|
             -> Element<'a, RightSubviewMsg
> {
                let field_id = form.field_ids[text_idx].clone();

                let input_widget: Element<'a, RightSubviewMsg
> =
                    text_input(placeholder, value)
                        .id(field_id)
                        .on_input(move |v| {
                            RightSubviewMsg
::AddServerMsg(on_change(v))
                        })
                        .size(font_size)
                        .font(font::PRIMARY.clone().into())
                        .align_x(iced::alignment::Horizontal::Right)
                        .padding([4, 8])
                        .width(Length::Fixed(340.0))
                        .style(move |theme: &Theme, status| {
                            let mut st =
                                theme::text_input::primary(theme, status);
                            st.background = iced::Color::TRANSPARENT.into();
                            st.border = iced::Border {
                                radius: 6.0.into(),
                                width: 1.5,
                                color: if matches!(
                                    status,
                                    text_input::Status::Focused { .. }
                                ) {
                                    yellow
                                } else {
                                    theme.styles().general.background
                                },
                            };
                            st
                        })
                        .into();

                let tabbed_input = crate::widget::decorate(input_widget)
                    .update(
                    move |_: &mut (),
                          inner: &mut Element<'a, RightSubviewMsg
>,
                          tree: &mut iced::advanced::widget::Tree,
                          event: &iced::Event,
                          layout: iced::advanced::Layout,
                          cursor: iced::mouse::Cursor,
                          renderer: &crate::widget::Renderer,
                          shell: &mut iced::advanced::Shell<
                        '_,
                        RightSubviewMsg
,
                    >,
                          viewport: &iced::Rectangle| {
                        if let iced::Event::Mouse(
                            iced::mouse::Event::ButtonPressed {
                                button: iced::mouse::Button::Left,
                                ..
                            },
                        ) = event
                            && cursor.is_over(layout.bounds())
                        {
                            shell.publish(RightSubviewMsg
::AddServerTab(
                                row_idx,
                            ));
                        }

                        inner.as_widget_mut().update(
                            tree, event, layout, cursor, renderer, shell,
                            viewport,
                        );
                    },
                );

                container(
                    row![
                        text(label)
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::primary),
                        iced::widget::Space::new().width(Length::Fill),
                        tabbed_input,
                    ]
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .padding(padding::vertical(10).horizontal(14))
                .style(qs_box_style)
                .into()
            };

            let toggle_bubble = |row_idx: usize,
                                 label: &'static str,
                                 active: bool,
                                 msg: AddServerMsg|
             -> Element<'a, RightSubviewMsg
> {
                let is_selected = form.focused_field == row_idx;

                iced::widget::button(
                    row![
                        text(label)
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::primary),
                        iced::widget::Space::new().width(Length::Fill),
                        text(if active { "On" } else { "Off" })
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::secondary),
                    ]
                    .width(Length::Fill)
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .padding(padding::vertical(10).horizontal(14))
                .style(move |theme: &Theme, status| {
                    qs_btn_style(theme, status, is_selected)
                })
                .on_press(RightSubviewMsg
::AddServerMsg(msg))
                .into()
            };

            let server_items: Vec<Element<'a, RightSubviewMsg
>> = vec![
                field_bubble(0, 0, "Name", &form.name, "", AddServerMsg::Name),
                field_bubble(
                    1,
                    1,
                    "Address",
                    &form.server,
                    "",
                    AddServerMsg::Server,
                ),
                field_bubble(2, 2, "Port", &form.port, "", AddServerMsg::Port),
                field_bubble(
                    3,
                    3,
                    "Nickname",
                    &form.nickname,
                    "",
                    AddServerMsg::Nickname,
                ),
                field_bubble(
                    4,
                    4,
                    "Channels",
                    &form.channels,
                    "",
                    AddServerMsg::Channels,
                ),
                toggle_bubble(
                    5,
                    "Autoconnect",
                    form.autoconnect,
                    AddServerMsg::ToggleAutoconnect,
                ),
                toggle_bubble(6, "TLS", form.use_tls, AddServerMsg::ToggleTls),
                toggle_bubble(
                    7,
                    "WebSocket",
                    form.websocket,
                    AddServerMsg::ToggleWebsocket,
                ),
                field_bubble(
                    8,
                    5,
                    "Delay (s)",
                    &form.delay,
                    "0",
                    AddServerMsg::Delay,
                ),
                field_bubble(
                    9,
                    6,
                    "SASL User",
                    &form.sasl_user,
                    "",
                    AddServerMsg::SaslUser,
                ),
                field_bubble(
                    10,
                    7,
                    "SASL Password",
                    &form.sasl_pass,
                    "",
                    AddServerMsg::SaslPass,
                ),
                field_bubble(
                    11,
                    8,
                    "Post-command",
                    &form.post_command,
                    "",
                    AddServerMsg::PostCommand,
                ),
            ];

            let server_scroll_content = container(
                Column::with_children(server_items)
                    .spacing(8)
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .align_x(iced::Alignment::Start);

            let server_list: Element<'a, RightSubviewMsg
> =
                iced::widget::Scrollable::new(server_scroll_content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::default()
                            .width(0)
                            .scroller_width(0),
                    ))
                    .style(theme::scrollable::hidden)
                    .smooth_scroll(config.runtime.smooth_scrolling)
                    .into();

            // Panel derecho fijo (Servers/Salas) ubicado sobre los botones redondos con 8px de distancia
            let q_lower =
                self.add_server_panel_search.trim().to_ascii_lowercase();
            let configured_servers = list_servers_with_channels_from_config();
            let mut right_rows: Vec<Element<'a, RightSubviewMsg
>> = Vec::new();
            for (srv_name, srv_channels) in configured_servers {
                let srv_matches = q_lower.is_empty()
                    || srv_name.to_ascii_lowercase().contains(&q_lower);
                let matching_chs: Vec<String> = srv_channels
                    .into_iter()
                    .filter(|ch| {
                        srv_matches
                            || ch.to_ascii_lowercase().contains(&q_lower)
                    })
                    .collect();
                if !srv_matches && matching_chs.is_empty() {
                    continue;
                }

                let is_editing_this = form
                    .editing_original_name
                    .as_deref()
                    .is_some_and(|orig| orig.eq_ignore_ascii_case(&srv_name));
                let srv_for_click = srv_name.clone();

                right_rows.push(
                    iced::widget::button(
                        container(
                            text(srv_name)
                                .size(font_size - 1.0)
                                .style(theme::text::secondary)
                                .font(font::PRIMARY.clone()),
                        )
                        .width(Length::Fill)
                        .padding(padding::vertical(3).left(4).right(4)),
                    )
                    .width(Length::Fill)
                    .padding(0)
                    .style(move |_theme: &Theme, status| {
                        let hovered = matches!(
                            status,
                            iced::widget::button::Status::Hovered
                        );
                        iced::widget::button::Style {
                            background: None,
                            border: iced::Border {
                                color: if is_editing_this || hovered {
                                    yellow
                                } else {
                                    iced::Color::TRANSPARENT
                                },
                                width: if is_editing_this || hovered {
                                    1.0
                                } else {
                                    0.0
                                },
                                radius: 4.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(RightSubviewMsg
::AddServerSelectServer(
                        srv_for_click.clone(),
                    ))
                    .into(),
                );
            }

            let panel_list_scroll = iced::widget::Scrollable::new(
                container(Column::with_children(right_rows).spacing(2))
                    .width(Length::Fill)
                    .align_y(iced::Alignment::End),
            )
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::default()
                    .width(0)
                    .scroller_width(0),
            ))
            .style(theme::scrollable::hidden)
            .width(Length::Fill)
            .height(Length::Shrink);

            let right_list_bubble = container(panel_list_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(iced::Alignment::End)
                .padding(padding::vertical(6).horizontal(8))
                .style(qs_box_style);

            let panel_search_icon: Option<Element<'a, RightSubviewMsg
>> =
                Some({
                    container(
                        crate::icon::search()
                            .width(15)
                            .height(15)
                            .style(theme::text::secondary),
                    )
                    .padding(padding::right(2))
                    .align_y(iced::Alignment::Center)
                    .into()
                });

            let panel_search_row = row![
                text_input("", &self.add_server_panel_search)
                    .on_input(RightSubviewMsg
::AddServerPanelSearch)
                    .size(font_size)
                    .font(qs_font)
                    .padding([4, 6])
                    .width(Length::Fill)
                    .style(move |theme, status| {
                        let mut st = theme::text_input::primary(theme, status);
                        st.background = iced::Color::TRANSPARENT.into();
                        st.border.width = 0.0;
                        if qs_terminal {
                            st.value = iced::Color::WHITE;
                        }
                        st
                    }),
            ]
            .extend(panel_search_icon)
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .width(Length::Fill);

            let panel_search_box: Element<'a, RightSubviewMsg
> =
                container(panel_search_row)
                    .width(Length::Fill)
                    .height(Length::Shrink)
                    .padding(padding::vertical(6).horizontal(12))
                    .style(qs_box_style)
                    .into();

            let action_btn = |glyph: &'static str,
                              w: f32,
                              msg: RightSubviewMsg
|
             -> Element<'a, RightSubviewMsg
> {
                iced::widget::button(
                    container(
                        text(glyph)
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::secondary),
                    )
                    .width(Length::Fill)
                    .padding(padding::vertical(8))
                    .align_x(iced::Alignment::Center)
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fixed(w))
                .height(Length::Shrink)
                .padding(0)
                .style(move |theme: &Theme, status| {
                    qs_btn_style(theme, status, false)
                })
                .on_press(msg)
                .into()
            };

            let can_submit = !form.name.trim().is_empty()
                || !form.server.trim().is_empty()
                || !form.nickname.trim().is_empty()
                || !form.channels.trim().is_empty();

            let can_submit = !form.name.trim().is_empty()
                || !form.server.trim().is_empty()
                || !form.nickname.trim().is_empty()
                || !form.channels.trim().is_empty();
            let bottom_right: Element<'a, RightSubviewMsg
> = if can_submit {
                let half_w = (panel_width - 8.0) / 2.0;
                row![
                    action_btn(
                        "✓",
                        half_w,
                        RightSubviewMsg
::AddServerMsg(AddServerMsg::Submit)
                    ),
                    action_btn("✕", half_w, RightSubviewMsg
::CloseSubView)
                ]
                .spacing(8)
                .width(Length::Fixed(panel_width))
                .align_y(iced::Alignment::Center)
                .into()
            } else {
                action_btn("✕", panel_width, RightSubviewMsg
::CloseSubView)
            };
            let right_column =
                column![right_list_bubble, panel_search_box, bottom_right]
                    .spacing(8)
                    .width(Length::Fixed(panel_width))
                    .height(Length::Fill);
            let mut add_server_row = row![
                container(
                    container(server_list)
                        .width(Length::Fill)
                        .height(Length::Shrink)
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(iced::Alignment::Center)
                .padding(padding::top(8).bottom(46).left(44).right(44))
            ];
            if qs_terminal {
                add_server_row = add_server_row.push(
                    container(
                        iced::widget::Space::new()
                            .width(Length::Fixed(1.0))
                            .height(Length::Fill),
                    )
                    .width(Length::Fixed(1.0))
                    .height(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(iced::Color::WHITE.into()),
                        ..Default::default()
                    }),
                );
            }
            add_server_row
                .push(right_column)
                .spacing(if qs_terminal { 0 } else { 8 })
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(padding::top(8).bottom(8).left(8).right(8))
                .into()
        } else if self.theme_picker_open {
            let presets: [(&'static str, iced::Color, iced::Color, iced::Color);
                29] = [
                (
                    "Terminal Console",
                    iced::Color::from_rgb8(0x00, 0x00, 0x00),
                    iced::Color::from_rgb8(0x00, 0x00, 0x00),
                    iced::Color::from_rgb8(0xff, 0xff, 0xff),
                ),
                (
                    "Solarized Cream",
                    iced::Color::from_rgb8(0xfd, 0xf6, 0xe3),
                    iced::Color::from_rgb8(0xee, 0xe8, 0xd5),
                    iced::Color::from_rgb8(0xb5, 0x89, 0x00),
                ),
                (
                    "Alabaster Mist",
                    iced::Color::from_rgb8(0xf8, 0xfa, 0xfc),
                    iced::Color::from_rgb8(0xe2, 0xe8, 0xf0),
                    iced::Color::from_rgb8(0x02, 0x84, 0xc7),
                ),
                (
                    "Warm Parchment",
                    iced::Color::from_rgb8(0xf7, 0xf3, 0xeb),
                    iced::Color::from_rgb8(0xea, 0xe2, 0xd3),
                    iced::Color::from_rgb8(0xb4, 0x53, 0x09),
                ),
                (
                    "Mint Breeze",
                    iced::Color::from_rgb8(0xf2, 0xfb, 0xf7),
                    iced::Color::from_rgb8(0xdc, 0xfc, 0xe7),
                    iced::Color::from_rgb8(0x05, 0x96, 0x69),
                ),
                (
                    "Lavender Cloud",
                    iced::Color::from_rgb8(0xf6, 0xf4, 0xfb),
                    iced::Color::from_rgb8(0xe9, 0xe3, 0xf5),
                    iced::Color::from_rgb8(0x7c, 0x3a, 0xed),
                ),
                (
                    "Rose Quartz",
                    iced::Color::from_rgb8(0xfd, 0xf2, 0xf5),
                    iced::Color::from_rgb8(0xfc, 0xe7, 0xf3),
                    iced::Color::from_rgb8(0xdb, 0x27, 0x77),
                ),
                (
                    "Peach Sand",
                    iced::Color::from_rgb8(0xff, 0xf7, 0xed),
                    iced::Color::from_rgb8(0xff, 0xed, 0xd5),
                    iced::Color::from_rgb8(0xea, 0x58, 0x0c),
                ),
                (
                    "Nordic Snow",
                    iced::Color::from_rgb8(0xec, 0xef, 0xf4),
                    iced::Color::from_rgb8(0xd8, 0xde, 0xe9),
                    iced::Color::from_rgb8(0x5e, 0x81, 0xac),
                ),
                (
                    "Sage Paper",
                    iced::Color::from_rgb8(0xf4, 0xf7, 0xf4),
                    iced::Color::from_rgb8(0xe3, 0xeb, 0xe3),
                    iced::Color::from_rgb8(0x4d, 0x7c, 0x0f),
                ),
                (
                    "Sky Daylight",
                    iced::Color::from_rgb8(0xf0, 0xf9, 0xff),
                    iced::Color::from_rgb8(0xe0, 0xf2, 0xfe),
                    iced::Color::from_rgb8(0x03, 0x69, 0xa1),
                ),
                (
                    "Cyberpunk Neon",
                    iced::Color::from_rgb8(0x12, 0x0d, 0x1d),
                    iced::Color::from_rgb8(0x1d, 0x15, 0x2e),
                    iced::Color::from_rgb8(0xff, 0x2a, 0x85),
                ),
                (
                    "Dracula Velvet",
                    iced::Color::from_rgb8(0x19, 0x1a, 0x21),
                    iced::Color::from_rgb8(0x24, 0x26, 0x31),
                    iced::Color::from_rgb8(0xbd, 0x93, 0xf9),
                ),
                (
                    "Monokai Ember",
                    iced::Color::from_rgb8(0x1c, 0x1b, 0x18),
                    iced::Color::from_rgb8(0x29, 0x27, 0x22),
                    iced::Color::from_rgb8(0xa6, 0xe2, 0x2e),
                ),
                (
                    "Deep Abyss",
                    iced::Color::from_rgb8(0x0c, 0x13, 0x18),
                    iced::Color::from_rgb8(0x14, 0x20, 0x28),
                    iced::Color::from_rgb8(0x38, 0xbd, 0xf8),
                ),
                (
                    "Crimson Shadow",
                    iced::Color::from_rgb8(0x1a, 0x11, 0x13),
                    iced::Color::from_rgb8(0x28, 0x19, 0x1d),
                    iced::Color::from_rgb8(0xf4, 0x3f, 0x5e),
                ),
                (
                    "Forest Moss",
                    iced::Color::from_rgb8(0x11, 0x18, 0x14),
                    iced::Color::from_rgb8(0x1a, 0x25, 0x1f),
                    iced::Color::from_rgb8(0x84, 0xcc, 0x16),
                ),
                (
                    "Espresso Roast",
                    iced::Color::from_rgb8(0x18, 0x13, 0x11),
                    iced::Color::from_rgb8(0x25, 0x1e, 0x1b),
                    iced::Color::from_rgb8(0xd9, 0x77, 0x06),
                ),
                (
                    "Indigo Dusk",
                    iced::Color::from_rgb8(0x12, 0x14, 0x24),
                    iced::Color::from_rgb8(0x1c, 0x1f, 0x36),
                    iced::Color::from_rgb8(0x81, 0x8c, 0xf8),
                ),
                (
                    "Graphite Copper",
                    iced::Color::from_rgb8(0x16, 0x16, 0x18),
                    iced::Color::from_rgb8(0x22, 0x22, 0x26),
                    iced::Color::from_rgb8(0xe0, 0x7a, 0x5f),
                ),
                (
                    "Teal Abyssal",
                    iced::Color::from_rgb8(0x0e, 0x17, 0x18),
                    iced::Color::from_rgb8(0x16, 0x24, 0x26),
                    iced::Color::from_rgb8(0x2d, 0xd4, 0xbf),
                ),
                (
                    "Default Gold",
                    iced::Color::from_rgb8(0x1b, 0x1a, 0x1d),
                    iced::Color::from_rgb8(0x27, 0x25, 0x2a),
                    iced::Color::from_rgb8(0xa6, 0x8c, 0x44),
                ),
                (
                    "Nordic Ice",
                    iced::Color::from_rgb8(0x19, 0x1e, 0x26),
                    iced::Color::from_rgb8(0x25, 0x2d, 0x39),
                    iced::Color::from_rgb8(0x88, 0xc0, 0xd0),
                ),
                (
                    "Emerald Night",
                    iced::Color::from_rgb8(0x13, 0x1c, 0x19),
                    iced::Color::from_rgb8(0x1e, 0x2c, 0x27),
                    iced::Color::from_rgb8(0x52, 0xd1, 0x9c),
                ),
                (
                    "Sakura Dark",
                    iced::Color::from_rgb8(0x1d, 0x16, 0x1c),
                    iced::Color::from_rgb8(0x2b, 0x20, 0x29),
                    iced::Color::from_rgb8(0xf2, 0x8f, 0xb2),
                ),
                (
                    "Amber Charcoal",
                    iced::Color::from_rgb8(0x17, 0x16, 0x15),
                    iced::Color::from_rgb8(0x24, 0x22, 0x20),
                    iced::Color::from_rgb8(0xf0, 0xa8, 0x54),
                ),
                (
                    "Midnight Violet",
                    iced::Color::from_rgb8(0x16, 0x14, 0x21),
                    iced::Color::from_rgb8(0x23, 0x20, 0x33),
                    iced::Color::from_rgb8(0xb4, 0x8e, 0xf2),
                ),
                (
                    "Ocean Slate",
                    iced::Color::from_rgb8(0x13, 0x1b, 0x24),
                    iced::Color::from_rgb8(0x1e, 0x2a, 0x37),
                    iced::Color::from_rgb8(0x63, 0xb3, 0xed),
                ),
                (
                    "Obsidian Mint",
                    iced::Color::from_rgb8(0x12, 0x14, 0x16),
                    iced::Color::from_rgb8(0x1d, 0x20, 0x24),
                    iced::Color::from_rgb8(0x76, 0xe4, 0xc4),
                ),
            ];
            let theme_q = self.theme_picker_search.trim().to_ascii_lowercase();
            let slots: [(
                usize,
                &'static str,
                &'a str,
                iced::Color,
                fn(String) -> RightSubviewMsg
,
            ); 6] = [
                (
                    0,
                    "Background",
                    &self.custom_theme_bg_input,
                    iced::Color::from_rgb8(0x1b, 0x1a, 0x1d),
                    RightSubviewMsg
::CustomThemeBg
                        as fn(String) -> RightSubviewMsg
,
                ),
                (
                    1,
                    "Bubbles & Panel",
                    &self.custom_theme_bubble_input,
                    iced::Color::from_rgb8(0x27, 0x25, 0x2a),
                    RightSubviewMsg
::CustomThemeBubble
                        as fn(String) -> RightSubviewMsg
,
                ),
                (
                    2,
                    "Accent / Selection",
                    &self.custom_theme_accent_input,
                    iced::Color::from_rgb8(0xa6, 0x8c, 0x44),
                    RightSubviewMsg
::CustomThemeAccent
                        as fn(String) -> RightSubviewMsg
,
                ),
                (
                    3,
                    "Mention Nick",
                    &self.custom_mention_color_input,
                    iced::Color::from_rgb8(0xa6, 0x8c, 0x44),
                    RightSubviewMsg
::CustomMentionColor
                        as fn(String) -> RightSubviewMsg
,
                ),
                (
                    4,
                    "My Messages",
                    &self.custom_self_msg_color_input,
                    iced::Color::from_rgb8(0xa8, 0xd5, 0xba),
                    RightSubviewMsg
::CustomSelfMsgColor
                        as fn(String) -> RightSubviewMsg
,
                ),
                (
                    5,
                    "Action (/me)",
                    &self.custom_action_color_input,
                    iced::Color::from_rgb8(0xd9, 0x82, 0x45),
                    RightSubviewMsg
::CustomActionColor
                        as fn(String) -> RightSubviewMsg
,
                ),
            ];
            let (_, _, sel_hex_raw, sel_fallback, _) =
                slots[self.theme_picker_selected_slot % 6];
            let active_picker_color =
                parse_hex_color(sel_hex_raw).unwrap_or(sel_fallback);
            let [pr, pg, pb, _] = active_picker_color.into_rgba8();
            let active_hex_text = format!("#{pr:02x}{pg:02x}{pb:02x}");
            let lum =
                0.299 * (pr as f32) + 0.587 * (pg as f32) + 0.114 * (pb as f32);
            let contrast_fg = if lum > 140.0 {
                iced::Color::from_rgb8(0x14, 0x14, 0x16)
            } else {
                iced::Color::from_rgb8(0xf4, 0xf4, 0xf6)
            };
            let theme_color_picker =
                container(crate::widget::color_picker::wallpaper_color_picker(
                    active_picker_color,
                    RightSubviewMsg
::ThemePickerColorPicked,
                ))
                .width(Length::Fill)
                .height(Length::Fixed(148.0))
                .padding(padding::bottom(4));
            let picker_hex_box = container(
                container(
                    text(active_hex_text).size(font_size).font(qs_font).style(
                        move |_: &Theme| iced::widget::text::Style {
                            color: Some(contrast_fg),
                        },
                    ),
                )
                .width(Length::Fill)
                .padding(padding::vertical(6).horizontal(10))
                .align_x(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(active_picker_color.into()),
                border: iced::Border {
                    radius: 10.0.into(),
                    width: 1.5,
                    color: yellow,
                },
                ..Default::default()
            });
            let mut slot_rows: Vec<Element<'a, RightSubviewMsg
>> = Vec::new();
            for (idx, title, val, fallback, on_chg) in slots {
                let is_sel = self.theme_picker_selected_slot == idx;
                let slot_color = parse_hex_color(val).unwrap_or(fallback);
                let [sr, sg, sb, _] = slot_color.into_rgba8();
                let s_lum = 0.299 * (sr as f32)
                    + 0.587 * (sg as f32)
                    + 0.114 * (sb as f32);
                let s_fg = if s_lum > 140.0 {
                    iced::Color::from_rgb8(0x14, 0x14, 0x16)
                } else {
                    iced::Color::from_rgb8(0xf4, 0xf4, 0xf6)
                };
                let title_btn = iced::widget::button(
                    text(title).size(font_size * 0.92).font(qs_font).style(
                        move |t: &Theme| {
                            if is_sel {
                                iced::widget::text::Style {
                                    color: Some(yellow),
                                }
                            } else {
                                theme::text::primary(t)
                            }
                        },
                    ),
                )
                .padding([2, 4])
                .style(|_, _| iced::widget::button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(RightSubviewMsg
::SelectThemeSlot(idx));
                let code_box = text_input("#000000", val)
                    .on_input(on_chg)
                    .size(font_size * 0.9)
                    .font(qs_font)
                    .align_x(iced::alignment::Horizontal::Center)
                    .padding([3, 6])
                    .width(Length::Fixed(104.0))
                    .style(move |theme: &Theme, status| {
                        let mut st = theme::text_input::primary(theme, status);
                        st.background = slot_color.into();
                        st.value = s_fg;
                        st.border = iced::Border {
                            radius: 8.0.into(),
                            width: 1.5,
                            color: if is_sel
                                || matches!(
                                    status,
                                    text_input::Status::Focused { .. }
                                ) {
                                yellow
                            } else {
                                theme.styles().buffer.background_text_input
                            },
                        };
                        st
                    });
                slot_rows.push(
                    column![title_btn, code_box]
                        .spacing(2)
                        .align_x(iced::Alignment::End)
                        .into(),
                );
            }
            let slots_bubble = container(
                Column::with_children(slot_rows)
                    .spacing(6)
                    .align_x(iced::Alignment::End),
            )
            .width(Length::Shrink)
            .padding(padding::vertical(8).horizontal(10))
            .style(qs_box_style);
            let random_bubble = container(
                iced::widget::button(
                    container(
                        text("Random")
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::primary),
                    )
                    .padding(padding::vertical(3).horizontal(6))
                    .align_x(iced::Alignment::End),
                )
                .padding(0)
                .style(move |_: &Theme, status| {
                    let h =
                        matches!(status, iced::widget::button::Status::Hovered);
                    iced::widget::button::Style {
                        background: None,
                        border: iced::Border {
                            radius: 6.0.into(),
                            width: if h { 1.0 } else { 0.0 },
                            color: if h {
                                yellow
                            } else {
                                iced::Color::TRANSPARENT
                            },
                        },
                        ..Default::default()
                    }
                })
                .on_press(RightSubviewMsg
::RandomTheme),
            )
            .width(Length::Shrink)
            .padding(padding::vertical(6).horizontal(10))
            .style(qs_box_style);
            let (mut light_rows, mut dark_rows): (
                Vec<Element<'a, RightSubviewMsg
>>,
                Vec<Element<'a, RightSubviewMsg
>>,
            ) = (Vec::new(), Vec::new());
            for (label, bg, bubble, accent) in presets {
                if !theme_q.is_empty()
                    && !label.to_ascii_lowercase().contains(&theme_q)
                {
                    continue;
                }
                let is_sel = parse_hex_color(&self.custom_theme_bg_input)
                    .is_some_and(|c| c == bg)
                    && parse_hex_color(&self.custom_theme_bubble_input)
                        .is_some_and(|c| c == bubble)
                    && parse_hex_color(&self.custom_theme_accent_input)
                        .is_some_and(|c| c == accent);
                let btn: Element<'a, RightSubviewMsg
> = iced::widget::button(
                    container(text(label).size(font_size).font(qs_font).style(
                        move |t: &Theme| {
                            if is_sel {
                                iced::widget::text::Style {
                                    color: Some(yellow),
                                }
                            } else {
                                theme::text::primary(t)
                            }
                        },
                    ))
                    .padding(padding::vertical(3).horizontal(6))
                    .align_x(iced::Alignment::End),
                )
                .padding(0)
                .style(move |_: &Theme, status| {
                    let h =
                        matches!(status, iced::widget::button::Status::Hovered);
                    iced::widget::button::Style {
                        background: None,
                        border: iced::Border {
                            radius: 6.0.into(),
                            width: if h { 1.0 } else { 0.0 },
                            color: if h {
                                yellow
                            } else {
                                iced::Color::TRANSPARENT
                            },
                        },
                        ..Default::default()
                    }
                })
                .on_press(RightSubviewMsg
::ApplyTheme(bg, bubble, accent))
                .into();
                let [r, g, b, _] = bg.into_rgba8();
                if 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32)
                    > 140.0
                {
                    light_rows.push(btn);
                } else {
                    dark_rows.push(btn);
                }
            }
            let mut right_theme_items: Vec<Element<'a, RightSubviewMsg
>> = vec![
                theme_color_picker.into(),
                picker_hex_box.into(),
                iced::widget::Space::new().height(8).into(),
                slots_bubble.into(),
                iced::widget::Space::new().height(8).into(),
                random_bubble.into(),
            ];
            if !light_rows.is_empty() {
                right_theme_items.extend([
                    iced::widget::Space::new().height(8).into(),
                    container(
                        Column::with_children(light_rows)
                            .spacing(3)
                            .align_x(iced::Alignment::End),
                    )
                    .width(Length::Shrink)
                    .padding(padding::vertical(8).horizontal(10))
                    .style(qs_box_style)
                    .into(),
                ]);
            }
            if !dark_rows.is_empty() {
                right_theme_items.extend([
                    iced::widget::Space::new().height(8).into(),
                    container(
                        Column::with_children(dark_rows)
                            .spacing(3)
                            .align_x(iced::Alignment::End),
                    )
                    .width(Length::Shrink)
                    .padding(padding::vertical(8).horizontal(10))
                    .style(qs_box_style)
                    .into(),
                ]);
            }
            let themes_scroll = iced::widget::Scrollable::new(
                Column::with_children(right_theme_items)
                    .align_x(iced::Alignment::End)
                    .spacing(0)
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Shrink)
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::default()
                    .width(0)
                    .scroller_width(0),
            ))
            .style(theme::scrollable::hidden)
            .smooth_scroll(config.runtime.smooth_scrolling);
            let right_themes_box = container(themes_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(iced::Alignment::Start)
                .padding(padding::vertical(8).horizontal(8))
                .style(qs_box_style);
            let theme_search_box = container(
                row![
                    text_input("", &self.theme_picker_search)
                        .on_input(RightSubviewMsg
::ThemePickerSearch)
                        .size(font_size)
                        .font(qs_font)
                        .padding([4, 6])
                        .width(Length::Fill)
                        .style(move |t, st| {
                            let mut x = theme::text_input::primary(t, st);
                            x.background = iced::Color::TRANSPARENT.into();
                            x.border.width = 0.0;
                            x
                        }),
                    container(
                        crate::icon::search()
                            .width(15)
                            .height(15)
                            .style(theme::text::secondary)
                    )
                    .padding(padding::right(2))
                    .align_y(iced::Alignment::Center)
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding(padding::vertical(6).horizontal(12))
            .style(qs_box_style);
            let half_w = (panel_width - 8.0) / 2.0;
            let t_btn = |g: &'static str, m: RightSubviewMsg
| {
                iced::widget::button(
                    container(
                        text(g)
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::secondary),
                    )
                    .width(Length::Fill)
                    .padding(padding::vertical(8))
                    .align_x(iced::Alignment::Center),
                )
                .width(Length::Fixed(half_w))
                .padding(0)
                .style(move |t, st| qs_btn_style(t, st, false))
                .on_press(m)
            };
            let right_theme_col = column![
                right_themes_box,
                theme_search_box,
                row![
                    t_btn("OK", RightSubviewMsg
::ThemePickerSave),
                    t_btn("✕", RightSubviewMsg
::ThemePickerDiscard)
                ]
                .spacing(8)
                .width(Length::Fixed(panel_width))
            ]
            .spacing(8)
            .width(Length::Fixed(panel_width))
            .height(Length::Fill);
            row![
                iced::widget::Space::new().width(Length::Fill),
                right_theme_col
            ]
            .spacing(8)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(padding::all(8))
            .into()
        } else if let Some(families) = self.font_picker_families.as_ref() {
            let cur_fam = load_mode_font_family();
            let fq = self.font_picker_search.trim().to_ascii_lowercase();
            let mut f_items: Vec<Element<'a, RightSubviewMsg
>> = Vec::new();
            for fam in families.iter().filter(|f| {
                fq.is_empty() || f.to_ascii_lowercase().contains(&fq)
            }) {
                let is_sel = cur_fam.eq_ignore_ascii_case(fam);
                let leaked: &'static str =
                    Box::leak(fam.clone().into_boxed_str());
                f_items.push(
                    iced::widget::button(
                        container(
                            text(fam.as_str())
                                .size(font_size)
                                .font(iced::Font::with_family(leaked))
                                .style(move |t: &Theme| {
                                    if is_sel {
                                        iced::widget::text::Style {
                                            color: Some(yellow),
                                        }
                                    } else {
                                        theme::text::primary(t)
                                    }
                                }),
                        )
                        .width(Length::Fill)
                        .padding([4, 8]),
                    )
                    .width(Length::Fill)
                    .padding(0)
                    .style(move |_, st| {
                        let h =
                            matches!(st, iced::widget::button::Status::Hovered);
                        iced::widget::button::Style {
                            background: None,
                            border: iced::Border {
                                radius: 6.0.into(),
                                width: if h { 1.0 } else { 0.0 },
                                color: if h {
                                    yellow
                                } else {
                                    iced::Color::TRANSPARENT
                                },
                            },
                            ..Default::default()
                        }
                    })
                    .on_press(RightSubviewMsg
::SelectFont(fam.clone()))
                    .into(),
                );
            }
            let box_border = move |t: &Theme| iced::Border {
                radius: 10.0.into(),
                width: 1.5,
                color: if qs_terminal {
                    iced::Color::WHITE
                } else {
                    t.styles().buffer.background_text_input
                },
            };
            let active_fc = parse_hex_color(&self.font_color_custom_input)
                .unwrap_or(iced::Color::from_rgb8(0xe8, 0xe6, 0xe3));
            let [fr, fg, fb, _] = active_fc.into_rgba8();
            let f_lum =
                0.299 * (fr as f32) + 0.587 * (fg as f32) + 0.114 * (fb as f32);
            let f_fg = if f_lum > 140.0 {
                iced::Color::from_rgb8(0x14, 0x14, 0x16)
            } else {
                iced::Color::from_rgb8(0xf4, 0xf4, 0xf6)
            };
            let f_picker =
                container(crate::widget::color_picker::wallpaper_color_picker(
                    active_fc,
                    RightSubviewMsg
::FontColorPicked,
                ))
                .width(Length::Fill)
                .height(Length::Fixed(148.0))
                .padding(0);
            let f_hex_box = container(
                container(
                    text(format!("#{fr:02x}{fg:02x}{fb:02x}"))
                        .size(font_size * 0.95)
                        .font(qs_font)
                        .style(move |_: &Theme| iced::widget::text::Style {
                            color: Some(f_fg),
                        }),
                )
                .width(Length::Fill)
                .padding([5, 8])
                .align_x(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .style(move |t: &Theme| container::Style {
                background: Some(active_fc.into()),
                border: box_border(t),
                ..Default::default()
            });
            let size_row = row![
                text("Tamaño")
                    .size(font_size * 0.95)
                    .font(qs_font)
                    .style(theme::text::primary),
                iced::widget::Space::new().width(Length::Fill),
                text_input("19", &self.font_size_custom_input)
                    .on_input(RightSubviewMsg
::FontSizeCustomInput)
                    .on_submit(RightSubviewMsg
::FontSizeCustomSubmit)
                    .size(font_size * 0.95)
                    .font(qs_font)
                    .align_x(iced::alignment::Horizontal::Center)
                    .padding([3, 6])
                    .width(Length::Fixed(72.0))
                    .style(move |t: &Theme, st| {
                        let mut x = theme::text_input::primary(t, st);
                        x.background = t.styles().general.background.into();
                        x.border = box_border(t);
                        x
                    })
            ]
            .width(Length::Fill)
            .align_y(iced::Alignment::Center);
            let color_row = row![
                text("Color")
                    .size(font_size * 0.95)
                    .font(qs_font)
                    .style(theme::text::primary),
                iced::widget::Space::new().width(Length::Fill),
                text_input("#e8e6e3", &self.font_color_custom_input)
                    .on_input(RightSubviewMsg
::FontColorCustomInput)
                    .on_submit(RightSubviewMsg
::FontColorCustomSubmit)
                    .size(font_size * 0.9)
                    .font(qs_font)
                    .align_x(iced::alignment::Horizontal::Center)
                    .padding([3, 6])
                    .width(Length::Fixed(96.0))
                    .style(move |t: &Theme, st| {
                        let mut x = theme::text_input::primary(t, st);
                        x.background = active_fc.into();
                        x.value = f_fg;
                        x.border = box_border(t);
                        x
                    })
            ]
            .width(Length::Fill)
            .align_y(iced::Alignment::Center);
            let f_opts_bubble = container(
                column![size_row, color_row].spacing(6).width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(qs_box_style);
            let cur_leaked: &'static str =
                Box::leak(cur_fam.clone().into_boxed_str());
            let active_font_box: Element<'_, RightSubviewMsg
> = container(
                container(
                    text(cur_fam)
                        .size(font_size)
                        .font(iced::Font::with_family(cur_leaked))
                        .style(theme::text::primary),
                )
                .width(Length::Fill)
                .padding([5, 10])
                .align_x(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .style(move |t: &Theme| container::Style {
                background: Some(t.styles().general.background.into()),
                border: box_border(t),
                ..Default::default()
            })
            .into();
            let fonts_scroll = iced::widget::Scrollable::new(
                Column::with_children(f_items)
                    .spacing(4)
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::default()
                    .width(0)
                    .scroller_width(0),
            ))
            .style(theme::scrollable::hidden)
            .smooth_scroll(config.runtime.smooth_scrolling);
            let fonts_list_bubble = container(fonts_scroll)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([8, 8])
                .style(qs_box_style);
            let f_search = container(
                row![
                    text_input("", &self.font_picker_search)
                        .on_input(RightSubviewMsg
::FontSearchChanged)
                        .size(font_size)
                        .font(qs_font)
                        .padding([4, 6])
                        .width(Length::Fill)
                        .style(move |t, st| {
                            let mut x = theme::text_input::primary(t, st);
                            x.background = iced::Color::TRANSPARENT.into();
                            x.border.width = 0.0;
                            x
                        }),
                    container(
                        crate::icon::search()
                            .width(15)
                            .height(15)
                            .style(theme::text::secondary)
                    )
                    .padding(padding::right(2))
                    .align_y(iced::Alignment::Center)
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 12])
            .style(qs_box_style);
            let half_w = (panel_width - 8.0) / 2.0;
            let f_btn = |g: &'static str, m: RightSubviewMsg
| {
                iced::widget::button(
                    container(
                        text(g)
                            .size(font_size * 0.92)
                            .font(qs_font)
                            .style(theme::text::secondary),
                    )
                    .width(Length::Fill)
                    .padding(padding::vertical(8))
                    .align_x(iced::Alignment::Center),
                )
                .width(Length::Fixed(half_w))
                .padding(0)
                .style(move |t, st| qs_btn_style(t, st, false))
                .on_press(m)
            };
            let f_col = column![
                f_picker,
                f_hex_box,
                f_opts_bubble,
                fonts_list_bubble,
                f_search,
                row![
                    f_btn("OK", RightSubviewMsg
::FontPickerSave),
                    f_btn("✕", RightSubviewMsg
::FontPickerDiscard)
                ]
                .spacing(8)
                .width(Length::Fixed(panel_width))
            ]
            .spacing(8)
            .width(Length::Fixed(panel_width))
            .height(Length::Fill);
            row![f_col]
                .spacing(8)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(padding::all(8))
                .into()
        } else if self.wallpaper_color_panel_open {
            let active_color = parse_hex_color(&self.wallpaper_color_input)
                .unwrap_or(iced::Color::from_rgb8(0x12, 0x1A, 0x24));
            let [wr, wg, wb, _] = active_color.into_rgba8();
            let w_lum =
                0.299 * (wr as f32) + 0.587 * (wg as f32) + 0.114 * (wb as f32);
            let w_fg = if w_lum > 140.0 {
                iced::Color::from_rgb8(0x14, 0x14, 0x16)
            } else {
                iced::Color::from_rgb8(0xf4, 0xf4, 0xf6)
            };
            let preview_card =
                container(crate::widget::color_picker::wallpaper_color_picker(
                    active_color,
                    RightSubviewMsg
::WallpaperColorPicked,
                ))
                .width(Length::Fill)
                .height(Length::Fixed(148.0))
                .padding(0);
            let hex_code_box =
                text_input("#121A24", &self.wallpaper_color_input)
                    .on_input(RightSubviewMsg
::WallpaperColorInput)
                    .size(font_size * 0.95)
                    .font(qs_font)
                    .align_x(iced::alignment::Horizontal::Center)
                    .padding([4, 6])
                    .width(Length::Fill)
                    .style(move |t: &Theme, st| {
                        let mut x = theme::text_input::primary(t, st);
                        x.background = active_color.into();
                        x.value = w_fg;
                        x.border = iced::Border {
                            radius: 10.0.into(),
                            width: 1.5,
                            color: yellow,
                        };
                        x
                    });
            let t_btn = |lbl: &'static str, is_c: bool| {
                iced::widget::button(
                    container(
                        text(lbl).size(font_size * 0.95).font(qs_font).style(
                            move |t: &Theme| {
                                if self.wallpaper_color_target_chat == is_c {
                                    iced::widget::text::Style {
                                        color: Some(yellow),
                                    }
                                } else {
                                    theme::text::secondary(t)
                                }
                            },
                        ),
                    )
                    .width(Length::Fill)
                    .align_x(iced::Alignment::Center),
                )
                .width(Length::FillPortion(1))
                .padding([4, 0])
                .style(|_, _| iced::widget::button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(RightSubviewMsg
::WallpaperColorTarget(is_c))
            };
            let img_on =
                matches!(self.wallpaper_mode, WallpaperMode::Image(_, _));
            let opt_row = |lbl: &'static str, on: bool, m: RightSubviewMsg
| {
                iced::widget::button(
                    row![
                        text(lbl)
                            .size(font_size * 0.95)
                            .font(qs_font)
                            .style(theme::text::primary),
                        iced::widget::Space::new().width(Length::Fill),
                        text(if on { "On" } else { "Off" })
                            .size(font_size * 0.95)
                            .font(qs_font)
                            .style(move |t: &Theme| if on {
                                iced::widget::text::Style {
                                    color: Some(yellow),
                                }
                            } else {
                                theme::text::secondary(t)
                            })
                    ]
                    .width(Length::Fill)
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .padding([4, 6])
                .style(|_, _| iced::widget::button::Style {
                    background: None,
                    ..Default::default()
                })
                .on_press(m)
            };
            let options_bubble = container(
                column![
                    row![t_btn("All", false), t_btn("Chat", true)]
                        .width(Length::Fill),
                    opt_row(
                        "Line",
                        self.chat_border_line,
                        RightSubviewMsg
::ToggleChatBorderLine
                    ),
                    opt_row("Imagen", img_on, RightSubviewMsg
::WallpaperImage)
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(qs_box_style);
            let color_presets: [(&'static str, &'static str); 34] = [
                ("Medianoche Profundo", "#0B121C"),
                ("Ciruela Nocturna", "#221426"),
                ("Esmeralda Oscuro", "#11241E"),
                ("Cobre Tostado", "#261A14"),
                ("Azul Cobalto", "#132238"),
                ("Púrpura Real", "#201730"),
                ("Musgo Profundo", "#172318"),
                ("Granate Oscuro", "#291419"),
                ("Anochecer Marino", "#12262E"),
                ("Ceniza Cálida", "#23201E"),
                ("Zafiro Oscuro", "#101D2E"),
                ("Berenjena", "#251624"),
                ("Pino Silvestre", "#122119"),
                ("Terracota Oscura", "#281915"),
                ("Océano Abisal", "#0E1B24"),
                ("Amatista Oscura", "#1D162B"),
                ("Jade Profundo", "#122522"),
                ("Caramelo Oscuro", "#241C14"),
                ("Índigo Marino", "#141A2E"),
                ("Carbón Ártico", "#192028"),
                ("Azul Base", "#121A24"),
                ("Carbón", "#1B1A1D"),
                ("Azul Noche", "#16222F"),
                ("Violeta Oscuro", "#1E1829"),
                ("Oliva Oscuro", "#1D2822"),
                ("Petróleo", "#13232A"),
                ("Pizarra", "#22262E"),
                ("Grafito Azul", "#1C2430"),
                ("Obsidiana", "#0F1115"),
                ("Burdeos Oscuro", "#26161D"),
                ("Cacao Profundo", "#231B18"),
                ("Bosque Nocturno", "#14211B"),
                ("Índigo Oscuro", "#181B2C"),
                ("Acero Oscuro", "#1D242B"),
            ];
            let mut p_col = Column::new().spacing(4).width(Length::Fill);
            for (name, hex_code) in color_presets {
                let is_sel = self
                    .wallpaper_color_input
                    .trim()
                    .eq_ignore_ascii_case(hex_code);
                p_col = p_col.push(
                    iced::widget::button(
                        container(
                            text(name)
                                .size(font_size * 0.92)
                                .font(qs_font)
                                .style(move |t: &Theme| {
                                    if is_sel {
                                        iced::widget::text::Style {
                                            color: Some(yellow),
                                        }
                                    } else {
                                        theme::text::primary(t)
                                    }
                                }),
                        )
                        .width(Length::Fill)
                        .align_x(iced::Alignment::End)
                        .padding([2, 6]),
                    )
                    .width(Length::Fill)
                    .padding(0)
                    .style(|_, _| iced::widget::button::Style {
                        background: None,
                        ..Default::default()
                    })
                    .on_press(
                        RightSubviewMsg
::WallpaperColorInput(
                            hex_code.to_string(),
                        ),
                    ),
                );
            }
            let p_bubble = container(
                iced::widget::Scrollable::new(p_col)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::default()
                            .width(0)
                            .scroller_width(0),
                    ))
                    .style(theme::scrollable::hidden),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([8, 8])
            .style(qs_box_style);
            let half_w = (panel_width - 8.0) / 2.0;
            let w_btn = |g: &'static str, m: RightSubviewMsg
| {
                iced::widget::button(
                    container(
                        text(g)
                            .size(font_size)
                            .font(qs_font)
                            .style(theme::text::secondary),
                    )
                    .width(Length::Fill)
                    .padding(padding::vertical(8))
                    .align_x(iced::Alignment::Center),
                )
                .width(Length::Fixed(half_w))
                .padding(0)
                .style(move |t, st| qs_btn_style(t, st, false))
                .on_press(m)
            };
            let wp_col = column![
                preview_card,
                hex_code_box,
                options_bubble,
                p_bubble,
                row![
                    w_btn("OK", RightSubviewMsg
::WallpaperColorSave),
                    w_btn("✕", RightSubviewMsg
::WallpaperColorClose)
                ]
                .spacing(8)
                .width(Length::Fixed(panel_width))
            ]
            .spacing(8)
            .width(Length::Fixed(panel_width))
            .height(Length::Fill);
            row![wp_col]
                .spacing(8)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(padding::all(8))
                .into()
        } else {
            let q = self.ignored_search_query.trim().to_ascii_lowercase();
            let mut n_col = Column::new().spacing(4).width(Length::Fill);
            for nick in self
                .ignored_draft_nicks
                .iter()
                .filter(|n| q.is_empty() || n.to_ascii_lowercase().contains(&q))
            {
                let is_sel = self
                    .ignored_selected_nick
                    .as_deref()
                    .is_some_and(|sel| sel.eq_ignore_ascii_case(nick));
                n_col = n_col.push(
                    iced::widget::button(
                        container(
                            text(nick.as_str())
                                .size(font_size)
                                .font(qs_font)
                                .style(move |t: &Theme| {
                                    if is_sel {
                                        iced::widget::text::Style {
                                            color: Some(yellow),
                                        }
                                    } else {
                                        theme::text::primary(t)
                                    }
                                }),
                        )
                        .width(Length::Fill)
                        .align_x(iced::Alignment::End)
                        .padding([4, 8]),
                    )
                    .width(Length::Fill)
                    .padding(0)
                    .style(|_, _| iced::widget::button::Style {
                        background: None,
                        ..Default::default()
                    })
                    .on_press(
                        RightSubviewMsg
::IgnoredSelectNick(nick.clone()),
                    ),
                );
            }
            let ign_box = container(
                iced::widget::Scrollable::new(n_col)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::default()
                            .width(0)
                            .scroller_width(0),
                    ))
                    .style(theme::scrollable::hidden),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([8, 8])
            .style(qs_box_style);
            let ign_s = container(
                row![
                    text_input("", &self.ignored_search_query)
                        .on_input(RightSubviewMsg
::IgnoredSearch)
                        .size(font_size)
                        .font(qs_font)
                        .padding([4, 6])
                        .width(Length::Fill)
                        .style(move |t, st| {
                            let mut x = theme::text_input::primary(t, st);
                            x.background = iced::Color::TRANSPARENT.into();
                            x.border.width = 0.0;
                            x
                        }),
                    container(
                        crate::icon::search()
                            .width(15)
                            .height(15)
                            .style(theme::text::secondary)
                    )
                    .padding(padding::right(2))
                    .align_y(iced::Alignment::Center)
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 12])
            .style(qs_box_style);
            let half_w = (panel_width - 8.0) / 2.0;
            let i_btn = |g: &'static str, m: RightSubviewMsg
| {
                iced::widget::button(
                    container(
                        text(g)
                            .size(font_size * 0.92)
                            .font(qs_font)
                            .style(theme::text::secondary),
                    )
                    .width(Length::Fill)
                    .padding(padding::vertical(8))
                    .align_x(iced::Alignment::Center),
                )
                .width(Length::Fixed(half_w))
                .padding(0)
                .style(move |t, st| qs_btn_style(t, st, false))
                .on_press(m)
            };
            let ign_col = column![
                ign_box,
                ign_s,
                row![
                    i_btn("Clear", RightSubviewMsg
::IgnoredDraftClear),
                    i_btn("Un-Ig", RightSubviewMsg
::IgnoredDraftUnignore)
                ]
                .spacing(8),
                row![
                    i_btn("OK", RightSubviewMsg
::IgnoredSave),
                    i_btn("✕", RightSubviewMsg
::IgnoredDiscard)
                ]
                .spacing(8)
            ]
            .spacing(8)
            .width(Length::Fixed(panel_width))
            .height(Length::Fill);
            row![ign_col]
                .spacing(8)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(padding::all(8))
                .into()
        };
        let base_qs: Element<'a, RightSubviewMsg
> = container(
            column![top_bar, body]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |theme: &Theme| {
            let is_right_sub = self.font_picker_families.is_some()
                || self.theme_picker_open
                || self.wallpaper_color_panel_open
                || self.ignored_users_open;
            container::Style {
                background: if is_right_sub {
                    None
                } else {
                    Some(
                        if qs_terminal {
                            iced::Color::BLACK
                        } else {
                            theme.styles().general.background
                        }
                        .into(),
                    )
                },
                border: iced::Border {
                    radius: if qs_terminal { 0.0.into() } else { 24.0.into() },
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into();

        base_qs.map(|msg| match msg {
            RightSubviewMsg
::SelectFont(family) => {
                Message::SelectFontFamily(family)
            }
            RightSubviewMsg
::FontPickerSave => Message::SaveFontPicker,
            RightSubviewMsg
::FontPickerDiscard => Message::DiscardFontPicker,
            RightSubviewMsg
::CloseSubView => {
                if self.font_picker_families.is_some() {
                    Message::CloseFontPicker
                } else if self.theme_picker_open {
                    Message::CloseThemePicker
                } else if self.ignored_users_open {
                    Message::CloseIgnoredUsers
                } else {
                    Message::AddServerCancel
                }
            }
            RightSubviewMsg
::AddServerMsg(sub) => match sub {
                AddServerMsg::Name(v) => Message::AddServerNameChanged(v),
                AddServerMsg::ToggleAutoconnect => {
                    let cur = self
                        .add_server_form
                        .as_ref()
                        .is_some_and(|f| f.autoconnect);
                    Message::AddServerAutoconnectToggled(!cur)
                }
                AddServerMsg::Server(v) => Message::AddServerHostChanged(v),
                AddServerMsg::Port(v) => Message::AddServerPortChanged(v),
                AddServerMsg::ToggleTls => {
                    let cur = self
                        .add_server_form
                        .as_ref()
                        .is_some_and(|f| f.use_tls);
                    Message::AddServerTlsToggled(!cur)
                }
                AddServerMsg::ToggleWebsocket => {
                    let cur = self
                        .add_server_form
                        .as_ref()
                        .is_some_and(|f| f.websocket);
                    Message::AddServerWebsocketToggled(!cur)
                }
                AddServerMsg::SaslUser(v) => {
                    Message::AddServerSaslUserChanged(v)
                }
                AddServerMsg::SaslPass(v) => {
                    Message::AddServerSaslPassChanged(v)
                }
                AddServerMsg::Nickname(v) => {
                    Message::AddServerNicknameChanged(v)
                }
                AddServerMsg::Delay(v) => Message::AddServerDelayChanged(v),
                AddServerMsg::Channels(v) => {
                    Message::AddServerChannelsChanged(v)
                }
                AddServerMsg::PostCommand(v) => {
                    Message::AddServerPostCmdChanged(v)
                }
                AddServerMsg::Submit => Message::AddServerSubmit,
            },
            RightSubviewMsg
::AddServerTab(idx) => {
                Message::AddServerFocusField(idx)
            }
            RightSubviewMsg
::AddServerSelectServer(srv) => {
                Message::AddServerSelectExisting(srv)
            }
            RightSubviewMsg
::AddServerPanelSearch(q) => {
                Message::AddServerPanelSearchChanged(q)
            }
            RightSubviewMsg
::DragWindow => Message::RightSubviewDragWindow
,
            RightSubviewMsg
::MinimizeWindow => {
                Message::RightSubviewMinimizeWindow

            }
            RightSubviewMsg
::MaximizeWindow => {
                Message::RightSubviewMaximizeWindow

            }
            RightSubviewMsg
::ToggleFullscreenWindow => {
                Message::RightSubviewToggleFullscreenWindow

            }
            RightSubviewMsg
::CloseWindow => {
                Message::Sidebar(sidebar::Message::QuitApplication)
            }
            RightSubviewMsg
::WallpaperImage => Message::WallpaperSelectImage,
            RightSubviewMsg
::WallpaperColorInput(v) => {
                Message::WallpaperColorChanged(v)
            }
            RightSubviewMsg
::WallpaperColorPicked(c) => {
                let [r, g, b, _] = c.into_rgba8();
                Message::WallpaperColorChanged(format!(
                    "#{r:02X}{g:02X}{b:02X}"
                ))
            }
            RightSubviewMsg
::WallpaperColorTarget(chat) => {
                Message::WallpaperColorTargetChanged(chat)
            }
            RightSubviewMsg
::WallpaperColorSave => Message::WallpaperColorSave,
            RightSubviewMsg
::WallpaperColorClose => {
                Message::WallpaperColorClose
            }
            RightSubviewMsg
::ToggleChatBorderLine => {
                Message::ToggleChatBorderLine
            }
            RightSubviewMsg
::ThemePickerSave => Message::SaveThemePicker,
            RightSubviewMsg
::ThemePickerDiscard => Message::DiscardThemePicker,
            RightSubviewMsg
::ThemePickerSearch(q) => {
                Message::ThemePickerSearchChanged(q)
            }
            RightSubviewMsg
::SelectThemeSlot(slot) => {
                Message::SelectThemePickerSlot(slot)
            }
            RightSubviewMsg
::ThemePickerColorPicked(c) => {
                let [r, g, b, _] = c.into_rgba8();
                let hex = format!("#{r:02x}{g:02x}{b:02x}");
                match self.theme_picker_selected_slot {
                    0 => Message::CustomThemeBgChanged(hex),
                    1 => Message::CustomThemeBubbleChanged(hex),
                    2 => Message::CustomThemeAccentChanged(hex),
                    3 => Message::CustomMentionColorChanged(hex),
                    4 => Message::CustomSelfMsgColorChanged(hex),
                    _ => Message::CustomActionColorChanged(hex),
                }
            }
            RightSubviewMsg
::ApplyTheme(bg, bubble, accent) => {
                Message::ApplyThreeColorTheme(bg, bubble, accent)
            }
            RightSubviewMsg
::RandomTheme => Message::RandomThreeColorTheme,
            RightSubviewMsg
::FontSizeCustomInput(v) => {
                Message::CustomFontSizeChanged(v)
            }
            RightSubviewMsg
::FontSizeCustomSubmit => {
                Message::SubmitCustomFontSize
            }
            RightSubviewMsg
::CustomThemeBg(v) => {
                Message::CustomThemeBgChanged(v)
            }
            RightSubviewMsg
::CustomThemeBubble(v) => {
                Message::CustomThemeBubbleChanged(v)
            }
            RightSubviewMsg
::CustomThemeAccent(v) => {
                Message::CustomThemeAccentChanged(v)
            }
            RightSubviewMsg
::FontColorCustomInput(v) => {
                Message::CustomFontColorChanged(v)
            }
            RightSubviewMsg
::FontColorPicked(c) => {
                let [r, g, b, _] = c.into_rgba8();
                Message::CustomFontColorChanged(format!(
                    "#{r:02x}{g:02x}{b:02x}"
                ))
            }
            RightSubviewMsg
::FontColorCustomSubmit => {
                Message::SubmitCustomFontColor
            }
            RightSubviewMsg
::CustomMentionColor(v) => {
                Message::CustomMentionColorChanged(v)
            }
            RightSubviewMsg
::CustomSelfMsgColor(v) => {
                Message::CustomSelfMsgColorChanged(v)
            }
            RightSubviewMsg
::CustomActionColor(v) => {
                Message::CustomActionColorChanged(v)
            }
            RightSubviewMsg
::IgnoredSearch(q) => {
                Message::IgnoredSearchChanged(q)
            }
            RightSubviewMsg
::IgnoredSelectNick(n) => {
                Message::SelectIgnoredNick(n)
            }
            RightSubviewMsg
::IgnoredDraftUnignore => {
                Message::IgnoredDraftUnignore
            }
            RightSubviewMsg
::IgnoredDraftClear => Message::IgnoredDraftClear,
            RightSubviewMsg
::IgnoredSave => Message::SaveIgnoredUsers,
            RightSubviewMsg
::IgnoredDiscard => Message::DiscardIgnoredUsers,
            RightSubviewMsg
::FontSearchChanged(q) => {
                Message::FontPickerSearchChanged(q)
            }
        })
    }
}

fn set_nicklist_enabled_in_config(enabled: bool) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    let section_header = "[buffer.channel.nicklist]";

    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == section_header)
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("enabled")
                && uncommented[7..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("enabled = {enabled}");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("enabled = {enabled}"));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push(section_header.to_string());
        lines.push(format!("enabled = {enabled}"));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_font_family_in_config(family: &str) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    if let Some(sec_idx) = lines.iter().position(|line| line.trim() == "[font]")
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("family")
                && uncommented[6..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("family = \"{family}\"");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("family = \"{family}\""));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push("[font]".to_string());
        lines.push(format!("family = \"{family}\""));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn add_server_focus_task(form: &AddServerForm) -> Task<Message> {
    let text_idx = match form.focused_field {
        0 => Some(0),
        1 => Some(1),
        2 => Some(2),
        3 => Some(3),
        4 => Some(4),
        8 => Some(5),
        9 => Some(6),
        10 => Some(7),
        11 => Some(8),
        _ => None, // 5, 6, 7 son burbujas On/Off
    };

    if let Some(t_idx) = text_idx {
        iced::widget::operation::focus(form.field_ids[t_idx].clone())
    } else {
        iced::widget::operation::focus(iced::widget::Id::unique())
    }
}

fn list_servers_with_channels_from_config() -> Vec<(String, Vec<String>)> {
    let Ok(content) = std::fs::read_to_string(Config::path()) else {
        return Vec::new();
    };
    let mut servers: Vec<(String, Vec<String>)> = Vec::new();
    let mut current: Option<usize> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if let Some(rest) = trimmed.strip_prefix("[servers.")
                && let Some(srv) = rest.strip_suffix(']')
                && !srv.contains('.')
            {
                servers.push((srv.to_string(), Vec::new()));
                current = Some(servers.len() - 1);
            } else {
                current = None;
            }
            continue;
        }
        if let Some(idx) = current
            && let Some(rest) = trimmed.strip_prefix("channels")
            && let Some(val) = rest.trim_start().strip_prefix('=')
        {
            let inner =
                val.trim().trim_start_matches('[').trim_end_matches(']');
            let chs: Vec<String> = inner
                .split(',')
                .map(|s| s.trim().trim_matches('"').to_string())
                .filter(|s| !s.is_empty())
                .collect();
            servers[idx].1 = chs;
        }
    }
    servers
}

fn load_server_form_from_config(target_name: &str) -> Option<AddServerForm> {
    let content = std::fs::read_to_string(Config::path()).ok()?;
    let mut form = AddServerForm {
        editing_original_name: Some(target_name.to_string()),
        name: target_name.to_string(),
        ..AddServerForm::default()
    };

    let exact_header = format!("[servers.{target_name}]");
    let sasl_header = format!("[servers.{target_name}.sasl.plain]");
    let mut section = 0; // 1 = server, 2 = sasl.plain
    let mut found = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if trimmed == exact_header {
                section = 1;
                found = true;
            } else if trimmed == sasl_header {
                section = 2;
            } else {
                section = 0;
            }
            continue;
        }

        if section == 1 {
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "server" => form.server = val.trim_matches('"').to_string(),
                    "port" => form.port = val.to_string(),
                    "nickname" => {
                        form.nickname = val.trim_matches('"').to_string()
                    }
                    "use_tls" => form.use_tls = val == "true",
                    "autoconnect" => form.autoconnect = val == "true",
                    "use_websocket" => form.websocket = val == "true",
                    "reconnect_delay" => form.delay = val.to_string(),
                    "channels" => {
                        let inner =
                            val.trim_start_matches('[').trim_end_matches(']');
                        let chs: Vec<String> = inner
                            .split(',')
                            .map(|s| s.trim().trim_matches('"').to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        form.channels = chs.join(", ");
                    }
                    "on_connect" => {
                        let inner =
                            val.trim_start_matches('[').trim_end_matches(']');
                        let cmds: Vec<String> = inner
                            .split(',')
                            .map(|s| s.trim().trim_matches('"').to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        form.post_command = cmds.join(", ");
                    }
                    _ => {}
                }
            }
        } else if section == 2
            && let Some((k, v)) = trimmed.split_once('=')
        {
            match k.trim() {
                "username" => {
                    form.sasl_user = v.trim().trim_matches('"').to_string()
                }
                "password" => {
                    form.sasl_pass = v.trim().trim_matches('"').to_string()
                }
                _ => {}
            }
        }
    }

    found.then_some(form)
}

fn append_server_to_config(form: &AddServerForm) -> std::io::Result<()> {
    let name = form.name.trim();
    let server = form.server.trim();
    let nickname = form.nickname.trim();

    if name.is_empty() || server.is_empty() || nickname.is_empty() {
        return Ok(());
    }

    let port: u16 = form.port.trim().parse().unwrap_or(if form.use_tls {
        6697
    } else {
        6667
    });

    let channels_list: Vec<String> = form
        .channels
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|ch| {
            if ch.starts_with('#') || ch.starts_with('&') {
                format!("\"{ch}\"")
            } else {
                format!("\"#{ch}\"")
            }
        })
        .collect();

    let path = Config::path();
    let mut content = std::fs::read_to_string(&path).unwrap_or_default();

    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }

    content.push_str(&format!(
        "\n[servers.{name}]\nnickname = \"{nickname}\"\nserver = \"{server}\"\nport = {port}\nuse_tls = {}\nautoconnect = {}\n",
        form.use_tls, form.autoconnect
    ));

    if form.websocket {
        content.push_str("use_websocket = true\n");
    }
    if let Ok(d) = form.delay.trim().parse::<u64>()
        && d > 0
    {
        content.push_str(&format!("reconnect_delay = {d}\n"));
    }
    if !channels_list.is_empty() {
        content
            .push_str(&format!("channels = [{}]\n", channels_list.join(", ")));
    }
    if !form.post_command.trim().is_empty() {
        content.push_str(&format!(
            "on_connect = [\"{}\"]\n",
            form.post_command.trim()
        ));
    }
    if !form.sasl_user.trim().is_empty() && !form.sasl_pass.trim().is_empty() {
        content.push_str(&format!(
            "\n[servers.{name}.sasl.plain]\nusername = \"{}\"\npassword = \"{}\"\n",
            form.sasl_user.trim(),
            form.sasl_pass.trim()
        ));
    }

    std::fs::write(path, content)
}
fn remove_server_from_config(name: &str) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    let target_exact = format!("[servers.{name}]");
    let target_prefix = format!("[servers.{name}.");
    let mut out = Vec::new();
    let mut skipping = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if trimmed == target_exact || trimmed.starts_with(&target_prefix) {
                skipping = true;
                continue;
            } else {
                skipping = false;
            }
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut updated = out.join("\n");
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    std::fs::write(path, updated)
}

fn set_scale_factor_in_config(factor: f32) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    let first_section = lines
        .iter()
        .position(|line| line.trim().starts_with('['))
        .unwrap_or(lines.len());

    let value_str = format!("scale_factor = {factor:.2}");
    let mut found = false;
    let mut i = 0;

    while i < first_section {
        let trimmed = lines[i].trim_start();
        let uncommented = trimmed.trim_start_matches('#').trim_start();
        if uncommented.starts_with("scale_factor")
            && uncommented[12..].trim_start().starts_with('=')
        {
            if !found {
                lines[i] = value_str.clone();
                found = true;
                i += 1;
            } else {
                lines.remove(i);
            }
        } else {
            i += 1;
        }
    }

    if !found {
        lines.insert(0, value_str);
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

pub fn is_preview_enabled_in_config() -> bool {
    let path = Config::path();
    let Ok(content) = std::fs::read_to_string(path) else {
        return true;
    };
    let mut in_preview = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_preview = trimmed == "[preview]";
            continue;
        }
        if in_preview
            && let Some(rest) = trimmed.strip_prefix("enabled")
            && let Some(val) = rest.trim_start().strip_prefix('=')
        {
            return val.trim() != "false";
        }
    }
    true
}

fn set_preview_enabled_in_config(enabled: bool) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    let section_header = "[preview]";

    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == section_header)
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("enabled")
                && uncommented[7..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("enabled = {enabled}");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("enabled = {enabled}"));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push(section_header.to_string());
        lines.push(format!("enabled = {enabled}"));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_tiling_actions_in_config(tiling: bool) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mode = if tiling { "new-pane" } else { "replace-pane" };

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    let upsert_section = |lines: &mut Vec<String>,
                          header: &str,
                          keys: &[&str]| {
        if let Some(sec_idx) =
            lines.iter().position(|line| line.trim() == header)
        {
            let mut next_sec_idx = lines
                .iter()
                .enumerate()
                .skip(sec_idx + 1)
                .find(|(_, line)| line.trim().starts_with('['))
                .map(|(i, _)| i)
                .unwrap_or(lines.len());

            let mut seen = vec![false; keys.len()];
            let mut i = sec_idx + 1;
            while i < next_sec_idx {
                let trimmed = lines[i].trim_start();
                let uncommented = trimmed.trim_start_matches('#').trim_start();
                let matched = keys.iter().position(|k| {
                    uncommented.starts_with(k)
                        && uncommented[k.len()..].trim_start().starts_with('=')
                });
                if let Some(idx) = matched {
                    if !seen[idx] {
                        lines[i] = format!("{} = \"{mode}\"", keys[idx]);
                        seen[idx] = true;
                        i += 1;
                    } else {
                        lines.remove(i);
                        next_sec_idx -= 1;
                    }
                } else {
                    i += 1;
                }
            }

            let mut insert_pos = sec_idx + 1;
            for (idx, k) in keys.iter().enumerate() {
                if !seen[idx] {
                    lines.insert(insert_pos, format!("{k} = \"{mode}\""));
                    insert_pos += 1;
                }
            }
        } else {
            if !lines.is_empty() && !lines.last().unwrap().is_empty() {
                lines.push(String::new());
            }
            lines.push(header.to_string());
            for k in keys {
                lines.push(format!("{k} = \"{mode}\""));
            }
        }
    };

    upsert_section(
        &mut lines,
        "[actions.buffer]",
        &[
            "click_channel_name",
            "click_highlight",
            "click_channel_discovery",
            "click_nickname",
            "join_channel",
            "local",
            "message_channel",
            "message_user",
        ],
    );

    upsert_section(
        &mut lines,
        "[actions.sidebar]",
        &["buffer", "channel", "query", "internal", "server"],
    );

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_font_size_in_config(size: u8) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    if let Some(sec_idx) = lines.iter().position(|line| line.trim() == "[font]")
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with("size")
                && uncommented[4..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("size = {size}");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("size = {size}"));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push("[font]".to_string());
        lines.push(format!("size = {size}"));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn upsert_toml_key_in_section(
    section_header: &str,
    key: &str,
    value: &str,
) -> std::io::Result<()> {
    let path = Config::path();
    let content = std::fs::read_to_string(&path).unwrap_or_default();

    let mut lines: Vec<String> =
        content.lines().map(ToString::to_string).collect();

    if let Some(sec_idx) =
        lines.iter().position(|line| line.trim() == section_header)
    {
        let mut next_sec_idx = lines
            .iter()
            .enumerate()
            .skip(sec_idx + 1)
            .find(|(_, line)| line.trim().starts_with('['))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());

        let mut found = false;
        let mut i = sec_idx + 1;
        while i < next_sec_idx {
            let trimmed = lines[i].trim_start();
            let uncommented = trimmed.trim_start_matches('#').trim_start();
            if uncommented.starts_with(key)
                && uncommented[key.len()..].trim_start().starts_with('=')
            {
                if !found {
                    lines[i] = format!("{key} = {value}");
                    found = true;
                    i += 1;
                } else {
                    lines.remove(i);
                    next_sec_idx -= 1;
                }
            } else {
                i += 1;
            }
        }

        if !found {
            lines.insert(sec_idx + 1, format!("{key} = {value}"));
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().is_empty() {
            lines.push(String::new());
        }
        lines.push(section_header.to_string());
        lines.push(format!("{key} = {value}"));
    }

    let mut updated = lines.join("\n");
    if content.ends_with('\n') || !updated.ends_with('\n') {
        updated.push('\n');
    }

    std::fs::write(path, updated)
}

fn set_topic_banner_enabled_in_config(enabled: bool) -> std::io::Result<()> {
    upsert_toml_key_in_section(
        "[buffer.channel.topic_banner]",
        "enabled",
        &enabled.to_string(),
    )
}

fn set_input_nickname_enabled_in_config(enabled: bool) -> std::io::Result<()> {
    upsert_toml_key_in_section(
        "[buffer.text_input.nickname]",
        "enabled",
        &enabled.to_string(),
    )
}

fn set_typing_show_in_config(show: bool) -> std::io::Result<()> {
    upsert_toml_key_in_section("[buffer.typing]", "show", &show.to_string())
}

fn set_nickname_badges_in_config(enabled: bool) -> std::io::Result<()> {
    upsert_toml_key_in_section(
        "[buffer.nickname]",
        "show_bot_icon",
        &enabled.to_string(),
    )?;
    upsert_toml_key_in_section(
        "[buffer.nickname]",
        "show_access_levels",
        &enabled.to_string(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificacionesMode {
    On,
    Off,
    Pv,
}

impl NotificacionesMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Off => "Off",
            Self::Pv => "Pv",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::Pv,
            Self::Pv => Self::On,
        }
    }
}

pub fn load_notificaciones_mode() -> NotificacionesMode {
    let path = mode_data_file("notificaciones_mode.txt");
    match std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "0" | "off" => NotificacionesMode::Off,
        "pv" | "2" => NotificacionesMode::Pv,
        _ => NotificacionesMode::On,
    }
}

fn save_notificaciones_mode(mode: NotificacionesMode) {
    let path = mode_data_file("notificaciones_mode.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let code = match mode {
        NotificacionesMode::On => "1",
        NotificacionesMode::Off => "0",
        NotificacionesMode::Pv => "pv",
    };
    let _ = std::fs::write(path, code);
}

pub fn notificaciones_enabled() -> bool {
    load_notificaciones_mode() == NotificacionesMode::On
}

pub fn is_server_messages_enabled_in_config() -> bool {
    let path = Config::path();
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    let sections = [
        "[buffer.server_messages.join]",
        "[buffer.server_messages.part]",
        "[buffer.server_messages.quit]",
        "[buffer.server_messages.kick]",
        "[buffer.server_messages.change_host]",
        "[buffer.server_messages.change_mode]",
        "[buffer.server_messages.change_nick]",
        "[buffer.server_messages.wallops]",
    ];

    let mut in_target = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_target = sections.contains(&trimmed);
            continue;
        }
        if in_target
            && let Some(rest) = trimmed.strip_prefix("enabled")
            && let Some(val) = rest.trim_start().strip_prefix('=')
            && val.trim() == "true"
        {
            return true;
        }
    }
    false
}

fn set_server_messages_enabled_in_config(enabled: bool) -> std::io::Result<()> {
    let sections = [
        "[buffer.server_messages.join]",
        "[buffer.server_messages.part]",
        "[buffer.server_messages.quit]",
        "[buffer.server_messages.kick]",
        "[buffer.server_messages.change_host]",
        "[buffer.server_messages.change_mode]",
        "[buffer.server_messages.change_nick]",
        "[buffer.server_messages.wallops]",
    ];

    for section in sections {
        upsert_toml_key_in_section(section, "enabled", &enabled.to_string())?;
    }
    Ok(())
}
