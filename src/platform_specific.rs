use data::Config;
use data::config::{platform_specific, sidebar};

/// Returns the content padding based on platform and configuration..
pub fn content_padding(config: &Config) -> u32 {
    // On macOS the content is either embedded into titlebar or padded below it.
    if cfg!(target_os = "macos") {
        let padding = match config.platform_specific.macos.content_padding {
            platform_specific::TitlebarPadding::EmbeddedContent => 0,
            platform_specific::TitlebarPadding::PaddedContent => 20,
        };

        match config.sidebar.position {
            sidebar::Position::Left => padding,
            sidebar::Position::Right => padding,
            sidebar::Position::Top => padding,
            sidebar::Position::Bottom => 0,
        }
    } else {
        0
    }
}

#[cfg(target_os = "linux")]
pub fn update_unread_pm_badge(count: i64) -> iced::Task<()> {
    iced::Task::perform(
        async move {
            let Ok(conn) = zbus::Connection::session().await else {
                return;
            };
            let mut props = std::collections::HashMap::<
                &str,
                zbus::zvariant::Value<'_>,
            >::new();
            props.insert("count", zbus::zvariant::Value::from(count));
            props.insert(
                "count-visible",
                zbus::zvariant::Value::from(count > 0),
            );
            props.insert("urgent", zbus::zvariant::Value::from(count > 0));

            let _ = conn
                .emit_signal(
                    None::<&str>,
                    "/org/squidowl/halloy",
                    "com.canonical.Unity.LauncherEntry",
                    "Update",
                    &("application://org.squidowl.halloy.desktop", props),
                )
                .await;
        },
        |()| (),
    )
}

#[cfg(not(target_os = "linux"))]
pub fn update_unread_pm_badge(_count: i64) -> iced::Task<()> {
    iced::Task::none()
}

pub fn popped_out_window_padding(config: &Config) -> u32 {
    if cfg!(target_os = "macos") {
        match config.platform_specific.macos.content_padding {
            platform_specific::TitlebarPadding::EmbeddedContent => 30,
            platform_specific::TitlebarPadding::PaddedContent => 0,
        }
    } else {
        0
    }
}

/// Returns the sidebar padding based on platform and configuration..
pub fn sidebar_padding(config: &Config) -> u32 {
    if cfg!(target_os = "macos") {
        let padding = match config.platform_specific.macos.sidebar_padding {
            platform_specific::TitlebarPadding::EmbeddedContent => 0,
            platform_specific::TitlebarPadding::PaddedContent => 20,
        };

        match config.sidebar.position {
            sidebar::Position::Left => padding,
            sidebar::Position::Right => padding,
            sidebar::Position::Top => padding,
            sidebar::Position::Bottom => 0,
        }
    } else {
        0
    }
}
