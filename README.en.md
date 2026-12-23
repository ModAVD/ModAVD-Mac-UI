# ModAVD-Mac-UI

[简体中文](README.md) | **English**

ModAVD desktop manager for Apple Silicon. Rust and Dioxus manage state and the system WebKit renders the interface. Select a device on the left and inspect its resources, display and controls on the right. The app supports Chinese and English, light and dark appearance, keyboard navigation and native file pickers.

Run the in-memory demo on a Mac with Xcode Command Line Tools and stable Rust.

```sh
cargo run --locked -- --demo
```

Demo changes last for this session. Real devices need a paired ModAVDManager CLI, Next engine, ADB and system image. Only connect trusted workspaces.

Source code is distributed under [AGPL-3.0-or-later](LICENSE). See [NOTICE](NOTICE).
