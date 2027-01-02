# Changelog

## Unreleased

- `make install` now clears the terminal, pulls, builds, installs for your account and restarts the running applet, like `make update`. Use `UPDATE=0` to skip the pull. For a system-wide install, use `make build` and `sudo make install-files`.

- Start live playback after four one-second segments and keep six seconds in the playlist to reduce delay.

- Expose the Google Cast backend as a Rust library for in-process discovery and screen sharing. The existing D-Bus service and CLI use the shared session controller.

- Reduce startup buffering with a lower video bitrate, five completed segments at launch, and a longer retained playlist.

- Use one-second HLS segments to reduce startup and playback delay while retaining the silent AAC track.

- Add a silent AAC compatibility track and retain a longer live playback buffer.

- Keep playback running through partial Cast status updates and use explicit receiver errors to end a stream.

- Keep the stream available when the receiver reports that it is still loading.

- Bundle the Cast icon and use the installed binary path in the panel launcher.
- Restart the running Cast applet and service after an update.

- Add user installation, update, and restart targets. Keep the copy button visible during cast setup.

- Use a fixed video port, distinguish launch failures from video fetch failures, and make error messages copyable.

- Add a versioned D-Bus and JSON CLI plugin API for discovery, start, stop, and status. Share one active session across the panel and Nebula Remote window.
- Discover Google Cast receivers in the applet and stream portal-selected PipeWire sources as live H.264 video.
- Open native Cast controls when launched from Nebula Remote.
- Add a native COSMIC applet and a command for opening the GNOME Network Displays cast workflow from Nebula Remote.

- Added the project brief, contribution guidelines, and GitHub issue and pull request templates.
