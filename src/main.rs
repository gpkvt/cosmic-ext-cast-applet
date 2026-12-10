mod cast;
mod discovery;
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
use discovery::Receiver;
use futures_util::SinkExt;
use std::process::{Command, Stdio};
use tokio_util::sync::CancellationToken;

fn main() -> cosmic::iced::Result {
    match std::env::args().nth(1).as_deref() {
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
        Some("--version") => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help") => {
            println!("Usage: cosmic-ext-cast-applet [--open | --version]");
            Ok(())
        }
        Some(_) => {
            eprintln!("Unknown argument. See --help.");
            std::process::exit(2);
        }
    }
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
    receivers: Vec<Receiver>,
    sharing: Option<CancellationToken>,
    status: String,
}

#[derive(Clone, Debug)]
enum Message {
    Toggle,
    Closed(Id),
    Exit,
    Refresh,
    Discovered(Result<Vec<Receiver>, String>),
    Share(Receiver),
    Progress(&'static str),
    Stop,
    Finished(Result<(), String>),
}

type AppTask = Task<cosmic::Action<Message>>;

impl CastApplet {
    fn controls(&self) -> Element<'_, Message> {
        let mut content = widget::Column::new()
            .padding(12)
            .spacing(8)
            .width(Length::Fill)
            .push(widget::text::body(&self.status));
        if self.sharing.is_some() {
            content =
                content.push(widget::button::standard("Stop casting").on_press(Message::Stop));
        } else {
            content = content.push(
                widget::button::standard("Find receivers")
                    .on_press_maybe((!self.discovering).then_some(Message::Refresh)),
            );
            for receiver in &self.receivers {
                content = content.push(
                    widget::button::standard(receiver.name.as_str())
                        .width(Length::Fill)
                        .on_press(Message::Share(receiver.clone())),
                );
            }
        }
        widget::scrollable(content).into()
    }

    fn discover(&mut self) -> AppTask {
        if self.discovering || self.sharing.is_some() {
            return Task::none();
        }
        self.discovering = true;
        self.receivers.clear();
        self.status = "Looking for Google Cast receivers…".into();
        Task::perform(discovery::discover(), |result| {
            cosmic::Action::App(Message::Discovered(result))
        })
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
            receivers: Vec::new(),
            sharing: None,
            status: "Choose a Google Cast receiver.".into(),
        };
        let task = if window { app.discover() } else { Task::none() };
        (app, task)
    }

    fn view(&self) -> Element<'_, Message> {
        if self.window {
            self.controls()
        } else {
            self.core
                .applet
                .icon_button("video-display-symbolic")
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
        if self.window {
            cosmic::iced::window::close_requests().map(|_| Message::Exit)
        } else {
            Subscription::none()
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
                    return Task::batch([get_popup(settings), discover]);
                }
            }
            Message::Closed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Exit => {
                if let Some(cancel) = &self.sharing {
                    self.closing = true;
                    cancel.cancel();
                    self.status = "Stopping…".into();
                } else {
                    return cosmic::iced::exit();
                }
            }
            Message::Refresh => return self.discover(),
            Message::Discovered(result) => {
                self.discovering = false;
                match result {
                    Ok(receivers) => {
                        self.status = if receivers.is_empty() {
                            "No Google Cast receivers found on the local network."
                        } else {
                            "Choose a receiver, then select a screen or window."
                        }
                        .into();
                        self.receivers = receivers;
                    }
                    Err(error) => self.status = format!("Cannot discover receivers: {error}"),
                }
            }
            Message::Share(receiver) if self.sharing.is_none() => {
                let cancel = CancellationToken::new();
                self.sharing = Some(cancel.clone());
                self.status = format!("Choose what to share with {}…", receiver.name);
                let events = cosmic::iced::stream::channel(4, async move |mut sender| {
                    let result = stream::share(receiver, cancel, |event| {
                        let status = match event {
                            stream::Event::Preparing => "Preparing the video stream…",
                            stream::Event::Accepted => "The receiver accepted the stream.",
                        };
                        let _ = sender.try_send(Message::Progress(status));
                    })
                    .await;
                    let _ = sender.send(Message::Finished(result)).await;
                });
                return Task::run(events, cosmic::Action::App);
            }
            Message::Share(_) => {}
            Message::Progress(status) => {
                if self
                    .sharing
                    .as_ref()
                    .is_some_and(|cancel| !cancel.is_cancelled())
                {
                    self.status = status.into();
                }
            }
            Message::Stop => {
                if let Some(cancel) = &self.sharing {
                    cancel.cancel();
                    self.status = "Stopping…".into();
                }
            }
            Message::Finished(result) => {
                self.sharing = None;
                if self.closing {
                    return cosmic::iced::exit();
                }
                self.status = result.err().unwrap_or_else(|| "Casting stopped.".into());
            }
        }
        Task::none()
    }
}
