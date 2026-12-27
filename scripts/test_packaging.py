"""Local policy tests. No process launch, production directory or real identity."""

import os
from pathlib import Path
import plistlib
import secrets
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import build
import dmg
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

    def sample_build(self):
        info = self.bundle / "Contents/Info.plist"
        info.parent.mkdir(parents=True)
        info.write_bytes(plistlib.dumps({"ModAVDLocalBuildNumber": "1234567890123456789"}))

    def test_finder_registration_is_private_and_uses_the_verified_marker(self):
        self.sample_build()
        with dev.locked(self.root) as parent, patch.object(dev, "pair", return_value=sample_pair()) as pair:
            pins = pair.return_value
            dev.issue(parent, pins)
            pair.return_value = sample_pair()
            with self.assertRaises(dev.InvalidSession):
                dev.register_finder(parent, self.bundle)
            self.assertEqual(len(list(self.store.iterdir())), 1)
            pair.return_value = pins
            dev.register_finder(parent, self.bundle)
            dev.register_finder(parent, self.bundle)
            self.assertEqual(len(list(self.store.iterdir())), 2)
            entry = self.store / dev.finder_name(self.bundle)
            self.assertEqual(entry.stat().st_mode & 0o777, 0o600)
            self.assertTrue(entry.read_bytes() == (self.root / dev.MARKER).read_bytes())
            self.assertNotIn(pins, entry.read_bytes())
            with patch.object(dev, "active", return_value=False):
                dev.existing(parent, self.bundle, retire=True)
            self.assertFalse(any(self.store.iterdir()))

    def test_finder_registration_does_not_take_over_an_existing_reference(self):
        self.sample_build()
        with dev.locked(self.root) as parent, patch.object(dev, "pair", return_value=sample_pair()) as pair:
            dev.issue(parent, pair.return_value)
            entry = self.store / dev.finder_name(self.bundle)
            entry.write_bytes(b"other")
            entry.chmod(0o600)
            with self.assertRaises(dev.InvalidSession):
                dev.register_finder(parent, self.bundle)
            self.assertEqual(entry.read_bytes(), b"other")

    def test_image_inputs_never_include_the_build_directory(self):
        self.sample_build()
        (self.root / dev.MARKER).write_text("private")
        layout = dmg.layout(self.bundle, self.root / "Install.png")
        self.assertEqual(layout["files"], [str(self.bundle)])
        self.assertEqual(layout["symlinks"], {"Applications": "/Applications"})
        self.assertEqual(list(dmg.files(self.bundle)), [Path("Contents/Info.plist")])
        for name in [dev.MARKER, "mv.ui.sample", "mv.peer.example"]:
            hidden = self.bundle / name
            hidden.write_text("private")
            with self.assertRaises(dev.InvalidSession):
                dmg.files(self.bundle)
            hidden.unlink()
        (self.bundle / "link").symlink_to(self.root / dev.MARKER)
        with self.assertRaises(dev.InvalidSession):
            dmg.files(self.bundle)

    def test_unexpected_volume_contents_and_wrong_applications_link_are_rejected(self):
        mount = self.root / "mount"
        mount.mkdir()
        self.sample_build()
        contents = dmg.files(self.bundle)
        self.bundle.rename(mount / dmg.APP)
        for name in (".DS_Store", ".VolumeIcon.icns", ".background.tiff"):
            (mount / name).write_bytes(b"asset")
        link = mount / "Applications"
        link.symlink_to("/Applications")
        with patch.object(dmg, "verify_bundle") as verify:
            dmg.check_volume(mount, True, contents)
            verify.assert_called_once_with(mount / dmg.APP, True)
            extra = mount / dev.MARKER
            extra.write_text("unexpected")
            with self.assertRaises(dev.InvalidSession):
                dmg.check_volume(mount, True, contents)
            extra.unlink()
            link.unlink()
            link.symlink_to("/tmp")
            with self.assertRaises(dev.InvalidSession):
                dmg.check_volume(mount, True, contents)
            link.unlink()
            link.symlink_to("/Applications")
            (mount / dmg.APP / "Contents/Info.plist").write_text("modified")
            with self.assertRaises(dev.InvalidSession):
                dmg.check_volume(mount, True, contents)
            verify.assert_called_once()

    def test_mounted_image_always_ejected_after_validation_failure(self):
        disk = self.root / "test.dmg"
        nodes = [{"dev-entry": "/dev/disk88"}, {"mount-point": str(self.root)}]
        attach = Mock(stdout=plistlib.dumps({"system-entities": nodes}))
        with patch.object(dmg.subprocess, "run", return_value=attach), \
                patch.object(dev, "command") as command, patch.object(os.path, "ismount", return_value=True), \
                patch.object(os, "statvfs") as stats, patch.object(dmg, "check_volume") as check:
            stats.return_value.f_flag = 0
            with self.assertRaises(dev.InvalidSession):
                dmg.verify_disk(disk, True, {})
            check.assert_not_called()
            command.assert_called_with(dmg.DISKUTIL, "eject", "/dev/disk88")
            stats.return_value.f_flag = os.ST_RDONLY
            check.side_effect = dev.InvalidSession
            with self.assertRaises(dev.InvalidSession):
                dmg.verify_disk(disk, True, {})
            check.assert_called_once_with(self.root, True, {})
            command.assert_called_with(dmg.DISKUTIL, "eject", "/dev/disk88")
            self.assertEqual(command.call_count, 4)

    def test_image_publication_is_exclusive_and_registration_failure_rolls_back(self):
        self.sample_build()
        self.bundle.rename(self.root / dmg.APP)
        fake = Mock()
        fake.build_dmg.side_effect = lambda path, *a, **kw: Path(path).write_bytes(b"image")
        disk = self.root / "ModAVD-0.1.0-macOS-arm64-local.dmg"
        digest = disk.with_suffix(".dmg.sha256")
        with patch.dict(sys.modules, {"dmgbuild": fake}), \
                patch.object(dmg, "verify_bundle", return_value="0.1.0"), \
                patch.object(dev, "existing"), patch.object(dev, "command"), \
                patch.object(dmg, "verify_disk"), patch.object(dev, "register_finder") as register:
            register.side_effect = dev.InvalidSession
            with self.assertRaises(dev.InvalidSession):
                dmg.image(self.root, True)
            self.assertFalse(disk.exists() or digest.exists())
            register.side_effect = None
            self.assertEqual(dmg.image(self.root, True), disk.name)
            self.assertEqual(digest.read_text(), f"{dmg.sha256(disk)}  {disk.name}\n")
            with self.assertRaises(dev.InvalidSession):
                dmg.image(self.root, True)
            self.assertEqual(register.call_count, 2)
            self.assertEqual(fake.build_dmg.call_count, 2)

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
