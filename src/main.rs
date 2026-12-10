mod cast;
mod discovery;
mod plugin;
mod stream;

use cosmic::{
    iced::{
        Length, Size, Subscription,
        platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup},
        window::Id,
    },
    prelude::*,
    widget,
};
use plugin::{ReceiverInfo, Status};
use std::{
    process::{Command, Stdio},
    time::Duration,
};

fn main() -> cosmic::iced::Result {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => cosmic::applet::run::<CastApplet>(false),
        Some("--window") => cosmic::app::run::<CastApplet>(
            cosmic::app::Settings::default()
                .size(Size::new(420.0, 360.0))
                .exit_on_close(false)
                .is_daemon(false),
            true,
        ),
        Some("--open") => {
            if let Err(error) = open_window() {
                eprintln!("Cannot open COSMIC Cast: {error}");
                std::process::exit(1);
            }
            Ok(())
        }
        Some("plugin") => run_plugin(plugin::cli(&args[1..])),
        Some("--plugin-service") => run_plugin(plugin::serve()),
        Some("--version") => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help") => {
            println!("Usage: cosmic-ext-cast-applet [--open | --version]");
            println!(
                "       cosmic-ext-cast-applet plugin discover | start RECEIVER_ID | stop [SESSION_ID] | status"
            );
            Ok(())
        }
        Some(_) => {
            eprintln!("Unknown argument. See --help.");
            std::process::exit(2);
        }
    }
}

fn run_plugin(task: impl Future<Output = Result<(), String>>) -> cosmic::iced::Result {
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())
        .and_then(|runtime| runtime.block_on(task));
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
    Ok(())
}

fn open_window() -> std::io::Result<()> {
    Command::new(std::env::current_exe()?)
        .arg("--window")
        .env_remove("WAYLAND_SOCKET")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

struct CastApplet {
    core: cosmic::Core,
    popup: Option<Id>,
    window: bool,
    closing: bool,
    discovering: bool,
    polling: bool,
    action_pending: bool,
    revision: u64,
    receivers: Vec<ReceiverInfo>,
    sharing: Option<Status>,
    owned_session: Option<String>,
    error: Option<String>,
}

#[derive(Clone, Debug)]
enum Message {
    Toggle,
    Closed(Id),
    Exit,
    CopyStatus,
    Refresh,
    Discovered(Result<Vec<ReceiverInfo>, String>),
    Poll,
    Polled(u64, Result<Status, String>),
    Share(String),
    Started(Result<Status, String>),
    Stop,
    Stopped(Result<Status, String>),
}

type AppTask = Task<cosmic::Action<Message>>;

impl CastApplet {
    fn error_text(&self) -> Option<&str> {
        self.error.as_deref().or_else(|| {
            self.sharing
                .as_ref()
                .filter(|status| status.state == "error")
                .map(|status| status.message.as_str())
        })
    }

    fn status_text(&self) -> &str {
        if self.discovering {
            "Looking for Google Cast receivers…"
        } else if let Some(status) = self
            .sharing
            .as_ref()
            .filter(|status| !status.message.is_empty())
        {
            status.message.as_str()
        } else if self.receivers.is_empty() {
            "No Google Cast receivers listed."
        } else {
            "Choose a receiver, then select a screen or window."
        }
    }

    fn controls(&self) -> Element<'_, Message> {
        let active = self.sharing.as_ref().is_some_and(Status::active);
        let mut content = widget::Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(widget::text::body(self.status_text()))
            .push_maybe(self.error.as_deref().map(widget::text::caption));
        if active {
            let can_stop = !self.action_pending
                && self.sharing.as_ref().is_some_and(|s| s.state != "stopping");
            content = content.push(
                widget::button::standard("Stop casting")
                    .on_press_maybe(can_stop.then_some(Message::Stop)),
            );
        } else {
            let available = !self.discovering && !self.action_pending;
            content = content.push(
                widget::button::standard("Find receivers")
                    .on_press_maybe(available.then_some(Message::Refresh)),
            );
            for receiver in &self.receivers {
                content = content.push(
                    widget::button::standard(receiver.name.as_str())
                        .width(Length::Fill)
                        .on_press_maybe(available.then(|| Message::Share(receiver.id.clone()))),
                );
            }
        }
        let copy_label = if self.error_text().is_some() {
            "Copy error"
        } else {
            "Copy status"
        };
        widget::Column::new()
            .padding(12)
            .spacing(8)
            .push(widget::button::standard(copy_label).on_press(Message::CopyStatus))
            .push(widget::scrollable(content))
            .into()
    }

    fn discover(&mut self) -> AppTask {
        if self.discovering || self.action_pending {
            return Task::none();
        }
        self.discovering = true;
        self.receivers.clear();
        self.error = None;
        Task::perform(plugin::discover(), |result| {
            cosmic::Action::App(Message::Discovered(result))
        })
    }

    fn poll(&mut self) -> AppTask {
        if self.polling || self.action_pending {
            return Task::none();
        }
        self.polling = true;
        let revision = self.revision;
        Task::perform(plugin::status(), move |result| {
            cosmic::Action::App(Message::Polled(revision, result))
        })
    }

    fn stop(&mut self, session: String) -> AppTask {
        self.action_pending = true;
        self.revision = self.revision.wrapping_add(1);
        self.error = None;
        Task::perform(plugin::stop(session), |result| {
            cosmic::Action::App(Message::Stopped(result))
        })
    }

    fn exit(&mut self) -> AppTask {
        self.closing = true;
        if self.action_pending {
            return Task::none();
        }
        if let Some(id) = self.owned_session.take() {
            return self.stop(id);
        }
        cosmic::iced::exit()
    }
}

impl cosmic::Application for CastApplet {
    type Executor = cosmic::executor::Default;
    type Flags = bool;
    type Message = Message;
    const APP_ID: &'static str = "com.gpkvt.CosmicCastApplet";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }
    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, window: bool) -> (Self, AppTask) {
        let mut app = Self {
            core,
            window,
            popup: None,
            closing: false,
            discovering: false,
            polling: false,
            action_pending: false,
            revision: 0,
            receivers: Vec::new(),
            sharing: None,
            owned_session: None,
            error: None,
        };
        let task = if window {
            Task::batch([app.discover(), app.poll()])
        } else {
            Task::none()
        };
        (app, task)
    }

    fn view(&self) -> Element<'_, Message> {
        if self.window {
            self.controls()
        } else {
            let mut icon = widget::icon::from_svg_bytes(
                include_bytes!("../data/com.gpkvt.CosmicCastApplet-symbolic.svg").as_slice(),
            );
            icon.symbolic = true;
            self.core
                .applet
                .icon_button_from_handle(icon)
                .on_press(Message::Toggle)
                .into()
        }
    }

    fn view_window(&self, id: Id) -> Element<'_, Message> {
        if self.window {
            self.controls()
        } else if self.popup == Some(id) {
            self.core.applet.popup_container(self.controls()).into()
        } else {
            widget::text("").into()
        }
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(if self.window {
            Message::Exit
        } else {
            Message::Closed(id)
        })
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        self.window.then_some(Message::Exit)
    }

    fn subscription(&self) -> Subscription<Message> {
        let status = if self.window || self.popup.is_some() {
            cosmic::iced::time::every(Duration::from_secs(1)).map(|_| Message::Poll)
        } else {
            Subscription::none()
        };
        if self.window {
            Subscription::batch([
                status,
                cosmic::iced::window::close_requests().map(|_| Message::Exit),
            ])
        } else {
            status
        }
    }

    fn update(&mut self, message: Message) -> AppTask {
        match message {
            Message::Toggle => {
                if let Some(id) = self.popup.take() {
                    return destroy_popup(id);
                }
                if let Some(parent) = self.core.main_window_id() {
                    let id = Id::unique();
                    self.popup = Some(id);
                    let settings = self.core.applet.get_popup_settings(
                        parent,
                        id,
                        Some((320, 260)),
                        None,
                        None,
                    );
                    let discover = if self.receivers.is_empty() {
                        self.discover()
                    } else {
                        Task::none()
                    };
                    return Task::batch([get_popup(settings), discover, self.poll()]);
                }
            }
            Message::Closed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Exit => return self.exit(),
            Message::CopyStatus => {
                let mut text = format!(
                    "COSMIC Cast {}\n{}",
                    env!("CARGO_PKG_VERSION"),
                    self.status_text()
                );
                if let Some(status) = self
                    .sharing
                    .as_ref()
                    .filter(|status| !status.receiver.is_empty())
                {
                    text.push_str(&format!(
                        "\nReceiver: {}\nState: {}",
                        status.receiver, status.state
                    ));
                }
                if let Some(error) = self
                    .error_text()
                    .filter(|error| *error != self.status_text())
                {
                    text.push_str(&format!("\nError: {error}"));
                }
                return cosmic::iced::clipboard::write(text);
            }
            Message::Refresh => return self.discover(),
            Message::Discovered(result) => {
                self.discovering = false;
                match result {
                    Ok(receivers) => self.receivers = receivers,
                    Err(error) => self.error = Some(format!("Cannot discover receivers: {error}")),
                }
            }
            Message::Poll => return self.poll(),
            Message::Polled(revision, result) => {
                self.polling = false;
                if self.revision == revision && !self.action_pending {
                    match result {
                        Ok(status) => {
                            if !status.active()
                                || self.owned_session.as_deref() != Some(&status.session_id)
                            {
                                self.owned_session = None;
                            }
                            self.sharing = Some(status);
                        }
                        Err(error) if self.error.is_none() => self.error = Some(error),
                        Err(_) => {}
                    }
                }
            }
            Message::Share(receiver) if !self.action_pending => {
                self.action_pending = true;
                self.revision = self.revision.wrapping_add(1);
                self.error = None;
                return Task::perform(plugin::start(receiver), |result| {
                    cosmic::Action::App(Message::Started(result))
                });
            }
            Message::Share(_) => {}
            Message::Started(result) => {
                self.action_pending = false;
                match result {
                    Ok(status) => {
                        self.owned_session = Some(status.session_id.clone());
                        self.sharing = Some(status);
                    }
                    Err(error) => self.error = Some(error),
                }
                if self.closing {
                    return self.exit();
                }
            }
            Message::Stop if !self.action_pending => {
                if let Some(id) = self
                    .sharing
                    .as_ref()
                    .map(|status| status.session_id.clone())
                {
                    return self.stop(id);
                }
            }
            Message::Stop => {}
            Message::Stopped(result) => {
                self.action_pending = false;
                if self.closing {
                    return cosmic::iced::exit();
                }
                match result {
                    Ok(status) => self.sharing = Some(status),
                    Err(error) => self.error = Some(error),
                }
            }
        }
        Task::none()
    }
}
