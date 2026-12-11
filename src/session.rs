use crate::{
    discovery::{self, Receiver},
    stream,
};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use zbus::{fdo, zvariant::Type};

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
            stream::Event::Encoding => ("preparing", "Buffering the first few seconds of video…"),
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

/// Owns discovery results and one active screen-sharing session.
#[derive(Default)]
pub struct CastSession(Arc<Mutex<State>>);

impl CastSession {
    pub async fn discover(&self) -> Result<Vec<ReceiverInfo>, String> {
        let receivers = discovery::discover().await?;
        Ok(self.0.lock().unwrap().remember(receivers))
    }

    /// Starts sharing with a receiver returned by discovery and opens the desktop picker.
    pub async fn start(&self, receiver_id: &str) -> fdo::Result<Status> {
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

    pub fn stop(&self, session_id: &str) -> fdo::Result<Status> {
        self.0.lock().unwrap().stop(session_id)
    }

    pub fn status(&self) -> Status {
        self.0.lock().unwrap().status.clone()
    }
}

impl Drop for CastSession {
    fn drop(&mut self) {
        if let Some(cancel) = &self.0.lock().unwrap().session {
            cancel.cancel();
        }
    }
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
}
