"""Local policy tests. No process launch, production directory or real identity."""

import os
from pathlib import Path
import secrets
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import build
import dev_session as dev


def sample_pair():
    return b"".join(secrets.token_hex(20).encode() + b"\n" for _ in range(2))


class SessionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.store = self.root / "private"
        self.store.mkdir(mode=0o700)
        self.bundle = self.root / "App.app"
        guard = patch.object(dev, "temporary", side_effect=lambda: dev.directory(self.store, True))
        guard.start()
        self.addCleanup(guard.stop)

    def test_reopen_preserves_the_same_binding_until_every_user_exits(self):
        pins = sample_pair()
        with dev.locked(self.root) as parent, patch.object(dev, "pair", return_value=pins):
            dev.issue(parent, pins)
            label = dev.existing(parent, self.bundle)
            self.assertEqual(len(label), 16)
            self.assertTrue(all(c in "0123456789abcdef" for c in label))
            self.assertTrue(dev.existing(parent, self.bundle) == label)
            self.assertEqual(len(list(self.store.iterdir())), 1)
            with patch.object(dev, "active", return_value=True):
                with self.assertRaises(dev.InvalidSession):
                    dev.existing(parent, self.bundle, retire=True)
            self.assertTrue(dev.existing(parent, self.bundle) == label)
            with patch.object(dev, "active", return_value=False):
                dev.existing(parent, self.bundle, retire=True)
            self.assertFalse(any(self.store.iterdir()))
            self.assertFalse((self.root / dev.MARKER).exists())

    def test_replaced_file_or_signature_cannot_be_adopted(self):
        pins = sample_pair()
        with dev.locked(self.root) as parent:
            dev.issue(parent, pins)
            with patch.object(dev, "pair", return_value=sample_pair()):
                with self.assertRaises(dev.InvalidSession):
                    dev.existing(parent, self.bundle)
            path, = self.store.iterdir()
            other = self.store / "other"
            other.write_bytes(pins)
            other.chmod(0o600)
            other.replace(path)
            with patch.object(dev, "pair", return_value=pins):
                with self.assertRaises(dev.InvalidSession):
                    dev.existing(parent, self.bundle)

    def test_malformed_pairs_never_create_a_file(self):
        with dev.locked(self.root) as parent:
            duplicate = sample_pair()[:41] * 2
            for data in (b"", duplicate, sample_pair()[:-1], secrets.token_bytes(82)):
                with self.assertRaises(dev.InvalidSession):
                    dev.issue(parent, data)
            self.assertFalse(any(self.store.iterdir()))

    def test_exclusive_owned_private_files_only(self):
        with dev.directory(self.store, True) as directory:
            owner = dev.write_once(directory, "owned", b"test")
            with self.assertRaises(FileExistsError):
                dev.write_once(directory, "owned", b"other")
            path = self.store / "owned"
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            path.chmod(0o644)
            with self.assertRaises(dev.InvalidSession):
                dev.read_file(directory, "owned")
            path.chmod(0o600)
            os.link(path, self.store / "second")
            with self.assertRaises(dev.InvalidSession):
                dev.read_file(directory, "owned")
            (self.store / "second").unlink()
            (self.store / "link").symlink_to(path)
            with self.assertRaises(OSError):
                dev.read_file(directory, "link")
            with self.assertRaises(dev.InvalidSession):
                dev.unlink(directory, "owned", (0, 0))
            dev.unlink(directory, "owned", owner)
        self.store.chmod(0o755)
        with self.assertRaises(dev.InvalidSession), dev.directory(self.store, True):
            self.fail("public directory accepted")

    def test_second_issue_cannot_replace_the_first(self):
        with dev.locked(self.root) as parent:
            dev.issue(parent, sample_pair())
            with self.assertRaises(FileExistsError):
                dev.issue(parent, sample_pair())
            self.assertEqual(len(list(self.store.iterdir())), 1)

    def test_adhoc_requires_distinct_roles_and_release_requires_one_team(self):
        with patch.object(dev, "signature", return_value=secrets.token_bytes(40)):
            with self.assertRaises(dev.InvalidSession):
                dev.pair(self.bundle, True)
        with patch.object(dev, "signature", side_effect=[b"a", b"a", b"b"]):
            with self.assertRaises(dev.InvalidSession):
                dev.pair(self.bundle, False)
        with patch.object(dev, "signature", return_value=b"same"):
            self.assertIsNone(dev.pair(self.bundle, False))

    def test_no_probe_or_experimental_clipboard_bundle(self):
        cache = self.root / "CMakeCache.txt"
        for testing, clipboard in [("ON", "OFF"), ("OFF", "ON"), ("ON", "ON")]:
            cache.write_text(f"CMAKE_BUILD_TYPE:STRING=Release\nND_TESTING:BOOL={testing}\n"
                             f"ND_EXPERIMENTAL_CLIPBOARD:BOOL={clipboard}\n")
            with self.assertRaises(dev.InvalidSession):
                build.validate_display(self.root)

    def test_signed_layouts_and_no_literal_pins_in_outer_seal(self):
        for development in (True, False):
            cli, display, ui = dev.products(self.bundle, development)
            self.assertEqual(cli.parent, display.parent)
            self.assertEqual(ui.parent, self.bundle / "Contents/MacOS")
            self.assertEqual(cli.parent == ui.parent, not development)
        file = self.bundle / "Contents/_CodeSignature/CodeResources"
        file.parent.mkdir(parents=True)
        file.write_bytes(b"resource seal")
        pins = sample_pair()
        build.check_seal(self.bundle, pins)
        file.write_bytes(pins[:40])
        with self.assertRaises(dev.InvalidSession):
            build.check_seal(self.bundle, pins)


if __name__ == "__main__":
    unittest.main()
