use data::config::actions::NicknameClickAction;
use data::dashboard::BufferAction;
use data::target::Target;
use data::user::Nick;
use data::{
    Config, Server, User, buffer, ctcp, history, isupport, message, metadata,
    preview, target,
};
use iced::widget::{Space, button, center, column, container, row, rule, span};
use iced::{
    Background, Border, Color, ContentFit, Length, Padding, alignment, mouse,
};
use jiff::Timestamp;
use std::str::FromStr;
use std::string::ToString;
use url::Url;

use crate::widget::{
    Element, Renderer, color_dot, context_menu, decorate, double_pass, image,
    selectable_rich_text, selectable_text, text,
};
use crate::{Theme, font, icon, theme};

#[derive(Clone)]
pub struct UserContext<'a> {
    pub server: &'a Server,
    pub prefix: &'a [isupport::PrefixMap],
    pub channel: Option<&'a target::Channel>,
    pub registry: &'a dyn metadata::Registry,
    pub avatar: Option<UserAvatar<'a>>,
    pub user: &'a User,
    pub current_user: Option<&'a User>,
    pub relayed_by: Option<&'a Nick>,
    pub message: Option<&'a message::Message>,
}

#[derive(Clone)]
pub struct UrlContext<'a> {
    pub url: &'a str,
    pub message: Option<&'a message::Message>,
}

#[derive(Clone)]
pub struct ChannelContext<'a> {
    pub server: &'a Server,
    pub channel: &'a target::Channel,
    pub is_open: bool,
    pub message: Option<&'a message::Message>,
}

pub trait ChannelsContext {
    fn is_focused(&self, server: &Server, channel: &target::Channel) -> bool;
    fn is_open(&self, server: &Server, channel: &target::Channel) -> bool;

    fn channel_entries(
        &self,
        server: &Server,
        channel: &target::Channel,
    ) -> Vec<Entry> {
        Entry::channel_list(
            self.is_open(server, channel),
            self.is_focused(server, channel),
        )
    }

    fn channel_context<'a>(
        &'a self,
        server: &'a Server,
        channel: &'a target::Channel,
        message: Option<&'a message::MessageDisplay>,
    ) -> ChannelContext<'a> {
        ChannelContext {
            server,
            channel,
            is_open: self.is_open(server, channel),
            message: message.map(|message| message.inner.as_ref()),
        }
    }
}

#[derive(Clone)]
pub enum Context<'a> {
    User(UserContext<'a>),
    Url(UrlContext<'a>),
    Channel(ChannelContext<'a>),
    Timestamp(&'a Timestamp),
    NotSentMessage(&'a message::Time, &'a history::Id),
    Message { message: &'a message::Message },
}

impl<'a> Context<'a> {
    pub fn link(
        link: &'a message::Link,
        message: Option<&'a message::Message>,
        into_user_context: Option<impl Fn(&'a User) -> UserContext<'a>>,
        into_url_context: Option<impl Fn(&'a str) -> UrlContext<'a>>,
        into_channel_context: Option<
            impl Fn(&'a Server, &'a target::Channel) -> ChannelContext<'a>,
        >,
    ) -> Option<Context<'a>> {
        match link {
            message::Link::User(_, user)
            | message::Link::ExpandMessage(
                _,
                _,
                Some(message::LinkContext::User(user)),
            )
            | message::Link::ContractMessage(
                _,
                _,
                Some(message::LinkContext::User(user)),
            ) => into_user_context.map(|into_user_context| {
                Context::User(into_user_context(user))
            }),
            message::Link::Url(url)
            | message::Link::ExpandMessage(
                _,
                _,
                Some(message::LinkContext::Url(url)),
            )
            | message::Link::ContractMessage(
                _,
                _,
                Some(message::LinkContext::Url(url)),
            ) => into_url_context
                .map(|into_url_context| Context::Url(into_url_context(url))),
            message::Link::Channel(server, channel, _)
            | message::Link::GoToMessage(
                buffer::Upstream::Channel(server, channel),
                _,
                _,
            )
            | message::Link::ExpandMessage(
                _,
                _,
                Some(message::LinkContext::Channel(server, channel)),
            )
            | message::Link::ContractMessage(
                _,
                _,
                Some(message::LinkContext::Channel(server, channel)),
            ) => into_channel_context.map(|into_channel_context| {
                Context::Channel(into_channel_context(server, channel))
            }),
            message::Link::ExpandMessage(_, _, None)
            | message::Link::ContractMessage(_, _, None) => {
                message.map(|message| Context::Message { message })
            }
            message::Link::GoToMessage(..) => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Entry {
    // user context
    IgnoreUser,
    UnignoreUser,
    Whois,
    Whowas,
    Query,
    SearchMessages,
    ToggleAccessLevelOp,
    ToggleAccessLevelVoice,
    SendFile,
    UserInfo,
    UserMetadata,
    HorizontalRule,
    CtcpRequestTime,
    CtcpRequestVersion,
    // url context
    CopyUrl,
    OpenUrl,
    HidePreview,
    ShowPreview,
    // channel context
    CopyChannel,
    OpenChannelInNewPane,
    OpenChannelInNewWindow,
    OpenChannelInFocusedPane,
    // timestamp context
    Timestamp,
    // not sent message context
    DeleteMessage,
    ResendMessage,
    // message context
    CopyMessage,
    TranslateMessage,
    CopyRedaction,
    Reply,
    AddReaction,
    Redact,
    HideWithRedaction,
    ShowRedactedMessage,
}

#[derive(Debug, Clone)]
pub enum UserAvatar<'a> {
    Pending,
    Loaded(&'a data::Image),
}

impl Entry {
    pub fn link_list<'a>(
        link: &'a message::Link,
        into_user_list: Option<impl Fn(&'a User) -> Vec<Self>>,
        into_url_list: Option<impl Fn(&'a str) -> Vec<Self>>,
        into_channel_list: Option<
            impl Fn(&'a Server, &'a target::Channel) -> Vec<Self>,
        >,
    ) -> Vec<Self> {
        match link {
            message::Link::User(_, user)
            | message::Link::ExpandMessage(
                _,
                _,
                Some(message::LinkContext::User(user)),
            )
            | message::Link::ContractMessage(
                _,
                _,
                Some(message::LinkContext::User(user)),
            ) => into_user_list
                .map_or(vec![], |into_user_list| into_user_list(user)),
            message::Link::Url(url)
            | message::Link::ExpandMessage(
                _,
                _,
                Some(message::LinkContext::Url(url)),
            )
            | message::Link::ContractMessage(
                _,
                _,
                Some(message::LinkContext::Url(url)),
            ) => {
                into_url_list.map_or(vec![], |into_url_list| into_url_list(url))
            }
            message::Link::Channel(server, channel, _)
            | message::Link::GoToMessage(
                buffer::Upstream::Channel(server, channel),
                _,
                _,
            )
            | message::Link::ExpandMessage(
                _,
                _,
                Some(message::LinkContext::Channel(server, channel)),
            )
            | message::Link::ContractMessage(
                _,
                _,
                Some(message::LinkContext::Channel(server, channel)),
            ) => into_channel_list.map_or(vec![], |into_channel_list| {
                into_channel_list(server, channel)
            }),
            message::Link::GoToMessage(..)
            | message::Link::ExpandMessage(..)
            | message::Link::ContractMessage(..) => vec![],
        }
    }

    pub fn not_sent_message_list(can_resend: bool) -> Vec<Self> {
        if can_resend {
            vec![Entry::DeleteMessage, Entry::ResendMessage]
        } else {
            vec![Entry::DeleteMessage]
        }
    }

    pub fn timestamp_list() -> Vec<Self> {
        vec![Entry::Timestamp]
    }

    pub fn message_list(
        has_redaction: bool,
        redaction_expanded: Option<bool>,
        can_send_reactions: bool,
        can_redact: bool,
        can_send_replies: bool,
    ) -> Vec<Self> {
        let mut entries = vec![];

        if let Some(redaction_expanded) = redaction_expanded {
            entries.push(if redaction_expanded {
                Entry::HideWithRedaction
            } else {
                Entry::ShowRedactedMessage
            });

            entries.push(Entry::HorizontalRule);
        }

        let (translate_on, reactions_on) =
            crate::screen::dashboard::load_feature_flags();

        entries.push(Entry::CopyMessage);
        if translate_on {
            entries.push(Entry::TranslateMessage);
        }
        if has_redaction {
            entries.push(Entry::CopyRedaction);
        }

        if can_send_replies
            || (can_send_reactions && reactions_on)
            || can_redact
        {
            entries.push(Entry::HorizontalRule);
        }

        if can_send_replies {
            entries.push(Entry::Reply);
        }

        if can_send_reactions && reactions_on {
            entries.push(Entry::AddReaction);
        }
        if can_redact {
            entries.push(Entry::Redact);
        }
        entries
    }

    pub fn channel_list(is_open: bool, is_focused: bool) -> Vec<Self> {
        let mut entries = vec![Entry::CopyChannel];

        if !is_open {
            entries.push(Entry::OpenChannelInNewPane);
            entries.push(Entry::OpenChannelInNewWindow);
        }

        if !is_focused {
            entries.push(Entry::OpenChannelInFocusedPane);
        }

        entries
    }

    pub fn url_list(preview_hidden: Option<bool>) -> Vec<Self> {
        let mut entries = vec![];

        entries.push(Entry::CopyUrl);
        entries.push(Entry::OpenUrl);

        if let Some(preview_hidden) = preview_hidden {
            entries.push(Entry::HorizontalRule);
            entries.push(if preview_hidden {
                Entry::ShowPreview
            } else {
                Entry::HidePreview
            });
        }

        entries
    }

    pub fn user_list(
        _is_channel: bool,
        _user_in_channel: Option<&User>,
        _our_user: Option<&User>,
        _file_transfer_enabled: bool,
        _has_metadata: bool,
        relayed_by: Option<&Nick>,
        _message_is_rerouted: bool,
    ) -> Vec<Self> {
        if relayed_by.is_some() {
            return vec![];
        }

        vec![Entry::SendFile, Entry::IgnoreUser, Entry::UnignoreUser]
    }

    pub fn view<'a>(
        self,
        context: Option<Context<'_>>,
        length: Length,
        config: &'a Config,
        theme: &'a Theme,
        selected: bool,
    ) -> Element<'a, Message> {
        context.map_or(row![].into(), |context| match (self, context) {
            (
                Entry::UserInfo,
                Context::User(UserContext {
                    user,
                    current_user,
                    relayed_by,
                    ..
                }),
            ) => user_info(
                current_user,
                relayed_by,
                user.nickname().to_owned(),
                length,
                config,
                theme,
            ),
            (
                Entry::UserMetadata,
                Context::User(UserContext {
                    user,
                    registry,
                    avatar,
                    ..
                }),
            ) => user_metadata(
                user,
                registry,
                avatar.as_ref(),
                config,
                theme,
                length,
            ),
            (Entry::HorizontalRule, _) => {
                if crate::screen::dashboard::terminal_skin_enabled() {
                    Space::new().width(0).height(0).into()
                } else {
                    match length {
                        Length::Fill => container(rule::horizontal(1))
                            .padding([0, 6])
                            .into(),
                        _ => Space::new().width(length).height(1).into(),
                    }
                }
            }
            (_, context) => self.as_label_and_message(&context, config).map_or(
                row![].into(),
                |(label, message)| {
                    menu_button(label, message, selected, length, theme, config)
                },
            ),
        })
    }

    pub fn as_label_and_message(
        &self,
        context: &Context<'_>,
        config: &Config,
    ) -> Option<(String, Option<Message>)> {
        match (self, context) {
            (Entry::Whois, Context::User(UserContext { server, user, .. })) => {
                Some((
                    "Whois".to_string(),
                    Some(Message::Whois(
                        (*server).clone(),
                        user.nickname().to_owned(),
                    )),
                ))
            }
            (
                Entry::Whowas,
                Context::User(UserContext { server, user, .. }),
            ) => Some((
                "Whowas".to_string(),
                Some(Message::Whowas(
                    (*server).clone(),
                    user.nickname().to_owned(),
                )),
            )),
            (
                Entry::SearchMessages,
                Context::User(UserContext { user, .. }),
            ) => Some((
                "Search messages".to_string(),
                Some(Message::SearchMessages(user.nickname().to_owned())),
            )),
            (
                Entry::IgnoreUser,
                Context::User(UserContext {
                    server,
                    channel,
                    user,
                    ..
                }),
            ) => Some((
                "Ignore".to_string(),
                Some(Message::IgnoreUser(
                    (*server).clone(),
                    channel.cloned(),
                    user.nickname().to_owned(),
                )),
            )),
            (
                Entry::UnignoreUser,
                Context::User(UserContext {
                    server,
                    channel,
                    user,
                    ..
                }),
            ) => Some((
                "Unignore".to_string(),
                Some(Message::UnignoreUser(
                    (*server).clone(),
                    channel.cloned(),
                    user.nickname().to_owned(),
                )),
            )),
            (Entry::Query, Context::User(UserContext { server, user, .. })) => {
                Some((
                    "Message".to_string(),
                    Some(Message::OpenTarget(
                        (*server).clone(),
                        target::Query::from(*user).into_target(),
                        config.actions.buffer.message_user,
                    )),
                ))
            }
            (
                Entry::ToggleAccessLevelOp,
                Context::User(UserContext {
                    server,
                    prefix,
                    channel,
                    user,
                    ..
                }),
            ) => {
                let operator_mode = prefix.iter().find_map(|prefix_map| {
                    (prefix_map.prefix == '@').then_some(prefix_map.mode)
                });

                if let (Some(channel), Some(operator_mode)) =
                    (channel, operator_mode)
                {
                    let is_op =
                        user.has_access_level(data::user::AccessLevel::Oper);
                    let prefix = if is_op { "-" } else { "+" };
                    let action = format!("{prefix}{operator_mode}");

                    Some((
                        format!(
                            "{} Op ({action})",
                            if is_op { "Take" } else { "Give" }
                        ),
                        Some(Message::ToggleAccessLevel(
                            (*server).clone(),
                            (*channel).clone(),
                            user.nickname().to_owned(),
                            action,
                        )),
                    ))
                } else {
                    None
                }
            }
            (
                Entry::ToggleAccessLevelVoice,
                Context::User(UserContext {
                    server,
                    prefix,
                    channel,
                    user,
                    ..
                }),
            ) => {
                let voice_mode = prefix.iter().find_map(|prefix_map| {
                    (prefix_map.prefix == '+').then_some(prefix_map.mode)
                });

                if let (Some(channel), Some(voice_mode)) = (channel, voice_mode)
                {
                    let has_voice =
                        user.has_access_level(data::user::AccessLevel::Voice);
                    let prefix = if has_voice { "-" } else { "+" };
                    let action = format!("{prefix}{voice_mode}");

                    Some((
                        format!(
                            "{} Voice ({action})",
                            if has_voice { "Take" } else { "Give" }
                        ),
                        Some(Message::ToggleAccessLevel(
                            (*server).clone(),
                            (*channel).clone(),
                            user.nickname().to_owned(),
                            action,
                        )),
                    ))
                } else {
                    None
                }
            }
            (
                Entry::SendFile,
                Context::User(UserContext { server, user, .. }),
            ) => Some((
                "Send File".to_string(),
                Some(Message::SendFile((*server).clone(), (*user).clone())),
            )),
            (
                Entry::CtcpRequestTime,
                Context::User(UserContext { server, user, .. }),
            ) => Some((
                "Local Time (TIME)".to_string(),
                Some(Message::CtcpRequest(
                    ctcp::Command::Time,
                    (*server).clone(),
                    user.nickname().to_owned(),
                    None,
                )),
            )),
            (
                Entry::CtcpRequestVersion,
                Context::User(UserContext { server, user, .. }),
            ) => Some((
                "Client (VERSION)".to_string(),
                Some(Message::CtcpRequest(
                    ctcp::Command::Version,
                    (*server).clone(),
                    user.nickname().to_owned(),
                    None,
                )),
            )),
            (Entry::CopyUrl, Context::Url(UrlContext { url, .. })) => Some((
                "Copy URL".to_string(),
                Some(Message::CopyText(url.to_string())),
            )),
            (Entry::OpenUrl, Context::Url(UrlContext { url, .. })) => Some((
                "Open URL".to_string(),
                Some(Message::OpenUrl(url.to_string())),
            )),
            (
                Entry::HidePreview,
                Context::Url(UrlContext { url, message, .. }),
            ) => Some((
                "Hide preview".to_string(),
                message.map(|message| {
                    Message::HidePreview(
                        preview_history(message),
                        message.history_id,
                        message.time,
                        url.to_string(),
                    )
                }),
            )),
            (
                Entry::ShowPreview,
                Context::Url(UrlContext { url, message, .. }),
            ) => Some((
                "Show preview".to_string(),
                message.map(|message| {
                    Message::ShowPreview(
                        preview_history(message),
                        message.history_id,
                        message.time,
                        url.to_string(),
                    )
                }),
            )),
            (
                Entry::CopyChannel,
                Context::Channel(ChannelContext { channel, .. }),
            ) => Some((
                "Copy channel".to_string(),
                Some(Message::CopyText(channel.to_string())),
            )),
            (
                Entry::OpenChannelInNewPane,
                Context::Channel(ChannelContext {
                    server, channel, ..
                }),
            ) => Some((
                "Open channel in new pane".to_string(),
                Some(Message::OpenTarget(
                    (*server).clone(),
                    channel.to_target(),
                    BufferAction::NewPane,
                )),
            )),
            (
                Entry::OpenChannelInNewWindow,
                Context::Channel(ChannelContext {
                    server, channel, ..
                }),
            ) => Some((
                "Open channel in new window".to_string(),
                Some(Message::OpenTarget(
                    (*server).clone(),
                    channel.to_target(),
                    BufferAction::NewWindow,
                )),
            )),
            (
                Entry::OpenChannelInFocusedPane,
                Context::Channel(ChannelContext {
                    server,
                    channel,
                    is_open,
                    ..
                }),
            ) => Some((
                if *is_open {
                    "Swap channel pane with current pane".to_string()
                } else {
                    "Replace current pane with channel".to_string()
                },
                Some(Message::OpenTarget(
                    (*server).clone(),
                    channel.to_target(),
                    BufferAction::ReplacePane,
                )),
            )),
            (Entry::Timestamp, Context::Timestamp(timestamp)) => Some((
                config.buffer.format_context_menu_timestamp(timestamp),
                Some(Message::CopyTimestamp(**timestamp)),
            )),
            (
                Entry::DeleteMessage,
                Context::NotSentMessage(time, history_id),
            ) => Some((
                "Delete Message".to_string(),
                Some(Message::DeleteMessage(**time, **history_id)),
            )),
            (
                Entry::ResendMessage,
                Context::NotSentMessage(time, history_id),
            ) => Some((
                "Re-send Message".to_string(),
                Some(Message::ResendMessage(**time, **history_id)),
            )),
            (
                Entry::CopyMessage,
                Context::Message { message, .. }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => Some((
                "Copy message".to_string(),
                Some(Message::CopyText(message.text().into_owned())),
            )),
            (
                Entry::TranslateMessage,
                Context::Message { message, .. }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => Some((
                "Traducir".to_string(),
                Some(Message::TranslateMessage(
                    message.history_id,
                    message.text().into_owned(),
                )),
            )),
            (
                Entry::CopyRedaction,
                Context::Message { message, .. }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => message.redaction.as_ref().map(|redaction| {
                (
                    "Copy redaction".to_string(),
                    Some(Message::CopyText(redaction.message())),
                )
            }),
            (
                Entry::Reply,
                Context::Message { message, .. }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => {
                message
                    .id
                    .as_ref()
                    .zip(message.user())
                    .map(|(msgid, user)| {
                        (
                            "Reply".to_string(),
                            Some(Message::Reply {
                                msgid: msgid.clone(),
                                time: message.time,
                                to_nick: user.nickname().to_owned(),
                            }),
                        )
                    })
            }
            (
                Entry::AddReaction,
                Context::Message { message }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => message.id.as_ref().map(|msgid| {
                (
                    "Add reaction".to_string(),
                    Some(Message::OpenReactionModal(
                        msgid.clone(),
                        message.time,
                    )),
                )
            }),
            (
                Entry::Redact,
                Context::Message { message, .. }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => message.id.as_ref().map(|msgid| {
                (
                    "Redact message".to_string(),
                    Some(Message::Redact(msgid.clone())),
                )
            }),
            (
                Entry::HideWithRedaction,
                Context::Message { message, .. }
                | Context::User(UserContext {
                    message: Some(message),
                    ..
                })
                | Context::Url(UrlContext {
                    message: Some(message),
                    ..
                })
                | Context::Channel(ChannelContext {
                    message: Some(message),
                    ..
                }),
            ) => Some((
                "Hide with redaction".to_string(),
                Some(Message::ContractMessage(
                    message.time,
                    message.history_id,
                )),
            )),
            (Entry::ShowRedactedMessage, Context::Message { message, .. }) => {
                Some((
                    "Show redacted message".to_string(),
                    Some(Message::ExpandMessage(
                        message.time,
                        message.history_id,
                    )),
                ))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Whois(Server, Nick),
    Whowas(Server, Nick),
    SearchMessages(Nick),
    IgnoreUser(Server, Option<target::Channel>, Nick),
    UnignoreUser(Server, Option<target::Channel>, Nick),
    OpenTarget(Server, Target, BufferAction),
    ToggleAccessLevel(Server, target::Channel, Nick, String),
    SendFile(Server, User),
    InsertNickname(Nick),
    PrependNickname(Nick),
    CtcpRequest(ctcp::Command, Server, Nick, Option<String>),
    CopyText(String),
    CopySelection,
    TranslateMessage(history::Id, String),
    SelectNick(Nick),
    SelectNickOnly(Nick),
    SelectAndMentionNick(Nick),
    OpenUrl(String),
    HidePreview(Option<history::Kind>, history::Id, message::Time, String),
    ShowPreview(Option<history::Kind>, history::Id, message::Time, String),
    CopyTimestamp(Timestamp),
    #[allow(clippy::enum_variant_names)]
    DeleteMessage(message::Time, history::Id),
    #[allow(clippy::enum_variant_names)]
    ResendMessage(message::Time, history::Id),
    OpenReactionModal(message::Id, message::Time),
    Redact(message::Id),
    RedactDirect(message::Id),
    HideLocalMessage(history::Id),
    RestoreNextHiddenMessage(history::Id),
    Reply {
        msgid: message::Id,
        time: message::Time,
        to_nick: Nick,
    },
    LoadUserAvatar(Server, url::Url),
    Link(message::Link),
    #[allow(clippy::enum_variant_names)]
    ExpandMessage(message::Time, history::Id),
    #[allow(clippy::enum_variant_names)]
    ContractMessage(message::Time, history::Id),
}

#[derive(Debug, Clone)]
pub enum Event {
    SendWhois(Server, Nick),
    SendWhowas(Server, Nick),
    SearchMessages(Nick),
    IgnoreUser(Server, Option<target::Channel>, Nick),
    UnignoreUser(Server, Option<target::Channel>, Nick),
    OpenTarget(Server, Target, BufferAction),
    ToggleAccessLevel(Server, target::Channel, Nick, String),
    SendFile(Server, User),
    InsertNickname(Nick),
    PrependNickname(Nick),
    CtcpRequest(ctcp::Command, Server, Nick, Option<String>),
    CopyText(String),
    CopySelection,
    TranslateMessage(history::Id, String),
    SelectNick(Nick),
    SelectNickOnly(Nick),
    SelectAndMentionNick(Nick),
    OpenUrl(String),
    HidePreview(Option<history::Kind>, history::Id, message::Time, String),
    ShowPreview(Option<history::Kind>, history::Id, message::Time, String),
    CopyTimestamp(Timestamp),
    DeleteMessage(message::Time, history::Id),
    ResendMessage(message::Time, history::Id),
    OpenReactionModal(message::Id, message::Time),
    RedactMessage(message::Id),
    RedactMessageDirect(message::Id),
    Reply {
        msgid: message::Id,
        time: message::Time,
        to_nick: Nick,
    },
    LoadUserAvatar(Server, url::Url),
    ExpandMessage(message::Time, history::Id),
    ContractMessage(message::Time, history::Id),
}

pub fn update(message: Message) -> Option<Event> {
    match message {
        Message::Whois(server, nick) => Some(Event::SendWhois(server, nick)),
        Message::Whowas(server, nick) => Some(Event::SendWhowas(server, nick)),
        Message::SearchMessages(nick) => Some(Event::SearchMessages(nick)),
        Message::IgnoreUser(server, channel, nick) => {
            Some(Event::IgnoreUser(server, channel, nick))
        }
        Message::UnignoreUser(server, channel, nick) => {
            Some(Event::UnignoreUser(server, channel, nick))
        }
        Message::OpenTarget(server, target, buffer_action) => {
            Some(Event::OpenTarget(server, target, buffer_action))
        }
        Message::ToggleAccessLevel(server, target, nick, mode) => {
            Some(Event::ToggleAccessLevel(server, target, nick, mode))
        }
        Message::SendFile(server, user) => Some(Event::SendFile(server, user)),
        Message::InsertNickname(nick) => Some(Event::InsertNickname(nick)),
        Message::PrependNickname(nick) => Some(Event::PrependNickname(nick)),
        Message::CtcpRequest(command, server, nick, params) => {
            Some(Event::CtcpRequest(command, server, nick, params))
        }
        Message::CopyText(text) => Some(Event::CopyText(text)),
        Message::CopySelection => Some(Event::CopySelection),
        Message::TranslateMessage(id, text) => {
            Some(Event::TranslateMessage(id, text))
        }
        Message::SelectNick(nick) => Some(Event::SelectNick(nick)),
        Message::SelectNickOnly(nick) => Some(Event::SelectNickOnly(nick)),
        Message::SelectAndMentionNick(nick) => {
            Some(Event::SelectAndMentionNick(nick))
        }
        Message::OpenUrl(url) => Some(Event::OpenUrl(url)),
        Message::HidePreview(kind, history_id, time, url) => {
            Some(Event::HidePreview(kind, history_id, time, url))
        }
        Message::ShowPreview(kind, history_id, time, url) => {
            Some(Event::ShowPreview(kind, history_id, time, url))
        }
        Message::CopyTimestamp(timestamp) => {
            Some(Event::CopyTimestamp(timestamp))
        }
        Message::DeleteMessage(time, history_id) => {
            Some(Event::DeleteMessage(time, history_id))
        }
        Message::ResendMessage(time, history_id) => {
            Some(Event::ResendMessage(time, history_id))
        }
        Message::OpenReactionModal(msgid, time) => {
            Some(Event::OpenReactionModal(msgid, time))
        }
        Message::Redact(msgid) => Some(Event::RedactMessage(msgid)),
        Message::RedactDirect(msgid) => Some(Event::RedactMessageDirect(msgid)),
        Message::HideLocalMessage(_) | Message::RestoreNextHiddenMessage(_) => {
            None
        }
        Message::Reply {
            msgid,
            time,
            to_nick,
        } => Some(Event::Reply {
            msgid,
            time,
            to_nick,
        }),
        Message::LoadUserAvatar(server, url) => {
            Some(Event::LoadUserAvatar(server, url))
        }
        Message::Link(message::Link::Url(url)) => Some(Event::OpenUrl(url)),
        Message::Link(_) => None,
        Message::ExpandMessage(time, history_id) => {
            Some(Event::ExpandMessage(time, history_id))
        }
        Message::ContractMessage(time, history_id) => {
            Some(Event::ContractMessage(time, history_id))
        }
    }
}

#[derive(Default)]
struct MessageClickState {
    press_pos: Option<iced::Point>,
    last_click_time: Option<std::time::Instant>,
    middle_press_time: Option<std::time::Instant>,
}

pub fn message<'a, M>(
    content: impl Into<Element<'a, M>>,
    message: &'a message::MessageDisplay,
    _can_send_replies: bool,
    _can_send_reactions: bool,
    can_redact: bool,
    _config: &'a Config,
    _theme: &'a Theme,
) -> Element<'a, M>
where
    M: From<Message> + 'a,
{
    if matches!(message.inner.source, message::Source::Internal(_)) {
        return content.into();
    }

    let text_for_copy = message.inner.text().into_owned();
    let text_for_translate = text_for_copy.clone();
    let history_id = message.inner.history_id;
    let _ = can_redact;

    decorate(content)
        .update(
            move |state: &mut MessageClickState,
                  inner: &mut Element<'a, M>,
                  tree: &mut iced::advanced::widget::Tree,
                  event: &iced::Event,
                  layout: iced::advanced::Layout,
                  cursor: mouse::Cursor,
                  renderer: &Renderer,
                  shell: &mut iced::advanced::Shell<'_, M>,
                  viewport: &iced::Rectangle| {
                inner.as_widget_mut().update(
                    tree, event, layout, cursor, renderer, shell, viewport,
                );

                match event {
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Left,
                        ..
                    }) => {
                        if cursor.is_over(layout.bounds()) {
                            state.press_pos = cursor.position();
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Left,
                    )) => {
                        if let Some(start) = state.press_pos.take() {
                            let now = std::time::Instant::now();
                            let is_multi_click =
                                state.last_click_time.is_some_and(|prev| {
                                    now.duration_since(prev)
                                        < std::time::Duration::from_millis(400)
                                });
                            state.last_click_time = Some(now);

                            let dragged = cursor
                                .position()
                                .is_some_and(|end| end.distance(start) > 4.0);

                            if dragged || is_multi_click {
                                shell.publish(M::from(Message::CopySelection));
                            } else if cursor.is_over(layout.bounds()) {
                                shell.publish(M::from(Message::CopyText(
                                    text_for_copy.clone(),
                                )));
                            }
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Right,
                        ..
                    }) => {
                        let (translate_on, _) =
                            crate::screen::dashboard::load_feature_flags();
                        if translate_on
                            && cursor.is_over(layout.bounds())
                            && !shell.is_event_captured()
                        {
                            shell.publish(M::from(Message::TranslateMessage(
                                history_id,
                                text_for_translate.clone(),
                            )));
                            shell.capture_event();
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Middle,
                        ..
                    }) => {
                        if cursor.is_over(layout.bounds())
                            && !shell.is_event_captured()
                        {
                            state.middle_press_time =
                                Some(std::time::Instant::now());
                            shell.capture_event();
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Middle,
                    )) => {
                        if let Some(pressed_at) = state.middle_press_time.take()
                            && cursor.is_over(layout.bounds())
                            && !shell.is_event_captured()
                        {
                            if pressed_at.elapsed()
                                >= std::time::Duration::from_secs(1)
                            {
                                shell.publish(M::from(
                                    Message::RestoreNextHiddenMessage(
                                        history_id,
                                    ),
                                ));
                            } else {
                                shell.publish(M::from(
                                    Message::HideLocalMessage(history_id),
                                ));
                            }
                            shell.capture_event();
                        }
                    }
                    _ => {}
                }
            },
        )
        .into()
}

pub fn preview<'a, M>(
    content: impl Into<Element<'a, M>>,
    url: &'a str,
    message: &'a message::MessageDisplay,
    append_entries: Vec<Entry>,
    config: &'a Config,
    theme: &'a Theme,
) -> Element<'a, M>
where
    M: From<Message> + 'a,
{
    let mut entries = Entry::url_list(Some(false));

    if !append_entries.is_empty() {
        entries.push(Entry::HorizontalRule);

        entries.extend(append_entries);
    }

    context_menu(
        context_menu::MouseButton::Right,
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        None,
        content,
        entries,
        move |entry, length| {
            entry
                .view(
                    Some(Context::Url(UrlContext {
                        url,
                        message: Some(&message.inner),
                    })),
                    length,
                    config,
                    theme,
                    false,
                )
                .map(M::from)
        },
    )
    .into()
}

pub fn user<'a>(
    content: impl Into<Element<'a, Message>>,
    server: &'a Server,
    prefix: &'a [isupport::PrefixMap],
    channel: Option<&'a target::Channel>,
    registry: &'a dyn metadata::Registry,
    previews: &'a preview::Collection,
    user: &'a User,
    current_user: Option<&'a User>,
    our_user: Option<&'a User>,
    relayed_by: Option<&'a Nick>,
    config: &'a Config,
    theme: &'a Theme,
    click: &'a NicknameClickAction,
) -> Element<'a, Message> {
    let entries = Entry::user_list(
        channel.is_some(),
        current_user,
        our_user,
        config.file_transfer.enabled,
        has_user_metadata(user, registry, config),
        relayed_by,
        false,
    );

    user_with_entries(
        content,
        server,
        prefix,
        channel,
        registry,
        previews,
        user,
        current_user,
        relayed_by,
        config,
        theme,
        click,
        entries,
        false,
    )
}

pub fn user_selectable<'a>(
    content: impl Into<Element<'a, Message>>,
    server: &'a Server,
    prefix: &'a [isupport::PrefixMap],
    channel: Option<&'a target::Channel>,
    registry: &'a dyn metadata::Registry,
    previews: &'a preview::Collection,
    user: &'a User,
    current_user: Option<&'a User>,
    our_user: Option<&'a User>,
    relayed_by: Option<&'a Nick>,
    config: &'a Config,
    theme: &'a Theme,
    click: &'a NicknameClickAction,
) -> Element<'a, Message> {
    let entries = Entry::user_list(
        channel.is_some(),
        current_user,
        our_user,
        config.file_transfer.enabled,
        has_user_metadata(user, registry, config),
        relayed_by,
        false,
    );

    user_with_entries(
        content,
        server,
        prefix,
        channel,
        registry,
        previews,
        user,
        current_user,
        relayed_by,
        config,
        theme,
        click,
        entries,
        true,
    )
}

pub fn rerouted_message_user<'a>(
    content: impl Into<Element<'a, Message>>,
    server: &'a Server,
    prefix: &'a [isupport::PrefixMap],
    registry: &'a dyn metadata::Registry,
    previews: &'a preview::Collection,
    user: &'a User,
    config: &'a Config,
    theme: &'a Theme,
    click: &'a NicknameClickAction,
) -> Element<'a, Message> {
    user_with_entries(
        content,
        server,
        prefix,
        None,
        registry,
        previews,
        user,
        None,
        None,
        config,
        theme,
        click,
        vec![Entry::Whois],
        false,
    )
}

fn user_with_entries<'a>(
    content: impl Into<Element<'a, Message>>,
    server: &'a Server,
    prefix: &'a [isupport::PrefixMap],
    channel: Option<&'a target::Channel>,
    registry: &'a dyn metadata::Registry,
    previews: &'a preview::Collection,
    user: &'a User,
    current_user: Option<&'a User>,
    relayed_by: Option<&'a Nick>,
    config: &'a Config,
    theme: &'a Theme,
    _click: &'a NicknameClickAction,
    entries: Vec<Entry>,
    select_on_click: bool,
) -> Element<'a, Message> {
    let srv_open = server.clone();
    let query_target = target::Query::from(user).into_target();
    let open_action = config.actions.buffer.message_user;
    let nick_prepend = user.nickname().to_owned();
    let srv_ignore = server.clone();
    let ch_ignore = channel.cloned();
    let nick_ignore = user.nickname().to_owned();

    let interactive = decorate(content).update(
        move |(left_pressed_at, fired_hold): &mut (
            Option<std::time::Instant>,
            bool,
        ),
              inner: &mut Element<'a, Message>,
              tree: &mut iced::advanced::widget::Tree,
              event: &iced::Event,
              layout: iced::advanced::Layout,
              cursor: mouse::Cursor,
              renderer: &Renderer,
              shell: &mut iced::advanced::Shell<'_, Message>,
              viewport: &iced::Rectangle| {
            inner
                .as_widget_mut()
                .update(tree, event, layout, cursor, renderer, shell, viewport);

            const HOLD_DURATION: std::time::Duration =
                std::time::Duration::from_millis(500);

            if let Some(start) = *left_pressed_at
                && !*fired_hold
                && start.elapsed() >= HOLD_DURATION
            {
                *fired_hold = true;
                *left_pressed_at = None;
                shell.publish(Message::PrependNickname(nick_prepend.clone()));
                shell.capture_event();
                return;
            }

            match event {
                iced::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Left,
                    ..
                }) => {
                    if cursor.is_over(layout.bounds())
                        && !shell.is_event_captured()
                    {
                        *left_pressed_at = Some(std::time::Instant::now());
                        *fired_hold = false;
                        shell.capture_event();
                    }
                }
                iced::Event::Mouse(mouse::Event::ButtonReleased(
                    mouse::Button::Left,
                )) => {
                    if let Some(start) = left_pressed_at.take() {
                        if !*fired_hold && cursor.is_over(layout.bounds()) {
                            if start.elapsed() >= HOLD_DURATION {
                                shell.publish(Message::PrependNickname(
                                    nick_prepend.clone(),
                                ));
                            } else if select_on_click {
                                shell.publish(Message::SelectNick(
                                    nick_prepend.clone(),
                                ));
                            } else {
                                shell.publish(Message::OpenTarget(
                                    srv_open.clone(),
                                    query_target.clone(),
                                    open_action,
                                ));
                            }
                        }
                        *fired_hold = false;
                        shell.capture_event();
                    }
                }
                iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                    if left_pressed_at.is_some()
                        && !cursor.is_over(layout.bounds())
                    {
                        *left_pressed_at = None;
                        *fired_hold = false;
                    }
                }
                iced::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Middle,
                    ..
                }) => {
                    if cursor.is_over(layout.bounds())
                        && !shell.is_event_captured()
                    {
                        shell.publish(Message::IgnoreUser(
                            srv_ignore.clone(),
                            ch_ignore.clone(),
                            nick_ignore.clone(),
                        ));
                        shell.capture_event();
                    }
                }
                iced::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Right,
                    ..
                }) => {
                    if select_on_click
                        && cursor.is_over(layout.bounds())
                        && !shell.is_event_captured()
                    {
                        shell.publish(Message::SelectNickOnly(
                            nick_prepend.clone(),
                        ));
                    }
                }
                _ => {}
            }
        },
    );

    let avatar_size = config.metadata.avatar_size();
    let avatar = user_avatar(user, registry, previews, avatar_size);

    context_menu(
        context_menu::MouseButton::Right,
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        Some(mouse::Interaction::Pointer),
        interactive,
        entries,
        move |entry, length| {
            entry.view(
                Some(Context::User(UserContext {
                    server,
                    prefix,
                    channel,
                    registry,
                    avatar: avatar.clone(),
                    user,
                    current_user,
                    relayed_by,
                    message: None,
                })),
                length,
                config,
                theme,
                false,
            )
        },
    )
    .into()
}

pub fn timestamp<'a>(
    content: impl Into<Element<'a, Message>>,
    timestamp: &'a Timestamp,
    config: &'a Config,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let entries = Entry::timestamp_list();

    context_menu(
        context_menu::MouseButton::default(),
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        None,
        content,
        entries,
        move |entry, length| {
            entry.view(
                Some(Context::Timestamp(timestamp)),
                length,
                config,
                theme,
                false,
            )
        },
    )
    .into()
}

#[allow(dead_code)]
pub fn not_sent_message<'a>(
    content: impl Into<Element<'a, Message>>,
    time: &'a message::Time,
    history_id: &'a history::Id,
    can_resend: bool,
    config: &'a Config,
    theme: &'a Theme,
) -> Element<'a, Message> {
    let entries = Entry::not_sent_message_list(can_resend);

    context_menu(
        context_menu::MouseButton::Left,
        context_menu::Anchor::Cursor,
        context_menu::ToggleBehavior::KeepOpen,
        Some(mouse::Interaction::Pointer),
        content,
        entries,
        move |entry, length| {
            entry.view(
                Some(Context::NotSentMessage(time, history_id)),
                length,
                config,
                theme,
                false,
            )
        },
    )
    .into()
}

pub(crate) fn menu_button<'a, M: Clone + 'a>(
    content: String,
    message: Option<M>,
    selected: bool,
    length: Length,
    theme: &Theme,
    config: &Config,
) -> Element<'a, M> {
    let text_style = if message.is_some() {
        theme::text::primary
    } else {
        theme::text::secondary
    };

    button(
        text(content)
            .style(text_style)
            .font_maybe(theme::font_style::primary(theme).map(font::get)),
    )
    .padding(config.context_menu.padding.entry)
    .width(length)
    .on_press_maybe(message)
    .style(move |theme, status| {
        theme::button::context_menu_entry(theme, status, selected)
    })
    .into()
}

fn right_justified_padding(config: &Config) -> Padding {
    let padding = config.context_menu.padding.entry;
    Padding::from(padding)
        .right(f32::from(padding[1]) + double_pass::horizontal_expansion())
}

fn user_info<'a>(
    current_user: Option<&User>,
    relayed_by: Option<&Nick>,
    nickname: Nick,
    length: Length,
    config: &Config,
    theme: &Theme,
) -> Element<'a, Message> {
    let state = if let Some(relayed_by) = relayed_by {
        Some(format!("Relayed by {relayed_by}"))
    } else if current_user.is_some_and(User::is_away) {
        Some("Away".to_string())
    } else if current_user.is_none() {
        Some("Offline".to_string())
    } else {
        None
    };
    let state = state.map(|state| {
        text(format!("({state})"))
            .style(theme::text::secondary)
            .font_maybe(theme::font_style::secondary(theme).map(font::get))
            .width(length)
    });

    let user_away_alpha = config
        .buffer
        .nickname
        .away
        .alpha(current_user.is_some_and(User::is_away));
    let user_is_offline = current_user.is_none() && relayed_by.is_none();
    let user_offline_style =
        config.buffer.nickname.offline.style(user_is_offline);
    let style = theme::text::nickname(
        theme,
        &config.buffer.nickname.color,
        Some(nickname.seed()),
        config.buffer.nickname.color_override(nickname.as_str()),
        user_away_alpha,
        user_offline_style,
    );

    let nickname = text(nickname.to_string()).style(move |_| style).font_maybe(
        theme::font_style::nickname(theme, user_is_offline).map(font::get),
    );

    column![
        container(row![nickname, state].width(length).spacing(4))
            .padding(right_justified_padding(config))
    ]
    .into()
}

pub fn has_user_metadata(
    user: &User,
    registry: &dyn metadata::Registry,
    config: &Config,
) -> bool {
    if !config.context_menu.show_user_metadata {
        return false;
    }

    let query = target::Query::from(user);

    config.metadata.preferred_keys.iter().copied().any(|key| {
        registry
            .get_user(&query, key)
            .is_some_and(|value| !value.is_empty())
    })
}

fn user_metadata<'a>(
    user: &User,
    registry: &dyn metadata::Registry,
    avatar: Option<&UserAvatar>,
    config: &Config,
    theme: &'a Theme,
    length: Length,
) -> Element<'a, Message> {
    let query = target::Query::from(user);
    let avatar_size = config.metadata.avatar.size;
    let avatar: Option<Element<'a, Message>> = avatar.map(|avatar| {
        let content: Element<'a, Message> = match avatar {
            UserAvatar::Loaded(data) => {
                container(image::from_data(data, true, ContentFit::Cover))
                    .width(f32::from(avatar_size))
                    .height(f32::from(avatar_size))
                    .into()
            }
            UserAvatar::Pending => avatar_placeholder(avatar_size),
        };

        container(content)
            .width(Length::Fixed(f32::from(avatar_size)))
            .height(Length::Fixed(f32::from(avatar_size)))
            .into()
    });
    let rows = config
        .metadata
        .preferred_keys
        .iter()
        .copied()
        .filter(|key| !matches!(key, metadata::Key::Avatar))
        .filter_map(|key| {
            registry
                .get_user(&query, key)
                .filter(|value| !value.is_empty())
                .map(|value| (key, value))
        })
        .map(|(key, value)| {
            match key {
                metadata::Key::Homepage => Url::parse(value).ok().map(|url| {
                    selectable_rich_text::<
                        Message,
                        message::Link,
                        (),
                        Theme,
                        Renderer,
                    >(vec![
                        if config.display.decode_urls {
                            span(data::url::display(&url).to_string())
                        } else {
                            span(value.to_string())
                        }
                        .color(theme.styles().buffer.url.color)
                        .link(message::Link::Url(url.as_str().to_string())),
                        span(format!(" ({key})")),
                    ])
                    .on_link(Message::Link)
                    .style(theme::selectable_text::secondary)
                    .font_maybe(
                        theme::font_style::secondary(theme).map(font::get),
                    )
                    .width(length)
                    .into()
                }),
                metadata::Key::Color => {
                    Color::from_str(value).ok().map(|color| {
                        row![
                            color_dot(color),
                            selectable_text(format!("{value} ({key})"))
                                .style(theme::selectable_text::secondary)
                                .font_maybe(
                                    theme::font_style::secondary(theme)
                                        .map(font::get),
                                )
                        ]
                        .spacing(5)
                        .align_y(alignment::Vertical::Center)
                        .width(length)
                        .into()
                    })
                }
                _ => None,
            }
            .unwrap_or(
                selectable_text(format!("{value} ({key})"))
                    .style(theme::selectable_text::secondary)
                    .font_maybe(
                        theme::font_style::secondary(theme).map(font::get),
                    )
                    .width(length)
                    .into(),
            )
        });

    let rows = column(rows).spacing(2);
    let content = if let Some(avatar) = avatar {
        column![avatar, rows].spacing(6)
    } else {
        column![rows]
    };

    content.padding(right_justified_padding(config)).into()
}

pub fn user_avatar<'a>(
    user: &User,
    registry: &dyn metadata::Registry,
    previews: &'a preview::Collection,
    size: Option<u16>,
) -> Option<UserAvatar<'a>> {
    let size = size?;

    metadata::avatar_url(user, registry, size).map(|url| {
        match previews.get(&url) {
            Some(preview::State::Loaded(preview)) => {
                if let Some(image) = preview.image() {
                    UserAvatar::Loaded(image)
                } else {
                    UserAvatar::Pending
                }
            }
            _ => UserAvatar::Pending,
        }
    })
}

fn avatar_placeholder<'a>(size: u16) -> Element<'a, Message> {
    center(icon::people().size(16).style(theme::text::secondary))
        .width(Length::Fixed(f32::from(size)))
        .height(Length::Fixed(f32::from(size)))
        .style(|theme| {
            let general = theme.styles().general;
            let text = theme.styles().text;

            container::Style {
                background: Some(Background::Color(general.background)),
                border: Border {
                    radius: 4.0.into(),
                    width: 0.5,
                    color: text.secondary.color,
                },
                ..Default::default()
            }
        })
        .into()
}

fn preview_history(message: &message::Message) -> Option<history::Kind> {
    match &message.target {
        message::Target::ChannelMonitor {
            server, channel, ..
        } => Some(history::Kind::Channel(server.clone(), channel.clone())),
        _ => None,
    }
}
