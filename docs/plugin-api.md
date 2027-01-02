# Plugin API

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

## In-process Rust integration

Native Rust applets can link the `cosmic_ext_cast_applet` library and retain a
`CastSession` for their lifetime. Call `discover()` to list receivers and
`start(receiver_id)` on a Tokio runtime after the user picks a receiver. The
desktop portal prompts the user to select a screen or window. Use `status()`
to present progress and pass its current session ID to `stop(session_id)`.
The existing per-user capture lock also applies to embedded sessions.
