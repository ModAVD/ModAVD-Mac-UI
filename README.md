# ModAVD-Mac-UI

**简体中文** | [English](README.en.md)

Apple Silicon 上的 ModAVD 桌面管理器。左侧选择实例，右侧调整资源和显示参数、启动 Android 或接管独立窗口。界面用 Rust 和 Dioxus 编写，由系统 WebKit 渲染，支持中英文、浅色和深色、键盘导航与原生文件选择器。

![极简启动台的浅色界面，显示三个演示实例](docs/launchpad-zh.png)

## 体验界面

在 Apple Silicon Mac 上安装 Xcode 命令行工具和支持 2024 版的稳定 Rust 工具链，然后从本仓库根目录运行演示。

```sh
cargo run --locked -- --demo
```

图中的三个实例是内存样例。可以试用新建、配置、切换和关机，退出后这些修改会丢弃。要管理真实实例，请先装配应用，再选择准备好的可信工作区。

## 操作 Android 实例

| 操作 | 结果 |
| --- | --- |
| 启动并开窗 | 启动 Android 并连接 NextDisplay。运行中可用「打开窗口」或「唤起窗口」继续当前会话。 |
| 无头启动 | 在后台运行。可以随时挂接窗口，也可以按需查看只读截图。 |
| 显示、隐藏 | 隐藏时窗口仍有授权。「窗口已连接」只表示授权有效。 |
| 分离、点击窗口关闭按钮 | 关闭独立窗口，Android 保持开机。重新打开会接回本次开机。 |
| Android 设置 | 在客体里启动系统设置，单独报告是否已绘制。宿主窗口的可见性需在桌面上确认。 |
| 关机 | Manager 同步数据并停止实例。界面会检查同步回执和后续离线状态。 |

用 ⌘O 选择工作区，⌘R 刷新，⌘N 新建实例，⌘1 至 ⌘3 切换页面。退出管理器后，独立窗口仍可操作。在独立窗口中用 ⌘[ 返回，⌘1 回到主屏幕，⌘I 切换可打印 ASCII 输入，⌘R 重连画面。

「取消等待」会结束界面上的等待，已经发出的操作可能仍在执行。如果开窗超时，先刷新列表检查 Android 是否已启动，再选择重新打开窗口、保持无头运行或正常关机。当前建议用横屏，部分强制竖屏的 Android 界面在独立窗口里可能侧转。

## 装配本地应用

本仓库只提供桌面端。构建前准备 Go 1.26.5 或更高的 1.26 工具链、Python 3.9+、CMake 3.25+、Ninja，以及所需的 Rust 和 Go 依赖。使用独立、可信的源码和构建目录。

- `CORE` 指向 ModAVD 源码根目录。联调使用 [Core 9d77404](https://github.com/ModAVD/ModAVD/tree/9d77404da6c85aac025ef840b5484664e48a317a)。按 [NextDisplay 构建说明](https://github.com/ModAVD/ModAVD/tree/main/ports/macos/next-display) 准备离线归档目录 `ND_ARCHIVES` 和 N11 协议文件 `ND_PROTO`。
- `MANAGER` 指向 ModAVDManager 源码根目录。联调使用已合入主线的 [Manager c9980a6](https://github.com/ModAVD/ModAVDManager/tree/c9980a64ead3e8fcd866d333a5bfe180fab87dad)，支持 macOS [窗口协议 v1](https://github.com/ModAVD/ModAVD/blob/main/tests/contracts/window/v1/README.md) 和 CLI JSON 协议 2。单独运行界面演示无需 Manager。
- `BUILD` 指向仓库外新建的私有构建目录。使用默认 Release 窗口，关闭测试入口和实验性剪贴板。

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

产物为 `out/macos-ui/ModAVD.app`。构建脚本编译原生 arm64 cgo CLI，依次签名窗口、CLI 和外层应用，检查 macOS 13.0 部署目标、动态库及随附声明。开发包把两个独立签名的工具并列放在 `Contents/Resources/Tools`，由外层签名逐文件封装。包内不含 Android 组件。

请按 [Manager 引擎说明](https://github.com/ModAVD/ModAVDManager/tree/main/internal/engine) 在应用包外准备独立的可写工作区和私有端口。联调使用 Next 37.1.11（17204250）、SDK 37.3.10、ADB 和 Android 17 ARM64 系统镜像。首次启动可用 ⌘O 选择工作区，也可以只为本次启动指定 `MODAVD_ROOT`。

### 本地签名与重开

本地 ad-hoc 构建只为本次签名后的两个产物建立开发绑定。每次打开或接管窗口都运行 `python3 -B dev_session.py run`。启动器校验已有绑定，退出桌面端时保留它。直接双击本地应用、缺少绑定或 CLI 未在 `help start` 中提供 `--window` 时，仍可使用无头功能。

所有相关工作区的实例关机、所有窗口及管理器退出后，运行 `python3 -B dev_session.py retire` 清理本次绑定。需要再次开发时重新构建。保留旧会话的同时构建新版本，请给构建脚本和会话脚本分别传入相同的新 `--output` 目录，例如 `python3 -B dev_session.py --output "$OUTPUT" run`。不要复制、提交或分发本地绑定。

### 发行签名

发行构建将 `--local-session` 换为 `--identity "$SIGNING_IDENTITY"`，使用单独的输出目录。CLI 和 NextDisplay 并列放在 `Contents/MacOS`。脚本要求同一团队的 Developer ID Application、指定的 CLI 和窗口角色，并禁用开发标签转交。公证和分发验证需另外完成。

## 连接 maa-cli、MaaEnd 和 M9A

1. 在已连接的工作区启动目标 Next 实例，打开「实例详情」并选择「导出连接」。选择本机私有目录。路径可含文字、数字、点、连字符和下划线，不含空格或 shell 符号。工作区路径不受这项限制。
2. 应用会核对所选实例、工作区 SDK、脚本专用 ADB 端口和在线序列号。核对通过才新建 `modavd-<脚本端口>-<实例编号>` 目录。同名目录已存在时停止。导出不会修改自动化工具的现有设置、选择任务或登录游戏。
3. 保留导出目录。它包含仅针对该实例的 `adb` 入口，调用工作区中的 SDK，不下载额外程序。只交给可信工具，ADB 可操作该 Android 实例。请勿公开含本机路径的导出文件。移除配置时也要移除工具中指向它的引用。

| 工具 | 接入方法 |
| --- | --- |
| [maa-cli](https://docs.maa.plus/zh-cn/manual/cli/config.html) | 运行 `maa dir config`，把与导出目录同名的 JSON 复制到该配置目录的 `profiles/` 下。保留已有文件。在自己的任务命令中指定 `-p <不含扩展名的文件名>`。预设为 ADB，连接配置为 CompatMac，触控方式为 ADB。 |
| MaaEnd、M9A | 另建 ADB 连接，将「复制 ADB 路径」的结果填入 adb 路径，将「复制序列号」的结果填入地址。选择普通 ADB 控制器。支持手动选择时可用 Encode 截图和 AdbShell 输入。`MaaFramework.json` 仅供对照，不能用来替换整份工具配置。 |

使用已登记的 `emulator-…` 序列号。只填实例详情里的回环地址可能找不到设备。导出的入口固定使用脚本专用端口，拒绝切换目标、修改服务或使用 5037。重建实例、更换工作区 SDK 或修改端口后请重新导出。本机验证范围为 maa-cli 的空任务和两款工具随附 MaaFramework 的连接与截图。工具各自的界面、识别效果和日常任务仍需单独验证。

## 检查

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

自动化测试使用脱敏样例。验证真实画面、点按和窗口接管需要已登录的可见桌面与独立测试实例。

源代码按 [AGPL-3.0-or-later](LICENSE) 分发。另见 [NOTICE](NOTICE)。
