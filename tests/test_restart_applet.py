import importlib.util
import os
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "restart_applet", Path(__file__).resolve().parents[1] / "scripts/restart-applet.py"
)
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)


class RestartTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.target = "/home/example/.local/bin/cosmic-ext-cast-applet"
        self.proc = root / "123"
        self.parent = root / "100"
        self.proc.mkdir()
        self.parent.mkdir()
        (self.proc / "exe").symlink_to(self.target + " (deleted)")
        (self.proc / "status").write_text("PPid:\t100\n")
        (self.parent / "exe").symlink_to("/usr/bin/cosmic-panel")

    def matches(self, *args, target=None):
        command = b"\0".join([b"cosmic-ext-cast-applet", *args]) + b"\0"
        (self.proc / "cmdline").write_bytes(command)
        return helper.is_cast_process(self.proc, target or self.target, os.getuid())

    def test_matches_supervised_applet_and_service_after_replacement(self):
        self.assertTrue(self.matches())
        self.assertTrue(self.matches(b"--plugin-service"))

    def test_leaves_cli_and_standalone_windows_alone(self):
        self.assertFalse(self.matches(b"plugin", b"status"))
        self.assertFalse(self.matches(b"--window"))
        self.assertFalse(self.matches(b"--plugin-service", target="/other/bin/cosmic-ext-cast-applet"))

    def test_requires_supervisor_for_panel_invocation_only(self):
        (self.parent / "exe").unlink()
        (self.parent / "exe").symlink_to("/usr/bin/bash")
        self.assertFalse(self.matches())
        self.assertTrue(self.matches(b"--plugin-service"))


if __name__ == "__main__":
    unittest.main()
