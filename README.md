# COSMIC Cast

A planned COSMIC panel applet for sharing a monitor or an individual application window with a TV or projector over the local network.

The first receiver target is Google Cast on the Nebula Capsule 3 Laser. Other Google Cast receivers will be tested against the same sender. Other casting protocols would require their own receiver discovery and streaming support.

## First milestone

- Discover Google Cast receivers and list them in the panel applet.
- Let the user select a monitor or window through the desktop screen-sharing picker.
- Stream the selected source to the receiver and provide a Stop button in the panel.
- Verify monitor and window casting on the Capsule 3 Laser, including stopping and reconnecting.

The planned capture path is the Wayland ScreenCast portal and PipeWire. The first technical milestone is to verify that the projector can play a live stream generated from that capture path.

Project status: planning.

[Capsule 3 Laser product specifications](https://www.soundcore.com/products/d2426-capsule-3-laser)

See [CONTRIBUTING.md](CONTRIBUTING.md) to get involved and [SECURITY.md](SECURITY.md) for private vulnerability reporting.

## License

[MIT](LICENSE)
