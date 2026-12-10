use futures_util::{SinkExt, StreamExt};
use prost::Message as _;
use rustls::{
    ClientConfig, DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, SocketAddrV4},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, client::TlsStream};
use tokio_util::codec::{Framed, LengthDelimitedCodec};

const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
const PLATFORM: &str = "receiver-0";
const SENDER: &str = "sender-0";
const APP_ID: &str = "CC1AD845";
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq, prost::Message)]
struct Envelope {
    #[prost(int32, required, tag = "1")]
    protocol_version: i32,
    #[prost(string, required, tag = "2")]
    source: String,
    #[prost(string, required, tag = "3")]
    destination: String,
    #[prost(string, required, tag = "4")]
    namespace: String,
    #[prost(int32, required, tag = "5")]
    payload_type: i32,
    #[prost(string, optional, tag = "6")]
    payload: Option<String>,
}

// Cast devices normally use a receiver certificate outside the public Web PKI.
// This only verifies possession of the TLS key, so discovery requires a trusted LAN.
#[derive(Debug)]
struct LocalReceiver(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for LocalReceiver {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, signature, &self.0)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, signature, &self.0)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}

pub struct Cast<S> {
    stream: Framed<S, LengthDelimitedCodec>,
    application: Option<(String, String)>,
    media_id: Option<u64>,
}

impl Cast<TlsStream<TcpStream>> {
    pub async fn connect(address: SocketAddrV4) -> Result<(Self, IpAddr), String> {
        tokio::time::timeout(TIMEOUT, Self::handshake(address))
            .await
            .map_err(|_| "The receiver connection timed out.".to_owned())?
    }

    async fn handshake(address: SocketAddrV4) -> Result<(Self, IpAddr), String> {
        let socket = TcpStream::connect(address)
            .await
            .map_err(|error| error.to_string())?;
        let local = socket.local_addr().map_err(|error| error.to_string())?.ip();
        #[allow(
            deprecated,
            reason = "The ring provider supports the TLS algorithms used by Cast receivers"
        )]
        let provider = rustls::crypto::ring::default_provider();
        let verifier = LocalReceiver(provider.signature_verification_algorithms);
        let config = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .map_err(|error| error.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        let socket = TlsConnector::from(Arc::new(config))
            .connect(
                ServerName::IpAddress(IpAddr::V4(*address.ip()).into()),
                socket,
            )
            .await
            .map_err(|error| error.to_string())?;
        let stream = LengthDelimitedCodec::builder()
            .max_frame_length(64 * 1024)
            .new_framed(socket);
        Ok((
            Self {
                stream,
                application: None,
                media_id: None,
            },
            local,
        ))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Cast<S> {
    async fn send(&mut self, to: &str, namespace: &str, payload: Value) -> Result<(), String> {
        let packet = Envelope {
            protocol_version: 0,
            source: SENDER.into(),
            destination: to.into(),
            namespace: namespace.into(),
            payload_type: 0,
            payload: Some(payload.to_string()),
        };
        tokio::time::timeout(
            TIMEOUT,
            self.stream
                .send(axum::body::Bytes::from(packet.encode_to_vec())),
        )
        .await
        .map_err(|_| "The receiver stopped accepting commands.".to_owned())?
        .map_err(|error| error.to_string())
    }

    async fn receive(&mut self) -> Result<(String, Value), String> {
        loop {
            let frame = self
                .stream
                .next()
                .await
                .ok_or("The receiver closed its connection.")?
                .map_err(|error| error.to_string())?;
            let packet = Envelope::decode(frame.freeze()).map_err(|error| error.to_string())?;
            if !matches!(packet.destination.as_str(), SENDER | "*") {
                continue;
            }
            let Some(payload) = packet.payload else {
                continue;
            };
            let value: Value = serde_json::from_str(&payload).map_err(|error| error.to_string())?;
            if packet.namespace == HEARTBEAT && value["type"] == "PING" {
                self.send(&packet.source, HEARTBEAT, json!({"type": "PONG"}))
                    .await?;
                continue;
            }
            if packet.namespace == CONNECTION && value["type"] == "CLOSE" {
                return Err("The receiver closed the Cast session.".into());
            }
            return Ok((packet.namespace, value));
        }
    }

    async fn response(
        &mut self,
        namespace: &str,
        matches: impl Fn(&Value) -> bool,
        timeout_message: &str,
    ) -> Result<Value, String> {
        tokio::time::timeout(TIMEOUT, async {
            loop {
                let (channel, value) = self.receive().await?;
                if channel == namespace && matches(&value) {
                    return Ok(value);
                }
            }
        })
        .await
        .map_err(|_| timeout_message.to_owned())?
    }

    pub async fn launch(&mut self) -> Result<(), String> {
        self.send(
            PLATFORM,
            CONNECTION,
            json!({"type":"CONNECT","origin":{},"userAgent":"COSMIC Cast"}),
        )
        .await?;
        self.send(
            PLATFORM,
            RECEIVER,
            json!({"type":"LAUNCH","appId":APP_ID,"requestId":1}),
        )
        .await?;
        let reply = self
            .response(
                RECEIVER,
                |reply| {
                    reply["requestId"].as_u64() == Some(1)
                        || (unsolicited(reply) && receiver_application(reply).is_some())
                },
                "The projector did not confirm the receiver launch.",
            )
            .await?;
        let application = receiver_application(&reply)
            .ok_or("The projector could not open the Default Media Receiver.")?;
        let transport = application["transportId"]
            .as_str()
            .ok_or("Missing receiver transport ID.")?
            .to_owned();
        self.send(
            &transport,
            CONNECTION,
            json!({"type":"CONNECT","origin":{},"userAgent":"COSMIC Cast"}),
        )
        .await?;
        let session = application["sessionId"]
            .as_str()
            .ok_or("Missing receiver session ID.")?
            .to_owned();
        self.application = Some((transport, session));
        Ok(())
    }

    pub async fn load(&mut self, url: &str) -> Result<(), String> {
        let (transport, session) = self
            .application
            .clone()
            .ok_or("The Cast receiver has not been launched.")?;
        self.send(&transport, MEDIA, json!({
            "type":"LOAD", "requestId":2, "autoplay":true, "sessionId":session,
            "media":{"contentId":url, "contentUrl":url, "contentType":"application/x-mpegurl", "streamType":"LIVE"}
        })).await?;
        let reply = self
            .response(
                MEDIA,
                |reply| is_load_response(reply, url),
                "The projector did not confirm loading the live video.",
            )
            .await?;
        let state = load_media_status(&reply, url);
        if reply["type"] != "MEDIA_STATUS" || !state.is_some_and(media_is_active) {
            return Err(load_failure(&reply, state));
        }
        // While loading, a receiver may report the new media ID in the
        // extended status or assign it only when buffering begins.
        self.media_id = state.and_then(media_session_id);
        Ok(())
    }

    pub async fn monitor(&mut self, url: &str) -> Result<(), String> {
        let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
        let mut last_seen = tokio::time::Instant::now();
        loop {
            tokio::select! {
                packet = self.receive() => {
                    let (namespace, value) = packet?;
                    last_seen = tokio::time::Instant::now();
                    if namespace == RECEIVER && value["type"] == "RECEIVER_STATUS"
                        && self.application.as_ref().is_some_and(|(_, session)| {
                            !value["status"]["applications"].as_array().is_some_and(|apps|
                                apps.iter().any(|app| app["sessionId"] == session.as_str()))
                        })
                    {
                        self.media_id = None;
                        return Err("The receiver closed the media application.".into());
                    }
                    if namespace == MEDIA && value["requestId"].as_u64() == Some(2)
                        && matches!(value["type"].as_str(), Some("LOAD_FAILED" | "LOAD_CANCELLED" | "INVALID_REQUEST" | "INVALID_PLAYER_STATE" | "ERROR"))
                    {
                        return Err(load_failure(&value, None));
                    }
                    if namespace == MEDIA && value["type"] == "MEDIA_STATUS" {
                        self.track_media_status(&value, url)?;
                    }
                }
                _ = heartbeat.tick() => {
                    if last_seen.elapsed() >= TIMEOUT { return Err("Lost contact with the receiver.".into()); }
                    self.send(PLATFORM, HEARTBEAT, json!({"type":"PING"})).await?;
                }
            }
        }
    }

    fn track_media_status(&mut self, reply: &Value, url: &str) -> Result<(), String> {
        let Some(items) = reply["status"].as_array() else {
            return Ok(());
        };
        let current = self
            .media_id
            .and_then(|id| items.iter().find(|item| media_session_id(item) == Some(id)))
            .or_else(|| media_for_url(reply, url));
        let Some(current) = current else {
            return Ok(());
        };
        if media_is_active(current) {
            self.media_id = media_session_id(current).or(self.media_id);
        } else if let Some(reason) = media_end_reason(current) {
            self.media_id = None;
            if reason == "ERROR" {
                return Err(load_failure(reply, Some(current)));
            }
            return Err(format!("Playback ended on the receiver ({reason})."));
        }
        Ok(())
    }

    pub async fn stop(&mut self) {
        if let Some((transport, session)) = self.application.take() {
            if let Some(id) = self.media_id.take() {
                let _ = self
                    .send(
                        &transport,
                        MEDIA,
                        json!({"type":"STOP","requestId":3,"mediaSessionId":id,"sessionId":session}),
                    )
                    .await;
            }
            let _ = self
                .send(&transport, CONNECTION, json!({"type":"CLOSE","origin":{}}))
                .await;
        }
    }
}

// The Cast SDK reports IDLE with extendedStatus.playerState = LOADING
// while the receiver initially fetches a new item.
fn media_is_loading(state: &Value) -> bool {
    state["extendedStatus"]["playerState"] == "LOADING"
}

fn media_is_active(state: &Value) -> bool {
    media_is_loading(state)
        || matches!(
            state["playerState"].as_str(),
            Some("BUFFERING" | "PLAYING" | "PAUSED")
        )
}

fn media_session_id(state: &Value) -> Option<u64> {
    if media_is_loading(state) {
        return state["extendedStatus"]["mediaSessionId"].as_u64();
    }
    state["mediaSessionId"].as_u64()
}

// A plain IDLE state or a partial broadcast can occur between updates.
fn media_end_reason(state: &Value) -> Option<&str> {
    (state["playerState"] == "IDLE" && !media_is_loading(state))
        .then(|| state["idleReason"].as_str())
        .flatten()
        .filter(|reason| matches!(*reason, "ERROR" | "CANCELLED" | "INTERRUPTED" | "FINISHED"))
}

fn load_media_status<'a>(reply: &'a Value, url: &str) -> Option<&'a Value> {
    media_for_url(reply, url).or_else(|| {
        if reply["requestId"].as_u64() == Some(2)
            && let [state] = reply["status"].as_array()?.as_slice()
        {
            return Some(state);
        }
        None
    })
}

fn is_load_response(reply: &Value, url: &str) -> bool {
    let correlated = reply["requestId"].as_u64() == Some(2);
    if reply["type"] != "MEDIA_STATUS" {
        return correlated;
    }
    (correlated || unsolicited(reply))
        && load_media_status(reply, url)
            .is_some_and(|state| media_is_active(state) || media_end_reason(state).is_some())
}

fn media_for_url<'a>(reply: &'a Value, url: &str) -> Option<&'a Value> {
    reply["status"].as_array()?.iter().find(|item| {
        let media = if media_is_loading(item) {
            &item["extendedStatus"]["media"]
        } else {
            &item["media"]
        };
        media["contentId"] == url || media["contentUrl"] == url
    })
}

fn load_failure(reply: &Value, state: Option<&Value>) -> String {
    let details = state
        .and_then(|status| status["idleReason"].as_str())
        .or_else(|| reply["reason"].as_str())
        .or_else(|| {
            reply["type"]
                .as_str()
                .filter(|kind| *kind != "MEDIA_STATUS")
        })
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 48
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte == b'_')
        });
    let mut message = "The receiver rejected the live video stream.".to_owned();
    if let Some(details) = details {
        message.push_str(&format!(" Receiver status: {details}."));
    }
    if let Some(code) = reply["detailedErrorCode"]
        .as_u64()
        .or_else(|| state.and_then(|status| status["detailedErrorCode"].as_u64()))
    {
        message.push_str(&format!(" Cast error code {code}."));
    }
    message
}

fn unsolicited(reply: &Value) -> bool {
    matches!(reply["requestId"].as_u64(), None | Some(0))
}

fn receiver_application(reply: &Value) -> Option<&Value> {
    if reply["type"] != "RECEIVER_STATUS" {
        return None;
    }
    reply["status"]["applications"]
        .as_array()?
        .iter()
        .find(|app| app["appId"] == APP_ID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_can_arrive_without_a_media_session_id() {
        let response = json!({
            "status": [{
                "playerState": "IDLE", "mediaSessionId": 99,
                "extendedStatus": {
                    "playerState": "LOADING",
                    "media": {"contentId": "http://host/stream.m3u8"}
                }
            }]
        });
        let state = media_for_url(&response, "http://host/stream.m3u8").unwrap();
        assert!(media_is_active(state));
        assert_eq!(media_session_id(state), None);
        let rejected = json!({"playerState": "IDLE", "idleReason": "ERROR"});
        assert!(!media_is_active(&rejected));
    }

    #[test]
    fn incomplete_load_status_does_not_confirm_or_reject_playback() {
        let url = "http://host/stream.m3u8";
        for status in [
            json!([]),
            json!([{"mediaSessionId":17, "volume":{"level":0.4}}]),
            json!([{"mediaSessionId":17, "playerState":"IDLE"}]),
        ] {
            let response = json!({"requestId":2,"type":"MEDIA_STATUS","status":status});
            assert!(!is_load_response(&response, url));
        }
        assert!(is_load_response(
            &json!({"requestId":2,"type":"LOAD_FAILED"}),
            url
        ));
    }

    #[tokio::test]
    async fn playback_survives_partial_and_unrelated_status_updates() {
        let url = "http://host/stream.m3u8";
        let (sender, _) = tokio::io::duplex(8192);
        let mut cast = Cast {
            stream: Framed::new(sender, LengthDelimitedCodec::new()),
            application: None,
            media_id: Some(17),
        };
        for status in [
            json!([]),
            json!([{"mediaSessionId":17,"currentTime":1.0}]),
            json!([{"mediaSessionId":17,"playerState":"IDLE"}]),
            json!([
                {"mediaSessionId":99,"playerState":"IDLE","idleReason":"INTERRUPTED","media":{"contentId":url}},
                {"mediaSessionId":17,"playerState":"PLAYING"}
            ]),
        ] {
            assert!(
                cast.track_media_status(&json!({"status":status}), url)
                    .is_ok()
            );
            assert_eq!(cast.media_id, Some(17));
        }
        let status =
            json!({"status":[{"mediaSessionId":17,"playerState":"IDLE","idleReason":"ERROR"}]});
        assert!(
            cast.track_media_status(&status, url)
                .unwrap_err()
                .contains("ERROR")
        );
        assert_eq!(cast.media_id, None);
    }

    #[tokio::test]
    async fn cast_loads_hls_and_stops_its_own_media_session() {
        let (sender, receiver) = tokio::io::duplex(8192);
        let mut cast = Cast {
            stream: Framed::new(sender, LengthDelimitedCodec::new()),
            application: None,
            media_id: None,
        };
        let mut fixture = Framed::new(receiver, LengthDelimitedCodec::new());
        let url = "http://192.168.1.50:8000/session/live.m3u8";
        let peer = async {
            for (to, channel, command, response) in [
                (PLATFORM, CONNECTION, "CONNECT", None),
                (
                    PLATFORM,
                    RECEIVER,
                    "LAUNCH",
                    Some(json!({
                        "type":"RECEIVER_STATUS", "requestId":0,
                        "status":{"applications":[{"appId":APP_ID,"transportId":"app-1","sessionId":"session-1"}]}
                    })),
                ),
                ("app-1", CONNECTION, "CONNECT", None),
                (
                    "app-1",
                    MEDIA,
                    "LOAD",
                    Some(json!({
                        "type":"MEDIA_STATUS", "requestId":0,
                        "status":[{"playerState":"IDLE", "mediaSessionId":99, "extendedStatus":{
                            "playerState":"LOADING", "mediaSessionId":17, "media":{"contentId":url}
                        }}]
                    })),
                ),
                ("app-1", MEDIA, "STOP", None),
                ("app-1", CONNECTION, "CLOSE", None),
            ] {
                let frame = fixture.next().await.unwrap().unwrap();
                let message = Envelope::decode(frame.freeze()).unwrap();
                assert_eq!(message.destination, to);
                assert_eq!(message.namespace, channel);
                let body: Value =
                    serde_json::from_str(message.payload.as_deref().unwrap()).unwrap();
                assert_eq!(body["type"], command);
                if command == "LOAD" {
                    assert_eq!(body["sessionId"], "session-1");
                    assert_eq!(body["media"]["contentUrl"], url);
                    assert_eq!(body["media"]["streamType"], "LIVE");
                }
                if command == "STOP" {
                    assert_eq!(body["mediaSessionId"], 17);
                }
                if let Some(response) = response {
                    let reply = Envelope {
                        protocol_version: 0,
                        source: to.into(),
                        destination: SENDER.into(),
                        namespace: channel.into(),
                        payload_type: 0,
                        payload: Some(response.to_string()),
                    };
                    fixture
                        .send(axum::body::Bytes::from(reply.encode_to_vec()))
                        .await
                        .unwrap();
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(peer, async {
                cast.launch().await.unwrap();
                cast.load(url).await.unwrap();
                cast.stop().await;
            });
        })
        .await
        .unwrap();
    }
}
