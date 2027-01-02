# Troubleshooting

## Read the current state

Use **Copy status** or **Copy error** at the top of the controls, or run:

```sh
cosmic-ext-cast-applet plugin status
```

`accepted` means that the receiver has accepted the load command. It does not prove that the picture is visible, so look at the receiver too.

## No receiver is found

List the receivers from a terminal:

```sh
cosmic-ext-cast-applet plugin discover
```

The computer and the receiver must be in the same network. Guest networks and wireless client isolation keep devices apart from each other.

## The receiver is found, but nothing plays

- **The Cast icon appears, but no picture:** the receiver has started, but probably cannot fetch the video. It does so over TCP port `17890` of the computer. See [Casting](../README.md#casting) for the firewall rule.
- **The picture is late:** this is expected. The receiver buffers the live stream and runs several seconds behind the desktop.
- **The desktop picker offers no screen or window:** the sources depend on the desktop portal, not on this applet.

If the problem stays, see [SUPPORT.md](../SUPPORT.md) for what a report needs.
