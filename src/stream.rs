use crate::{cast::Cast, discovery::Receiver};
use ashpd::desktop::screencast::{
    CursorMode, OpenPipeWireRemoteOptions, Screencast, SelectSourcesOptions, SourceType,
    StartCastOptions,
};
use ashpd::desktop::{PersistMode, Session};
use axum::{
    Router,
    extract::{ConnectInfo, Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use futures_util::StreamExt;
use std::{
    fs::{File, Permissions},
    net::{IpAddr, SocketAddr},
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::fs::PermissionsExt,
    },
    path::PathBuf,
    process::Stdio,
    time::Duration,
};
use tokio::{net::TcpListener, process::Command};
use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};

pub enum Event {
    Preparing,
    Accepted,
}

pub async fn share(
    receiver: Receiver,
    cancel: CancellationToken,
    events: impl FnMut(Event) + Send,
) -> Result<(), String> {
    let _capture_lock = acquire_capture_lock()?;
    let portal = Screencast::new().await.map_err(portal_error)?;
    let sources = portal
        .available_source_types()
        .await
        .map_err(portal_error)?
        & (SourceType::MONITOR | SourceType::WINDOW);
    if sources.is_empty() {
        return Err("The screen-sharing portal offers neither monitors nor windows.".into());
    }
    let cursor = portal
        .available_cursor_modes()
        .await
        .map_err(portal_error)?;
    let session = portal
        .create_session(Default::default())
        .await
        .map_err(portal_error)?;
    let result = async {
        let closed = session.receive_closed().await.map_err(portal_error)?;
        tokio::pin!(closed);
        let source = tokio::select! {
            _ = cancel.cancelled() => return Ok(()),
            _ = closed.next() => return Err("The desktop ended screen sharing.".into()),
            result = select_source(&portal, &session, sources, cursor) => result?,
        };
        let live = run_stream(receiver, source.0, source.1, cancel.clone(), events);
        tokio::pin!(live);
        tokio::select! {
            result = &mut live => result,
            _ = closed.next() => {
                cancel.cancel();
                let _ = live.await;
                Err("The desktop ended screen sharing.".into())
            }
        }
    }
    .await;
    let _ = tokio::time::timeout(Duration::from_secs(2), session.close()).await;
    result
}

async fn select_source(
    portal: &Screencast,
    session: &Session<Screencast>,
    sources: SourceType,
    cursor: CursorMode,
) -> Result<(OwnedFd, u32), String> {
    let mut options = SelectSourcesOptions::default()
        .set_sources(sources)
        .set_multiple(false)
        .set_persist_mode(PersistMode::DoNot);
    if cursor.contains(CursorMode::EMBEDDED) {
        options = options.set_cursor_mode(CursorMode::EMBEDDED);
    }
    portal
        .select_sources(session, options)
        .await
        .map_err(portal_error)?
        .response()
        .map_err(portal_error)?;
    let response = portal
        .start(session, None, StartCastOptions::default())
        .await
        .map_err(portal_error)?
        .response()
        .map_err(portal_error)?;
    let [source] = response.streams() else {
        return Err("Select one screen or window to cast.".into());
    };
    let fd = portal
        .open_pipe_wire_remote(session, OpenPipeWireRemoteOptions::default())
        .await
        .map_err(portal_error)?;
    Ok((fd, source.pipe_wire_node_id()))
}

fn portal_error(error: ashpd::Error) -> String {
    format!("Screen sharing: {error}")
}

fn acquire_capture_lock() -> Result<File, String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or("The desktop session did not set XDG_RUNTIME_DIR.")?;
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(PathBuf::from(runtime).join("cosmic-ext-cast-applet.lock"))
        .map_err(|error| error.to_string())?;
    file.try_lock()
        .map_err(|error| format!("Cannot start a second capture: {error}"))?;
    Ok(file)
}

async fn run_stream(
    receiver: Receiver,
    fd: OwnedFd,
    node: u32,
    cancel: CancellationToken,
    mut events: impl FnMut(Event) + Send,
) -> Result<(), String> {
    events(Event::Preparing);
    let Some((mut cast, local_ip)) = cancel
        .run_until_cancelled(Cast::connect(receiver.address))
        .await
        .transpose()?
    else {
        return Ok(());
    };
    let directory = tempfile::Builder::new()
        .prefix("cast-")
        .rand_bytes(24)
        .permissions(Permissions::from_mode(0o700))
        .tempdir()
        .map_err(|error| error.to_string())?;
    let token = directory
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Cannot create a stream URL.")?
        .to_owned();
    let listener = TcpListener::bind(SocketAddr::new(local_ip, 0))
        .await
        .map_err(|error| format!("Cannot serve the Cast stream: {error}"))?;
    let url = format!(
        "http://{}/{token}/live.m3u8",
        listener.local_addr().map_err(|error| error.to_string())?
    );
    let server = Router::new()
        .route("/{token}/{file}", get(media))
        .with_state(Media {
            receiver: IpAddr::V4(*receiver.address.ip()),
            token,
            directory: directory.path().to_owned(),
        });
    let mut server = AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(
            listener,
            server.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    }));
    let mut encoder = encoder(fd, node, directory.path())?;
    let result = tokio::select! {
        _ = cancel.cancelled() => Ok(()),
        result = &mut server => Err(format!("The stream server stopped: {result:?}")),
        result = encoder.wait() => Err(format!("The capture encoder stopped: {}",
            result.map(|status| status.to_string()).unwrap_or_else(|error| error.to_string()))),
        result = async {
            wait_for_playlist(directory.path()).await?;
            cast.start(&url).await?;
            events(Event::Accepted);
            cast.monitor().await
        } => result,
    };
    let _ = encoder.kill().await;
    drop(server);
    let _ = tokio::time::timeout(Duration::from_secs(2), cast.stop()).await;
    result
}

fn encoder(
    fd: OwnedFd,
    node: u32,
    directory: &std::path::Path,
) -> Result<tokio::process::Child, String> {
    let mut command = Command::new("gst-launch-1.0");
    command
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    let descriptor = fd.as_raw_fd();
    // Only the encoder inherits the portal descriptor. Leave CLOEXEC set
    // in the parent to avoid leaking capture access to other children.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(descriptor, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
        .args(["-q", "pipewiresrc", &format!("fd={descriptor}"), &format!("path={node}"), "do-timestamp=true"])
        .args(HLS_PIPELINE)
        .spawn().map_err(|error| format!(
        "Cannot start GStreamer: {error}. Install the GStreamer tools, PipeWire source, H.264 encoder, and HLS plugins."
    ))
}

const HLS_PIPELINE: &[&str] = &[
    "!",
    "queue",
    "leaky=downstream",
    "max-size-buffers=3",
    "!",
    "videoconvertscale",
    "!",
    "videorate",
    "!",
    "video/x-raw,format=I420,framerate=30/1,width=1280,height=720,pixel-aspect-ratio=1/1",
    "!",
    "x264enc",
    "tune=zerolatency",
    "speed-preset=ultrafast",
    "bitrate=3500",
    "key-int-max=30",
    "!",
    "video/x-h264,profile=baseline",
    "!",
    "h264parse",
    "config-interval=-1",
    "!",
    "hlssink2",
    "target-duration=1",
    "playlist-length=4",
    "max-files=7",
    "playlist-location=live.m3u8",
    "location=segment%06d.ts",
];

async fn wait_for_playlist(directory: &std::path::Path) -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if tokio::fs::read_to_string(directory.join("live.m3u8"))
                .await
                .is_ok_and(|text| {
                    text.lines()
                        .filter(|line| line.starts_with("#EXTINF:"))
                        .count()
                        >= 3
                })
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .map_err(|_| {
        "Capture did not produce live video. Check the portal and GStreamer plugins.".into()
    })
}

#[derive(Clone)]
struct Media {
    receiver: IpAddr,
    token: String,
    directory: PathBuf,
}

async fn media(
    State(state): State<Media>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((token, file)): Path<(String, String)>,
) -> Response {
    if peer.ip() != state.receiver || token != state.token {
        return StatusCode::NOT_FOUND.into_response();
    }
    let content_type = match file.as_str() {
        "live.m3u8" => "application/x-mpegurl",
        name if name
            .strip_prefix("segment")
            .and_then(|name| name.strip_suffix(".ts"))
            .is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            }) =>
        {
            "video/mp2t"
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match tokio::fs::read(state.directory.join(file)).await {
        Ok(content) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            content,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[tokio::test]
    async fn media_is_only_served_to_selected_receiver_and_session() {
        let directory = tempfile::tempdir().unwrap();
        tokio::fs::write(directory.path().join("live.m3u8"), "#EXTM3U")
            .await
            .unwrap();
        let receiver = Ipv4Addr::new(192, 168, 1, 21);
        let state = Media {
            receiver: receiver.into(),
            token: "session".into(),
            directory: directory.path().into(),
        };
        let request = |ip, token: &str, file: &str| {
            media(
                State(state.clone()),
                ConnectInfo(SocketAddr::new(IpAddr::V4(ip), 1234)),
                Path((token.to_owned(), file.to_owned())),
            )
        };
        let playlist = request(receiver, "session", "live.m3u8").await;
        assert_eq!(playlist.status(), StatusCode::OK);
        assert_eq!(
            playlist.headers()[header::CONTENT_TYPE],
            "application/x-mpegurl"
        );
        assert_eq!(
            request(receiver, "wrong", "live.m3u8").await.status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            request(Ipv4Addr::LOCALHOST, "session", "live.m3u8")
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            request(receiver, "session", "../live.m3u8").await.status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    #[ignore = "requires GStreamer runtime plugins"]
    async fn test_pattern_produces_playable_hls_files() {
        let directory = tempfile::tempdir().unwrap();
        let mut child = Command::new("gst-launch-1.0")
            .current_dir(directory.path())
            .args([
                "-q",
                "videotestsrc",
                "is-live=true",
                "num-buffers=150",
                "!",
                "video/x-raw,width=320,height=240,framerate=30/1",
            ])
            .args(HLS_PIPELINE)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        tokio::select! {
            result = wait_for_playlist(directory.path()) => result.unwrap(),
            status = child.wait() => panic!("Encoder stopped before a live playlist was available: {status:?}"),
        }
        let playlist = tokio::fs::read_to_string(directory.path().join("live.m3u8"))
            .await
            .unwrap();
        assert!(playlist.starts_with("#EXTM3U"));
        for segment in playlist.lines().filter(|line| line.ends_with(".ts")) {
            let bytes = tokio::fs::read(directory.path().join(segment))
                .await
                .unwrap();
            assert_eq!(bytes.first(), Some(&0x47), "MPEG-TS sync byte in {segment}");
        }
        child.kill().await.unwrap();
    }
}
