# COSMIC Cast

Share a monitor or an application window from the COSMIC panel to a Google Cast receiver. COSMIC Cast discovers receivers over the local network, opens the desktop screen-sharing picker, and encodes the selected PipeWire stream as live 720p H.264 video.

The Nebula Capsule 3 Laser is the first hardware target. This implementation uses the Google Cast Default Media Receiver and sends video only. Source availability depends on the desktop portal. Receiver playback, including on the Capsule 3 Laser, still needs hardware verification. [Google Cast streaming formats](https://developers.google.com/cast/docs/media/streaming_protocols)

## Installation

On Pop!_OS or Ubuntu, install the runtime and build dependencies:

```sh
sudo apt install gstreamer1.0-tools gstreamer1.0-pipewire \
    gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly \
    build-essential cmake pkgconf libexpat1-dev libfontconfig-dev \
    libfreetype-dev libxkbcommon-dev libwayland-dev libudev-dev \
    libdbus-1-dev libgbm-dev libclang-dev
```

With Rust 1.93 or newer, run `make check`. Install with `sudo make install`, then add **COSMIC Cast** from the panel applet picker.

## Casting

1. Connect the computer and receiver to the same trusted local network.
2. Open **COSMIC Cast** and select a receiver.
3. Choose a screen or window in the desktop picker.
4. To end sharing, open the panel applet and select **Stop casting**. From the standalone window you can also close the window.

If discovery works but playback cannot start, check whether a firewall or wireless client isolation blocks the receiver from reaching the computer. The receiver pulls the live playlist and segments over HTTP from a temporary TCP listener on the computer.

## Nebula Remote integration

With both applets installed, select **Cast screen or window** in the Nebula remote view. The remote launches `cosmic-ext-cast-applet --open`, which opens the native cast controls in a standalone window. Receiver selection is independent of the remote’s saved projector address and pairing. You can use the integration without adding COSMIC Cast to the panel.

## Security and privacy

Sharing requires a receiver selection and confirmation in the desktop picker. Stream files are stored in a private temporary directory and removed when the session ends. The HTTP listener binds to the local interface used to reach the receiver and serves the playlist and segments only to the selected receiver’s address. Discovery and receiver identity are unauthenticated, and video is transmitted over HTTP, so only cast on a trusted local network.

See [CONTRIBUTING.md](CONTRIBUTING.md) to get involved and [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## License

[MIT](LICENSE)
