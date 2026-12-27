# ModAVD-Mac-UI

[简体中文](README.md) | **English**

ModAVD desktop manager for Apple Silicon. Select an instance on the left, then adjust its resources and display, start Android or reconnect to an independent window on the right. The app uses Rust, Dioxus and the system WebKit. It supports Chinese and English, light and dark appearance, keyboard navigation and native file pickers.

![Dark launchpad with three demo instances](docs/launchpad-en.png)

## Try the interface

Install Xcode Command Line Tools and stable Rust with edition 2024 support on an Apple Silicon Mac. Run the demo from the root of this repository.

```sh
cargo run --locked -- --demo
```

The screenshot shows three in-memory examples. Try creating, configuring, switching and shutting down instances. Changes disappear on exit. To manage real instances, build the application and select a provisioned, trusted workspace.

## Work with Android instances

| Control | Behavior |
| --- | --- |
| Start in window | Boot Android and attach NextDisplay. Use Open window or Bring forward to continue an existing session. |
| Start headless | Run Android in the background. Attach a window later or take a read-only screenshot. |
| Show, Hide | A hidden window keeps its authorization. Window attached only indicates an active grant. |
| Detach or close the window | Close the independent window and leave Android running. Reopening preserves the current boot. |
| Android Settings | Launch Settings and report the guest drawing result separately. Check the host desktop to confirm visibility. |
| Shut down | Manager syncs the guest and stops the instance. The UI checks the acknowledgment and subsequent offline state. |

Use ⌘O to select a workspace, ⌘R to refresh, ⌘N to create an instance and ⌘1 through ⌘3 to change pages. The independent window remains usable after you quit the manager. In that window, ⌘[ goes back, ⌘1 goes home, ⌘I toggles printable ASCII input and ⌘R reconnects the video stream.

Stop waiting dismisses the wait in the UI. A dispatched command may still finish. If a window request times out, refresh to see whether Android started. You can then reopen the window, keep using the headless guest or shut it down normally. Landscape is recommended because forced portrait layouts can appear sideways in the independent window.

## Build the local app

This repository contains the desktop frontend. Install Go 1.26.5 or a later 1.26 toolchain, Python 3.9+, CMake 3.25+, Ninja and the required Rust and Go dependencies. Use separate, trusted source and build directories.

- Set `CORE` to a ModAVD checkout. Integration testing used [Core 9d77404](https://github.com/ModAVD/ModAVD/tree/9d77404da6c85aac025ef840b5484664e48a317a). Follow the [NextDisplay build instructions](https://github.com/ModAVD/ModAVD/tree/main/ports/macos/next-display) to prepare the offline archive directory `ND_ARCHIVES` and N11 protocol file `ND_PROTO`.
- Set `MANAGER` to a ModAVDManager checkout. Integration testing used [Manager c9980a6](https://github.com/ModAVD/ModAVDManager/tree/c9980a64ead3e8fcd866d333a5bfe180fab87dad) from main, which supports macOS [window protocol v1](https://github.com/ModAVD/ModAVD/blob/main/tests/contracts/window/v1/README.md) and CLI JSON protocol 2. The demo runs without Manager.
- Set `BUILD` to a new private build directory outside the repositories. Use a default Release window with testing and experimental clipboard support disabled.

```sh
umask 077
cmake -S "$CORE/ports/macos/next-display" -B "$BUILD" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_SYSROOT="$(xcrun --sdk macosx --show-sdk-path)" \
  -DND_ARCHIVES="$ND_ARCHIVES" -DND_PROTO="$ND_PROTO" \
  -DND_TESTING=OFF -DND_EXPERIMENTAL_CLIPBOARD=OFF
cmake --build "$BUILD" --target NextDisplay -j 8
python3 -B build.py --manager-source "$MANAGER" --display-build "$BUILD" --local-session
python3 -B dev_session.py run
```

The output is `out/macos-ui/ModAVD.app`. The script builds a native arm64 cgo CLI, signs the window, CLI and enclosing app in that order, and checks the macOS 13.0 deployment target, dynamic libraries and bundled notices. Development builds put both independently signed tools in `Contents/Resources/Tools` so that the outer signature seals each file. Supply Android components separately.

Follow the [Manager engine instructions](https://github.com/ModAVD/ModAVDManager/tree/main/internal/engine) to prepare a writable workspace outside the app with dedicated ports. Integration testing used Next 37.1.11 (17204250), SDK 37.3.10, ADB and an Android 17 ARM64 system image. Select the workspace with ⌘O or set `MODAVD_ROOT` for a single launch.

### Local signing and reopening

An ad-hoc build creates a development binding for its final signed pair. Without a registered local disk image, run `python3 -B dev_session.py run` each time you open the app or take over an existing window. The launcher verifies the existing binding and keeps it after the desktop quits. Headless controls remain available when opening an unregistered local app directly, when the binding is missing or when the CLI omits `--window` from `help start`.

Once all related instances are offline and all windows and managers have exited, run `python3 -B dev_session.py retire` to remove this binding. Rebuild to start a fresh development session. To keep an old session while building another version, pass the same new `--output` directory to the build and session scripts, for example `python3 -B dev_session.py --output "$OUTPUT" run`. Keep local bindings private and out of source control and distribution.

### Build and install a disk image

Build a local app from the current source as described above. Image creation also needs Python 3.11+, Swift and an Apple Silicon build host with `diskutil image`. The build host requirements are separate from the app deployment target. Install the pinned build dependencies in a dedicated environment.

```sh
python3 -m venv out/dmg-tools
out/dmg-tools/bin/python3 -m pip install --require-hashes -r scripts/dmg-requirements.txt
out/dmg-tools/bin/python3 -B dmg.py --local-session
```

Pass the same `--output` to `dmg.py` if you built the app in a custom directory. The script creates `ModAVD-<version>-macOS-arm64-local.dmg` and a matching `.sha256` file there. Existing files are never overwritten. The image contains the app, an Applications link and Finder layout assets. Validation mounts the image read-only, compares every file and checks signatures in strict mode.

Open the disk image, drag ModAVD to Applications, eject the image and launch the installed app. Use ⌘O to choose a prepared external workspace. Supply the Android SDK, system images, games and workspace data separately.

The unnotarized local build is for this Mac only. Packaging registers a reference to the existing binding in the current user's private system temporary directory. Finder can reuse it for copies of this build. Launching never issues a binding. No reference, label or binding travels with the image. Window support may become unavailable after temporary files are cleared or when changing user or machine. Keep the build directory and close all instances and app copies before retiring the binding. For a distribution build use `dmg.py --developer-id` to check same-team signatures. DMG signing, notarization and distribution testing remain separate steps.

### Distribution signing

Replace `--local-session` with `--identity "$SIGNING_IDENTITY"` and use a separate output directory. The CLI and NextDisplay are siblings under `Contents/MacOS`. The script requires Developer ID Application signatures from one team, checks the CLI and window roles and disables development label forwarding. Notarization and distribution validation are separate steps.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
cargo test --locked --all-targets --all-features
python3 -B -I scripts/test_packaging.py
python3 -B scripts/privacy.py .
git diff --check
```

Automated checks use sanitized fixtures. Testing real frames, input and window handoff requires a visible, logged-in desktop and an isolated Android instance.

Source code is distributed under [AGPL-3.0-or-later](LICENSE). See [NOTICE](NOTICE).
