use cosmic_ext_cast_applet::CastSession;
pub use cosmic_ext_cast_applet::{ReceiverInfo, Status};
use futures_util::StreamExt;
use std::{sync::Arc, time::Duration};
use zbus::{Connection, fdo};

#[derive(Clone, Default)]
struct Plugin(Arc<CastSession>);

#[zbus::interface(name = "com.gpkvt.CosmicCastApplet.Plugin1")]
impl Plugin {
    async fn discover(&self) -> fdo::Result<Vec<ReceiverInfo>> {
        self.0.discover().await.map_err(fdo::Error::Failed)
    }

    async fn start(&self, receiver_id: &str) -> fdo::Result<Status> {
        self.0.start(receiver_id).await
    }

    fn stop(&self, session_id: &str) -> fdo::Result<Status> {
        self.0.stop(session_id)
    }

    fn status(&self) -> Status {
        self.0.status()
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
    let session_id = plugin.0.status().session_id;
    if !session_id.is_empty() {
        let _ = plugin.0.stop(&session_id);
    }
    let _ = tokio::time::timeout(Duration::from_secs(8), async {
        while plugin.0.status().active() {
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
