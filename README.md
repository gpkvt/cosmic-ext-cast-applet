# COSMIC Cast

Share a monitor or an application window from the COSMIC panel to a Google Cast receiver. COSMIC Cast discovers receivers over the local network, opens the desktop screen-sharing picker, and encodes the selected PipeWire stream as live 720p H.264 video.

The Nebula Capsule 3 Laser is the first hardware target. This implementation uses the Google Cast Default Media Receiver. It sends video with a generated silent AAC track for compatibility. COSMIC Cast prepares four one-second segments before loading the receiver. The 720p video targets 2 Mb/s to reduce bandwidth spikes. The receiver buffers the live HLS stream, so playback runs several seconds behind the desktop. Source availability depends on the desktop portal. Receiver playback, including on the Capsule 3 Laser, still needs hardware verification. [Google Cast streaming formats](https://developers.google.com/cast/docs/media/streaming_protocols)

## Installation

On Pop!_OS or Ubuntu, install the runtime and build dependencies:

```sh
sudo apt install gstreamer1.0-tools gstreamer1.0-pipewire \
    gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly \
    build-essential cmake pkgconf python3 libexpat1-dev libfontconfig-dev \
    libfreetype-dev libxkbcommon-dev libwayland-dev libudev-dev \
    libdbus-1-dev libgbm-dev libclang-dev
```

With Rust 1.93 or newer and Python 3 installed, run `make install-user` to build and install for your account, then add **COSMIC Cast** from the panel applet picker. The install uses `~/.local/bin` and your XDG data directory for the launcher, icon, and service registration. For a system-wide install, run `make build` followed by `sudo make install-files`.

Run `make update` from the checkout to pull `origin/main` with fast-forward-only Git updates, rebuild, install for your account, and restart the running Cast applet and Cast service. COSMIC Panel relaunches the applet it supervises. Set `UPDATE_BRANCH` or `UPDATE_REMOTE` to use another source. If the branches have diverged or the pull fails, the target stops before installing. After installing local changes with `make install-user`, run `make restart-user` from the desktop session to reload them.

## Casting

1. Connect the computer and receiver to the same trusted local network.
2. Open **COSMIC Cast** and select a receiver.
3. Choose a screen or window in the desktop picker.
4. To end sharing, open the panel applet and select **Stop casting**. Closing the standalone window stops a session started from that window.

If discovery works but playback cannot start, check whether a firewall or wireless client isolation blocks the receiver from reaching the computer. The receiver pulls the live playlist and segments over HTTP on TCP port `17890`. If UFW blocks the connection, allow that port from the receiver’s IP address. For example, replace `192.168.1.50` with the IP shown in the Cast error message:

```sh
sudo ufw allow from 192.168.1.50 to any port 17890 proto tcp
```

Use **Copy status** during setup and playback or **Copy error** when a failure appears. Both are available at the top of the controls.

## Nebula Remote integration

With both applets installed, select **Cast screen or window** in the Nebula remote view. The remote launches `cosmic-ext-cast-applet --open`, which opens the native cast controls in a standalone window. Receiver selection is independent of the remote’s saved projector address and pairing. You can use the integration without adding COSMIC Cast to the panel.

## Plugin API

Installing COSMIC Cast also registers the D-Bus service. Other applets can call the CLI and parse its JSON output. The panel and standalone window use the same session service. Clients on the desktop session bus can read the current status and control that session.

```sh
cosmic-ext-cast-applet plugin discover
cosmic-ext-cast-applet plugin start 'RECEIVER_ID_FROM_DISCOVERY'
cosmic-ext-cast-applet plugin status
cosmic-ext-cast-applet plugin stop SESSION_ID_FROM_START
```

Discovery returns an array of records with `id`, `name`, and `address`. Use the returned `id`, which is valid for two minutes after discovery. Start returns a status record as soon as the session is queued. The user must confirm the source in the desktop picker before streaming can begin. Status, Start, and Stop return a record with `session_id`, `receiver`, `state`, and `message`. States are `idle`, `selecting`, `preparing`, `accepted`, `stopping`, `stopped`, and `error`. The `accepted` state records the receiver’s response to the load command. Use the session ID returned by Start when stopping a session from an integration. Running CLI Stop with no ID stops the currently active session.

For direct D-Bus calls, the session-bus name and interface are both `com.gpkvt.CosmicCastApplet.Plugin1`. The object path is `/com/gpkvt/CosmicCastApplet/Plugin1`.

| Method | Input | Return signature |
| --- | --- | --- |
| `Discover` | None | `a(sss)`, each record holds receiver ID, name, and address |
| `Start` | `s`, receiver ID | `(ssss)`, status record in the order listed above |
| `Status` | None | `(ssss)` |
| `Stop` | `s`, session ID | `(ssss)` |

### In-process Rust integration

Native Rust applets can link the `cosmic_ext_cast_applet` library and retain a
`CastSession` for their lifetime. Call `discover()` to list receivers and
`start(receiver_id)` on a Tokio runtime after the user picks a receiver. The
desktop portal prompts the user to select a screen or window. Use `status()`
to present progress and pass its current session ID to `stop(session_id)`.
The existing per-user capture lock also applies to embedded sessions.


## Security and privacy

Sharing requires a receiver selection and confirmation in the desktop picker. Stream files are stored in a private temporary directory and removed when the session ends. The HTTP listener binds to the local interface used to reach the receiver and serves the playlist and segments only to the selected receiver’s address. Discovery and receiver identity are unauthenticated, and video is transmitted over HTTP, so only cast on a trusted local network.

See [CONTRIBUTING.md](CONTRIBUTING.md) to get involved and [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## License

[MIT](LICENSE)
