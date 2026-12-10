use crate::{
    discovery::{self, Receiver},
    stream,
};
use futures_util::StreamExt;
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use zbus::{Connection, fdo, zvariant::Type};

#[derive(Clone, Debug, Serialize, serde::Deserialize, Type)]
pub struct ReceiverInfo {
    pub id: String,
    pub name: String,
    pub address: String,
}

#[derive(Clone, Debug, Serialize, serde::Deserialize, Type)]
pub struct Status {
    pub session_id: String,
    pub receiver: String,
    pub state: String,
    pub message: String,
}

impl Status {
    pub fn active(&self) -> bool {
        matches!(
            self.state.as_str(),
            "selecting" | "preparing" | "accepted" | "stopping"
        )
    }
}

struct State {
    receivers: HashMap<String, (Receiver, Instant)>,
    session: Option<CancellationToken>,
    status: Status,
}

impl Default for State {
    fn default() -> Self {
        Self {
            receivers: HashMap::new(),
            session: None,
            status: Status {
                session_id: String::new(),
                receiver: String::new(),
                state: "idle".into(),
                message: String::new(),
            },
        }
    }
}

impl State {
    fn remember(&mut self, receivers: Vec<Receiver>) -> Vec<ReceiverInfo> {
        let now = Instant::now();
        self.receivers.retain(|_, (_, expiry)| *expiry > now);
        receivers
            .into_iter()
            .map(|receiver| {
                let info = ReceiverInfo {
                    id: receiver.id.clone(),
                    name: receiver.name.clone(),
                    address: receiver.address.to_string(),
                };
                self.receivers.insert(
                    receiver.id.clone(),
                    (receiver, now + Duration::from_secs(120)),
                );
                info
            })
            .collect()
    }

    fn begin(&mut self, receiver_id: &str) -> fdo::Result<(Receiver, Status, CancellationToken)> {
        if self.session.is_some() {
            return Err(fdo::Error::Failed(
                "A cast session is already active.".into(),
            ));
        }
        let (receiver, _) = self
            .receivers
            .get(receiver_id)
            .filter(|(_, expiry)| *expiry > Instant::now())
            .ok_or_else(|| {
                fdo::Error::InvalidArgs("Receiver not found. Run discovery again.".into())
            })?;
        let status = Status {
            session_id: uuid::Uuid::new_v4().to_string(),
            receiver: receiver.name.clone(),
            state: "selecting".into(),
            message: format!("Choose what to share with {}…", receiver.name),
        };
        let cancel = CancellationToken::new();
        self.status = status.clone();
        self.session = Some(cancel.clone());
        Ok((receiver.clone(), status, cancel))
    }

    fn progress(&mut self, event: stream::Event) {
        if self.status.state == "stopping" {
            return;
        }
        let (state, message) = match event {
            stream::Event::Connecting => ("preparing", "Connecting to the projector…"),
            stream::Event::Encoding => (
                "preparing",
                "Waiting for video from the screen-sharing source…",
            ),
            stream::Event::Launching => {
                ("preparing", "Opening the Cast receiver on the projector…")
            }
            stream::Event::WaitingForVideo => {
                ("preparing", "Waiting for the projector to fetch the video…")
            }
            stream::Event::Accepted => ("accepted", "The receiver requested live video."),
        };
        self.status.state = state.into();
        self.status.message = message.into();
    }

    fn stop(&mut self, session_id: &str) -> fdo::Result<Status> {
        if self.status.session_id != session_id || session_id.is_empty() {
            return Err(fdo::Error::InvalidArgs(
                "The session ID is no longer current.".into(),
            ));
        }
        if let Some(session) = &self.session {
            self.status.state = "stopping".into();
            self.status.message = "Stopping…".into();
            session.cancel();
        }
        Ok(self.status.clone())
    }

    fn finish(&mut self, result: Result<(), String>) {
        let stopped = self.status.state == "stopping";
        let (state, message) = match result {
            Ok(()) => ("stopped", "Casting stopped.".into()),
            Err(_) if stopped => ("stopped", "Casting stopped.".into()),
            Err(error) => ("error", error),
        };
        self.status.state = state.into();
        self.status.message = message;
        self.session = None;
    }
}

#[derive(Clone, Default)]
struct Plugin(Arc<Mutex<State>>);

#[zbus::interface(name = "com.gpkvt.CosmicCastApplet.Plugin1")]
impl Plugin {
    async fn discover(&self) -> fdo::Result<Vec<ReceiverInfo>> {
        let receivers = discovery::discover().await.map_err(fdo::Error::Failed)?;
        Ok(self.0.lock().unwrap().remember(receivers))
    }

    async fn start(&self, receiver_id: &str) -> fdo::Result<Status> {
        let (receiver, status, cancel) = self.0.lock().unwrap().begin(receiver_id)?;
        let state = self.0.clone();
        tokio::spawn(async move {
            let result = stream::share(receiver, cancel, |event| {
                state.lock().unwrap().progress(event);
            })
            .await;
            state.lock().unwrap().finish(result);
        });
        Ok(status)
    }

    fn stop(&self, session_id: &str) -> fdo::Result<Status> {
        self.0.lock().unwrap().stop(session_id)
    }

    fn status(&self) -> Status {
        self.0.lock().unwrap().status.clone()
    }
}

#[zbus::proxy(
    interface = "com.gpkvt.CosmicCastApplet.Plugin1",
    default_service = "com.gpkvt.CosmicCastApplet.Plugin1",
    default_path = "/com/gpkvt/CosmicCastApplet/Plugin1"
)]
trait CastPlugin {
    fn discover(&self) -> zbus::Result<Vec<ReceiverInfo>>;
    fn start(&self, receiver_id: &str) -> zbus::Result<Status>;
    fn stop(&self, session_id: &str) -> zbus::Result<Status>;
    fn status(&self) -> zbus::Result<Status>;
}

async fn proxy() -> Result<CastPluginProxy<'static>, String> {
    let bus = Connection::session()
        .await
        .map_err(|error| error.to_string())?;
    CastPluginProxy::new(&bus)
        .await
        .map_err(|error| error.to_string())
}

pub async fn discover() -> Result<Vec<ReceiverInfo>, String> {
    proxy()
        .await?
        .discover()
        .await
        .map_err(|error| error.to_string())
}

pub async fn start(receiver_id: String) -> Result<Status, String> {
    proxy()
        .await?
        .start(&receiver_id)
        .await
        .map_err(|error| error.to_string())
}

pub async fn stop(session_id: String) -> Result<Status, String> {
    proxy()
        .await?
        .stop(&session_id)
        .await
        .map_err(|error| error.to_string())
}

pub async fn status() -> Result<Status, String> {
    proxy()
        .await?
        .status()
        .await
        .map_err(|error| error.to_string())
}

pub async fn serve() -> Result<(), String> {
    let plugin = Plugin::default();
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|error| error.to_string())?;
    let bus = zbus::connection::Builder::session()
        .serve_at("/com/gpkvt/CosmicCastApplet/Plugin1", plugin.clone())
        .name("com.gpkvt.CosmicCastApplet.Plugin1")
        .build()
        .await
        .map_err(|error| error.to_string())?;
    let mut messages = zbus::MessageStream::from(bus);
    let result = tokio::select! {
        _ = terminate.recv() => Ok(()),
        result = async {
            while let Some(message) = messages.next().await {
                message.map_err(|error| error.to_string())?;
            }
            Ok(())
        } => result,
    };
    drop(messages);
    if let Some(cancel) = plugin.0.lock().unwrap().session.as_ref() {
        cancel.cancel();
    }
    let _ = tokio::time::timeout(Duration::from_secs(8), async {
        while plugin.0.lock().unwrap().session.is_some() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    result
}

pub async fn cli(args: &[String]) -> Result<(), String> {
    let json = match args {
        [command] if command == "discover" => serde_json::to_string(&discover().await?),
        [command, receiver] if command == "start" => serde_json::to_string(&start(receiver.clone()).await?),
        [command] if command == "status" => serde_json::to_string(&status().await?),
        [command] if command == "stop" => {
            let current = status().await?;
            let result = if current.active() { stop(current.session_id).await? } else { current };
            serde_json::to_string(&result)
        }
        [command, session] if command == "stop" => serde_json::to_string(&stop(session.clone()).await?),
        _ => return Err("Usage: cosmic-ext-cast-applet plugin discover | start RECEIVER_ID | stop [SESSION_ID] | status".into()),
    }.map_err(|error| error.to_string())?;
    println!("{json}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_rejects_stale_stops_and_keeps_stopping_until_cleanup() {
        let mut state = State::default();
        let receiver = Receiver {
            id: "fixture".into(),
            name: "Fixture".into(),
            address: "192.168.1.1:8009".parse().unwrap(),
        };
        assert!(state.begin(&receiver.id).is_err());
        let id = state.remember(vec![receiver]).remove(0).id;
        let (_, first, first_cancel) = state.begin(&id).unwrap();
        assert_eq!(state.status.state, "selecting");
        assert!(state.begin(&id).is_err());
        state.progress(stream::Event::Accepted);
        assert!(state.status.active());
        state.stop(&first.session_id).unwrap();
        assert!(first_cancel.is_cancelled());
        state.progress(stream::Event::Encoding);
        assert_eq!(state.status.state, "stopping");
        assert!(state.begin(&id).is_err());
        state.finish(Ok(()));
        assert_eq!(state.status.state, "stopped");
        let (_, _, second_cancel) = state.begin(&id).unwrap();
        assert!(state.stop(&first.session_id).is_err());
        assert!(!second_cancel.is_cancelled());
    }

    #[tokio::test]
    async fn dbus_proxy_reads_status_and_rejects_an_unknown_receiver() {
        use zbus::connection::{Builder, socket::Channel};

        let (client, server) = Channel::pair();
        let guid = zbus::Guid::generate();
        let server = Builder::authenticated_socket(server, guid.clone())
            .p2p()
            .serve_at("/com/gpkvt/CosmicCastApplet/Plugin1", Plugin::default())
            .build();
        let client = Builder::authenticated_socket(client, guid).p2p().build();
        tokio::time::timeout(Duration::from_secs(3), async {
            let (client, server) = tokio::try_join!(client, server).unwrap();
            let proxy = CastPluginProxy::new(&client).await.unwrap();
            let status = proxy.status().await.unwrap();
            assert_eq!(status.state, "idle");
            assert!(status.session_id.is_empty());
            let error = proxy.start("unknown").await.unwrap_err();
            assert!(error.to_string().contains("Run discovery again"), "{error}");
            drop(server);
        })
        .await
        .unwrap();
    }

    #[test]
    fn dbus_interface_exposes_plugin_methods() {
        let mut xml = String::new();
        zbus::object_server::Interface::introspect_to_writer(&Plugin::default(), &mut xml, 0);
        for method in ["Discover", "Start", "Stop", "Status"] {
            assert!(xml.contains(&format!("method name=\"{method}\"")), "{xml}");
        }
    }
}
