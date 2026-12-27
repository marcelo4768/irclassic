use std::borrow::Cow;
use std::time::Duration;

use data::buffer::{BuffersContext, RightAlignmentWidths};
use data::command::Irc;
use data::config::actions::{ImageClickAction, NicknameClickAction};
use data::config::buffer::{
    CondensationIcon, HideConsecutiveEnabled, ScrollPosition,
};
use data::dashboard::BufferAction;
use data::history::{self, model, storage};
use data::isupport::ChathistoryState;
use data::message::{self, Limit, Searchable, Temporal};
use data::preview::{self, Previews};
use data::rate_limit::TokenPriority;
use data::reaction::Reaction;
use data::server::Server;
use data::target::{self, Target};
use data::{Config, Image, Preview, client, metadata, reaction};
use hashbrown::{HashMap, HashSet};
use iced::widget::{
    self, Scrollable, column, container, row, rule, scrollable, sensor, space,
    text,
};
use iced::{Length, Size, Task, padding};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use tokio::time;

use self::correct_viewport::correct_viewport;
use self::keyed::keyed;
use super::message_focus::{
    FocusDirection, FocusMenu, FocusedComponent, FocusedMessage, focus_outline,
};
use super::{context_menu, input_view};
use crate::widget::user_display::UserDisplay;
use crate::widget::{Element, decorate, notify_visibility};
use crate::{Theme, buffer, font, icon, theme};

const SCROLL_TO_TIMEOUT: Duration = Duration::from_millis(300);
/// Pages of off-screen messages to keep rendered above and below the viewport
const BUFFER_PAGES: usize = 3;

/// Trunca un mensaje a las primeras `max_lines` líneas visuales (ancho `max_text_width`),
/// recortando la última línea por palabras si es necesario.
pub fn truncate_message_lines(
    text: &str,
    max_lines: usize,
    max_text_width: f32,
    font_config: &data::config::Font,
) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut used: usize = 0;

    for part in text.split('\n') {
        let part = part.trim_end();
        let w = font::width_from_str(part, font_config);
        let lines = ((w / max_text_width).ceil() as usize).max(1);

        if used + lines <= max_lines {
            out.push(part.to_string());
            used += lines;
            if used >= max_lines {
                break;
            }
            continue;
        }

        let remaining = max_lines.saturating_sub(used).max(1);
        let budget = (max_text_width * remaining as f32 - 12.0).max(20.0);
        let approx_chars = ((budget / w.max(1.0)) * part.chars().count() as f32).floor() as usize;
        let cut_byte = part
            .char_indices()
            .nth(approx_chars)
            .map(|(i, _)| i)
            .unwrap_or(part.len());
        let mut piece = part[..cut_byte].trim_end();
        if let Some(pos) = piece.rfind(char::is_whitespace) {
            if piece.len() - pos - 1 <= 12 {
                piece = &piece[..pos];
            }
        }
        let mut piece = piece.to_string();
        if cut_byte < part.len() {
            piece.push('…');
        }
        out.push(piece);
        break;
    }

    out.join("\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAnchor {
    #[default]
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollToPosition {
    #[default]
    Top,
    Bottom,
}

const HIGHLIGHT_HOLD_MS: u64 = 2000;
const HIGHLIGHT_ALPHA_START: f32 = 1.0;
const HOVER_HIGHLIGHT_ALPHA: f32 = 0.4;
const HIGHLIGHT_ALPHA_TICK_MS: u64 = 20;
const HIGHLIGHT_ALPHA_STEP: f32 =
    HIGHLIGHT_ALPHA_START / (400.0 / HIGHLIGHT_ALPHA_TICK_MS as f32);

#[derive(Debug, Clone)]
pub enum Message {
    Scrolled {
        limit: Limit,
        visible_message_range: VisibleMessageRange,
        has_more_older_messages: bool,
        has_more_newer_messages: bool,
        status: Status,
        scroll: scrollable::Scroll,
    },
    ContextMenu(context_menu::Message),
    Translated(history::Id, String),
    AutoTranslated(history::Id, Option<String>),
    Link(message::Link),
    ImagePreview(Image),
    AnimatePreview(crate::widget::animated_image::hover::Request),
    ScrollTo(keyed::Hit),
    ScrollToMissed(keyed::Key),
    ScrollToTop,
    RequestOlderChathistory,
    EnteringViewport(history::Id, Vec<url::Url>),
    ExitingViewport(history::Id),
    ReplyPreviewHovered(history::Id, history::Id, Vec<url::Url>),
    ReplyPreviewUnhovered(history::Id),
    EnteredViewport(history::Id),
    ExitedViewport(history::Id),
    PreviewHovered(history::Id, usize),
    PreviewUnhovered(history::Id, usize),
    HidePreview(history::Id, message::Time, url::Url),
    MarkAsRead,
    ContentResized(Size),
    PendingScrollTo,
    FadeHighlight(keyed::Key, u64),
    HeightsCollected(Vec<(keyed::Row, f32)>),
    AnchorChanged(Option<keyed::Anchor>),
    OpenBubbleEmojiPicker {
        history_id: history::Id,
        msgid: Option<message::Id>,
        slot: Option<usize>,
    },
    ToggleBubbleExpand(history::Id),
    Reacted {
        msgid: message::Id,
        text: Cow<'static, str>,
    },
    Unreacted {
        msgid: message::Id,
        text: Cow<'static, str>,
    },
    NavigateFocus(FocusDirection, bool),
    #[allow(clippy::enum_variant_names)]
    ActivateFocusedMessage,
    OpenFocusMenu,
    FocusMenuSelect(usize),
    FocusMenuActivate(context_menu::Message),
    FocusMenuClose,
    ExitFocus,
    ToggleUserList,
}

impl From<context_menu::Message> for Message {
    fn from(message: context_menu::Message) -> Self {
        Message::ContextMenu(message)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VisibleMessageRange {
    pub start_history_id: Option<history::Id>,
    pub end_history_id: Option<history::Id>,
}

#[derive(Debug, Clone)]
pub enum Event {
    ContextMenu(context_menu::Event),
    OpenBuffer(Server, Target, BufferAction),
    GoToMessage(buffer::Upstream, message::MessageLink, BufferAction),
    RequestOlderChathistory,
    PreviewChanged,
    HidePreview(history::Kind, history::Id, message::Time, url::Url),
    MarkAsRead,
    OpenUrl(String),
    ImagePreview(Image),
    ExpandMessage(message::Time, history::Id),
    ContractMessage(message::Time, history::Id),
    ExitFocus(Option<context_menu::Event>),
    FocusAction(input_view::FocusAction),
    FocusContextAction(context_menu::Message),
    ToggleUserList,
    OpenEmojiReactionPicker,
}

pub trait LayoutMessage<'a> {
    fn format(
        &self,
        message: &'a data::MessageDisplay,
        right_alignment_widths: Option<RightAlignmentWidths>,
        hide_timestamp: bool,
        hide_nickname: bool,
        visible_for_source: Option<
            &impl Fn(&Preview, &message::Source) -> bool,
        >,
        visible_url_messages: &HashMap<history::Id, Vec<url::Url>>,
        hovered_preview: Option<(history::Id, usize)>,
        hovered_reply: Option<history::Id>,
        channels_context: &'a dyn context_menu::ChannelsContext,
        focused_component: Option<&FocusedComponent>,
        focus_menu: Option<&'a FocusMenu>,
        translated_text: Option<&'a str>,
    ) -> Option<Element<'a, Message>> {
        self.format_with_truncation(
            message,
            right_alignment_widths,
            hide_timestamp,
            hide_nickname,
            visible_for_source,
            visible_url_messages,
            hovered_preview,
            hovered_reply,
            channels_context,
            focused_component,
            focus_menu,
            translated_text,
            None,
        )
    }

    fn format_with_truncation(
        &self,
        message: &'a data::MessageDisplay,
        right_alignment_widths: Option<RightAlignmentWidths>,
        hide_timestamp: bool,
        hide_nickname: bool,
        visible_for_source: Option<
            &impl Fn(&Preview, &message::Source) -> bool,
        >,
        visible_url_messages: &HashMap<history::Id, Vec<url::Url>>,
        hovered_preview: Option<(history::Id, usize)>,
        hovered_reply: Option<history::Id>,
        channels_context: &'a dyn context_menu::ChannelsContext,
        focused_component: Option<&FocusedComponent>,
        focus_menu: Option<&'a FocusMenu>,
        translated_text: Option<&'a str>,
        truncate_body_lines: Option<usize>,
    ) -> Option<Element<'a, Message>>;
}

impl<'a, T> LayoutMessage<'a> for T
where
    T: Fn(
        &'a data::MessageDisplay,
        Option<RightAlignmentWidths>,
        bool,
        bool,
    ) -> Option<Element<'a, Message>>,
{
    fn format_with_truncation(
        &self,
        message: &'a data::MessageDisplay,
        right_alignment_widths: Option<RightAlignmentWidths>,
        hide_timestamp: bool,
        hide_nickname: bool,
        _visible_for_source: Option<
            &impl Fn(&Preview, &message::Source) -> bool,
        >,
        _visible_url_messages: &HashMap<history::Id, Vec<url::Url>>,
        _hovered_preview: Option<(history::Id, usize)>,
        _hovered_reply: Option<history::Id>,
        _channels_context: &'a dyn context_menu::ChannelsContext,
        _focused_component: Option<&FocusedComponent>,
        _focus_menu: Option<&'a FocusMenu>,
        _translated_text: Option<&'a str>,
        _truncate_body_lines: Option<usize>,
    ) -> Option<Element<'a, Message>> {
        self(
            message,
            right_alignment_widths,
            hide_timestamp,
            hide_nickname,
        )
    }
}
/// Check if a message has a visible image preview
fn has_visible_preview(
    message: &data::MessageDisplay,
    state: &State,
    previews: Option<Previews>,
    visible_for_source: &Option<impl Fn(&Preview, &message::Source) -> bool>,
) -> bool {
    let message = &message.inner;

    if let message::Content::Fragments(fragments) = &message.content
        && let Some(previews) = previews
        && let Some(visible_urls) =
            state.visible_url_messages.get(&message.history_id)
    {
        return fragments.iter().filter_map(message::Fragment::url).any(
            |url| {
                // Check if URL is hidden by user
                if message.hidden_urls.contains(url) {
                    return false;
                }

                // Check if URL is in visible URLs list
                if !visible_urls.contains(url) {
                    return false;
                }

                // Check if preview is loaded and visible for source
                if let Some(preview::State::Loaded(preview)) = previews.get(url)
                {
                    let is_visible_for_source =
                        if let Some(visible_for_source) = visible_for_source {
                            visible_for_source(preview, &message.source)
                        } else {
                            true
                        };

                    return is_visible_for_source;
                }

                false
            },
        );
    }
    false
}

fn is_consecutive_user_message(
    message: &data::MessageDisplay,
    prev_message: Option<&data::MessageDisplay>,
    duration: Option<SignedDuration>,
    config: &Config,
) -> bool {
    let message = &message.inner;
    let prev_message = prev_message.map(|prev_message| &prev_message.inner);

    matches!(message.source, message::Source::User(_))
        && prev_message.is_some_and(|prev_message| {
            if duration.is_none_or(|duration| {
                message.time.utc.duration_since(prev_message.time.utc)
                    < duration
            }) && message.is_rerouted() == prev_message.is_rerouted()
                && let message::Source::User(user) = &message.source
                && let message::Source::User(prev_user) = &prev_message.source
            {
                user.has_matching_display(
                    prev_user,
                    config.buffer.nickname.show_access_levels,
                    config.buffer.nickname.show_bot_icon,
                )
            } else {
                false
            }
        })
}

fn is_duplicate_consecutive_message(
    message: &data::MessageDisplay,
    prev_message: Option<&data::MessageDisplay>,
) -> bool {
    let Some(prev) = prev_message else {
        return false;
    };

    let msg = &message.inner;
    let prev_msg = &prev.inner;

    let time_diff = msg.time.utc.duration_since(prev_msg.time.utc).abs();
    if time_diff > SignedDuration::from_secs(120) {
        return false;
    }

    let msg_text = msg.text();
    let prev_text = prev_msg.text();
    let norm1: Vec<&str> = msg_text.split_whitespace().collect();
    let norm2: Vec<&str> = prev_text.split_whitespace().collect();
    if norm1.is_empty() || norm1 != norm2 {
        return false;
    }

    match (&msg.source, &prev_msg.source) {
        (message::Source::User(u1), message::Source::User(u2)) => {
            u1.nickname() == u2.nickname()
        }
        (
            message::Source::Action(Some(u1)),
            message::Source::Action(Some(u2)),
        ) => u1.nickname() == u2.nickname(),
        (message::Source::Action(_), message::Source::Action(_)) => {
            norm1.first().is_some() && norm1.first() == norm2.first()
        }
        _ => false,
    }
}

pub fn view<'a>(
    state: &'a State,
    focused_message: &'a Option<FocusedMessage>,
    kind_ref: history::KindRef<'a>,
    models: &'a model::Manager,
    previews: Option<Previews<'a>>,
    visible_for_source: Option<impl Fn(&Preview, &message::Source) -> bool>,
    _chathistory_state: Option<ChathistoryState>,
    reserved_bottom_padding: f32,
    right_panel_hidden: bool,
    config: &'a Config,
    _theme: &'a Theme,
    formatter: impl LayoutMessage<'a> + 'a,
    registry: &'a dyn metadata::Registry,
    channels_context: &'a dyn context_menu::ChannelsContext,
) -> Element<'a, Message> {
    let terminal = crate::screen::dashboard::terminal_skin_enabled();
    let line_skin = crate::screen::dashboard::line_skin_enabled();
    let _divider_font_size =
        config.font.size.map_or(theme::TEXT_SIZE, f32::from) - 1.0;

    let search_limit = state
        .chat_search_query
        .as_ref()
        .map(|_| Limit::Bottom(3000));
    let effective_limit = search_limit.as_ref().unwrap_or(&state.limit);

    let Some(model::View {
        mut old_messages,
        mut new_messages,
        has_more_older_messages,
        has_more_newer_messages,
        cleared: _,
        migrating,
        ..
    }) = models.view(kind_ref, effective_limit, config)
    else {
        return column![].into();
    };

    const MAX_HISTORY_LINES: usize = 3000;
    let total_raw = old_messages.len() + new_messages.len();
    if total_raw > MAX_HISTORY_LINES {
        let mut excess = total_raw - MAX_HISTORY_LINES;
        let drop_old = excess.min(old_messages.len());
        old_messages.drain(..drop_old);
        excess -= drop_old;
        if excess > 0 {
            let drop_new = excess.min(new_messages.len());
            new_messages.drain(..drop_new);
        }
    }

    if let Some(raw_q) = state.chat_search_query.as_deref() {
        let q = raw_q.trim().to_ascii_lowercase();
        let matches_search = |msg: &&data::MessageDisplay| -> bool {
            if q.is_empty() {
                return true;
            }
            let sender_match = match &msg.inner.source {
                message::Source::User(user) => {
                    user.nickname().as_str().to_ascii_lowercase().contains(&q)
                }
                message::Source::Action(Some(user)) => {
                    user.nickname().as_str().to_ascii_lowercase().contains(&q)
                }
                _ => false,
            };
            sender_match || msg.inner.text().to_ascii_lowercase().contains(&q)
        };
        old_messages.retain(matches_search);
        new_messages.retain(matches_search);
    }

    if migrating {
        return container(text("Migrating, please wait."))
            .center(Length::Fill)
            .into();
    }

    let top_row: Option<Element<Message>> = None;

    let count = old_messages.len() + new_messages.len();

    let start_index = old_messages
        .iter()
        .chain(&new_messages)
        .position(|message| {
            state.visible_messages.contains(message.history_id())
        })
        .unwrap_or(count);

    let end_index = old_messages
        .iter()
        .chain(&new_messages)
        .skip(start_index)
        .position(|message| {
            !state.visible_messages.contains(message.history_id())
        })
        .map_or(count, |from_start_index| start_index + from_start_index - 1);

    let visible_message_range = VisibleMessageRange {
        start_history_id: old_messages
            .iter()
            .chain(&new_messages)
            .nth(start_index)
            .map(|message| *message.history_id()),
        end_history_id: old_messages
            .iter()
            .chain(&new_messages)
            .nth(end_index)
            .map(|message| *message.history_id()),
    };

    let status = state.status;
    let limit = state.limit;

    let line_spacing = config.buffer.line_spacing;

    // Only create widgets for messages near the viewport, use height
    // spacers for the rest so we don't lay out thousands of children.
    let row_height =
        theme::resolve_line_height(&config.font) + line_spacing as f32;
    let total = old_messages.len() + new_messages.len();
    let visible = (state.pane_size.height / row_height).ceil() as usize;
    let buffer = visible * BUFFER_PAGES;
    let render_budget = visible + 2 * buffer;

    let msg_height = |msg: &&data::MessageDisplay| -> f32 {
        state
            .height_cache
            .get(&keyed::Key::Message(*msg.history_id()))
            .filter(|(revision, _)| *revision == keyed::Row::revision(msg))
            .map_or(row_height, |(_, h)| h + line_spacing as f32)
    };
    let div_height = state
        .height_cache
        .get(&keyed::Key::Divider)
        .map_or(0.0, |(_, height)| *height);

    let index_of = |key: keyed::Key| match key {
        keyed::Key::Divider => Some(old_messages.len()),
        keyed::Key::Message(history_id) => old_messages
            .iter()
            .chain(&new_messages)
            .position(|message| *message.history_id() == history_id),
        keyed::Key::Preview(..) => None,
    };

    let render_window = |index: usize| {
        (
            index.saturating_sub(buffer),
            (index + visible + buffer).min(total),
        )
    };

    let (render_start, render_end) = if total <= render_budget {
        (0, total)
    } else {
        let anchor_index = state
            .anchor
            .filter(|_| matches!(state.status, Status::Unlocked))
            .and_then(|anchor| match (anchor.key, anchor.time) {
                (keyed::Key::Message(id), Some(time)) => models
                    .resolve_anchor(kind_ref, &id, &time, &config.buffer)
                    .map(keyed::Key::Message),
                (key, _) => Some(key),
            })
            .and_then(index_of);

        let first_visible =
            anchor_index.unwrap_or_else(|| match state.status {
                Status::Bottom => {
                    let offset = state.last_scroll_offset;
                    let mut acc = 0.0_f32;
                    let mut from_bottom = 0;
                    for m in old_messages.iter().chain(&new_messages).rev() {
                        if from_bottom == new_messages.len() {
                            acc += div_height;
                            if acc > offset {
                                break;
                            }
                        }

                        acc += msg_height(m);
                        if acc > offset {
                            break;
                        }
                        from_bottom += 1;
                    }
                    total.saturating_sub(from_bottom + visible)
                }
                Status::Unlocked => {
                    let offset = state.last_scroll_offset;
                    let mut acc = 0.0_f32;
                    let mut idx = 0;
                    for m in old_messages.iter().chain(&new_messages) {
                        if idx == old_messages.len() {
                            acc += div_height;
                            if acc > offset {
                                break;
                            }
                        }

                        acc += msg_height(m);
                        if acc > offset {
                            break;
                        }
                        idx += 1;
                    }
                    idx
                }
            });

        let (start, end) = render_window(first_visible);

        match state
            .scroll_to
            .as_ref()
            .and_then(|scroll_to| index_of(scroll_to.key))
        {
            Some(target) => {
                let (target_start, target_end) = render_window(target);
                (start.min(target_start), end.max(target_end))
            }
            None => (start, end),
        }
    };

    let old_start = render_start.min(old_messages.len());
    let old_end = render_end.min(old_messages.len());
    let new_start = render_start
        .saturating_sub(old_messages.len())
        .min(new_messages.len());
    let new_end = render_end
        .saturating_sub(old_messages.len())
        .min(new_messages.len());

    let alignment_messages = || {
        old_messages[old_start..old_end]
            .iter()
            .chain(&new_messages[new_start..new_end])
    };

    let right_alignment_widths =
        (config.buffer.nickname.alignment.is_right() || terminal).then_some({
            let max_prefixes_width = alignment_messages()
                .filter_map(|message| prefixes_width(message, config))
                .fold(0.0, f32::max);

            let max_timestamp_width = alignment_messages()
                .filter_map(|message| timestamp_width(message, config))
                .fold(0.0, f32::max);

            let max_nick_width = alignment_messages()
                .filter_map(|message| match &message.inner.source {
                    message::Source::User(user) => {
                        let user_display = UserDisplay::new(
                            user,
                            config.buffer.nickname.show_access_levels,
                            config.buffer.nickname.show_bot_icon,
                            message.inner.is_rerouted(),
                            registry,
                            &config.display.nickname,
                            config.buffer.nickname.truncate,
                            config.display.truncation_character,
                            Some(&config.buffer.nickname.brackets),
                            true,
                        );

                        Some(user_display.width(config) + 1.0)
                    }
                    _ => None,
                })
                .fold(0.0, f32::max);

            let range_end_timestamp_width = if config
                .buffer
                .server_messages
                .condense
                .any()
                && config
                    .buffer
                    .server_messages
                    .condense
                    .timestamp
                    .show_range()
            {
                alignment_messages()
                    .filter_map(|message| {
                        if let message::Source::Internal(
                            message::source::Internal::Condensed(end_timestamp),
                        ) = &message.inner.source
                            && message.time().utc != *end_timestamp
                        {
                            config
                                .buffer
                                .format_range_end_timestamp(end_timestamp)
                                .map(|(dash, end_timestamp)| {
                                    let condensation_icon = !matches!(
                                        config
                                            .buffer
                                            .server_messages
                                            .condense
                                            .icon,
                                        CondensationIcon::None
                                    );

                                    let range_end_timestamp_width =
                                        font::width_from_str(
                                            &(if condensation_icon {
                                                format!(
                                                    "{dash}{end_timestamp} "
                                                )
                                            } else {
                                                format!("{dash}{end_timestamp}")
                                            }),
                                            &config.font,
                                        );

                                    range_end_timestamp_width
                                        + if condensation_icon {
                                            font::width_of_message_marker(
                                                &config.font,
                                            )
                                        } else {
                                            0.0
                                        }
                                        + 1.0
                                })
                        } else {
                            None
                        }
                    })
                    .fold(0.0, f32::max)
            } else {
                0.0
            };

            let message_marker_width =
                font::width_of_message_marker(&config.font) + 1.0;

            let max_middle_width = max_nick_width
                .max(range_end_timestamp_width)
                .max(message_marker_width);

            RightAlignmentWidths {
                prefixes: max_prefixes_width,
                timestamp: max_timestamp_width,
                middle: max_middle_width,
            }
        });

    let buttons_zone_width = if right_panel_hidden {
        config
            .buffer
            .channel
            .nicklist
            .width
            .unwrap_or(super::right_panel::PANEL_WIDTH)
            .max(super::right_panel::PANEL_WIDTH)
    } else {
        0.0
    };

    let message_rows = |last_date: Option<Date>,
                        messages: &[&'a data::MessageDisplay],
                        is_first_segment: bool| {
        // 1. Formateamos cada mensaje visible individualmente detectando consecutivos
        let formatted_items: Vec<(
            &'a data::MessageDisplay,
            bool,
            bool,
            bool,
            Option<&'a FocusedComponent>,
            Option<&'a FocusMenu>,
            Element<'a, Message>,
        )> = messages
            .iter()
            .copied()
            .filter(|message| {
                if state.hidden_messages.contains(message.history_id()) {
                    return false;
                }
                if matches!(kind_ref, history::KindRef::Channel(..))
                    && crate::screen::dashboard::load_notificaciones_mode()
                        != crate::screen::dashboard::NotificacionesMode::On
                    && !matches!(
                        message.inner.source,
                        message::Source::User(_)
                            | message::Source::Action(Some(_))
                    )
                {
                    return false;
                }
                true
            })
            .scan(
                Option::<&data::MessageDisplay>::None,
                |prev_message, message| {
                    if is_duplicate_consecutive_message(message, *prev_message)
                    {
                        return Some(None);
                    }
                    let is_consecutive = message.inner.reply_to.is_none()
                        && is_consecutive_user_message(
                            message,
                            *prev_message,
                            None,
                            config,
                        );

                    let hide_timestamp = is_consecutive
                        || if let HideConsecutiveEnabled::Enabled(duration) =
                            config.buffer.timestamp.hide_consecutive.enabled
                        {
                            message.inner.reply_to.is_none()
                                && is_consecutive_user_message(
                                    message,
                                    *prev_message,
                                    duration,
                                    config,
                                )
                        } else {
                            false
                        };

                    let hide_nickname = is_consecutive
                        || if let HideConsecutiveEnabled::Enabled(duration) =
                            config.buffer.nickname.hide_consecutive.enabled
                        {
                            !config.buffer.nickname.alignment.is_top()
                                && message.inner.reply_to.is_none()
                                && is_consecutive_user_message(
                                    message,
                                    *prev_message,
                                    duration,
                                    config,
                                )
                                && !(config
                                    .buffer
                                    .nickname
                                    .hide_consecutive
                                    .show_after_previews
                                    && prev_message.is_some_and(|prev_msg| {
                                        has_visible_preview(
                                            prev_msg,
                                            state,
                                            previews,
                                            &visible_for_source,
                                        )
                                    }))
                        } else {
                            false
                        };

                    *prev_message = Some(message);

                    let (focused_component, focus_menu) =
                        if let Some(focused_message) = focused_message.as_ref()
                            && focused_message.is_match(message)
                        {
                            (
                                focused_message.focused_component(),
                                focused_message.menu(),
                            )
                        } else {
                            (None, None)
                        };

                    Some(
                        formatter
                            .format(
                                message,
                                right_alignment_widths,
                                hide_timestamp,
                                hide_nickname,
                                visible_for_source.as_ref(),
                                &state.visible_url_messages,
                                state.hovered_preview,
                                state.hover_highlighted_message,
                                channels_context,
                                focused_component,
                                focus_menu,
                                state
                                    .translations
                                    .get(message.history_id())
                                    .map(String::as_str),
                            )
                            .map(|element| {
                                (
                                    message,
                                    is_consecutive,
                                    hide_timestamp,
                                    hide_nickname,
                                    focused_component,
                                    focus_menu,
                                    element,
                                )
                            }),
                    )
                },
            )
            .flatten()
            .collect();

        // 2. En modo Top (solo fuera de Terminal Mode), agrupamos los mensajes consecutivos en una burbuja
        if !terminal && config.buffer.nickname.alignment.is_top() {
            #[derive(Clone, Copy)]
            struct FormatMeta<'m> {
                hide_timestamp: bool,
                hide_nickname: bool,
                focused_component: Option<&'m FocusedComponent>,
                focus_menu: Option<&'m FocusMenu>,
            }
            struct GroupItem<'m> {
                message: &'m data::MessageDisplay,
                msg_lines: usize,
                element: Element<'m, Message>,
                meta: FormatMeta<'m>,
            }

            let mut groups: Vec<(
                &'a data::MessageDisplay,
                &'a data::MessageDisplay,
                usize,
                Vec<GroupItem<'a>>,
            )> = Vec::new();

            let font_px = config
                .font
                .size
                .map_or(theme::TEXT_SIZE, f32::from);
            let max_bubble_width = (state.pane_size.width * 0.78).max(220.0);
            let max_text_width = (max_bubble_width - 28.0).max(120.0);

            for (message, is_consecutive, hide_timestamp, hide_nickname, focused_component, focus_menu, element) in formatted_items {
                let is_user_msg =
                    matches!(message.inner.source, message::Source::User(_));
                let msg_lines = {
                    let mut lines: usize = 0;
                    for part in message.inner.text().split('\n') {
                        let part = part.trim_end();
                        let w = font::width_from_str(part, &config.font);
                        lines += ((w / max_text_width).ceil() as usize).max(1);
                    }
                    lines.max(1)
                };
                let wrapped = {
                    let is_visible =
                        state.visible_messages.contains(message.history_id());
                    let wrapped = if is_visible {
                        notify_visibility(
                            element,
                            0.0,
                            notify_visibility::When::MostlyOutside,
                            *message.history_id(),
                            Message::ExitedViewport(*message.history_id()),
                        )
                    } else {
                        notify_visibility(
                            element,
                            0.0,
                            notify_visibility::When::MostlyContained,
                            *message.history_id(),
                            Message::EnteredViewport(*message.history_id()),
                        )
                    };
                    keyed::message(message, wrapped)
                };

                let item = GroupItem {
                    message,
                    msg_lines,
                    element: wrapped,
                    meta: FormatMeta {
                        hide_timestamp,
                        hide_nickname,
                        focused_component,
                        focus_menu,
                    },
                };

                if is_consecutive
                    && is_user_msg
                    && let Some((_, last_msg, total_msg_lines, last_group)) =
                        groups.last_mut()
                {
                    *last_msg = message;
                    *total_msg_lines += msg_lines;
                    last_group.push(item);
                } else {
                    groups.push((message, message, msg_lines, vec![item]));
                }
            }

            let _ = last_date;

            groups
                .into_iter()
                .enumerate()
                .map(|(idx, (first_msg, last_msg, total_msg_lines, items))| {
                    let is_action_msg = matches!(
                        first_msg.inner.source,
                        message::Source::Action(_)
                    );
                    let is_bubble_msg = matches!(
                        first_msg.inner.source,
                        message::Source::User(_) | message::Source::Action(_)
                    );

                    let content = if is_bubble_msg {
                        let is_ours = first_msg.inner.is_ours();

                        let reactions_feature_on =
                        crate::screen::dashboard::load_feature_flags().1
                            && !terminal;
                    let bubble_id = *first_msg.history_id();
                    let msg_id = last_msg
                        .inner
                        .id
                        .clone()
                        .or_else(|| first_msg.inner.id.clone());

                    // Colapsable solo cuando el total de líneas de mensaje es >= 5
                    // (1 a 4 líneas, individual o agrupado, se muestran completas sin botón).
                    let is_collapsible = is_bubble_msg
                        && !is_action_msg
                        && total_msg_lines >= 5;
                    let is_expanded = state.expanded_bubbles.contains(&bubble_id);

                    let display_items: Vec<Element<'a, Message>> = if !is_expanded && is_collapsible {
                        // Tomar mensajes cuya suma acumulada no supere 4 (garantizando al menos el primero).
                        let mut taken: Vec<GroupItem<'a>> = Vec::new();
                        let mut acc_lines: usize = 0;
                        for item in items.into_iter() {
                            if !taken.is_empty() && acc_lines + item.msg_lines > 4 {
                                break;
                            }
                            acc_lines += item.msg_lines;
                            taken.push(item);
                            if acc_lines >= 4 {
                                break;
                            }
                        }

                        // Si el primer (y único tomado) mensaje supera 4 líneas, truncar su cuerpo a 4 líneas
                        // pero conservando la cabecera (nick/insignias/timestamp) formateada.
                        if taken.len() == 1 && taken[0].msg_lines > 4 {
                            let item = taken.into_iter().next().unwrap();
                            let truncated_el: Element<'a, Message> = formatter
                                .format_with_truncation(
                                    item.message,
                                    right_alignment_widths,
                                    item.meta.hide_timestamp,
                                    item.meta.hide_nickname,
                                    visible_for_source.as_ref(),
                                    &state.visible_url_messages,
                                    state.hovered_preview,
                                    state.hover_highlighted_message,
                                    channels_context,
                                    item.meta.focused_component,
                                    item.meta.focus_menu,
                                    state
                                        .translations
                                        .get(item.message.history_id())
                                        .map(String::as_str),
                                    Some(4),
                                )
                                .unwrap_or(item.element);
                            vec![truncated_el]
                        } else {
                            taken.into_iter().map(|item| item.element).collect()
                        }
                    } else {
                        items.into_iter().map(|item| item.element).collect()
                    };

                    let base_bubble_body: Element<'a, Message> = {
                        let col = iced::widget::Column::with_children(display_items)
                            .spacing(2)
                            .width(Length::Shrink)
                            .height(Length::Shrink)
                            .align_x(if is_ours {
                                iced::Alignment::End
                            } else {
                                iced::Alignment::Start
                            });

                        if !is_action_msg
                            && let Some(ts_str) = config
                                .buffer
                                .format_timestamp(&last_msg.time().utc)
                        {
                            let ts_el = container(
                                crate::widget::selectable_text(ts_str)
                                    .size(font_px * (17.0 / 24.0))
                                    .style(theme::selectable_text::timestamp)
                                    .font_maybe(
                                        theme::font_style::timestamp(_theme).map(font::get),
                                    ),
                            )
                            .width(Length::Shrink);

                            // Anchor timestamp to the full bubble width (not to the first item width),
                            // so own bubbles always keep the time at absolute top-left of the bubble
                            // even when grouped consecutive messages have different widths.
                            // Other users keep timestamp at top-right.
                            let ts_layer = container(ts_el)
                                .width(Length::Fill)
                                .height(Length::Shrink)
                                .align_x(if is_ours {
                                    iced::Alignment::Start
                                } else {
                                    iced::Alignment::End
                                })
                                .align_y(iced::alignment::Vertical::Top);

                            iced::widget::stack![col, ts_layer].into()
                        } else {
                            col.into()
                        }
                    };

                    let bubble_body: Element<'a, Message> = if !is_action_msg
                        && (reactions_feature_on || is_collapsible)
                    {
                        let expand_btn: Option<Element<'a, Message>> = if is_collapsible {
                            let btn_size = (font_px + 6.0).clamp(22.0, 32.0);
                            let icon_el = if is_expanded {
                                icon::chevron_up()
                            } else {
                                icon::chevron_down()
                            }
                            .size((btn_size * 0.5).max(12.0));

                            let btn = iced::widget::button(
                                container(icon_el)
                                    .width(btn_size)
                                    .height(btn_size)
                                    .align_x(iced::Alignment::Center)
                                    .align_y(iced::Alignment::Center),
                            )
                            .width(btn_size)
                            .height(btn_size)
                            .padding(0)
                            .style(move |theme: &Theme, status| {
                                let hovered = matches!(
                                    status,
                                    iced::widget::button::Status::Hovered
                                );
                                iced::widget::button::Style {
                                    background: Some(theme.styles().general.background.into()),
                                    text_color: if hovered {
                                        iced::Color::WHITE
                                    } else {
                                        theme.styles().text.secondary.color
                                    },
                                    border: iced::Border {
                                        radius: (btn_size / 2.0).into(),
                                        width: 1.5,
                                        color: if hovered {
                                            iced::Color::WHITE
                                        } else {
                                            theme.styles().buffer.background_text_input
                                        },
                                    },
                                    ..Default::default()
                                }
                            })
                            .on_press(Message::ToggleBubbleExpand(bubble_id));
                            Some(btn.into())
                        } else {
                            None
                        };

                        let reactions_row: Option<Element<'a, Message>> = if reactions_feature_on {
                            let emojis = state
                                .bubble_emojis
                                .get(&bubble_id)
                                .cloned()
                                .unwrap_or_default();

                            let make_round_btn =
                                |glyph: String,
                                 slot: Option<usize>,
                                 allow_right_add: bool|
                                 -> Element<'a, Message> {
                                    let msgid_left = msg_id.clone();
                                    let msgid_right = msg_id.clone();

                                    let is_plus = glyph == "+";
                                    let max_solo_emoji = config
                                        .font
                                        .only_emojis_size
                                        .map_or(32.0, f32::from);
                                    let glyph_size = if is_plus {
                                        20.0
                                    } else {
                                        24.0_f32.min(max_solo_emoji)
                                    };

                                    let btn = iced::widget::button(
                                        container(
                                            text(glyph)
                                                .line_height(
                                                    iced::widget::text::LineHeight::Relative(1.0),
                                                )
                                                .size(glyph_size)
                                                .font(font::PRIMARY.clone())
                                                .style(theme::text::primary),
                                        )
                                        .width(34)
                                        .height(34)
                                        .align_x(iced::Alignment::Center)
                                        .align_y(iced::Alignment::Center),
                                    )
                                    .width(34)
                                    .height(34)
                                    .padding(0)
                                    .style(move |theme: &Theme, status| {
                                        let hovered = matches!(
                                            status,
                                            iced::widget::button::Status::Hovered
                                        );
                                        let yellow = iced::Color::from_rgb8(
                                            0xa6, 0x8c, 0x44,
                                        );
                                        iced::widget::button::Style {
                                            background: Some(
                                                theme
                                                    .styles()
                                                    .general
                                                    .background
                                                    .into(),
                                            ),
                                            text_color: theme
                                                .styles()
                                                .text
                                                .primary
                                                .color,
                                            border: iced::Border {
                                                radius: 17.0.into(),
                                                width: if hovered {
                                                    1.5
                                                } else {
                                                    0.0
                                                },
                                                color: if hovered {
                                                    yellow
                                                } else {
                                                    iced::Color::TRANSPARENT
                                                },
                                            },
                                            ..Default::default()
                                        }
                                    })
                                    .on_press(Message::OpenBubbleEmojiPicker {
    history_id: bubble_id,
    msgid: msgid_left,
    slot,
});
if allow_right_add {
    iced::widget::mouse_area(btn)
        .on_right_press(Message::OpenBubbleEmojiPicker {
            history_id: bubble_id,
            msgid: msgid_right,
            slot: None,
        })
        .into()
} else {
    btn.into()
}
};
                            let mut btns_row = iced::widget::Row::new()
                                .spacing(4)
                                .align_y(iced::Alignment::Center);
                            if emojis.is_empty() {
                                btns_row = btns_row.push(make_round_btn("+".to_string(), None, false));
                            } else {
                                let can_add_more = emojis.len() < 4;
                                // Los nuevos emojis agregados con clic derecho aparecen hacia la izquierda
                                for (idx, em) in emojis.iter().enumerate().rev() {
                                    btns_row = btns_row.push(make_round_btn(
                                        em.clone(),
                                        Some(idx),
                                        can_add_more,
                                    ));
                                }
                            }
                            Some(Element::<'a, Message>::from(btns_row))
                        } else {
                            None
                        };

                        // Solo reacciones (no colapsable): preservar layout compacto previo.
                        if !is_collapsible {
                            if let Some(btns_row) = reactions_row {
                                iced::widget::column![base_bubble_body, btns_row]
                                    .spacing(4)
                                    .width(Length::Shrink)
                                    .align_x(if is_ours {
                                        iced::Alignment::End
                                    } else {
                                        iced::Alignment::Start
                                    })
                                    .into()
                            } else {
                                base_bubble_body
                            }
                        } else {
                            let bottom_row: Element<'a, Message> = match (expand_btn, reactions_row, is_ours) {
                                (Some(expand), Some(react), false) => {
                                    // Recibidos: botón expand a la izquierda, reacciones a la derecha.
                                    iced::widget::row![expand, react]
                                        .spacing(8)
                                        .align_y(iced::Alignment::Center)
                                        .width(Length::Shrink)
                                        .into()
                                }
                                (Some(expand), Some(react), true) => {
                                    // Propios: reacciones a la izquierda, botón expand a la derecha.
                                    iced::widget::row![react, expand]
                                        .spacing(8)
                                        .align_y(iced::Alignment::Center)
                                        .width(Length::Shrink)
                                        .into()
                                }
                                (Some(expand), None, _) => iced::widget::row![expand]
                                    .width(Length::Shrink)
                                    .into(),
                                (None, Some(react), _) => iced::widget::row![react]
                                    .width(Length::Shrink)
                                    .into(),
                                (None, None, _) => iced::widget::Space::new().width(Length::Shrink).into(),
                            };

                            iced::widget::column![base_bubble_body, bottom_row]
                                .spacing(4)
                                .width(Length::Shrink)
                                .align_x(if is_ours {
                                    iced::Alignment::End
                                } else {
                                    iced::Alignment::Start
                                })
                                .into()
                        }
                    } else {
                        base_bubble_body
                    };
let bubble = container(bubble_body)
    .width(if terminal {
        Length::Fill
    } else {
        Length::Shrink.max(max_bubble_width)
    })
    .padding(if terminal {
        padding::vertical(1).horizontal(0)
    } else {
        padding::vertical(6).horizontal(10)
    })
    .style(move |theme| {
        let mut style = theme::container::buffer_text_input(theme);
        if is_action_msg || terminal {
            style.background = None;
            style.border.width = 0.0;
            style.border.radius = 0.0.into();
        } else if line_skin {
            let bubble_border_color =
                theme.styles().buffer.background_text_input;
            style.background = Some(theme.styles().general.background.into());
            style.border = iced::Border {
                radius: style.border.radius,
                width: 1.5,
                color: bubble_border_color,
            };
        }
        style
    });
                        let protected = container(
                            iced::widget::mouse_area(bubble)
                                .on_press(Message::FocusMenuClose),
                        )
                        .width(Length::Shrink);

                        let font_px = config
                            .font
                            .size
                            .map_or(theme::TEXT_SIZE, f32::from);
                        let est_width =
                            (total_msg_lines as f32 * (font_px * 8.0) + 95.0)
                                .min(max_bubble_width);
                        let overlaps_buttons = right_panel_hidden
                            && (is_ours
                                || is_action_msg
                                || est_width
                                    > (state.pane_size.width
                                        - buttons_zone_width
                                        - 16.0)
                                        .max(0.0));

                   let top_pad = if is_first_segment
                       && idx == 0
                       && overlaps_buttons
                   {
                       48.0
                   } else {
                       8.0
                   };

                        let el = container(protected)
                            .width(Length::Fill)
                            .align_x(if terminal {
                                iced::alignment::Horizontal::Left
                            } else if is_action_msg {
                                iced::alignment::Horizontal::Center
                            } else if is_ours {
                                iced::alignment::Horizontal::Right
                            } else {
                                iced::alignment::Horizontal::Left
                            })
                            .padding(padding::top(if terminal {
                                2.0
                            } else {
                                top_pad
                            }))
                            .into();

                        (el, overlaps_buttons, top_pad)
                    } else {
                        (
                            iced::widget::Column::with_children(
                                items.into_iter().map(|item| item.element),
                            )
                            .into(),
                            false,
                            0.0,
                        )
                    };

                    let (content, overlaps_buttons, top_pad) = content;

                    keyed::message(
                        first_msg,
                        hide_if_clipped_top(content, overlaps_buttons, top_pad),
                    )
                })
                .collect()
        } else {
            // Modo Right / Left: comportamiento original intacto
            formatted_items
                .into_iter()
                .scan(last_date, |last_date, (message, _, _hide_ts, _hide_nick, _focused_component, _focus_menu, element)| {
                    let date = message.time().system_date();
                    *last_date = Some(date);

                    let element = if focused_message.as_ref().is_some_and(
                        |focused_message| {
                            focused_message.is_match(message)
                                && !focused_message.has_focused_component()
                        },
                    ) {
                        focus_outline(
                            container(element).width(Length::Fill).into(),
                        )
                    } else if let Some((
                        keyed::Key::Message(history_id)
                        | keyed::Key::Preview(history_id, _),
                        alpha,
                    )) = state.highlighted
                        && history_id == *message.history_id()
                    {
                        container(element)
                            .width(Length::Fill)
                            .style(move |theme| {
                                theme::container::highlighted(theme, alpha)
                            })
                            .into()
                    } else if state.hover_highlighted_message
                        == Some(*message.history_id())
                    {
                        container(element)
                            .width(Length::Fill)
                            .style(move |theme| {
                                theme::container::highlighted(
                                    theme,
                                    HOVER_HIGHLIGHT_ALPHA,
                                )
                            })
                            .into()
                    } else {
                        element
                    };

                    let element = {
                        let is_visible = state
                            .visible_messages
                            .contains(message.history_id());
                        if is_visible {
                            notify_visibility(
                                element,
                                0.0,
                                notify_visibility::When::MostlyOutside,
                                *message.history_id(),
                                Message::ExitedViewport(*message.history_id()),
                            )
                        } else {
                            notify_visibility(
                                element,
                                0.0,
                                notify_visibility::When::MostlyContained,
                                *message.history_id(),
                                Message::EnteredViewport(*message.history_id()),
                            )
                        }
                    };
                    Some(keyed::message(
                        message,
                        hide_if_clipped_top(
                            element,
                            right_panel_hidden && !terminal,
                            0.0,
                        ),
                    ))
                })
                .collect()
        }
    };

    let old_last_date = old_start
        .checked_sub(1)
        .and_then(|i| old_messages.get(i))
        .map(|m| m.time().system_date());

    let new_last_date = new_start
        .checked_sub(1)
        .and_then(|i| new_messages.get(i))
        .map(|m| m.time().system_date())
        .or_else(|| old_messages.last().map(|m| m.time().system_date()));

    let old_slice = &old_messages[old_start..old_end];
    let new_slice = &new_messages[new_start..new_end];
    let old: Vec<Element<'a, Message>> =
        message_rows(old_last_date, old_slice, render_start == 0);
    let new = message_rows(
        new_last_date,
        new_slice,
        render_start == 0 && old_slice.is_empty(),
    );
    let top_spacer = (render_start > 0).then(|| {
        let h: f32 = old_messages[..old_start]
            .iter()
            .chain(&new_messages[..new_start])
            .map(&msg_height)
            .sum();
        space::vertical().height(h)
    });
    let bottom_spacer = (render_end < total).then(|| {
        let h: f32 = old_messages[old_end..]
            .iter()
            .chain(&new_messages[new_end..])
            .map(&msg_height)
            .sum();
        space::vertical().height(h)
    });

    let divider: Option<Element<Message>> = None;

    let effective_spacing = if config.buffer.nickname.alignment.is_top() {
        0
    } else {
        line_spacing
    };

    let mut content_column = widget::Column::new()
        .padding(padding::bottom(reserved_bottom_padding))
        .spacing(effective_spacing);

    if let Some(top_row) = top_row {
        content_column = content_column.push(top_row);
    }

    if let Some(top_spacer) = top_spacer {
        content_column = content_column.push(top_spacer);
    }

    if !old.is_empty() {
        content_column =
            content_column.push(column(old).spacing(effective_spacing));
    }

    if let Some(divider) = divider {
        content_column =
            content_column.push(keyed(keyed::Key::Divider, divider));
    }

    if !new.is_empty() {
        content_column =
            content_column.push(column(new).spacing(effective_spacing));
    }

    if let Some(bottom_spacer) = bottom_spacer {
        content_column = content_column.push(bottom_spacer);
    }

    let content =
        sensor(content_column.push(space::vertical().height(line_spacing)))
            .on_resize(Message::ContentResized);

    let scrollable_view = correct_viewport(
        Scrollable::new(container(content).width(Length::Fill).padding([0, 8]))
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::default()
                    .anchor(status.anchor())
                    .width(config.pane.scrollbar.width)
                    .scroller_width(config.pane.scrollbar.scroller_width),
            ))
            .style(if config.pane.scrollbar.hidden {
                theme::scrollable::hidden
            } else {
                theme::scrollable::primary
            })
            .smooth_scroll(true)
            .on_scroll(move |scroll| Message::Scrolled {
                limit,
                visible_message_range,
                has_more_older_messages,
                has_more_newer_messages,
                status,
                scroll,
            })
            .id(state.scrollable.clone()),
        state.scrollable.clone(),
        matches!(state.status, Status::Unlocked),
        move |key, time| match (key, time) {
            (keyed::Key::Message(id), Some(time)) => models
                .resolve_anchor(kind_ref, &id, &time, &config.buffer)
                .map(keyed::Key::Message),
            _ => Some(key),
        },
    );

    let base_scroll: Element<'a, Message> =
        container(scrollable_view).padding(padding::top(8)).into();

    base_scroll
}

#[derive(Debug, Clone)]
pub struct State {
    pub scrollable: widget::Id,
    pane_size: Size,
    content_size: Size,
    limit: Limit,
    status: Status,
    last_scroll_offset: f32,
    anchor: Option<keyed::Anchor>,
    height_cache: HashMap<keyed::Key, (Option<u64>, f32)>,
    last_font_size: Option<u8>,
    scroll_to: Option<ScrollTo>,
    highlighted: Option<(keyed::Key, f32)>,
    hover_highlighted_message: Option<history::Id>,
    highlight_generation: u64,
    visible_url_messages: HashMap<history::Id, Vec<url::Url>>,
    visible_messages: HashSet<history::Id>,
    pending_preview_exits: HashSet<history::Id>,
    reply_preview_urls: HashMap<history::Id, Vec<url::Url>>,
    hovered_preview: Option<(history::Id, usize)>,
    translations: HashMap<history::Id, String>,
    pub room_translate_active: bool,
    auto_translating: HashSet<history::Id>,
    manually_toggled: HashSet<history::Id>,
    hidden_messages: HashSet<history::Id>,
    bubble_emojis: HashMap<history::Id, Vec<String>>,
    pending_reaction_bubble: Option<PendingBubbleReaction>,
    expanded_bubbles: HashSet<history::Id>,
    pub chat_search_query: Option<String>,
}

#[derive(Debug, Clone)]
struct PendingBubbleReaction {
    history_id: history::Id,
    msgid: Option<message::Id>,
    slot: Option<usize>,
}

impl State {
    pub fn cancel_pending_reaction(&mut self) {
        self.pending_reaction_bubble = None;
    }

    pub fn apply_selected_emoji(
        &mut self,
        emoji: &str,
        clients: &mut client::Map,
        buffer: Option<&buffer::Upstream>,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> bool {
        let Some(pending) = self.pending_reaction_bubble.take() else {
            return false;
        };

        let list = self.bubble_emojis.entry(pending.history_id).or_default();
        let mut replaced_old: Option<String> = None;

        if let Some(slot_idx) = pending.slot {
            if slot_idx < list.len() {
                replaced_old = Some(list[slot_idx].clone());
                list[slot_idx] = emoji.to_string();
            } else if list.len() < 4 {
                list.push(emoji.to_string());
            }
        } else if list.len() < 4 {
            list.push(emoji.to_string());
        }

        save_bubble_emojis(&self.bubble_emojis);

        // Si el servidor soporta IRCv3 +draft/react y el mensaje tiene msgid, sincronizar con IRC
        if let (Some(buf), Some(msgid)) = (buffer, pending.msgid)
            && clients.get_server_can_send_reactions(buf.as_server())
        {
            if let Some(old_emoji) = replaced_old
                && old_emoji != emoji
                && clients.get_server_can_send_unreactions(buf.as_server())
                && let Some(unreact_update) = send_reaction(
                    clients,
                    Some(buf),
                    msgid.clone(),
                    Cow::Owned(old_emoji),
                    true,
                )
            {
                storage.write(
                    vec![unreact_update],
                    clients,
                    buffers_context,
                    focused_window,
                    config,
                );
            }

            if let Some(react_update) = send_reaction(
                clients,
                Some(buf),
                msgid,
                Cow::Owned(emoji.to_string()),
                false,
            ) {
                storage.write(
                    vec![react_update],
                    clients,
                    buffers_context,
                    focused_window,
                    config,
                );
            }
        }

        true
    }

    pub fn new(
        pane_size: Size,
        kind: history::Kind,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Self {
        let message_count = step_messages(8.0 * pane_size.height, config);

        let limit = match config.buffer.scroll_position_on_open {
            ScrollPosition::OldestUnread => Limit::Backlog(message_count),
            ScrollPosition::Newest => Limit::Bottom(message_count),
        };

        storage.set_model_limit(kind, limit);

        Self {
            scrollable: widget::Id::unique(),
            pane_size,
            content_size: Size::default(), // Set initially by the content sensor.
            limit,
            status: Status::default(),
            last_scroll_offset: 0.0,
            anchor: None,
            height_cache: HashMap::with_capacity(message_count),
            last_font_size: config.font.size,
            scroll_to: None,
            highlighted: None,
            hover_highlighted_message: None,
            highlight_generation: 0,
            visible_url_messages: HashMap::new(),
            visible_messages: HashSet::new(),
            pending_preview_exits: HashSet::new(),
            reply_preview_urls: HashMap::new(),
            hovered_preview: None,
            translations: HashMap::new(),
            room_translate_active: false,
            auto_translating: HashSet::new(),
            manually_toggled: HashSet::new(),
            hidden_messages: load_hidden_messages(),
            bubble_emojis: load_bubble_emojis(),
            pending_reaction_bubble: None,
            expanded_bubbles: HashSet::new(),
            chat_search_query: None,
        }
    }

    pub fn set_room_translate_active(
        &mut self,
        active: bool,
        kind_ref: history::KindRef,
        models: &model::Manager,
        config: &Config,
    ) -> Task<Message> {
        self.room_translate_active = active;
        if active {
            self.auto_translate_pending(kind_ref, models, config)
        } else {
            self.translations.clear();
            self.auto_translating.clear();
            self.manually_toggled.clear();
            Task::none()
        }
    }

    fn auto_translate_pending(
        &mut self,
        kind_ref: history::KindRef,
        models: &model::Manager,
        config: &Config,
    ) -> Task<Message> {
        if !self.room_translate_active
            || crate::screen::dashboard::load_translate_mode()
                != crate::screen::dashboard::TranslateMode::On
            || crate::screen::dashboard::load_translate_behavior()
                != crate::screen::dashboard::TranslateBehavior::Auto
            || !matches!(
                kind_ref,
                history::KindRef::Channel(..) | history::KindRef::Query(..)
            )
        {
            return Task::none();
        }

        let Some(model::View {
            old_messages,
            new_messages,
            ..
        }) = models.view(kind_ref, &self.limit, config)
        else {
            return Task::none();
        };

        let tasks: Vec<Task<Message>> = old_messages
            .iter()
            .copied()
            .chain(new_messages.iter().copied())
            .filter(|m| {
                !m.inner.is_ours()
                    && matches!(
                        m.inner.source,
                        message::Source::User(_)
                            | message::Source::Action(Some(_))
                    )
            })
            .filter_map(|m| {
                let id = *m.history_id();
                let raw = m.inner.text().into_owned();
                if raw.trim().is_empty()
                    || self.translations.contains_key(&id)
                    || self.manually_toggled.contains(&id)
                    || !self.auto_translating.insert(id)
                {
                    return None;
                }
                Some(Task::perform(
                    async move {
                        input_view::translate_local(&raw, "en", "es").await
                    },
                    move |translated| Message::AutoTranslated(id, translated),
                ))
            })
            .collect();

        Task::batch(tasks)
    }

    pub fn update(
        &mut self,
        message: Message,
        focused_message: &mut Option<FocusedMessage>,
        infinite_scroll: bool,
        kind_ref: history::KindRef,
        buffer: Option<&buffer::Upstream>,
        clients: &mut client::Map,
        buffers_context: &dyn BuffersContext,
        focused_window: &Option<iced::window::Id>,
        models: &model::Manager,
        storage: &mut storage::Manager,
        previews: &preview::Collection,
        config: &Config,
    ) -> (Task<Message>, Option<Event>) {
        if self.last_font_size != config.font.size {
            self.last_font_size = config.font.size;
            self.height_cache.clear();
        }

        match message {
            Message::Scrolled {
                limit,
                visible_message_range,
                has_more_older_messages,
                has_more_newer_messages,
                status: old_status,
                scroll,
            } => {
                if self.scroll_to.is_some()
                    || !accepts_scroll(
                        self.limit,
                        limit,
                        has_more_older_messages,
                        has_more_newer_messages,
                    )
                {
                    return (Task::none(), None);
                }

                self.last_scroll_offset = scroll.viewport.absolute_offset().y;

                let relative_offset = scroll.viewport.relative_offset().y;
                let absolute_offset = scroll.viewport.absolute_offset().y;
                let height = self.pane_size.height;

                let mut event = None;

                let count = self.adjusted_message_count(
                    has_more_older_messages || has_more_newer_messages,
                    config,
                );

                if old_status.is_page_from_bottom(
                    absolute_offset,
                    height,
                    self.content_size.height,
                ) && has_more_newer_messages
                {
                    // Scrolling down from top & need to load more messages.

                    if let Some(end_history_id) =
                        visible_message_range.end_history_id
                    {
                        self.status = Status::Unlocked;

                        self.limit = Limit::Around(count, end_history_id);
                    }
                } else if old_status.is_bottom(relative_offset)
                    && !has_more_newer_messages
                {
                    // Hit bottom, anchor it

                    if !matches!(self.status, Status::Bottom)
                        && config.buffer.mark_as_read.on_scroll_to_bottom
                    {
                        event = Some(Event::MarkAsRead);
                    }

                    self.status = Status::Bottom;

                    self.limit = Limit::Bottom(count);
                } else if old_status.is_page_from_top(
                    absolute_offset,
                    height,
                    self.content_size.height,
                ) && has_more_older_messages
                {
                    // Scrolling up from bottom & have more to load

                    if let Some(start_history_id) =
                        visible_message_range.start_history_id
                    {
                        self.status = Status::Unlocked;

                        self.limit = Limit::Around(count, start_history_id);
                    }
                } else if old_status.is_top(relative_offset)
                    && !has_more_older_messages
                {
                    // Hit top

                    // If we're infinite scroll & out of messages, load more via chathistory
                    if infinite_scroll && !has_more_older_messages {
                        event = Some(Event::RequestOlderChathistory);
                    }

                    // Anchor it
                    self.status = Status::Unlocked;

                    self.limit = Limit::Top(count);
                } else {
                    match old_status {
                        // Move away from bottom
                        Status::Bottom
                            if !old_status.is_bottom(relative_offset)
                                && let Some(start_history_id) =
                                    visible_message_range.start_history_id =>
                        {
                            self.status = Status::Unlocked;
                            self.limit = Limit::Around(count, start_history_id);
                        }
                        // Normal scrolling, always unlocked
                        _ => {
                            self.status = Status::Unlocked;

                            if !matches!(
                                self.limit,
                                Limit::Top(_) | Limit::Around(_, _)
                            ) && let Some(start_history_id) =
                                visible_message_range.start_history_id
                            {
                                self.limit =
                                    Limit::Around(count, start_history_id);
                            }
                        }
                    }
                }

                storage.set_model_limit(kind_ref.into(), self.limit);

                let collect = keyed::collect_heights(
                    self.scrollable.clone(),
                    self.limit.count(),
                )
                .map(Message::HeightsCollected);

                // If alignment changes, we need to flip the scrollable translation
                // for the new offset
                if let Some(new_offset) =
                    self.status.flipped(old_status, scroll.viewport)
                {
                    self.last_scroll_offset = new_offset.y;
                    let scroll_to = correct_viewport::scroll_to(
                        self.scrollable.clone(),
                        new_offset,
                    );

                    return (scroll_to.chain(collect), event);
                }

                return (collect, event);
            }
            Message::ContextMenu(message) => {
                if let context_menu::Message::HideLocalMessage(history_id) =
                    message
                {
                    self.hidden_messages.insert(history_id);
                    save_hidden_messages(Some(history_id), None);
                    return (Task::none(), None);
                }

                if let context_menu::Message::RestoreNextHiddenMessage(
                    history_id,
                ) = message
                {
                    if let Some(model::View {
                        old_messages,
                        new_messages,
                        ..
                    }) = models.view(kind_ref, &self.limit, config)
                    {
                        let mut after_target = old_messages
                            .iter()
                            .copied()
                            .chain(new_messages.iter().copied())
                            .skip_while(|m| *m.history_id() != history_id);

                        let _ = after_target.next();

                        if let Some(next_msg) = after_target.next() {
                            let restored_id = *next_msg.history_id();
                            self.hidden_messages.remove(&restored_id);
                            save_hidden_messages(None, Some(restored_id));
                        }
                    }
                    return (Task::none(), None);
                }

                if let context_menu::Message::TranslateMessage(
                    history_id,
                    text,
                ) = message
                {
                    // Recolectar todos los mensajes consecutivos del mismo autor en esta burbuja
                    let mut group_messages: Vec<(history::Id, String, bool)> =
                        vec![];

                    if let Some(model::View {
                        old_messages,
                        new_messages,
                        ..
                    }) = models.view(kind_ref, &self.limit, config)
                    {
                        let all: Vec<&data::MessageDisplay> = old_messages
                            .iter()
                            .copied()
                            .chain(new_messages.iter().copied())
                            .collect();

                        if let Some(idx) = all
                            .iter()
                            .position(|m| *m.history_id() == history_id)
                        {
                            let mut start = idx;
                            while start > 0
                                && all[start].inner.reply_to.is_none()
                                && is_consecutive_user_message(
                                    all[start],
                                    Some(all[start - 1]),
                                    None,
                                    config,
                                )
                            {
                                start -= 1;
                            }

                            let mut end = idx;
                            while end + 1 < all.len()
                                && all[end + 1].inner.reply_to.is_none()
                                && is_consecutive_user_message(
                                    all[end + 1],
                                    Some(all[end]),
                                    None,
                                    config,
                                )
                            {
                                end += 1;
                            }

                            for m in &all[start..=end] {
                                let msg_text = m.inner.text();
                                if !msg_text.trim().is_empty() {
                                    group_messages.push((
                                        *m.history_id(),
                                        msg_text.into_owned(),
                                        m.inner.is_ours(),
                                    ));
                                }
                            }
                        }
                    }

                    if group_messages.is_empty() {
                        group_messages.push((history_id, text, false));
                    }

                    // Si alguno ya estaba traducido, restaurar toda la burbuja al original
                    if group_messages
                        .iter()
                        .any(|(id, _, _)| self.translations.contains_key(id))
                    {
                        for (id, _, _) in &group_messages {
                            self.translations.remove(id);
                            self.auto_translating.remove(id);
                            if self.room_translate_active {
                                self.manually_toggled.insert(*id);
                            }
                        }
                        return (Task::none(), None);
                    }

                    if self.room_translate_active {
                        for (id, _, _) in &group_messages {
                            self.manually_toggled.insert(*id);
                            self.auto_translating.remove(id);
                        }
                    }

                    let tasks = group_messages
                        .into_iter()
                        .map(|(msg_id, msg_text, is_ours)| {
                            if is_ours
                                && let Some(original) =
                                    input_view::original_spanish_for(&msg_text)
                            {
                                return Task::done(Message::Translated(
                                    msg_id, original,
                                ));
                            }
                            Task::perform(
                                async move {
                                    input_view::translate_local(
                                        &msg_text, "en", "es",
                                    )
                                    .await
                                    .unwrap_or(msg_text)
                                },
                                move |translated| {
                                    Message::Translated(msg_id, translated)
                                },
                            )
                        })
                        .collect::<Vec<_>>();

                    return (Task::batch(tasks), None);
                }

                if matches!(message, context_menu::Message::CopySelection) {
                    return (
                        crate::widget::selectable_text::selected(|selection| {
                            let text = selection
                                .into_iter()
                                .map(|(_, s)| s)
                                .collect::<Vec<_>>()
                                .join("\n");
                            Message::ContextMenu(
                                context_menu::Message::CopyText(text),
                            )
                        }),
                        None,
                    );
                }

                return (
                    Task::none(),
                    context_menu::update(message).map(Event::ContextMenu),
                );
            }
            Message::Translated(history_id, translated) => {
                self.auto_translating.remove(&history_id);
                self.translations.insert(history_id, translated);
            }
            Message::AutoTranslated(history_id, translated) => {
                let active = self.room_translate_active
                    && crate::screen::dashboard::load_translate_mode()
                        == crate::screen::dashboard::TranslateMode::On
                    && crate::screen::dashboard::load_translate_behavior()
                        == crate::screen::dashboard::TranslateBehavior::Auto;
                if !active || self.manually_toggled.contains(&history_id) {
                    self.auto_translating.remove(&history_id);
                    return (Task::none(), None);
                }
                if let Some(translated) = translated {
                    self.auto_translating.remove(&history_id);
                    if !self.translations.contains_key(&history_id) {
                        self.translations.insert(history_id, translated);
                    }
                }
            }
            Message::Link(message::Link::Channel(
                server,
                channel,
                buffer_action,
            )) => {
                return (
                    Task::none(),
                    buffer_action.map(|buffer_action| {
                        Event::OpenBuffer(
                            server,
                            Target::Channel(channel),
                            buffer_action,
                        )
                    }),
                );
            }
            Message::Link(message::Link::Url(url)) => {
                if crate::screen::dashboard::is_preview_enabled_in_config() {
                    return (Task::none(), Some(Event::OpenUrl(url)));
                }

                let event = match config.actions.buffer.click_image_url {
                    ImageClickAction::OpenUrl => Event::OpenUrl(url),
                    ImageClickAction::Preview => {
                        let image =
                            url::Url::parse(&url).ok().and_then(|url| {
                                previews.get(&url).and_then(|state| match state
                                {
                                    preview::State::Loaded(
                                        data::Preview::Image(image),
                                    ) => Some(image.clone()),
                                    _ => None,
                                })
                            });

                        image.map_or_else(
                            || Event::OpenUrl(url),
                            Event::ImagePreview,
                        )
                    }
                };

                return (Task::none(), Some(event));
            }
            Message::Link(message::Link::User(server, user)) => {
                let event = match config.actions.buffer.click_username {
                    NicknameClickAction::OpenQuery(buffer_action) => {
                        let query = target::Query::from(user);

                        Some(Event::OpenBuffer(
                            server,
                            Target::Query(query),
                            buffer_action,
                        ))
                    }
                    NicknameClickAction::InsertNickname => {
                        Some(Event::ContextMenu(
                            context_menu::Event::InsertNickname(
                                user.nickname().to_owned(),
                            ),
                        ))
                    }
                    NicknameClickAction::Noop => None,
                };

                return (Task::none(), event);
            }
            Message::Link(message::Link::GoToMessage(
                buffer,
                message,
                buffer_action,
            )) => {
                return (
                    Task::none(),
                    Some(Event::GoToMessage(
                        buffer,
                        message,
                        buffer_action.unwrap_or_default(),
                    )),
                );
            }
            Message::ScrollTo(keyed::Hit {
                key,
                hit_bounds,
                scrollable,
                ..
            }) => {
                let (highlight, align, position) =
                    self.scroll_to.as_ref().map_or(
                        (false, ScrollAnchor::default(), None),
                        |scroll_to| {
                            (
                                scroll_to.highlight,
                                scroll_to.align,
                                scroll_to.position,
                            )
                        },
                    );

                let fade_task = if highlight {
                    self.highlight_generation += 1;

                    let generation = self.highlight_generation;

                    self.highlighted = Some((key, HIGHLIGHT_ALPHA_START));

                    Task::perform(
                        time::sleep(Duration::from_millis(HIGHLIGHT_HOLD_MS)),
                        move |()| Message::FadeHighlight(key, generation),
                    )
                } else {
                    Task::none()
                };

                let max_offset = scrollable.max_vertical_offset();

                let content_top = hit_bounds.y - scrollable.bounds.y;
                let content_bottom = content_top + hit_bounds.height;

                let inset = theme::resolve_line_height(&config.font) * 2.75;
                let reverse_inset =
                    theme::resolve_line_height(&config.font) * 0.5;

                let viewport_top = scrollable.translation.y;
                let viewport_top_inset = viewport_top
                    + match align {
                        ScrollAnchor::Top => inset,
                        ScrollAnchor::Bottom => reverse_inset,
                    };

                let viewport_bottom =
                    scrollable.translation.y + scrollable.bounds.height;
                let viewport_bottom_inset = viewport_bottom
                    - match align {
                        ScrollAnchor::Top => reverse_inset,
                        ScrollAnchor::Bottom => inset,
                    };

                let fully_within_inset_viewport = content_top
                    >= viewport_top_inset
                    && content_bottom <= viewport_bottom_inset;
                let covers_viewport = content_top <= viewport_top
                    && content_bottom >= viewport_bottom;

                if (fully_within_inset_viewport || covers_viewport)
                    && position.is_none()
                {
                    self.scroll_to = None;

                    return (fade_task, None);
                }

                // offset that puts the message's bottom at the viewport's bottom
                let bottom_aligned = content_bottom - scrollable.bounds.height;
                // capped so a message taller than the viewport doesn't get its
                // top pushed out the other side
                let reveal_bottom = bottom_aligned.min(content_top);

                // Make the smallest change in scroll position necessary to move
                // the message into view, except when scrolling to the backlog
                // divider.
                let aligned_y = match align {
                    ScrollAnchor::Top => match position {
                        Some(ScrollToPosition::Top) => content_top - inset,
                        Some(ScrollToPosition::Bottom) => {
                            reveal_bottom + reverse_inset
                        }
                        None => {
                            if content_top < viewport_top_inset {
                                content_top - inset
                            } else {
                                reveal_bottom + reverse_inset
                            }
                        }
                    },
                    ScrollAnchor::Bottom => match position {
                        Some(ScrollToPosition::Top) => {
                            content_top - reverse_inset
                        }
                        Some(ScrollToPosition::Bottom) => reveal_bottom + inset,
                        None => {
                            if content_bottom > viewport_bottom_inset {
                                reveal_bottom + inset
                            } else {
                                content_top - reverse_inset
                            }
                        }
                    },
                };

                let offset = aligned_y.max(0.0).min(max_offset);

                if (offset - max_offset).abs() <= f32::EPSILON {
                    self.scroll_to = None;
                    self.status = Status::Bottom;
                    self.last_scroll_offset = 0.0;

                    return (
                        Task::batch([
                            correct_viewport::scroll_to(
                                self.scrollable.clone(),
                                scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                            ),
                            fade_task,
                        ]),
                        None,
                    );
                } else {
                    if let Some(scroll_to) = &mut self.scroll_to {
                        scroll_to.state = ScrollToState::Scrolling;
                    }
                    self.status = Status::Unlocked;

                    return (
                        Task::batch([
                            correct_viewport::scroll_to(
                                self.scrollable.clone(),
                                scrollable::AbsoluteOffset {
                                    x: 0.0,
                                    y: offset,
                                },
                            ),
                            fade_task,
                        ]),
                        None,
                    );
                }
            }
            Message::ScrollToMissed(key) => {
                if let Some(scroll_to) = &mut self.scroll_to
                    && scroll_to.key == key
                    && matches!(scroll_to.state, ScrollToState::Active)
                {
                    if models
                        .view(kind_ref, &self.limit, config)
                        .is_none_or(|view| view.loading)
                    {
                        // not rendered until history loads, try again
                        scroll_to.state = ScrollToState::Pending;

                        return (
                            Task::perform(
                                time::sleep(SCROLL_TO_TIMEOUT),
                                move |()| Message::PendingScrollTo,
                            ),
                            None,
                        );
                    }

                    // target never shows up (eg hidden backlog divider), drop
                    // it or every scroll gets ignored
                    self.scroll_to = None;
                }
            }
            Message::ScrollToTop => {
                return (
                    correct_viewport::scroll_to(
                        self.scrollable.clone(),
                        scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                    ),
                    None,
                );
            }
            Message::Link(message::Link::ExpandMessage(
                server_time,
                history_id,
                _,
            )) => {
                return (
                    Task::none(),
                    Some(Event::ExpandMessage(server_time, history_id)),
                );
            }
            Message::Link(message::Link::ContractMessage(
                server_time,
                history_id,
                _,
            )) => {
                return (
                    Task::none(),
                    Some(Event::ContractMessage(server_time, history_id)),
                );
            }
            Message::RequestOlderChathistory => {
                if let Some(server) = kind_ref.as_server() {
                    self.status = Status::Unlocked;
                    self.limit = Limit::Top(
                        clients.get_server_chathistory_limit(server) as usize
                            + step_messages(self.pane_size.height, config),
                    );

                    return (
                        Task::none(),
                        Some(Event::RequestOlderChathistory),
                    );
                }
            }
            Message::EnteringViewport(history_id, urls) => {
                self.pending_preview_exits.remove(&history_id);
                self.visible_url_messages.insert(history_id, urls);
                return (Task::none(), Some(Event::PreviewChanged));
            }
            Message::ExitingViewport(history_id) => {
                if self.visible_url_messages.contains_key(&history_id) {
                    self.pending_preview_exits.insert(history_id);
                }
                return (Task::none(), None);
            }
            Message::EnteredViewport(history_id) => {
                self.visible_messages.insert(history_id);
                let task = self.auto_translate_pending(
                    kind_ref, models, config,
                );
                return (task, None);
            }
            Message::ExitedViewport(history_id) => {
                self.visible_messages.remove(&history_id);
            }
            Message::ReplyPreviewHovered(
                history_id,
                reply_history_id,
                urls,
            ) => {
                if config.buffer.reply.highlight_hovered_message
                    && self.visible_messages.contains(&reply_history_id)
                {
                    self.hover_highlighted_message = Some(reply_history_id);
                } else {
                    self.hover_highlighted_message = None;
                    if !urls.is_empty() {
                        let prev =
                            self.reply_preview_urls.insert(history_id, urls);
                        if prev.is_none() {
                            return (Task::none(), Some(Event::PreviewChanged));
                        }
                    }
                }
            }
            Message::ReplyPreviewUnhovered(history_id) => {
                self.hover_highlighted_message = None;
                if self.reply_preview_urls.remove(&history_id).is_some() {
                    return (Task::none(), Some(Event::PreviewChanged));
                }
            }
            Message::PreviewHovered(history_id, idx) => {
                self.hovered_preview = Some((history_id, idx));
            }
            Message::PreviewUnhovered(history_id, idx) => {
                // Remove if its the one currently hovered
                if self
                    .hovered_preview
                    .is_some_and(|(a, b)| a == history_id && b == idx)
                {
                    self.hovered_preview = None;
                }
            }
            Message::HidePreview(history_id, time, url) => {
                return (
                    Task::none(),
                    Some(Event::HidePreview(
                        kind_ref.into(),
                        history_id,
                        time,
                        url,
                    )),
                );
            }
            Message::MarkAsRead => {
                return (Task::none(), Some(Event::MarkAsRead));
            }
            Message::ContentResized(size) => {
                self.content_size = size;

                let adjusted_count = self.adjusted_message_count(
                    models.has_more_messages(kind_ref),
                    config,
                );

                if self.limit.count() != adjusted_count {
                    self.limit = self.limit.with_count(adjusted_count);

                    storage.set_model_limit(kind_ref.into(), self.limit);
                }

                let task = self.auto_translate_pending(
                    kind_ref, models, config,
                );
                return (task, None);
            }
            Message::ImagePreview(image) => {
                return (Task::none(), Some(Event::ImagePreview(image)));
            }
            Message::AnimatePreview(request) => {
                return (request.play(), None);
            }
            Message::PendingScrollTo => {
                if let Some(ScrollTo { key, state, .. }) = &mut self.scroll_to
                    && matches!(state, ScrollToState::Pending)
                {
                    *state = ScrollToState::Active;

                    let scroll_to =
                        find_scroll_to(self.scrollable.clone(), *key);

                    return (scroll_to, None);
                }
            }
            Message::FadeHighlight(key, generation) => {
                if let Some((current_key, alpha)) = &mut self.highlighted
                    && *current_key == key
                    && generation == self.highlight_generation
                {
                    *alpha -= HIGHLIGHT_ALPHA_STEP;
                    if *alpha <= 0.0 {
                        self.highlighted = None;
                    } else {
                        return (
                            Task::perform(
                                time::sleep(Duration::from_millis(
                                    HIGHLIGHT_ALPHA_TICK_MS,
                                )),
                                move |()| {
                                    Message::FadeHighlight(key, generation)
                                },
                            ),
                            None,
                        );
                    }
                }
            }
            Message::AnchorChanged(anchor) => {
                self.anchor = anchor;

                if self.scroll_to.as_ref().is_some_and(|scroll_to| {
                    matches!(scroll_to.state, ScrollToState::Scrolling)
                }) {
                    self.scroll_to = None;
                }
            }
            Message::HeightsCollected(heights) => {
                for (row, height) in &heights {
                    self.height_cache.insert(row.key, (row.revision, *height));
                }

                let mut preview_changed = false;

                if !self.pending_preview_exits.is_empty()
                    || !self.visible_messages.is_empty()
                {
                    let rendered_history_ids = heights
                        .iter()
                        .filter_map(|(row, _)| match &row.key {
                            keyed::Key::Message(history_id) => {
                                Some(*history_id)
                            }
                            _ => None,
                        })
                        .collect::<HashSet<_>>();

                    self.pending_preview_exits.retain(|history_id| {
                        if rendered_history_ids.contains(history_id) {
                            true
                        } else {
                            if self
                                .visible_url_messages
                                .remove(history_id)
                                .is_some()
                            {
                                preview_changed = true;
                            }
                            false
                        }
                    });

                    self.visible_messages.retain(|history_id| {
                        rendered_history_ids.contains(history_id)
                    });
                }

                let event = preview_changed.then_some(Event::PreviewChanged);
                let auto_task =
                    self.auto_translate_pending(kind_ref, models, config);

                if let Some(ScrollTo { key, state, .. }) = &mut self.scroll_to
                    && !matches!(state, ScrollToState::Scrolling)
                {
                    if matches!(state, ScrollToState::Active) {
                        // Ideally we are never collecting heights while there
                        // is an active scroll_to, but if we are then we should
                        // still trigger a new scroll_to here (after heights
                        // have been collected).
                        log::debug!(
                            "active scroll_to while collecting heights"
                        );
                    }

                    *state = ScrollToState::Active;

                    let scroll_to =
                        find_scroll_to(self.scrollable.clone(), *key);

                    return (Task::batch([scroll_to, auto_task]), event);
                }

                if event.is_some() {
                    return (auto_task, event);
                }

                return (auto_task, None);
            }
            Message::OpenBubbleEmojiPicker {
                history_id,
                msgid,
                slot,
            } => {
                self.pending_reaction_bubble = Some(PendingBubbleReaction {
                    history_id,
                    msgid,
                    slot,
                });
                return (Task::none(), Some(Event::OpenEmojiReactionPicker));
            }
            Message::ToggleBubbleExpand(history_id) => {
                if !self.expanded_bubbles.insert(history_id) {
                    self.expanded_bubbles.remove(&history_id);
                }
            }
            Message::Reacted { msgid, text } => {
                if let Some(history_update) =
                    send_reaction(clients, buffer, msgid, text, false)
                {
                    storage.write(
                        vec![history_update],
                        clients,
                        buffers_context,
                        focused_window,
                        config,
                    );
                }
            }
            Message::Unreacted { msgid, text } => {
                if let Some(history_update) =
                    send_reaction(clients, buffer, msgid, text, true)
                {
                    storage.write(
                        vec![history_update],
                        clients,
                        buffers_context,
                        focused_window,
                        config,
                    );
                }
            }
            Message::NavigateFocus(direction, repeat) => {
                let Some(model::View {
                    old_messages,
                    new_messages,
                    ..
                }) = models.view(kind_ref, &self.limit, config)
                else {
                    return (Task::none(), None);
                };

                let all: Vec<&data::MessageDisplay> = old_messages
                    .iter()
                    .copied()
                    .chain(new_messages.iter().copied())
                    .collect();

                if all.is_empty() {
                    return (Task::none(), None);
                }

                // The focus sequence steps through each message and then its
                // individual links before moving on to the next message
                let message_to_focus: Option<FocusedMessage> = match direction {
                    FocusDirection::Up => match focused_message.as_ref() {
                        None => all
                            .iter()
                            .rev()
                            .find(|message| {
                                self.visible_messages
                                    .contains(message.history_id())
                            })
                            .map(|message| {
                                FocusedMessage::new(message, config)
                            }),
                        Some(fm) => {
                            let Some(focused_position) = all
                                .iter()
                                .position(|message| fm.is_match(message))
                            else {
                                return self.exit_focus(focused_message, None);
                            };

                            // Re-select the same message if already at the oldest message.
                            if let Some(previous_message) =
                                all.get(focused_position.saturating_sub(1))
                            {
                                Some(FocusedMessage::new(
                                    previous_message,
                                    config,
                                ))
                            } else {
                                return self.exit_focus(focused_message, None);
                            }
                        }
                    },
                    FocusDirection::Down => match focused_message.as_ref() {
                        None => {
                            if repeat {
                                None
                            } else {
                                all.iter()
                                    .find(|message| {
                                        self.visible_messages
                                            .contains(message.history_id())
                                    })
                                    .map(|message| {
                                        FocusedMessage::new(message, config)
                                    })
                            }
                        }
                        Some(fm) => {
                            let Some(focused_position) = all
                                .iter()
                                .position(|message| fm.is_match(message))
                            else {
                                return self.exit_focus(focused_message, None);
                            };

                            if let Some(next_message) =
                                all.get(focused_position.saturating_add(1))
                            {
                                Some(FocusedMessage::new(next_message, config))
                            } else {
                                return self.exit_focus(focused_message, None);
                            }
                        }
                    },
                    FocusDirection::Left => {
                        if let Some(fm) = focused_message.as_mut() {
                            fm.focus_previous_component();
                        }
                        None
                    }
                    FocusDirection::Right => {
                        if let Some(fm) = focused_message.as_mut() {
                            fm.focus_next_component();
                        }
                        None
                    }
                };

                let Some(message_to_focus) = message_to_focus else {
                    return (Task::none(), None);
                };

                let scroll_to_history_id = *message_to_focus.history_id();
                let scroll_to_time = *message_to_focus.time();

                *focused_message = Some(message_to_focus);

                // Anchor the message to the edge we're moving toward, so a
                // scroll reveals it at that edge rather than snapping it to the
                // opposite side of the viewport.
                let anchor = match direction {
                    FocusDirection::Up => Some(ScrollAnchor::Top),
                    FocusDirection::Down => Some(ScrollAnchor::Bottom),
                    FocusDirection::Left | FocusDirection::Right => None,
                };

                let task = if let Some(anchor) = anchor {
                    self.scroll_to_message(
                        scroll_to_history_id,
                        scroll_to_time,
                        kind_ref,
                        models,
                        storage,
                        config,
                        false,
                        anchor,
                    )
                } else {
                    Task::none()
                };

                return (task, None);
            }
            Message::ActivateFocusedMessage => {
                let Some(focused_message) = focused_message.as_mut() else {
                    return (Task::none(), None);
                };

                let history_id = focused_message.history_id();
                let time = focused_message.time();

                let Some(message) = models
                    .find_message_by_history_id(history_id, kind_ref, time)
                else {
                    return (Task::none(), None);
                };

                if message.expanded {
                    return (
                        Task::none(),
                        Some(Event::ContractMessage(*time, *history_id)),
                    );
                } else if (message.inner.redaction.is_some()
                    && config.buffer.redaction.display.is_redacted())
                    || message.condensed.is_some()
                {
                    return (
                        Task::none(),
                        Some(Event::ExpandMessage(*time, *history_id)),
                    );
                } else {
                    let Some(server) = kind_ref.as_server() else {
                        return (Task::none(), None);
                    };

                    let open_task = focused_message
                        .open_menu(message, server, clients, previews, config);

                    return (open_task, None);
                }
            }
            Message::OpenFocusMenu => {
                let Some(focused_message) = focused_message.as_mut() else {
                    return (Task::none(), None);
                };

                let Some(server) = kind_ref.as_server() else {
                    return (Task::none(), None);
                };

                let Some(message) = models.find_message_by_history_id(
                    focused_message.history_id(),
                    kind_ref,
                    focused_message.time(),
                ) else {
                    return (Task::none(), None);
                };

                let open_task = focused_message
                    .open_menu(message, server, clients, previews, config);

                return (open_task, None);
            }
            Message::FocusMenuSelect(index) => {
                if let Some(focused_message) = focused_message.as_mut() {
                    focused_message.menu_select(index);
                }
            }
            Message::FocusMenuActivate(message) => {
                return self.exit_focus(
                    focused_message,
                    context_menu::update(message),
                );
            }
            Message::FocusMenuClose => {
                if let Some(focused_message) = focused_message.as_mut() {
                    focused_message.close_menu();
                }
            }
            Message::ExitFocus => {
                return self.exit_focus(focused_message, None);
            }
            Message::ToggleUserList => {
                return (Task::none(), Some(Event::ToggleUserList));
            }
        }

        (Task::none(), None)
    }

    fn exit_focus(
        &mut self,
        focused_message: &mut Option<FocusedMessage>,
        context_menu_event: Option<context_menu::Event>,
    ) -> (Task<Message>, Option<Event>) {
        *focused_message = None;

        (Task::none(), Some(Event::ExitFocus(context_menu_event)))
    }

    pub fn update_pane_size(
        &mut self,
        pane_size: Size,
        kind_ref: history::KindRef,
        models: &model::Manager,
        storage: &mut storage::Manager,
        config: &Config,
    ) {
        let adjusted_count = self
            .adjusted_message_count(models.has_more_messages(kind_ref), config);

        if self.limit.count() != adjusted_count {
            self.limit = self.limit.with_count(adjusted_count);

            storage.set_model_limit(kind_ref.into(), self.limit);
        }

        let width_changed = self.pane_size.width != pane_size.width;

        self.pane_size = pane_size;

        if width_changed {
            self.height_cache.clear();
        }
    }

    pub fn scroll_up_page(&mut self) -> Task<Message> {
        correct_viewport::scroll_by(
            self.scrollable.clone(),
            self.status.anchor(),
            |bounds| scrollable::AbsoluteOffset {
                x: 0.0,
                y: -(bounds.height - 20.0).max(0.0).min(bounds.height),
            },
        )
    }

    pub fn scroll_down_page(&mut self) -> Task<Message> {
        correct_viewport::scroll_by(
            self.scrollable.clone(),
            self.status.anchor(),
            |bounds| scrollable::AbsoluteOffset {
                x: 0.0,
                y: (bounds.height - 20.0).max(0.0).min(bounds.height),
            },
        )
    }

    pub fn scroll_to_start(
        &mut self,
        kind_ref: history::KindRef,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        let minimum_count = step_messages(8.0 * self.pane_size.height, config);

        if matches!(self.status, Status::Unlocked)
            && let Limit::Top(count) = self.limit
            && count >= minimum_count
        {
            if self.last_scroll_offset == 0.0 {
                return Task::none();
            } else {
                self.last_scroll_offset = 0.0;

                return correct_viewport::scroll_to(
                    self.scrollable.clone(),
                    scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                );
            }
        }

        self.status = Status::Unlocked;
        self.last_scroll_offset = 0.0;
        self.scroll_to = None;
        self.limit = Limit::Top(minimum_count);

        storage.set_model_limit(kind_ref.into(), self.limit);

        Task::perform(time::sleep(SCROLL_TO_TIMEOUT), move |()| {
            Message::ScrollToTop
        })
    }

    pub fn scroll_to_end(
        &mut self,
        kind_ref: history::KindRef,
        storage: &mut storage::Manager,
        config: &Config,
    ) -> Task<Message> {
        let minimum_count = step_messages(8.0 * self.pane_size.height, config);

        if matches!(self.status, Status::Bottom)
            && let Limit::Bottom(count) = self.limit
            && count >= minimum_count
        {
            return Task::none();
        }

        self.status = Status::Bottom;
        self.last_scroll_offset = 0.0;
        self.scroll_to = None;
        self.limit = Limit::Bottom(minimum_count);

        storage.set_model_limit(kind_ref.into(), self.limit);

        correct_viewport::scroll_to(
            self.scrollable.clone(),
            scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        )
    }

    pub fn is_scrolled_to_bottom(&self) -> bool {
        matches!(self.status, Status::Bottom)
    }

    pub fn scroll_to_message(
        &mut self,
        history_id: history::Id,
        time: message::Time,
        kind_ref: history::KindRef,
        models: &model::Manager,
        storage: &mut storage::Manager,
        config: &Config,
        highlight: bool,
        align: ScrollAnchor,
    ) -> Task<Message> {
        let message_scroll_to = ScrollTo {
            key: keyed::Key::Message(history_id),
            highlight,
            position: None,
            align,
            state: ScrollToState::Pending,
        };

        let (old_messages, new_messages) = if let Some(model::View {
            old_messages,
            new_messages,
            loading,
            ..
        }) =
            models.view(kind_ref, &self.limit, config)
            && !loading
        {
            (old_messages, new_messages)
        } else {
            // We're still loading history, set pending scroll_to to scroll to
            // the target message.
            self.scroll_to = Some(message_scroll_to);

            return Task::perform(time::sleep(SCROLL_TO_TIMEOUT), move |()| {
                Message::PendingScrollTo
            });
        };

        if !old_messages
            .iter()
            .chain(&new_messages)
            .any(|m| *m.history_id() == history_id)
        {
            let scroll_to_position =
                if old_messages.iter().chain(&new_messages).last().is_some_and(
                    |newest_message| *newest_message.time() <= time,
                ) {
                    ScrollToPosition::Bottom
                } else {
                    ScrollToPosition::Top
                };

            // Load a window of messages centered on the target.
            self.limit = Limit::Around(self.limit.count(), history_id);

            storage.set_model_limit(kind_ref.into(), self.limit);

            // The target message is not in the currently loaded history.  The
            // model limit has just been set to ensure the target message is in
            // the history when it loads, so set the pending scroll_to to scroll
            // to the target message.
            self.scroll_to = Some(ScrollTo {
                position: Some(scroll_to_position),
                ..message_scroll_to
            });
            self.scroll_to = Some(message_scroll_to);

            return Task::perform(time::sleep(SCROLL_TO_TIMEOUT), move |()| {
                Message::PendingScrollTo
            });
        };

        self.scroll_to = Some(ScrollTo {
            state: ScrollToState::Active,
            ..message_scroll_to
        });

        find_scroll_to(self.scrollable.clone(), keyed::Key::Message(history_id))
    }

    pub fn scroll_to_backlog(
        &mut self,
        kind_ref: history::KindRef,
        models: &model::Manager,
        storage: &mut storage::Manager,
        config: &Config,
        highlight: bool,
    ) -> Task<Message> {
        if self.scroll_to.is_some() {
            // A scroll_to is already pending, just make sure it will be
            // performed.
            return Task::perform(time::sleep(SCROLL_TO_TIMEOUT), move |()| {
                Message::PendingScrollTo
            });
        }

        let backlog_scroll_to = ScrollTo {
            key: keyed::Key::Divider,
            highlight,
            position: Some(ScrollToPosition::Top),
            align: ScrollAnchor::Top,
            state: ScrollToState::Pending,
        };

        if let Some(model::View {
            old_messages,
            new_messages,
            has_more_older_messages,
            has_more_newer_messages,
            loading,
            ..
        }) = models.view(kind_ref, &self.limit, config)
            && !loading
            && (!old_messages.is_empty() || !has_more_older_messages)
            && (!new_messages.is_empty() || !has_more_newer_messages)
        {
            self.scroll_to = Some(ScrollTo {
                state: ScrollToState::Active,
                ..backlog_scroll_to
            });

            find_scroll_to(self.scrollable.clone(), keyed::Key::Divider)
        } else {
            // Load a window of messages centered on the backlog divider.
            self.limit = Limit::Backlog(self.limit.count());

            storage.set_model_limit(kind_ref.into(), self.limit);

            self.scroll_to = Some(backlog_scroll_to);

            Task::perform(time::sleep(SCROLL_TO_TIMEOUT), move |()| {
                Message::PendingScrollTo
            })
        }
    }

    pub fn has_scroll_to(&self) -> bool {
        self.scroll_to.is_some()
    }

    pub fn visible_urls(&self) -> impl Iterator<Item = &url::Url> {
        self.visible_url_messages
            .values()
            .flatten()
            .chain(self.reply_preview_urls.values().flatten())
    }

    fn adjusted_message_count(
        &self,
        has_more_messages: bool,
        config: &Config,
    ) -> usize {
        let mut count = self.limit.count();

        let step = step_messages(self.pane_size.height, config);

        if self.content_size.height < 8.0 * self.pane_size.height
            && has_more_messages
        {
            count = count.saturating_add(step);
        } else if self.content_size.height > 16.0 * self.pane_size.height
            && count > 4 * step
        {
            count = count.saturating_sub(step);
        }

        count.min(3000)
    }
}

fn send_reaction(
    clients: &mut client::Map,
    buffer: Option<&buffer::Upstream>,
    msgid: message::Id,
    text: Cow<'static, str>,
    unreact: bool,
) -> Option<storage::Update> {
    let buffer = buffer?;
    let server = buffer.as_server();
    let target = buffer.target()?;
    let command = match unreact {
        true => Irc::Unreact {
            target: target.to_string(),
            msgid: msgid.clone(),
            text: text.clone(),
        },
        false => Irc::React {
            target: target.to_string(),
            msgid: msgid.clone(),
            text: text.clone(),
        },
    };

    let encoded = message::Encoded::try_from(command).ok()?;
    let labeled_response_context =
        clients.send_from_buffer(buffer, encoded, TokenPriority::User);

    if !clients.get_server_supports_echoes(server) {
        let nick = clients.nickname(server)?;

        Some(storage::Update::Reaction(
            server.clone(),
            reaction::ReactionWithContext {
                inner: Reaction {
                    sender: nick.to_owned(),
                    text: text.into_owned(),
                    unreact,
                    id: None,
                    time: message::Time::client(Timestamp::now()),
                },
                target,
                in_reply_to: msgid,
                // TODO: Confirm delivery of reactions, and allow to re-send
                // when failed (or simply remove?).
                direction: message::Direction::Sent { command: None },
                labeled_response_context: None,
                historical: false,
                notification_allowed: false,
            }
            .with_labeled_response_context(labeled_response_context),
        ))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub enum Status {
    #[default]
    Bottom,
    Unlocked,
}

impl Status {
    fn anchor(self) -> scrollable::Anchor {
        match self {
            Status::Bottom => scrollable::Anchor::End,
            Status::Unlocked => scrollable::Anchor::Start,
        }
    }

    fn is_top(self, relative_offset: f32) -> bool {
        match self.anchor() {
            scrollable::Anchor::Start => relative_offset == 0.0,
            scrollable::Anchor::End => relative_offset == 1.0,
        }
    }

    fn is_bottom(self, relative_offset: f32) -> bool {
        match self.anchor() {
            scrollable::Anchor::Start => relative_offset == 1.0,
            scrollable::Anchor::End => relative_offset == 0.0,
        }
    }

    fn is_page_from_top(
        self,
        absolute_offset: f32,
        page_height: f32,
        content_height: f32,
    ) -> bool {
        match self.anchor() {
            scrollable::Anchor::Start => absolute_offset <= page_height,
            scrollable::Anchor::End => {
                absolute_offset >= content_height - 2.0 * page_height
            }
        }
    }

    fn is_page_from_bottom(
        self,
        absolute_offset: f32,
        page_height: f32,
        content_height: f32,
    ) -> bool {
        match self.anchor() {
            scrollable::Anchor::Start => {
                absolute_offset >= content_height - 2.0 * page_height
            }
            scrollable::Anchor::End => absolute_offset <= page_height,
        }
    }

    fn flipped(
        self,
        other: Self,
        viewport: scrollable::Viewport,
    ) -> Option<scrollable::AbsoluteOffset> {
        if self.anchor() != other.anchor() {
            let offset = viewport.absolute_offset();
            let reversed_offset = viewport.absolute_offset_reversed();

            Some(scrollable::AbsoluteOffset {
                x: offset.x,
                y: reversed_offset.y,
            })
        } else {
            None
        }
    }
}

fn find_scroll_to(scrollable: widget::Id, key: keyed::Key) -> Task<Message> {
    keyed::find(scrollable, key).map(move |hit| {
        hit.map_or(Message::ScrollToMissed(key), Message::ScrollTo)
    })
}

fn accepts_scroll(
    requested: Limit,
    rendered: Limit,
    more_older: bool,
    more_newer: bool,
) -> bool {
    requested == rendered
        && match requested {
            Limit::Top(_) => !more_older,
            Limit::Bottom(_) => !more_newer,
            Limit::Around(..) | Limit::Backlog(_) => true,
        }
}

pub fn date_separator<'a, M: 'a>(
    label: String,
    config: &Config,
    theme: &Theme,
) -> Element<'a, M> {
    let font_size = config.font.size.map_or(theme::TEXT_SIZE, f32::from) - 1.0;

    row![
        container(rule::horizontal(1).style(theme::rule::date))
            .width(Length::Fill)
            .padding(padding::right(6)),
        text(label)
            .size(font_size)
            .style(theme::text::date_separator)
            .font_maybe(theme::font_style::secondary(theme).map(font::get)),
        container(rule::horizontal(1).style(theme::rule::date))
            .width(Length::Fill)
            .padding(padding::left(6))
    ]
    .padding(2)
    .align_y(iced::Alignment::Center)
    .into()
}

fn step_messages(height: f32, config: &Config) -> usize {
    let line_height = theme::resolve_line_height(&config.font);

    (height / line_height).max(8.0) as usize
}

pub mod keyed {
    use data::message::Searchable;
    use data::{history, message};
    use iced::advanced::widget::{self, Operation};
    use iced::{Rectangle, Size, Task, Vector, advanced};

    use crate::widget::{Element, Renderer, decorate};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Key {
        Divider,
        Message(history::Id),
        Preview(history::Id, usize),
    }

    #[derive(Debug, Clone, Copy)]
    pub struct Row {
        pub key: Key,
        pub time: Option<message::Time>,
        pub revision: Option<u64>,
    }

    impl Row {
        pub fn revision(message: &message::MessageDisplay) -> Option<u64> {
            use std::hash::{Hash, Hasher};
            let message::Source::Internal(
                message::source::Internal::Condensed(end),
            ) = &message.inner.source
            else {
                return None;
            };

            let mut hash = std::hash::DefaultHasher::new();
            end.hash(&mut hash);
            match &message.inner.content {
                message::Content::Plain(text) => text.hash(&mut hash),
                message::Content::Fragments(fragments) => {
                    fragments.hash(&mut hash);
                }
                message::Content::Log(record) => record.message.hash(&mut hash),
            }
            Some(hash.finish())
        }
    }

    pub fn message<'a, Message: 'a>(
        message: &message::MessageDisplay,
        inner: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        keyed_row(
            Row {
                key: Key::Message(*message.history_id()),
                time: Some(message.inner.time),
                revision: Row::revision(message),
            },
            inner,
        )
    }

    pub fn keyed<'a, Message: 'a>(
        key: Key,
        inner: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        keyed_row(
            Row {
                key,
                time: None,
                revision: None,
            },
            inner,
        )
    }

    fn keyed_row<'a, Message: 'a>(
        row: Row,
        inner: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        decorate(inner)
            .operate(
                move |_state: &mut (),
                      inner: &mut Element<'a, Message>,
                      tree: &mut advanced::widget::Tree,
                      layout: advanced::Layout,
                      viewport: &Rectangle,
                      renderer: &Renderer,
                      operation: &mut dyn advanced::widget::Operation<()>| {
                    let mut row = row;
                    operation.custom(None, layout.bounds(), &mut row);
                    inner.as_widget_mut().operate(tree, layout, viewport, renderer, operation);
                },
            )
            .into()
    }

    #[derive(Debug, Clone, Copy)]
    pub struct Hit {
        pub key: Key,
        pub time: Option<message::Time>,
        pub hit_bounds: Rectangle,
        pub scrollable: Scrollable,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct Anchor {
        pub key: Key,
        pub time: Option<message::Time>,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct Scrollable {
        pub bounds: Rectangle,
        pub content: Size,
        pub translation: Vector,
    }

    impl Scrollable {
        pub fn max_vertical_offset(&self) -> f32 {
            (self.content.height - self.bounds.height).max(0.0)
        }
    }

    pub fn find(scrollable: widget::Id, key: Key) -> Task<Option<Hit>> {
        widget::operate(Find {
            active: false,
            scrollable_id: scrollable,
            key,
            scrollable: None,
            hit_bounds: None,
            time: None,
        })
    }

    #[derive(Debug, Clone)]
    pub struct Find {
        pub active: bool,
        pub key: Key,
        pub scrollable_id: widget::Id,
        pub scrollable: Option<Scrollable>,
        pub hit_bounds: Option<Rectangle>,
        pub time: Option<message::Time>,
    }

    impl Operation<Option<Hit>> for Find {
        fn scrollable(
            &mut self,
            id: Option<&widget::Id>,
            bounds: Rectangle,
            content: Size,
            translation: Vector,
            _state: &mut dyn widget::operation::Scrollable,
        ) {
            if id.is_some_and(|id| *id == self.scrollable_id) {
                self.scrollable = Some(Scrollable {
                    bounds,
                    content,
                    translation,
                });
                self.active = true;
            } else {
                self.active = false;
            }
        }

        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn Operation<Option<Hit>>),
        ) {
            operate(self);
        }

        fn custom(
            &mut self,
            _id: Option<&widget::Id>,
            bounds: Rectangle,
            state: &mut dyn std::any::Any,
        ) {
            if self.active
                && let Some(row) = state.downcast_ref::<Row>()
                && self.key == row.key
            {
                self.hit_bounds = Some(bounds);
                self.time = row.time;
            }
        }

        fn finish(&self) -> widget::operation::Outcome<Option<Hit>> {
            // report misses too so a stuck scroll_to can be dropped
            widget::operation::Outcome::Some(
                self.scrollable.zip(self.hit_bounds).map(
                    |(scrollable, hit_bounds)| Hit {
                        key: self.key,
                        time: self.time,
                        scrollable,
                        hit_bounds,
                    },
                ),
            )
        }
    }

    #[derive(Debug, Clone)]
    pub struct TopOfViewport {
        pub active: bool,
        pub scrollable_id: widget::Id,
        pub scrollable: Option<Scrollable>,
        pub hit_bounds: Option<(Row, Rectangle)>,
    }

    impl Operation<Hit> for TopOfViewport {
        fn scrollable(
            &mut self,
            id: Option<&widget::Id>,
            bounds: Rectangle,
            content: Size,
            translation: Vector,
            _state: &mut dyn widget::operation::Scrollable,
        ) {
            if id.is_some_and(|id| *id == self.scrollable_id) {
                self.scrollable = Some(Scrollable {
                    bounds,
                    content,
                    translation,
                });
                self.active = true;
            } else {
                self.active = false;
            }
        }

        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn Operation<Hit>),
        ) {
            operate(self);
        }

        fn custom(
            &mut self,
            _id: Option<&widget::Id>,
            bounds: Rectangle,
            state: &mut dyn std::any::Any,
        ) {
            if self.active
                && let Some(row) = state.downcast_ref::<Row>()
                && self.hit_bounds.is_none()
                && self.scrollable.is_some_and(|scrollable| {
                    scrollable
                        .bounds
                        .intersects(&(bounds - scrollable.translation))
                })
            {
                self.hit_bounds = Some((*row, bounds));
            }
        }

        fn finish(&self) -> widget::operation::Outcome<Hit> {
            match self.scrollable.zip(self.hit_bounds).map(
                |(scrollable, (row, hit_bounds))| Hit {
                    key: row.key,
                    time: row.time,
                    scrollable,
                    hit_bounds,
                },
            ) {
                Some(hit) => widget::operation::Outcome::Some(hit),
                None => widget::operation::Outcome::None,
            }
        }
    }

    pub struct CollectHeights {
        active: bool,
        scrollable_id: widget::Id,
        heights: Vec<(Row, f32)>,
    }

    impl Operation<Vec<(Row, f32)>> for CollectHeights {
        fn scrollable(
            &mut self,
            id: Option<&widget::Id>,
            _bounds: Rectangle,
            _content: Size,
            _translation: Vector,
            _state: &mut dyn widget::operation::Scrollable,
        ) {
            self.active = id == Some(&self.scrollable_id);
        }

        fn container(
            &mut self,
            _id: Option<&widget::Id>,
            _bounds: Rectangle,
            _viewport: &Rectangle,
        ) {
        }

        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn Operation<Vec<(Row, f32)>>),
        ) {
            operate(self);
        }

        fn custom(
            &mut self,
            _id: Option<&widget::Id>,
            bounds: Rectangle,
            state: &mut dyn std::any::Any,
        ) {
            if self.active
                && let Some(row) = state.downcast_ref::<Row>()
                && matches!(row.key, Key::Message(_) | Key::Divider)
            {
                self.heights.push((*row, bounds.height));
            }
        }

        fn finish(&self) -> widget::operation::Outcome<Vec<(Row, f32)>> {
            if self.heights.is_empty() {
                widget::operation::Outcome::None
            } else {
                widget::operation::Outcome::Some(self.heights.clone())
            }
        }
    }

    pub fn collect_heights(
        scrollable: widget::Id,
        message_count: usize,
    ) -> Task<Vec<(Row, f32)>> {
        widget::operate(CollectHeights {
            active: false,
            scrollable_id: scrollable,
            heights: Vec::with_capacity(message_count),
        })
    }
}

mod correct_viewport {
    use std::any::Any;
    use std::sync::{Arc, Mutex};

    use iced::advanced::widget::operation::{Scrollable, scrollable};
    use iced::advanced::widget::{Id, Operation};
    use iced::advanced::{self, shell, widget};
    use iced::widget::scrollable::{AbsoluteOffset, Anchor};
    use iced::{Rectangle, Size, Task, Vector};

    use super::{Message, keyed};
    use crate::widget::{Element, Renderer, decorate};

    /// Ventana de gracia tras eventos de rueda/touchpad para no corregir el anclaje
    /// mientras el scroll suave sigue en movimiento.
    const POINTER_SCROLL_GRACE: std::time::Duration =
        std::time::Duration::from_millis(300);

    #[derive(Debug, Default)]
    struct State {
        hit: Option<keyed::Hit>,
        published: Option<keyed::Key>,
        scrolled_to: bool,
        previous_corrections: [Option<Correction>; 3],
        last_pointer_scroll: Option<std::time::Instant>,
    }

    impl State {
        fn is_jitter_loop(&self, correction: Correction) -> bool {
            self.previous_corrections[1] == Some(correction)
                && self.previous_corrections[2].is_some()
                && self.previous_corrections[2] == self.previous_corrections[0]
        }

        fn record_correction(&mut self, correction: Correction) {
            self.previous_corrections[2] = self.previous_corrections[1];
            self.previous_corrections[1] = self.previous_corrections[0];
            self.previous_corrections[0] = Some(correction);
        }
    }

    #[derive(Debug, Clone, Copy)]
    struct Correction {
        key: keyed::Key,
        offset_y: f32,
    }

    impl PartialEq for Correction {
        fn eq(&self, other: &Self) -> bool {
            self.key == other.key
                && (self.offset_y - other.offset_y).abs() <= f32::EPSILON
        }
    }

    impl Eq for Correction {}

    fn top_of_viewport(
        inner: &mut Element<'_, Message>,
        tree: &mut advanced::widget::Tree,
        layout: advanced::Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        scrollable: &iced::widget::Id,
    ) -> Option<keyed::Hit> {
        let hit = Arc::new(Mutex::new(None));

        let mut operation = widget::operation::map(
            keyed::TopOfViewport {
                active: false,
                scrollable_id: scrollable.clone(),
                scrollable: None,
                hit_bounds: None,
            },
            {
                let hit = hit.clone();
                move |result| {
                    *hit.lock().unwrap() = Some(result);
                }
            },
        );

        inner.as_widget_mut().operate(
            tree,
            layout,
            viewport,
            renderer,
            &mut operation,
        );
        operation.finish();
        drop(operation);

        Arc::into_inner(hit)
            .and_then(|m| m.into_inner().ok())
            .flatten()
    }

    fn corrected_offset(old: &keyed::Hit, new: &keyed::Hit) -> f32 {
        let within_row = (old.scrollable.bounds.y
            - (old.hit_bounds.y - old.scrollable.translation.y))
            .min((new.hit_bounds.height - 1.0).max(0.0));
        (new.hit_bounds.y + within_row - new.scrollable.bounds.y)
            .clamp(0.0, new.scrollable.max_vertical_offset())
    }

    pub fn correct_viewport<'a>(
        inner: impl Into<Element<'a, Message>>,
        scrollable: iced::widget::Id,
        enabled: bool,
        resolve: impl Fn(
            keyed::Key,
            Option<data::message::Time>,
        ) -> Option<keyed::Key>
        + 'a,
    ) -> Element<'a, Message> {
        decorate(inner)
            .update({
                let scrollable = scrollable.clone();
                move |state: &mut State,
                      inner: &mut Element<'a, Message>,
                      tree: &mut advanced::widget::Tree,
                      event: &iced::Event,
                      layout: advanced::Layout,
                      cursor: advanced::mouse::Cursor,
                      renderer: &Renderer,
                      shell: &mut advanced::Shell<'_, Message>,
                      viewport: &iced::Rectangle| {
                    let is_redraw = matches!(
                        event,
                        iced::Event::Window(iced::window::Event::RedrawRequested(_))
                    );

                    // No corregir el anclaje mientras se procesan eventos de
                    // rueda/touchpad o durante la inercia inmediata del scroll suave.
                    if matches!(
                        event,
                        iced::Event::Mouse(
                            iced::mouse::Event::WheelScrolled { .. }
                        ) | iced::Event::Touch(_)
                    ) {
                        state.last_pointer_scroll = Some(std::time::Instant::now());
                    }
                    let pointer_scroll_active = match state.last_pointer_scroll {
                        Some(at) if at.elapsed() < POINTER_SCROLL_GRACE => true,
                        Some(_) => {
                            state.last_pointer_scroll = None;
                            false
                        }
                        None => false,
                    };

                    // Check if top-of-viewport element has shifted since we
                    // last scrolled and adjust
                    if let (true, true, Some(old)) = (
                        enabled && !pointer_scroll_active,
                        is_redraw,
                        &state.hit,
                    ) && let Some(key) = resolve(old.key, old.time)
                    {
                        let hit = Arc::new(Mutex::new(None));

                        let mut operation = widget::operation::map(
                            keyed::Find {
                                active: false,
                                key,
                                scrollable_id: scrollable.clone(),
                                scrollable: None,
                                hit_bounds: None,
                                time: None,
                            },
                            {
                                let hit = hit.clone();
                                move |result| {
                                    *hit.lock().unwrap() = Some(result);
                                }
                            },
                        );

                        inner
                            .as_widget_mut()
                            .operate(tree, layout, viewport, renderer, &mut operation);
                        operation.finish();
                        drop(operation);

                        if let Some(new) = Arc::into_inner(hit)
                            .and_then(|m| m.into_inner().ok())
                            .flatten()
                            .flatten()
                        {
                            // Something shifted this, let's put it back to the
                            // top of the viewport
                            if new.hit_bounds.y != old.hit_bounds.y || new.key != old.key {
                                let new_offset = corrected_offset(old, &new);

                                let correction = Correction {
                                    key: old.key,
                                    offset_y: new_offset,
                                };

                                if !state.is_jitter_loop(correction) {
                                    state.record_correction(correction);
                                    let mut operation = scrollable::scroll_to(
                                        scrollable.clone(),
                                        scrollable::AbsoluteOffset {
                                            x: None,
                                            y: Some(new_offset),
                                        },
                                        widget::operation::Animation::Instant,
                                    );
                                    inner
                                        .as_widget_mut()
                                        .operate(tree, layout, viewport, renderer, &mut operation);
                                    operation.finish();
                                }
                            }
                        }
                    }

                    let mut messages = shell::Bus::new();
                    let mut local_shell = shell.local(&mut messages);

                    inner.as_widget_mut().update(
                        tree,
                        event,
                        layout,
                        cursor,
                        renderer,
                        &mut local_shell,
                        viewport,
                    );

                    // Merge shell (we can't use Shell::merge as we'd lose
                    // access to messages)
                    {
                        match local_shell.redraw_request() {
                            iced::window::RedrawRequest::NextFrame => shell.request_redraw(),
                            iced::window::RedrawRequest::At(at) => shell.request_redraw_at(at),
                            iced::window::RedrawRequest::Wait => {}
                        }

                        shell.invalidate(local_shell.invalidation());

                        if local_shell.is_event_captured() {
                            shell.capture_event();
                        }
                    }

                    let mut is_scrolled = false;
                    for message in messages {
                        is_scrolled |=
                            matches!(message, Message::Scrolled { .. });
                        shell.publish(message);
                    }

                    // Re-query top of viewport any-time we scroll
                    if is_scrolled || (is_redraw && state.hit.is_none()) {
                        state.hit = top_of_viewport(
                            inner,
                            tree,
                            layout,
                            viewport,
                            renderer,
                            &scrollable,
                        );
                    }

                    let key = state.hit.map(|hit| hit.key);
                    if std::mem::take(&mut state.scrolled_to) || key != state.published {
                        state.published = key;
                        shell.publish(Message::AnchorChanged(state.hit.map(|hit| {
                            keyed::Anchor {
                                key: hit.key,
                                time: hit.time,
                            }
                        })));
                    }
                }
            })
            .operate(
                move |state: &mut State,
                      inner: &mut Element<'a, Message>,
                      tree: &mut advanced::widget::Tree,
                      layout: advanced::Layout,
                      viewport: &iced::Rectangle,
                      renderer: &Renderer,
                      operation: &mut dyn advanced::widget::Operation<()>| {
                    inner.as_widget_mut().operate(tree, layout, viewport, renderer, operation);

                    let mut is_scroll_to = false;

                    operation.custom(
                        Some(&scrollable),
                        layout.bounds(),
                        &mut is_scroll_to,
                    );

                    if is_scroll_to {
                        state.hit = top_of_viewport(
                            inner,
                            tree,
                            layout,
                            viewport,
                            renderer,
                            &scrollable,
                        );
                        state.scrolled_to = true;
                    }
                },
            )
            .into()
    }

    pub fn scroll_to<T: Send + 'static>(
        target: impl Into<Id>,
        offset: AbsoluteOffset,
    ) -> Task<T> {
        struct ScrollTo {
            target: Id,
            offset: AbsoluteOffset,
        }

        impl<T> Operation<T> for ScrollTo {
            fn container(
                &mut self,
                _id: Option<&Id>,
                _bounds: Rectangle,
                _viewport: &Rectangle,
            ) {
            }

            fn traverse(
                &mut self,
                operate: &mut dyn FnMut(&mut dyn Operation<T>),
            ) {
                operate(self);
            }

            fn scrollable(
                &mut self,
                id: Option<&Id>,
                bounds: Rectangle,
                content: Size,
                _translation: Vector,
                state: &mut dyn Scrollable,
            ) {
                if id.is_some_and(|id| *id == self.target) {
                    state.scroll_to(
                        self.offset.into(),
                        widget::operation::Animation::Instant,
                        bounds,
                        content,
                    );
                }
            }

            fn custom(
                &mut self,
                id: Option<&Id>,
                _bounds: Rectangle,
                state: &mut dyn Any,
            ) {
                if id.is_some_and(|id| *id == self.target)
                    && let Some(is_scroll_to) = state.downcast_mut::<bool>()
                {
                    *is_scroll_to = true;
                }
            }
        }

        widget::operate(ScrollTo {
            target: target.into(),
            offset,
        })
    }

    pub fn scroll_by<T: Send + 'static>(
        target: impl Into<Id>,
        anchor: Anchor,
        f: impl Fn(Rectangle) -> AbsoluteOffset + Send + 'static,
    ) -> Task<T> {
        struct ScrollBy {
            target: Id,
            anchor: Anchor,
            f: Box<dyn Fn(Rectangle) -> AbsoluteOffset + Send>,
        }

        impl<T> Operation<T> for ScrollBy {
            fn container(
                &mut self,
                _id: Option<&Id>,
                _bounds: Rectangle,
                _viewport: &Rectangle,
            ) {
            }

            fn traverse(
                &mut self,
                operate: &mut dyn FnMut(&mut dyn Operation<T>),
            ) {
                operate(self);
            }

            fn scrollable(
                &mut self,
                id: Option<&Id>,
                bounds: Rectangle,
                content: Size,
                _translation: Vector,
                state: &mut dyn Scrollable,
            ) {
                if Some(&self.target) == id {
                    let mut offset = (self.f)(bounds);

                    // Flip offset
                    if matches!(self.anchor, Anchor::End) {
                        offset.y = -offset.y;
                    }

                    state.scroll_by(
                        offset,
                        widget::operation::Animation::Instant,
                        bounds,
                        content,
                    );
                }
            }

            fn custom(
                &mut self,
                id: Option<&Id>,
                _bounds: Rectangle,
                state: &mut dyn Any,
            ) {
                if id.is_some_and(|id| *id == self.target)
                    && let Some(is_scroll_to) = state.downcast_mut::<bool>()
                {
                    *is_scroll_to = true;
                }
            }
        }

        widget::operate(ScrollBy {
            target: target.into(),
            anchor,
            f: Box::new(f),
        })
    }
}

fn prefixes_width(
    message: &data::MessageDisplay,
    config: &Config,
) -> Option<f32> {
    message.inner.target.prefixes().map(|prefixes| {
        font::width_from_str(
            &format!(
                "{} ",
                config
                    .buffer
                    .status_message_prefix
                    .brackets
                    .format(prefixes.iter().collect::<String>())
            ),
            &config.font,
        ) + 1.0
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScrollTo {
    key: keyed::Key,
    highlight: bool,
    align: ScrollAnchor,
    position: Option<ScrollToPosition>,
    state: ScrollToState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollToState {
    Pending,
    Active,
    Scrolling,
}

fn timestamp_width(
    message: &data::MessageDisplay,
    config: &Config,
) -> Option<f32> {
    let message = &message.inner;

    let date_time = match &message.source {
        message::Source::Internal(message::source::Internal::Condensed(
            end_server_time,
        )) => config
            .buffer
            .server_messages
            .condense
            .timestamp
            .primary(&message.time.utc, end_server_time),
        _ => Some(&message.time.utc),
    }?;

    config
        .buffer
        .format_timestamp(date_time)
        .map(|timestamp| font::width_from_str(&timestamp, &config.font) + 1.0)
}

fn hide_if_clipped_top<'a>(
    element: Element<'a, Message>,
    overlaps_buttons: bool,
    top_pad: f32,
) -> Element<'a, Message> {
    decorate(element)
        .draw(
            move |_: &(),
                  inner: &Element<'a, Message>,
                  tree: &iced::advanced::widget::Tree,
                  renderer: &mut crate::widget::Renderer,
                  theme: &Theme,
                  style: &iced::advanced::renderer::Style,
                  layout: iced::advanced::Layout,
                  cursor: iced::mouse::Cursor,
                  viewport: &iced::Rectangle| {
                let bounds = layout.bounds();
                let visible_top = bounds.y + top_pad;
                let min_top_y = if overlaps_buttons {
                    viewport.y + 42.0
                } else {
                    viewport.y
                };

                if visible_top >= min_top_y {
                    inner.as_widget().draw(
                        tree, renderer, theme, style, layout, cursor, viewport,
                    );
                }
            },
        )
        .into()
}

fn bubble_emojis_path() -> std::path::PathBuf {
    data::environment::data_dir().join("bubble_emojis.txt")
}

fn load_bubble_emojis() -> HashMap<history::Id, Vec<String>> {
    let mut map = HashMap::new();
    let Ok(raw) = std::fs::read_to_string(bubble_emojis_path()) else {
        return map;
    };

    for line in raw.lines() {
        if let Some((id_str, emojis_str)) = line.split_once('|')
            && let Ok(raw_id) = id_str.trim().parse::<u64>()
        {
            let list: Vec<String> = emojis_str
                .split('\t')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(4)
                .map(ToString::to_string)
                .collect();
            if !list.is_empty() {
                map.insert(history::Id::Determined(raw_id), list);
            }
        }
    }

    map
}

fn save_bubble_emojis(map: &HashMap<history::Id, Vec<String>>) {
    let path = bubble_emojis_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut merged = load_bubble_emojis();
    for (id, list) in map {
        if list.is_empty() {
            merged.remove(id);
        } else {
            merged.insert(*id, list.clone());
        }
    }

    let out: String = merged
        .into_iter()
        .filter_map(|(id, list)| match id {
            history::Id::Determined(raw_id) => {
                Some(format!("{raw_id}|{}\n", list.join("\t")))
            }
            _ => None,
        })
        .collect();
    let _ = std::fs::write(path, out);
}

fn hidden_messages_path() -> std::path::PathBuf {
    data::environment::data_dir().join("hidden_messages.txt")
}

fn load_hidden_messages() -> HashSet<history::Id> {
    let mut set = HashSet::new();
    let Ok(raw) = std::fs::read_to_string(hidden_messages_path()) else {
        return set;
    };

    for line in raw.lines() {
        if let Ok(raw_id) = line.trim().parse::<u64>() {
            set.insert(history::Id::Determined(raw_id));
        }
    }

    set
}

fn save_hidden_messages(add: Option<history::Id>, remove: Option<history::Id>) {
    let path = hidden_messages_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut merged = load_hidden_messages();
    if let Some(id) = add {
        merged.insert(id);
    }
    if let Some(id) = remove {
        merged.remove(&id);
    }

    let out: String = merged
        .into_iter()
        .filter_map(|id| match id {
            history::Id::Determined(raw_id) => Some(format!("{raw_id}\n")),
            _ => None,
        })
        .collect();
    let _ = std::fs::write(path, out);
}
