use crate::model::*;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

#[derive(Clone, Debug)]
pub struct Manager {
    pub root: PathBuf,
    program: PathBuf,
    pub window_supported: bool,
}

#[derive(Debug, Deserialize)]
struct Envelope {
    ok: bool,
    data: Option<Value>,
    error: Option<Failure>,
}

#[derive(Debug, Deserialize)]
struct Failure {
    code: String,
    message: String,
    #[serde(default)]
    advice: String,
}

pub struct Outcome {
    pub selected: Option<Id>,
    pub next_boot: bool,
}

fn decode<T: DeserializeOwned>(bytes: &[u8], success: bool, t: Translate) -> Result<T, String> {
    let malformed = t(
        "管理器返回的数据无法识别，请检查随附的命令行版本。",
        "Invalid response. Check the bundled Manager version.",
    );
    let response: Envelope = serde_json::from_slice(bytes).map_err(|_| malformed)?;
    if !response.ok || !success {
        let Some(err) = response.error else {
            return Err(malformed.into());
        };
        return Err([err.message, err.advice, err.code]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"));
    }
    serde_json::from_value(response.data.ok_or(malformed)?).map_err(|_| malformed.into())
}

pub fn is_workspace(path: &Path) -> bool {
    path.is_dir() && (path.join("mas-avd.json").is_file() || path.join("sdk").is_dir())
}

// The CLI intentionally parses unsupported switches to explain errors. Only
// options advertised for "start" apply to this host. Ignore translated prose.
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

impl Manager {
    pub fn new(root: PathBuf) -> Self {
        // Never run a binary from the selected data folder.
        let program = std::env::current_exe()
            .expect("Application path")
            .with_file_name("modavd");
        let root = root.canonicalize().unwrap_or(root);
        Self {
            root,
            program,
            window_supported: false,
        }
    }

    fn command(&self, t: Translate) -> Result<Command, String> {
        if !is_workspace(&self.root) {
            return Err(t(
                "未找到工作区，请选择包含 mas-avd.json 或 sdk 的 ModAVD 目录。",
                "Choose a ModAVD folder containing mas-avd.json or sdk.",
            )
            .into());
        }
        let mut cmd = Command::new(&self.program);
        cmd.arg("--root")
            .arg(&self.root)
            .arg("--quiet")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        Ok(cmd)
    }

    async fn run<T: DeserializeOwned>(
        &self,
        args: &[OsString],
        query: bool,
        t: Translate,
    ) -> Result<T, String> {
        let mut cmd = self.command(t)?;
        cmd.arg("--json").args(args).kill_on_drop(query);
        // Stop waiting only on read-only queries. Manager owns the boot,
        // initialization and synchronized shutdown deadlines.
        let output = if query {
            timeout(Duration::from_secs(45), cmd.output())
                .await
                .map_err(|_| {
                    t(
                        "管理器查询超时，请刷新。",
                        "Manager query timed out. Refresh to retry.",
                    )
                })?
        } else {
            cmd.output().await
        }
        .map_err(|e| {
            format!(
                "{}\n{e}",
                t(
                    "无法启动随附的 modavd，请检查应用是否完整。",
                    "Cannot run modavd. Check the app bundle."
                )
            )
        })?;
        decode(&output.stdout, output.status.success(), t)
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
        let help = ["help".into(), "start".into()];
        let (data, options) = tokio::join!(
            self.run::<Value>(&version, true, t),
            self.run::<Value>(&help, true, t)
        );
        let data = data?;
        if data["protocol"] != 2 {
            return Err(t(
                "管理器协议不兼容，请重新构建应用。",
                "Incompatible Manager protocol. Rebuild the app.",
            )
            .into());
        }
        self.window_supported = options.as_ref().is_ok_and(advertises_window);
        let version = data["version"].as_str().unwrap_or("—").to_owned();
        Ok((version, self.list(t).await?))
    }
    pub async fn list(&self, t: Translate) -> Result<Inventory, String> {
        let inventory: Inventory = self.run(&["list".into()], true, t).await?;
        if self
            .root
            .canonicalize()
            .ok()
            .as_ref()
            .is_none_or(|p| Some(p) != Path::new(&inventory.root).canonicalize().ok().as_ref())
        {
            return Err(t(
                "管理器返回的工作区与选择的目录不同。",
                "Manager reported a different workspace.",
            )
            .into());
        }
        Ok(inventory)
    }
    pub async fn check(&self, t: Translate) -> Result<Check, String> {
        self.run(&["check".into()], true, t).await
    }
    pub async fn usage(&self, t: Translate) -> Result<Usage, String> {
        self.run(&["usage".into()], true, t).await
    }

    async fn revalidate(&self, before: &Instance, t: Translate) -> Result<Instance, String> {
        let now: Instance = self
            .run(&["info".into(), before.index.to_string().into()], true, t)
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

    pub async fn apply(
        &self,
        action: &Action,
        previous: Option<&Instance>,
        mode: StartMode,
        t: Translate,
    ) -> Result<Outcome, String> {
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
        let args = arguments(action, previous, self.start_mode(mode));
        let data: Value = self.run(&args, false, t).await?;
        outcome(action, &data, t)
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
        let mut cmd = self.command(t)?;
        const LIMIT: u64 = 20 * 1024 * 1024;
        let read = async {
            let mut child = cmd
                .args([
                    "adb",
                    &now.index.to_string(),
                    "--",
                    "exec-out",
                    "screencap",
                    "-p",
                ])
                .stdout(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|_| error)?;
            let mut bytes = Vec::new();
            child
                .stdout
                .take()
                .ok_or(error)?
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| error)?;
            if bytes.len() as u64 > LIMIT
                || !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                || !child.wait().await.map_err(|_| error)?.success()
            {
                return Err(error);
            }
            Ok(bytes)
        };
        let png = timeout(Duration::from_secs(25), read)
            .await
            .map_err(|_| error)??;
        Ok(format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(png)
        ))
    }
}

fn outcome(action: &Action, data: &Value, t: Translate) -> Result<Outcome, String> {
    let instance = match action {
        Action::Start(_) | Action::Edit(_, _) => &data["instance"],
        _ => data,
    };
    let id = serde_json::from_value::<Id>(instance["index"].clone())
        .ok()
        .filter(|i| valid_id(*i) && action.id().is_none_or(|old| old == *i))
        .ok_or(t(
            "返回的实例编号不正确，请刷新列表。",
            "Unexpected instance ID. Refresh the list.",
        ))?;
    if matches!(action, Action::Stop(_))
        && data["synced"] != true
        && data["method"] != "already_offline"
    {
        return Err(t(
            "无法确认数据已同步，请检查运行状态。",
            "Sync unconfirmed. Check the instance state.",
        )
        .into());
    }
    Ok(Outcome {
        selected: Some(id),
        next_boot: data["applies_next_boot"] == true,
    })
}

// Every argument is passed directly to exec. A leading dash or an equals
// sign in a title cannot become another CLI option.
fn arguments(action: &Action, previous: Option<&Instance>, mode: StartMode) -> Vec<OsString> {
    let mut args: Vec<OsString> = match action {
        Action::Start(i) => {
            let mut args: Vec<OsString> = vec!["start".into(), i.to_string().into()];
            // Adopt an unfinished boot as-is. A flag here can request a
            // different mode than the already-running emulator.
            if !previous.is_some_and(|i| i.phase() == Phase::Starting) {
                args.push(match mode {
                    StartMode::Headless => "--headless".into(),
                    StartMode::Windowed => "--window".into(),
                });
            }
            args
        }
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
