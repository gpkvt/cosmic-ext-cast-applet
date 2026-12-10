# COSMIC Cast

Share a monitor or an application window from the COSMIC panel. COSMIC Cast opens GNOME Network Displays, which handles receiver discovery and streaming and uses the desktop screen-sharing portal to select a source.

The Nebula Capsule 3 Laser is the first target. GNOME Network Displays supports Google Cast and Miracast receivers. Available source types depend on the desktop portal. Receiver playback, including on the Capsule 3 Laser, still needs hardware verification. [Backend capabilities](https://github.com/GNOME/gnome-network-displays/tree/master)

## Installation

Install GNOME Network Displays 0.91 or later with your distribution’s package manager. On Pop!_OS or Ubuntu, install the runtime and build dependencies:

```sh
sudo apt install gnome-network-displays build-essential cmake pkgconf \
    libexpat1-dev libfontconfig-dev libfreetype-dev libxkbcommon-dev \
    libwayland-dev libudev-dev libdbus-1-dev libgbm-dev libclang-dev
```

With Rust 1.93 or newer, run `make check` and `make build`. Install with `sudo make install`, then add **COSMIC Cast** from the panel applet picker.

## Casting

1. Open COSMIC Cast and choose **Cast screen or window**.
2. Select your receiver in GNOME Network Displays. For Google Cast, connect the computer and receiver to the same local network.
3. Choose a monitor or window when the desktop portal prompts. To end the stream, disconnect in GNOME Network Displays.

## Nebula Remote integration

With both applets installed, select **Cast screen or window** in the Nebula remote view. Nebula Remote launches `cosmic-ext-cast-applet --open`. You can use this integration without adding COSMIC Cast to the panel. Receiver selection is handled in GNOME Network Displays, independently of the remote’s saved projector address and pairing.

See [CONTRIBUTING.md](CONTRIBUTING.md) to get involved and [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## License

[MIT](LICENSE)
