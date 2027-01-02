# Repository instructions

- Keep changes focused. Target the Rust/libcosmic panel applet and use the desktop ScreenCast portal for selecting a monitor or window.
- Require explicit source and receiver selection before streaming. Keep capture and network I/O off the UI thread, and release capture resources when sharing stops.
- Verify receiver capabilities with documentation or observed behavior. Report the device and firmware when describing hardware test results.
- Use fixtures or loopback for automated tests. Keep live-device testing separate.
- Update the README and changelog for user-visible changes. Report the checks actually run.

## Components and integration

- `src/main.rs` contains the panel and standalone window. `src/plugin.rs` owns the shared session and exposes the D-Bus `com.gpkvt.CosmicCastApplet.Plugin1` interface and JSON CLI.
- `src/discovery.rs` discovers Google Cast receivers. `src/cast.rs` manages receiver commands. `src/stream.rs` opens the portal capture, starts GStreamer, and serves the live HLS stream.
- Nebula Remote opens the standalone controls with `cosmic-ext-cast-applet --open`. Keep that entry point and the documented Plugin1 command signatures compatible with existing clients. Stop requests are scoped to a session ID so a stale request cannot stop a later cast.

## Build and verification

- Run `make check` for formatting, tests, and a locked Cargo check. Run `cargo test --locked test_pattern_produces_playable_hls_files -- --ignored` when changing the encoder or stream packaging. This test uses a generated pattern and requires the GStreamer runtime plugins.
- Run `make build` for the release binary. `make install-user` installs the binary, desktop entry, and D-Bus service. `make restart-user` reloads the installed Cast applet and service. `make install` (or `make update`) pulls with fast-forward only, then builds, installs for the user and restarts; `UPDATE=0` skips the pull.
- Check staged installs with `make install-files DESTDIR=/path/to/stage`. Validate the desktop entry with `desktop-file-validate data/com.gpkvt.CosmicCastApplet.desktop`.

## Casting diagnostics

- Use `cosmic-ext-cast-applet plugin status` or the panel's **Copy status** or **Copy error** button to inspect the current stage.
- Distinguish receiver launch, playlist fetch, video segment requests, and observed playback. A Cast icon on the projector confirms launch. A segment request confirms delivery activity. Verify playback on the receiver before reporting success.
- The receiver fetches video over TCP port `17890`. The applet binds the listener to the local interface used to reach the receiver and checks the receiver IP and session token before serving files. Preserve those checks when changing HTTP handling.
