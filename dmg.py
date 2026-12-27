#!/usr/bin/env python3
"""Build a drag-to-Applications disk image from the verified desktop bundle."""

import argparse
import hashlib
import os
from pathlib import Path
import platform
import plistlib
import re
import subprocess
import sys
import tempfile

import build
import dev_session as session
from dev_session import BUNDLE_ID, OUTPUT, require

APP = "ModAVD.app"
BACKGROUND = Path(__file__).resolve().parent / "scripts" / "dmg-background.swift"
HDIUTIL = "/usr/bin/hdiutil"
DISKUTIL = "/usr/sbin/diskutil"


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def files(bundle):
    require(bundle.is_dir() and not bundle.is_symlink())
    result = {}
    for p in bundle.rglob("*"):
        require(not p.is_symlink() and (p.is_file() or p.is_dir()))
        require(p.name != session.MARKER and not p.name.startswith(("mv.peer.", "mv.ui.")))
        if p.is_file():
            result[p.relative_to(bundle)] = sha256(p)
    return result


def verify_bundle(bundle, local):
    info = plistlib.loads((bundle / "Contents" / "Info.plist").read_bytes())
    require(info["CFBundleIdentifier"] == BUNDLE_ID and info["ModAVDLocalBuild"] is local)
    require(info["LSMinimumSystemVersion"] == build.MIN_OS)
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", info["CFBundleShortVersionString"]))
    pins = session.pair(bundle, local)
    if local:
        build.check_seal(bundle, pins)
        require(session.finder_name(bundle) is not None)
    return info["CFBundleShortVersionString"]


def layout(bundle, backdrop):
    # Do not glob the output directory. It may contain a development marker,
    # an entire Android workspace or unrelated build artifacts.
    return {
        "format": "UDZO",
        "filesystem": "HFS+",
        "files": [str(bundle)],
        "symlinks": {"Applications": "/Applications"},
        "background": str(backdrop),
        "icon": str(bundle / "Contents/Resources/ModAVD.icns"),
        "window_rect": ((160, 150), (688, 410)),
        "default_view": "icon-view",
        "icon_locations": {APP: (163, 200), "Applications": (525, 200)},
        # Hiding the extension sets FinderInfo on the sealed application.
        # Leave its metadata intact for codesign --strict.
        "text_size": 14,
        "icon_size": 116,
    }


def check_volume(mount, local, contents):
    mandatory = {APP, "Applications", ".DS_Store", ".VolumeIcon.icns", ".background.tiff"}
    system = {".fseventsd", ".Trashes", ".Spotlight-V100", ".TemporaryItems", ".metadata_never_index"}
    names = {p.name for p in mount.iterdir()}
    require(mandatory <= names <= mandatory | system)
    require(os.readlink(mount / "Applications") == "/Applications")
    for name in mandatory - {APP, "Applications"}:
        p = mount / name
        require(p.is_file() and not p.is_symlink() and p.stat().st_size > 0)
    require(files(mount / APP) == contents)
    verify_bundle(mount / APP, local)


def verify_disk(disk, local, contents):
    session.command(HDIUTIL, "verify", disk)
    attach = subprocess.run([DISKUTIL, "image", "attach", "--readOnly", "--nobrowse",
                             "--plist", disk], capture_output=True, check=True)
    nodes = plistlib.loads(attach.stdout)["system-entities"]
    device = nodes[0]["dev-entry"]
    require(re.fullmatch(r"(?:/dev/)?disk[0-9]+", device))
    try:
        mounts = [Path(item["mount-point"]) for item in nodes if item.get("mount-point")]
        require(len(mounts) == 1 and os.path.ismount(mounts[0]))
        require(os.statvfs(mounts[0]).f_flag & os.ST_RDONLY)
        check_volume(mounts[0], local, contents)
    finally:
        session.command(DISKUTIL, "eject", device)


def image(output, local):
    import dmgbuild

    bundle = output / APP
    with session.locked(output) as parent:
        version = verify_bundle(bundle, local)
        contents = files(bundle)
        if local:
            session.existing(parent, bundle)
        suffix = "-local" if local else ""
        target = output / f"ModAVD-{version}-macOS-arm64{suffix}.dmg"
        checksum = target.with_suffix(".dmg.sha256")
        require(not os.path.lexists(target) and not os.path.lexists(checksum))
        with tempfile.TemporaryDirectory(prefix=".image-", dir=output) as stage:
            stage = Path(stage)
            disk = stage / "ModAVD.dmg"
            session.command("/usr/bin/xcrun", "swift", BACKGROUND, stage, "local" if local else "release")
            dmgbuild.build_dmg(str(disk), "ModAVD" + (" Local" if local else ""),
                               settings=layout(bundle, stage / "Install.png"))
            verify_disk(disk, local, contents)
            digest = sha256(disk)
            # Both files are new and on the same filesystem. Never clobber
            # another build's result or replace a path between checks.
            os.link(disk, target)
            try:
                owner = session.write_once(parent, checksum.name, f"{digest}  {target.name}\n".encode())
                if local:
                    try:
                        session.register_finder(parent, bundle)
                    except BaseException:
                        session.unlink(parent, checksum.name, owner)
                        raise
            except BaseException:
                if disk.samefile(target):
                    target.unlink()
                raise
    return target.name


def main():
    if (platform.system(), platform.machine()) != ("Darwin", "arm64"):
        raise SystemExit("Build the disk image on an Apple Silicon Mac.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", default=OUTPUT, type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--local-session", action="store_true", help="Verify and register this build on this Mac")
    mode.add_argument("--developer-id", action="store_true", help="Require matching Developer ID signatures")
    args = parser.parse_args()
    os.umask(0o077)
    output = args.output.resolve(strict=True)
    require(not any(p.suffix.lower() == ".app" for p in (output, *output.parents)))
    print("Verified", image(output, args.local_session))
    if args.local_session:
        print("Local use only. This disk image contains no development binding.")


if __name__ == "__main__":
    try:
        main()
    except ImportError:
        sys.exit("Install the pinned disk image build requirements first.")
    except (OSError, KeyError, ValueError, session.InvalidSession, subprocess.SubprocessError):
        sys.exit("Disk image verification failed. Check the signed input, mount, binding and output names.")
