# Repository instructions

- Keep changes focused. Target the Rust/libcosmic panel applet and use the desktop ScreenCast portal for selecting a monitor or window.
- Require explicit source and receiver selection before streaming. Keep capture and network I/O off the UI thread, and release capture resources when sharing stops.
- Verify receiver capabilities with documentation or observed behavior. Report the device and firmware when describing hardware test results.
- Use fixtures or loopback for automated tests. Keep live-device testing separate.
- Update the README and changelog for user-visible changes. Report the checks actually run.
