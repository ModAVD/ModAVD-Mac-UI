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

## 检查 PlayCover 迁移与添加快捷方式

在真实工作区选定实例，打开「游戏」下的「PlayCover 迁移检查与快捷方式」。只有打开这一页才会核对 PlayCover 默认应用目录里已知游戏的 `Info.plist` 标识。当前仅支持以下国服官包。

| 游戏 | PlayCover 应用标识 | Android 包名 |
| --- | --- | --- |
| 明日方舟 | `com.hypergryph.arknights` | `com.hypergryph.arknights` |
| 明日方舟：终末地 | `com.hypergryph.endfield` | `com.hypergryph.endfield` |
| 重返未来：1999 | `com.bluepoch.m.reverse1999` | `com.shenlan.m.reverse1999` |

**需要免登录或保留本地存档时，请继续使用原游戏。** 目前这三款都没有经过验证的跨平台会话或本地存档导入途径。[终末地的新设备验证说明](https://customer-service.hypergryph.com/app/endfield/question/ART176886838236482880873401)也提到默认短信验证。检查页不会启动实例、下载、安装、读取钥匙串或复制游戏数据。

如果接受重新登录，可以勾选「另装安卓版」并核对目标游戏，再点「安装或打开安卓版」。切换游戏时需重新选择。ModAVD 会按需启动所选实例，直接打开已安装的同包名游戏。若未安装，会从发行商的 HTTPS 地址下载单包 APK，也可以选取自己信任的官方 APK。仅允许已知的跳转路径，文件上限为 4 GiB。下载暂存于工作区，安装结束后清理。包名核对无法证明签名可信。首次安装要求 [Manager #747](https://github.com/ModAVD/ModAVDManager/pull/747) 的 `--new-package`，缺少该选项时停止。不会覆盖已有应用。

「已安装的安卓游戏」支持输入包名或 `包名/Activity`。成功启动后才保存快捷方式，移除快捷方式会保留游戏。正常启动时按工作区和实例保存，显式指定工作区时本次变更仅在当前会话有效。切换账号、服务器或渠道前请向发行商确认进度互通范围。取消等待不会回滚已发出的安装或启动命令。

## 装配本地应用

本仓库只提供桌面端。构建前准备 Go 1.26.5 或更高的 1.26 工具链、Python 3.9+、CMake 3.25+、Ninja，以及所需的 Rust 和 Go 依赖。使用独立、可信的源码和构建目录。

- `CORE` 指向 ModAVD 源码根目录。联调使用 [Core 9d77404](https://github.com/ModAVD/ModAVD/tree/9d77404da6c85aac025ef840b5484664e48a317a)。按 [NextDisplay 构建说明](https://github.com/ModAVD/ModAVD/tree/main/ports/macos/next-display) 准备离线归档目录 `ND_ARCHIVES` 和 N11 协议文件 `ND_PROTO`。
- `MANAGER` 指向 ModAVDManager 源码根目录。游戏联调使用 [Manager a7ab972](https://github.com/ModAVD/ModAVDManager/tree/a7ab972aaf1a013340b7a96381e472a1f8711ced)，支持 macOS [窗口协议 v1](https://github.com/ModAVD/ModAVD/blob/main/tests/contracts/window/v1/README.md) 和 CLI JSON 协议 2。单独运行界面演示无需 Manager。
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
