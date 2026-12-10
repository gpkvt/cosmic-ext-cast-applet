use cosmic::{
    iced::{
        platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup},
        window::Id,
    },
    prelude::*,
    widget,
};
use std::process::{Command, Stdio};

fn main() -> cosmic::iced::Result {
    match std::env::args().nth(1).as_deref() {
        None => cosmic::applet::run::<CastApplet>(()),
        Some("--open") => {
            if let Err(error) = open_cast() {
                eprintln!("{error}");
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

fn open_cast() -> Result<(), String> {
    let mut child = Command::new("gnome-network-displays")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                "Install GNOME Network Displays 0.91 or later to cast.".into()
            } else {
                format!("Could not open GNOME Network Displays: {error}")
            }
        })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

struct CastApplet {
    core: cosmic::Core,
    popup: Option<Id>,
    error: Option<String>,
}

#[derive(Clone, Debug)]
enum Message {
    Toggle,
    Closed(Id),
    Open,
}

impl cosmic::Application for CastApplet {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "com.gpkvt.CosmicCastApplet";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _: ()) -> (Self, Task<cosmic::Action<Message>>) {
        (
            Self {
                core,
                popup: None,
                error: None,
            },
            Task::none(),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        self.core
            .applet
            .icon_button("video-display-symbolic")
            .on_press(Message::Toggle)
            .into()
    }

    fn view_window(&self, id: Id) -> Element<'_, Message> {
        if self.popup != Some(id) {
            return widget::text("").into();
        }
        let content = widget::Column::new()
            .padding(12)
            .spacing(8)
            .push(widget::button::standard("Cast screen or window").on_press(Message::Open))
            .push_maybe(self.error.as_deref().map(widget::text::body));
        self.core.applet.popup_container(content).into()
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::Closed(id))
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::Toggle => {
                if let Some(id) = self.popup.take() {
                    return destroy_popup(id);
                }
                if let Some(parent) = self.core.main_window_id() {
                    let id = Id::unique();
                    self.popup = Some(id);
                    return get_popup(
                        self.core
                            .applet
                            .get_popup_settings(parent, id, None, None, None),
                    );
                }
            }
            Message::Closed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Open => {
                self.error = open_cast().err();
                if self.error.is_none() {
                    if let Some(id) = self.popup.take() {
                        return destroy_popup(id);
                    }
                }
            }
        }
        Task::none()
    }
}
