# ModAVD-Mac-UI

**简体中文** | [English](README.en.md)

Apple Silicon 上的 ModAVD 桌面管理器。Rust 和 Dioxus 管理状态，系统 WebKit 显示界面。左侧选择实例，右侧查看资源、显示参数和操作。支持中英文、浅色和深色、键盘导航与原生文件选择器。

在安装了 Xcode 命令行工具和稳定版 Rust 的 Mac 上运行内存演示。

```sh
cargo run --locked -- --demo
```

演示数据仅在本次会话内有效。真实实例需要配套的 ModAVDManager 命令行、Next 引擎、ADB 和系统镜像。请只连接可信的工作区。

源代码按 [AGPL-3.0-or-later](LICENSE) 分发。另见 [NOTICE](NOTICE)。
