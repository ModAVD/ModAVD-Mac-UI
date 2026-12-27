#!/usr/bin/env python3
"""Assemble a signed arm64 desktop app from explicit, trusted local inputs."""

import argparse
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

import dev_session as session
from dev_session import BUNDLE_ID, CLI_ROLE, DISPLAY, DISPLAY_ROLE, OUTPUT, require

HERE = Path(__file__).resolve().parent
MIN_OS = "13.0"
ARCH = "aarch64-apple-darwin"
LEGAL = {"abseil", "c-ares", "grpc-NOTICE", "grpc-utf8_range", "grpc", "openssl",
         "protobuf-utf8_range", "protobuf", "re2"}


def run(*args, cwd=HERE, capture=False, env=None):
    # In particular, never relay codesign diagnostics or staging paths.
    result = subprocess.run(args, cwd=cwd, env=env, capture_output=True)
    if result.returncode:
        raise SystemExit(f"Build step {Path(args[0]).name} failed ({result.returncode}).")
    if capture:
        return result.stdout


def icon(staging, resources):
    iconset = staging / "ModAVD.iconset"
    iconset.mkdir()
    for point in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            name = iconset / f"icon_{point}x{point}{suffix}.png"
            size = str(point * scale)
            run("sips", "-s", "format", "png", "-z", size, size,
                HERE / "assets/ModAVD.svg", "--out", name, capture=True)
    run("iconutil", "-c", "icns", iconset, "-o", resources / "ModAVD.icns")


def notices(resources, packages):
    for name in ("LICENSE", "NOTICE"):
        shutil.copyfile(HERE / name, resources / name)
    # Record the selected Rust dependencies, including their upstream notices
    # where present in the source packages. Never put local paths in the bundle.
    with (resources / "Rust-Dependencies.txt").open("w", encoding="utf-8") as report:
        for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
            if not package["source"]:
                continue
            name, version = package["name"], package["version"]
            print(f"\n{name} {version} ({package['license']})", file=report)
            print(f"https://crates.io/crates/{name}/{version}", file=report)
            directory = Path(package["manifest_path"]).parent
            for entry in sorted(directory.iterdir()):
                if entry.name.upper().startswith(("LICENSE", "NOTICE", "COPYING")) and entry.is_file():
                    print(entry.read_text(errors="replace"), file=report)


def go_notices(resources, manager, env):
    def go(*args):
        return run("go", *args, cwd=manager, env=env, capture=True).decode().strip()

    modules = go("list", "-mod=readonly", "-deps", "-f",
                 "{{if .Module}}{{if not .Module.Main}}{{.Module.Path}} {{.Module.Version}}{{end}}{{end}}", ".")
    with (resources / "Go-Dependencies.txt").open("w", encoding="utf-8") as report:
        print("Go runtime", go("env", "GOVERSION"), file=report)
        print((Path(go("env", "GOROOT")) / "LICENSE").read_text(), file=report)
        for module in sorted(set(modules.splitlines())):
            if not module.strip():
                continue
            name, version = module.split()
            folder = Path(go("list", "-mod=readonly", "-m", "-f", "{{.Dir}}", name))
            require(folder.is_absolute())
            print(name, version, file=report)
            print((folder / "LICENSE").read_text(), file=report)


def validate_display(build):
    cache = set((build / "CMakeCache.txt").read_text().splitlines())
    require({"CMAKE_BUILD_TYPE:STRING=Release", "ND_TESTING:BOOL=OFF",
             "ND_EXPERIMENTAL_CLIPBOARD:BOOL=OFF"}.issubset(cache))
    app = build / DISPLAY
    require(not app.is_symlink() and not any(p.is_symlink() for p in app.rglob("*")))
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    require(info.get("CFBundleIdentifier") == DISPLAY_ROLE
            and info.get("CFBundleExecutable") == "NextDisplay"
            and info.get("LSMinimumSystemVersion") == MIN_OS)
    legal = app / "Contents/Resources/Legal"
    for name in LEGAL:
        require((legal / (name + ".txt")).stat().st_size > 0)
    binary = (app / "Contents/MacOS/NextDisplay").read_bytes()
    require(all(flag not in binary for flag in (b"--probe", b"--lab", b"--fail-setup")))
    session.verify(app)
    return app


def check_executable(path):
    require(run("lipo", "-archs", path, capture=True).strip() == b"arm64")
    info = run("xcrun", "vtool", "-show-build", path, capture=True)
    require(re.findall(rb"\bminos (\S+)", info) == [MIN_OS.encode()] and b"platform MACOS" in info)
    links = run("otool", "-L", path, capture=True).splitlines()[1:]
    require(links and all(line.strip().startswith((b"/usr/lib/", b"/System/Library/")) for line in links))


def sign(path, identity, identifier=None):
    opts = ["--options", "runtime", "--timestamp"] if identity else ["--timestamp=none"]
    if identifier:
        opts.extend(["--identifier", identifier])
    run("/usr/bin/codesign", "--force", "--sign", identity or "-", *opts, path)
    session.verify(path)


def environment(manager):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("MODAVD_", "DYLD_"))}
    env.update(MACOSX_DEPLOYMENT_TARGET=MIN_OS, CGO_ENABLED="1", GOOS="darwin", GOARCH="arm64",
               GOWORK="off", GOTOOLCHAIN="local")
    for name in ("CGO_CFLAGS", "CGO_CXXFLAGS", "CGO_LDFLAGS"):
        env[name] = f"-O2 -g -mmacosx-version-min={MIN_OS}"
    flags = env.get("CARGO_ENCODED_RUSTFLAGS")
    if flags is None:
        flags = "\x1f".join(env.get("RUSTFLAGS", "").split())
    sysroot = run("rustc", "--print", "sysroot", capture=True).decode().strip()
    paths = [(Path.home(), "~"), (env.get("CARGO_HOME", Path.home() / ".cargo"), "cargo"),
             (env.get("CARGO_TARGET_DIR", HERE / "target"), "target"), (HERE, "ModAVD-Mac-UI"),
             (sysroot, "rust")]
    extra = [f"--remap-path-prefix={p}={v}" for p, v in paths]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, [flags, *extra]))
    require(run("go", "env", "GOOS", "GOARCH", "CGO_ENABLED", cwd=manager,
                env=env, capture=True).splitlines() == [b"darwin", b"arm64", b"1"])
    return env


def build(staging, manager, source, identity):
    env = environment(manager)
    features = [] if identity else ["--features", "local-peer"]
    if not identity:
        # Public build number only. No development label or peer digest is
        # known until every bundled executable has been signed and verified.
        serial = str(time.time_ns())
        env["MODAVD_LOCAL_BUILD_NUMBER"] = serial
    print("Building the Rust desktop and native Manager CLI…", flush=True)
    run("cargo", "build", "--release", "--locked", "--target", ARCH, *features, env=env)
    manifest = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked",
                              "--filter-platform", ARCH, *features, capture=True, env=env))
    bundle = staging / "ModAVD.app"
    cli, display, ui = session.products(bundle, not identity)
    resources = bundle / "Contents/Resources"
    ui.parent.mkdir(parents=True)
    resources.mkdir()
    cli.parent.mkdir(exist_ok=True)
    shutil.copy(Path(manifest["target_directory"]) / ARCH / "release" / ui.name, ui)
    run("xcrun", "strip", "-S", "-x", ui)
    shutil.copytree(source, display)
    # Per-build public serials separate reproducible ad-hoc signatures. They
    # are not labels and cannot grant access to another build's sessions.
    flags = "-s -w"
    if not identity:
        flags += " -buildid=" + serial
        plist = display / "Contents/Info.plist"
        info = plistlib.loads(plist.read_bytes())
        info["ModAVDLocalBuildNumber"] = serial
        plist.write_bytes(plistlib.dumps(info))
    run("go", "build", "-mod=readonly", "-trimpath", "-buildvcs=false", "-ldflags=" + flags,
        "-o", cli, ".", cwd=manager, env=env)
    sign(display, identity)
    sign(cli, identity, CLI_ROLE)
    for path in (ui, cli, display / "Contents/MacOS/NextDisplay"):
        check_executable(path)
    result = json.loads(run(cli, "--root", ".", "--quiet", "--json", "version", cwd=staging,
                            env=dict(env, MODAVD_NEXT_DISPLAY=DISPLAY), capture=True))
    require(result.get("ok") is True and result["data"]["protocol"] == 2)
    version = result["data"]["version"]
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version))
    info = {
        "CFBundleDisplayName": "ModAVD", "CFBundleName": "ModAVD",
        "CFBundleExecutable": ui.name, "CFBundleIconFile": "ModAVD.icns",
        "CFBundleIdentifier": BUNDLE_ID, "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundlePackageType": "APPL", "CFBundleShortVersionString": version,
        "CFBundleVersion": version, "CFBundleDevelopmentRegion": "zh-Hans",
        "CFBundleLocalizations": ["zh-Hans", "en"], "LSMinimumSystemVersion": MIN_OS,
        "NSHighResolutionCapable": True, "NSPrincipalClass": "NSApplication",
        "ModAVDLocalBuild": not identity,
    }
    if not identity:
        info["ModAVDLocalBuildNumber"] = serial
    plist = bundle / "Contents/Info.plist"
    plist.write_bytes(plistlib.dumps(info))
    run("plutil", "-lint", plist)
    icon(staging, resources)
    notices(resources, manifest["packages"])
    go_notices(resources, manager, env)
    for name in ("LICENSE", "NOTICE"):
        shutil.copyfile(manager / name, resources / ("Manager-" + name + ".txt"))
    sign(bundle, identity)
    pins = session.pair(bundle, not identity)
    if pins:
        check_seal(bundle, pins)
    return bundle, pins


def check_seal(bundle, pins):
    # Inspect final signed files, including the outer CodeResources. Never put
    # any of these values in a program argument or diagnostic.
    for path in bundle.rglob("*"):
        require(not path.is_symlink())
        if path.is_file():
            data = path.read_bytes()
            require(not any(pin in data for pin in pins.splitlines()))


def install(output, parent, staging, bundle, pins):
    target = output / bundle.name
    previous = staging / "previous.app"
    require(not target.is_symlink())
    if target.exists():
        info = plistlib.loads((target / "Contents/Info.plist").read_bytes())
        require(info.get("CFBundleIdentifier") == BUNDLE_ID and info.get("ModAVDLocalBuild") is True)
        require(not session.active(target))
        target.rename(previous)
    try:
        bundle.rename(target)
        require(session.pair(target, pins is not None) == pins)
        if pins is not None:
            session.issue(parent, pins)
    except BaseException:
        if not bundle.exists():
            target.rename(bundle)
        if previous.exists():
            previous.rename(target)
        raise


def main():
    if (platform.system(), platform.machine()) != ("Darwin", "arm64"):
        raise SystemExit("Run this build natively on Apple Silicon.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manager-source", required=True, type=Path)
    parser.add_argument("--display-build", required=True, type=Path)
    parser.add_argument("--output", default=OUTPUT, type=Path)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--identity", help="Developer ID Application signing identity")
    group.add_argument("--local-session", action="store_true", help="Sign ad hoc and issue a development binding")
    args = parser.parse_args()
    require(args.local_session or (args.identity and args.identity.startswith("Developer ID Application: ")))
    os.umask(0o077)
    manager = args.manager_source.resolve(strict=True)
    display = validate_display(args.display_build.resolve(strict=True))
    require((manager / "internal/macos/display_darwin.go").is_file())
    output = args.output.resolve()
    require(not any(p.suffix.lower() == ".app" for p in (output, *output.parents)))
    output.mkdir(parents=True, exist_ok=True)
    with session.locked(output) as parent:
        if os.path.lexists(output / session.MARKER):
            raise SystemExit("Retire the existing development session or use a separate output directory.")
        with tempfile.TemporaryDirectory(prefix=".build-", dir=output) as directory:
            staging = Path(directory)
            bundle, pins = build(staging, manager, display, args.identity)
            install(output, parent, staging, bundle, pins)
    print("Verified ModAVD.app (arm64, macOS 13+).")
    if args.local_session:
        print("Local binding ready. Use dev_session.py run to open or reconnect.")


if __name__ == "__main__":
    try:
        main()
    except (session.InvalidSession, OSError, ValueError, KeyError, plistlib.InvalidFileException):
        sys.exit("Build validation failed. Check the input, deployment target, signing roles and output ownership.")
