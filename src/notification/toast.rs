use data::config::actions::NotificationAction;
#[cfg(target_os = "linux")]
use image::EncodableLayout;
use notify_rust::Notification;
#[cfg(target_os = "linux")]
use notify_rust::NotificationResponse;

#[cfg(target_os = "macos")]
pub fn prepare() {
    match notify_rust::set_application(data::environment::APPLICATION_ID) {
        Ok(()) => {}
        Err(error) => {
            log::error!("error preparing notification backend: {error}");
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn prepare() {}

pub struct Toast {
    #[allow(dead_code)]
    notification: Notification,
    #[cfg(target_os = "linux")]
    fallback_summary: String,
    #[cfg(target_os = "linux")]
    fallback_body: String,
}

impl Toast {
    pub fn new(
        title: &str,
        subtitle: Option<&str>,
        body: &str,
        has_buffer_context: bool,
        notification_action: NotificationAction,
    ) -> Self {
        let mut notification = notify_rust::Notification::new();

        notification.body(body);

        #[cfg(not(target_os = "macos"))]
        let formatted_summary = if let Some(subtitle) = subtitle {
            format!("{title} ({subtitle})")
        } else {
            title.to_string()
        };

        #[cfg(target_os = "macos")]
        {
            notification.summary(title);
            if let Some(subtitle) = subtitle {
                notification.subtitle(subtitle);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            notification.summary(&formatted_summary);
            notification.appname("IRClassic");
            notification.icon(data::environment::APPLICATION_ID);
        }
        #[cfg(target_os = "linux")]
        {
            let is_cosmic = std::env::var("XDG_CURRENT_DESKTOP")
                .is_ok_and(|d| d.to_ascii_lowercase().contains("cosmic"));

            if !is_cosmic
                && let Some(logo) = image::load_from_memory_with_format(
                    include_bytes!("../../assets/logo.png"),
                    image::ImageFormat::Png,
                )
                .ok()
                .and_then(|image| {
                    image.as_rgba8().and_then(|image| {
                        notify_rust::Image::from_rgba(
                            image.width().try_into().unwrap_or_default(),
                            image.height().try_into().unwrap_or_default(),
                            image.as_bytes().to_vec(),
                        )
                        .ok()
                    })
                })
            {
                notification.image_data(logo);
            }
        }
        #[cfg(target_os = "windows")]
        {
            notification.app_id(data::environment::APPLICATION_ID);
        }

        match notification_action {
            NotificationAction::ActivateApplication => {
                notification.action("default", "Open Halloy");
                if has_buffer_context {
                    notification.action("open_buffer", "Open Buffer");
                }
            }
            NotificationAction::OpenBuffer => {
                if has_buffer_context {
                    notification.action("default", "Open Buffer");
                }
            }
        }

        Self {
            notification: notification.finalize(),
            #[cfg(target_os = "linux")]
            fallback_summary: formatted_summary,
            #[cfg(target_os = "linux")]
            fallback_body: body.to_string(),
        }
    }

    #[cfg(target_os = "linux")]
    pub async fn show_and_wait_for_response(
        self,
        _default_action: NotificationAction,
    ) -> Option<Action> {
        let Self {
            notification: _,
            fallback_summary,
            fallback_body,
        } = self;

        let _ = tokio::process::Command::new("notify-send")
            .args([
                "-a",
                "IRClassic",
                "-i",
                data::environment::APPLICATION_ID,
                &fallback_summary,
                &fallback_body,
            ])
            .status()
            .await;

        None
    }

    #[cfg(not(target_os = "linux"))]
    pub fn show(self) {
        if let Err(error) = self.notification.show() {
            log::error!("error showing toast: {error}");
        }
    }

    #[cfg(target_os = "linux")]
    #[allow(dead_code)]
    fn handle_response(
        response: &NotificationResponse,
        default_action: NotificationAction,
        action: &mut Option<Action>,
    ) {
        match response {
            NotificationResponse::Default => match default_action {
                NotificationAction::ActivateApplication => {
                    *action = Some(Action::ActivateApplication);
                }
                NotificationAction::OpenBuffer => {
                    *action = Some(Action::OpenBuffer);
                }
            },
            NotificationResponse::Action(response_action)
                if response_action == "open_buffer" =>
            {
                *action = Some(Action::OpenBuffer);
            }
            NotificationResponse::Action(_)
            | NotificationResponse::Reply(_)
            | NotificationResponse::Closed(_) => {
                *action = Some(Action::Dismiss);
            }
        }
    }
}

#[derive(Debug, Copy, Clone)]
pub enum Action {
    ActivateApplication,
    OpenBuffer,
    Dismiss,
}
