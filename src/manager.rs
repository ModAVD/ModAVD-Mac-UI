use crate::{games::Progress, model::*};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::LazyLock,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

mod migration;
mod protocol;
pub use protocol::Outcome;
use protocol::{SETTINGS, Status, decode, outcome, timed_out};

const LABEL_ENV: &str = "MODAVD_NEXT_PEER_MANIFEST";
const PREVIEW_BYTES: usize = 20 * 1024 * 1024;

#[derive(Clone)]
pub struct Manager {
    pub root: PathBuf,
    workspace_identity: Option<(u64, u64)>,
    cli: Option<Cli>,
    pub window_supported: bool,
}

fn directory_identity(path: &Path) -> Option<(u64, u64)> {
    let st = fs::symlink_metadata(path).ok()?;
    st.is_dir().then(|| (st.dev(), st.ino()))
}

fn workspace(path: &Path) -> bool {
    path.is_absolute()
        && path.canonicalize().ok().as_deref() == Some(path)
        && !path
            .ancestors()
            .any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
        && (path.join("mas-avd.json").is_file() || path.join("sdk").is_dir())
}

fn bind(cmd: &mut Command, label: Option<&OsStr>, development: bool) {
    // The Manager resolves this constant against its own executable and
    // verifies both peers. Never let a workspace or inherited path override it.
    cmd.env_remove("MODAVD_ROOT")
        .env("MODAVD_NEXT_DISPLAY", "NextDisplay.app")
        .env_remove(LABEL_ENV);
    if development
        && let Some(label) = label.and_then(OsStr::to_str)
        && label.len() == 16
        && label.bytes().all(|b| matches!(b, b'0'..=b'9'|b'a'..=b'f'))
    {
        cmd.env(LABEL_ENV, label);
    }
}

fn advertises_window(help: &Value) -> bool {
    help["commands"].as_array().is_some_and(|commands| {
        commands.iter().any(|cmd| {
            cmd["name"] == "start"
                && cmd["options"]
                    .as_array()
                    .is_some_and(|opts| opts.iter().any(|option| option["flag"] == "--window"))
        })
    })
}

#[derive(Clone, PartialEq, Eq)]
struct Cli {
    path: PathBuf,
    device: u64,
    inode: u64,
    changed: (i64, i64),
}

impl Cli {
    fn read(path: &Path) -> Option<Self> {
        let st = fs::symlink_metadata(path).ok()?;
        if !st.is_file() || !path.is_absolute() || path.canonicalize().ok()? != path {
            return None;
        }
        Some(Self {
            path: path.to_owned(),
            device: st.dev(),
            inode: st.ino(),
            changed: (st.ctime(), st.ctime_nsec()),
        })
    }

    fn bundled(ui: &Path) -> Option<Self> {
        if !ui.ends_with("Contents/MacOS/modavd-macos") {
            return None;
        }
        let contents = ui.parent()?.parent()?;
        if contents.parent()?.extension()? != "app" || !contents.join("Info.plist").is_file() {
            return None;
        }
        // Ad-hoc tools are individually sealed resources. A cargo demo has no
        // bundle and must never search its build or launch directory for a CLI.
        let relative = if cfg!(feature = "local-peer") {
            "Resources/Tools/modavd"
        } else {
            "MacOS/modavd"
        };
        Self::read(&contents.join(relative))
    }
}

// Capture the installed tool even if the app starts on the demo screen.
// Switching workspaces probes capabilities again, never adopts a replacement.
static INSTALLED_CLI: LazyLock<Option<Cli>> = LazyLock::new(|| {
    let ui = std::env::current_exe().ok()?.canonicalize().ok()?;
    Cli::bundled(&ui)
});

pub fn pin_cli_at_launch() {
    LazyLock::force(&INSTALLED_CLI);
}

impl Manager {
    pub fn new(root: PathBuf) -> Self {
        Self::for_workspace(root, INSTALLED_CLI.clone())
    }

    pub fn identity(&self) -> Option<(u64, u64)> {
        self.workspace_identity
    }

    fn for_workspace(root: PathBuf, cli: Option<Cli>) -> Self {
        let root = root.canonicalize().unwrap_or(root);
        Self {
            workspace_identity: directory_identity(&root),
            root,
            cli,
            window_supported: false,
        }
    }

    #[cfg(test)]
    fn at(root: PathBuf, program: PathBuf) -> Self {
        Self::for_workspace(root, Cli::read(&program))
    }

    fn command(&self, t: Translate) -> Result<Command, String> {
        if !workspace(&self.root)
            || self.workspace_identity.is_none()
            || directory_identity(&self.root) != self.workspace_identity
        {
            return Err(t(
                "未找到可信的工作区，请重新选择 ModAVD 目录。",
                "Choose a trusted ModAVD workspace again.",
            )
            .into());
        }
        let Some(cli) = self
            .cli
            .as_ref()
            .filter(|cli| Cli::read(&cli.path).as_ref() == Some(cli))
        else {
            return Err(t(
                "随附命令行已变化或缺失，请重新打开完整应用。",
                "Bundled Manager changed or missing. Reopen the complete app.",
            )
            .into());
        };
        let mut cmd = Command::new(&cli.path);
        cmd.current_dir(&self.root)
            .args(["--root", ".", "--quiet", "--json"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        bind(
            &mut cmd,
            std::env::var_os(LABEL_ENV).as_deref(),
            cfg!(feature = "local-peer"),
        );
        Ok(cmd)
    }

    async fn run<T: DeserializeOwned>(&self, args: &[OsString], t: Translate) -> Result<T, String> {
        let mut cmd = self.command(t)?;
        let name = args.first().and_then(|s| s.to_str()).unwrap_or_default();
        let seconds = match name {
            "help" => 6,
            "create" => 1500,
            "start" | "play" => 420,
            "stop" | "delete" => 150,
            "install" => 1000, // 900 s ADB install plus guest lock and boot checks.
            "shell" => 25,
            _ => 45,
        };
        let limit = if name == "shell" {
            PREVIEW_BYTES * 2
        } else {
            4 * 1024 * 1024
        };
        cmd.args(args);
        execute(cmd, limit, Duration::from_secs(seconds), t).await
    }

    pub fn start_mode(&self, preferred: StartMode) -> StartMode {
        if self.window_supported {
            preferred
        } else {
            StartMode::Headless
        }
    }

    pub async fn connect(&mut self, t: Translate) -> Result<(String, Inventory), String> {
        let version = ["version".into()];
        let data: Value = self.run(&version, t).await?;
        if data["protocol"] != 2 {
            return Err(t(
                "管理器协议不兼容，请重新构建应用。",
                "Incompatible Manager protocol. Rebuild the app.",
            )
            .into());
        }
        let version = data["version"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 40
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
            })
            .ok_or(t("管理器版本无效。", "Invalid Manager version."))?
            .to_owned();
        Ok((version, self.refresh(t).await?))
    }

    pub async fn refresh(&mut self, t: Translate) -> Result<Inventory, String> {
        let help = ["help".into(), "start".into()];
        let (options, list) = tokio::join!(self.run::<Value>(&help, t), self.list(t));
        self.window_supported = options.as_ref().is_ok_and(advertises_window);
        list
    }

    pub async fn list(&self, t: Translate) -> Result<Inventory, String> {
        let inventory: Inventory = self.run(&["list".into()], t).await?;
        let mut ids = std::collections::HashSet::new();
        if !Path::new(&inventory.root).is_absolute()
            || Path::new(&inventory.root).canonicalize().ok().as_ref() != Some(&self.root)
            || inventory
                .instances
                .iter()
                .any(|i| !ids.insert(i.index) || (i.window && !i.running))
        {
            return Err(t(
                "实例列表与工作区不一致，请重新连接。",
                "Inconsistent workspace inventory. Reconnect to the workspace.",
            )
            .into());
        }
        Ok(inventory)
    }

    async fn status(&self, id: Id, t: Translate) -> Result<Status, String> {
        let status: Status = self
            .run(&["status".into(), id.to_string().into()], t)
            .await?;
        if status.index != id || (status.window && !status.running) {
            return Err(t("实例状态不匹配。", "Inconsistent device status.").into());
        }
        Ok(status)
    }

    pub async fn check(&self, t: Translate) -> Result<Check, String> {
        self.run(&["check".into()], t).await
    }
    pub async fn usage(&self, t: Translate) -> Result<Usage, String> {
        self.run(&["usage".into()], t).await
    }

    async fn revalidate(&self, before: &Instance, t: Translate) -> Result<Instance, String> {
        let now: Instance = self
            .run(&["info".into(), before.index.to_string().into()], t)
            .await?;
        if before.index != now.index
            || before.name != now.name
            || before.title != now.title
            || before.engine != now.engine
            || before.config != now.config
            || before.started_at != now.started_at
            || before.pid != now.pid
            || before.window != now.window
            || before.phase() != now.phase()
        {
            return Err(t(
                "实例已变化，请刷新后重新确认。",
                "Instance changed. Refresh and confirm again.",
            )
            .into());
        }
        Ok(now)
    }

    async fn apply(
        &self,
        action: &Action,
        previous: Option<&Instance>,
        canceled: &Cell<bool>,
        progress: &dyn Fn(Progress),
        t: Translate,
    ) -> Result<Outcome, String> {
        if action.needs_display() && !self.window_supported {
            return Err(t(
                "当前未绑定窗口，可选择无头启动。",
                "Window unavailable. Headless start is available.",
            )
            .into());
        }
        if let Some(old) = previous {
            let now = self.revalidate(old, t).await?;
            let live = Inventory {
                instances: vec![now],
                ..Default::default()
            };
            if !live.permits(action) {
                return Err(t(
                    "当前实例不允许此操作。",
                    "Action unavailable on this instance.",
                )
                .into());
            }
        } else if action.id().is_some() {
            return Err(t("找不到该实例。", "Instance not found.").into());
        }
        if canceled.get() {
            return Err(t("请求已取消。", "Request canceled.").into());
        }
        if let Action::Game(game, source) = action {
            let before = previous.ok_or(t("找不到该实例。", "Instance not found."))?;
            if let Some(source) = source {
                self.prepare_android(game, source, before, canceled, progress, t)
                    .await?;
            }
            if canceled.get() {
                return Err(t("请求已取消。", "Request canceled.").into());
            }
            progress(Progress::Launching);
        }
        let args = arguments(action, previous);
        let data: Value = self.run(&args, t).await?;
        outcome(action, &data, t)
    }

    // Mutations are never retried here. Even an unsuccessful start may have
    // booted Android. Read a fresh status and list before publishing any result.
    pub async fn perform(
        &mut self,
        action: &Action,
        old: Option<&Instance>,
        canceled: &Cell<bool>,
        progress: &dyn Fn(Progress),
        t: Translate,
    ) -> (Result<Outcome, String>, Result<Inventory, String>) {
        let mut result = self.apply(action, old, canceled, progress, t).await;
        let status = match action.id() {
            Some(id) if action.observes_boot() => Some(self.status(id, t).await),
            _ => None,
        };
        let list = self.refresh(t).await;
        if result.is_ok()
            && let Some(status) = status
        {
            result = result.and_then(|receipt| {
                let current = list.as_ref().map_err(Clone::clone)?;
                status?.confirm(action, current, t)?;
                Ok(receipt)
            });
        }
        (result, list)
    }

    pub async fn screenshot(&self, instance: &Instance, t: Translate) -> Result<String, String> {
        let now = self.revalidate(instance, t).await?;
        let error = t(
            "暂时无法读取画面，请确认 Android 已开机后重试。",
            "No frame available. Wait for Android to finish booting and retry.",
        );
        if !now.supported() || now.phase() != Phase::Online {
            return Err(error.into());
        }
        // adb passthrough has no JSON envelope. This argument is a fixed guest
        // command; no title, package name or path can be interpolated into it.
        let args = [
            "shell".into(),
            now.index.to_string().into(),
            "--timeout".into(),
            "20".into(),
            "screencap -p | base64".into(),
        ];
        let data: Value = self.run(&args, t).await?;
        preview(&data).ok_or_else(|| error.to_owned())
    }
}

fn preview(data: &Value) -> Option<String> {
    if data["exit_code"] != 0 {
        return None;
    }
    let encoded: String = data["output"].as_str()?.lines().collect();
    let png = BASE64_STANDARD.decode(&encoded).ok()?;
    (png.len() <= PREVIEW_BYTES
        && png.starts_with(b"\x89PNG\r\n\x1a\n")
        && png.ends_with(b"IEND\xaeB\x60\x82"))
    .then(|| format!("data:image/png;base64,{encoded}"))
}

async fn execute<T: DeserializeOwned>(
    mut cmd: Command,
    limit: usize,
    deadline: Duration,
    t: Translate,
) -> Result<T, String> {
    // Dropping the wait on timeout/cancellation must not terminate the Manager
    // in the middle of a boot or sync. The task drains stdout and reaps it.
    let worker = tokio::spawn(async move {
        let mut child = cmd.kill_on_drop(false).spawn().ok()?;
        let mut stdout = child.stdout.take()?.take(limit as u64 + 1);
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).await.ok()?;
        if bytes.len() > limit {
            drop(stdout);
            let _ = child.wait().await;
            return None;
        }
        Some((bytes, child.wait().await.ok()?.success()))
    });
    let (bytes, ok) = timeout(deadline, worker)
        .await
        .map_err(|_| timed_out(t))?
        .ok()
        .flatten()
        .ok_or(t(
            "无法读取管理器回执，请检查应用是否完整。",
            "Cannot read the Manager response. Check the app bundle.",
        ))?;
    decode(&bytes, ok, t)
}

fn arguments(action: &Action, previous: Option<&Instance>) -> Vec<OsString> {
    let mut args: Vec<OsString> = match action {
        Action::Start(i) => vec!["start".into(), i.to_string().into(), "--headless".into()],
        Action::Open(i) => vec!["start".into(), i.to_string().into(), "--window".into()],
        Action::Window(i, command) => vec![
            "window".into(),
            i.to_string().into(),
            command.argument().into(),
        ],
        Action::Game(game, _) => match game.mode {
            StartMode::Windowed => vec![
                "play".into(),
                game.index.to_string().into(),
                game.target.clone().into(),
            ],
            StartMode::Headless => vec![
                "start".into(),
                game.index.to_string().into(),
                "--headless".into(),
                "--launch".into(),
                game.target.clone().into(),
            ],
        },
        Action::Settings(i) => vec!["play".into(), i.to_string().into(), SETTINGS.into()],
        Action::Stop(i) => vec!["stop".into(), i.to_string().into()],
        Action::Resume(i) => vec!["create".into(), "--resume".into(), i.to_string().into()],
        Action::Delete(i) => vec!["delete".into(), i.to_string().into(), "--yes".into()],
        Action::Install(i, file) => vec![
            "install".into(),
            i.to_string().into(),
            file.as_os_str().to_owned(),
        ],
        Action::Create(form) => {
            let disk = if form.storage == 0 {
                "auto".to_owned()
            } else {
                form.storage.to_string()
            };
            vec![
                "create".into(),
                "--engine=next".into(),
                format!("--data-gb={disk}").into(),
            ]
        }
        Action::Edit(i, _) => vec!["set".into(), i.to_string().into()],
    };
    if let Action::Create(form) | Action::Edit(_, form) = action {
        let p = &form.profile;
        if previous.is_none_or(|i| i.label() != form.title) {
            args.push(format!("--title={}", form.title).into());
        }
        let before = previous.map(|i| &i.config);
        for (key, value, old) in [
            ("memory", p.memory_mb, before.map(|p| p.memory_mb)),
            ("cpu", p.cpu, before.map(|p| p.cpu)),
            ("fps", p.fps, before.map(|p| p.fps)),
            ("resolution", p.resolution, before.map(|p| p.resolution)),
            ("dpi", p.dpi_setting, before.map(|p| p.dpi_setting)),
        ] {
            if Some(value) != old {
                let v = if key == "dpi" && value == 0 {
                    "auto".into()
                } else {
                    value.to_string()
                };
                args.push(format!("--{key}={v}").into());
            }
        }
        if before.is_none_or(|old| old.orientation != p.orientation) {
            args.push(format!("--orientation={}", p.orientation).into());
        }
    }
    args
}

#[cfg(test)]
mod tests;
