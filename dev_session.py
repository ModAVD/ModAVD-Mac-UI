#!/usr/bin/env python3
"""Local only. The trusted build issues a binding. Reopening never issues one."""

import argparse
import contextlib
import fcntl
import os
from pathlib import Path
import plistlib
import re
import secrets
import stat
import subprocess
import sys

OUTPUT = Path(__file__).resolve().parent / "out" / "macos-ui"
MARKER = ".next-session"
LABEL_ENV = "MODAVD_NEXT_PEER_MANIFEST"
DISPLAY = "NextDisplay.app"
CLI_ROLE = "org.modavd.cli"
DISPLAY_ROLE = "org.modavd.NextDisplay.lab"
BUNDLE_ID = "org.modavd.manager.mac"


class InvalidSession(Exception):
    """Never include credentials or process output in an exception."""


def require(value):
    if not value:
        raise InvalidSession()


def command(*args):
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    require(result.returncode == 0)
    return result.stdout + result.stderr


def verify(path):
    command("/usr/bin/codesign", "--verify", "--deep", "--strict", path)


def signature(path, role, development):
    verify(path)
    lines = command("/usr/bin/codesign", "-dvvv", path).splitlines()
    require(b"Identifier=" + role.encode() in lines)
    if development:
        require(b"Signature=adhoc" in lines)
        matches = [s[7:] for s in lines if re.fullmatch(b"CDHash=[0-9a-f]{40}", s)]
    else:
        require(any(s.startswith(b"Authority=Developer ID Application: ") for s in lines))
        matches = [s[15:] for s in lines if re.fullmatch(b"TeamIdentifier=[A-Z0-9]{10}", s)]
    require(len(matches) == 1)
    return matches[0]


def products(bundle, development=True):
    macos = bundle / "Contents/MacOS"
    # codesign writes literal ad-hoc designated requirements for code directly
    # under MacOS. Seal every byte of the development tools as resources instead.
    # Verify each signed role independently in both layouts.
    tools = bundle / "Contents/Resources/Tools" if development else macos
    return tools / "modavd", tools / DISPLAY, macos / "modavd-macos"


def pair(bundle, development):
    cli, display, _ = products(bundle, development)
    outer = signature(bundle, BUNDLE_ID, development)
    one = signature(cli, CLI_ROLE, development)
    two = signature(display, DISPLAY_ROLE, development)
    if development:
        require(one != two)
        return one + b"\n" + two + b"\n"
    require(outer == one == two)


@contextlib.contextmanager
def directory(path, private):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        info = os.fstat(fd)
        require(info.st_uid == os.getuid())
        require(stat.S_IMODE(info.st_mode) == 0o700 if private else not info.st_mode & 0o022)
        yield fd
    finally:
        os.close(fd)


def temporary():
    root = Path(command("/usr/bin/getconf", "DARWIN_USER_TEMP_DIR").decode().strip()).resolve(strict=True)
    require(Path("/private/var/folders") in root.parents)
    return directory(root, True)


def checked(info):
    require(stat.S_ISREG(info.st_mode) and info.st_uid == os.getuid()
            and info.st_nlink == 1 and stat.S_IMODE(info.st_mode) == 0o600)
    return info.st_dev, info.st_ino


def unlink(parent, name, expected):
    require(checked(os.stat(name, dir_fd=parent, follow_symlinks=False)) == expected)
    os.unlink(name, dir_fd=parent)


def write_once(parent, name, data):
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC
    fd = os.open(name, flags, 0o600, dir_fd=parent)
    try:
        identity = checked(os.fstat(fd))
        try:
            require(os.write(fd, data) == len(data))
            os.fsync(fd)
            require(checked(os.fstat(fd)) == identity)
        except BaseException:
            unlink(parent, name, identity)
            raise
        return identity
    finally:
        os.close(fd)


def read_file(parent, name):
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK, dir_fd=parent)
    try:
        identity = checked(os.fstat(fd))
        data = os.read(fd, 128)
        require(len(data) < 128 and checked(os.fstat(fd)) == identity)
        return data, identity
    finally:
        os.close(fd)


@contextlib.contextmanager
def locked(output):
    with directory(output, False) as parent:
        fcntl.flock(parent, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield parent


def issue(parent, pins):
    """Called only with the signed, verified output of this build, under lock."""
    require(re.fullmatch(rb"[0-9a-f]{40}\n[0-9a-f]{40}\n", pins) and pins[:40] != pins[41:81])
    label = secrets.token_hex(8)
    name = "mv.peer." + label
    with temporary() as root:
        device, inode = write_once(root, name, pins)
        try:
            # Keep only an opaque label and the file identity outside the application.
            write_once(parent, MARKER, f"{label} {device} {inode}\n".encode())
        except BaseException:
            unlink(root, name, (device, inode))
            raise


def active(bundle):
    cli, display, ui = products(bundle)
    paths = (ui, cli, display / "Contents/MacOS/NextDisplay")
    require(all(path.is_file() for path in paths))
    result = subprocess.run(["/usr/sbin/lsof", "-nP", "-t", *paths], capture_output=True)
    require(result.returncode in (0, 1) and not result.stderr)
    return result.returncode == 0 or bool(result.stdout)


def finder_name(bundle):
    # Keep compatibility with local builds made before Finder registration.
    info = bundle / "Contents/Info.plist"
    if not info.is_file():
        return None
    serial = plistlib.loads(info.read_bytes()).get("ModAVDLocalBuildNumber")
    if serial is None:
        return None
    require(isinstance(serial, str) and re.fullmatch(r"[0-9]{19,20}", serial))
    return "mv.ui." + serial


def register_finder(parent, bundle):
    """Register a verified local build on this Mac only, while holding locked(output)."""
    existing(parent, bundle)
    marker, _ = read_file(parent, MARKER)
    name = finder_name(bundle)
    require(name is not None)
    with temporary() as root:
        try:
            write_once(root, name, marker)
        except FileExistsError:
            saved, _ = read_file(root, name)
            require(secrets.compare_digest(saved, marker))


def unregister_finder(root, bundle, marker):
    name = finder_name(bundle)
    if name is None:
        return
    try:
        saved, identity = read_file(root, name)
    except FileNotFoundError:
        return
    require(secrets.compare_digest(saved, marker))
    unlink(root, name, identity)


def existing(parent, bundle, retire=False):
    marker, owner = read_file(parent, MARKER)
    fields = re.fullmatch(rb"([0-9a-f]{16}) ([0-9]+) ([0-9]+)\n", marker)
    require(fields)
    label = fields[1].decode()
    name = "mv.peer." + label
    with temporary() as root:
        data, identity = read_file(root, name)
        require(identity == (int(fields[2]), int(fields[3])))
        require(secrets.compare_digest(data, pair(bundle, True)))
        if retire:
            require(not active(bundle))
            unregister_finder(root, bundle, marker)
            unlink(root, name, identity)
            unlink(parent, MARKER, owner)
    return label


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("action", choices=("run", "retire"))
    args = parser.parse_args()
    output = args.output.resolve(strict=True)
    bundle = output / "ModAVD.app"
    with locked(output) as parent:
        label = existing(parent, bundle, args.action == "retire")
        if args.action == "run":
            # A second desktop process may take over the same independent window.
            # exec releases the build lock (O_CLOEXEC).
            ui = products(bundle)[2]
            env = dict(os.environ)
            env[LABEL_ENV] = label
            os.execve(ui, [ui], env)
    print("Local binding retired.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, InvalidSession, UnicodeError):
        sys.exit("Cannot use this local session. Check the signed build and stop all sessions before retiring it.")
