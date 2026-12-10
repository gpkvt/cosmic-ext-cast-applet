#!/usr/bin/env python3
"""Restart the installed Cast applet and its session-bus service."""

import os
from pathlib import Path
import signal
import sys


def executable(proc):
    return os.readlink(proc / "exe").removesuffix(" (deleted)")


def is_cast_process(proc, target, uid):
    """Match our service or a panel-supervised instance of our applet."""
    if proc.stat().st_uid != uid or executable(proc) != target:
        return False
    args = (proc / "cmdline").read_bytes().rstrip(b"\0").split(b"\0")
    if not args[0]:
        return False
    if args[1:] == [b"--plugin-service"]:
        return True
    if len(args) != 1:
        return False
    parent = next(
        (line.split()[1] for line in (proc / "status").read_text().splitlines()
         if line.startswith("PPid:")),
        "",
    )
    if not parent.isdigit() or parent == "0":
        return False
    supervisor = proc.parent / parent
    return (supervisor.stat().st_uid == uid
            and Path(executable(supervisor)).name == "cosmic-panel")


def restart(target, proc_root=Path("/proc")):
    uid = os.getuid()
    if uid == 0:
        print("Skipping restart as root; run make restart-user as your desktop user.")
        return 0
    target = str(Path(target).resolve(strict=True))
    count = 0
    failed = False
    for proc in proc_root.iterdir():
        if not proc.name.isdecimal():
            continue
        try:
            if not is_cast_process(proc, target, uid):
                continue
            # A pidfd avoids signalling an unrelated process if the PID is reused.
            with_pid = os.pidfd_open(int(proc.name))
            try:
                if not is_cast_process(proc, target, uid):
                    continue
                signal.pidfd_send_signal(with_pid, signal.SIGTERM)
                count += 1
            finally:
                os.close(with_pid)
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            # Other users' processes and exiting processes are normal.
            continue
        except OSError as error:
            print(f"Applet restart request failed: {error}", file=sys.stderr)
            failed = True
    if count:
        print(f"Requested restart of {count} COSMIC Cast process(es).")
    elif not failed:
        print("No running COSMIC Cast applet or service found.")
    return int(failed)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: restart-applet.py INSTALLED_BINARY")
    try:
        sys.exit(restart(sys.argv[1]))
    except OSError as error:
        sys.exit(f"Applet restart unavailable: {error}")
