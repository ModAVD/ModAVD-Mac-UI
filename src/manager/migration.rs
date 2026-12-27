//! A separate Android install is opt-in. Never transplant a PlayCover session,
//! touch guest private storage or fall back to replacement installation.
use super::*;
use crate::games::{Game, Shortcut, Source};
use tempfile::TempDir;
const APK: &str = "game.apk";

const MAX_APK: u64 = 4 * 1024 * 1024 * 1024;
const MARKER: &str = "modavd-query-complete";

fn supports_install(data: &Value) -> bool {
    data["commands"].as_array().is_some_and(|commands| {
        commands.iter().any(|cmd| {
            cmd["name"] == "install"
                && cmd["options"].as_array().is_some_and(|options| {
                    options.iter().any(|o| {
                        o["flag"].as_str().and_then(|s| s.split_whitespace().next())
                            == Some("--new-package")
                    })
                })
        })
    })
}

// An empty, truncated or diagnostic response cannot authorize a download.
fn installed(reply: &Value, game: Game) -> Option<bool> {
    if reply["exit_code"] != 0 {
        return None;
    }
    let mut lines = reply["output"].as_str()?.lines();
    if lines.next_back()? != MARKER {
        return None;
    }
    let mut found = false;
    for line in lines {
        let name = line.strip_prefix("package:")?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b))
        {
            return None;
        }
        found |= name == game.package();
    }
    Some(found)
}

fn active(canceled: &Cell<bool>, t: Translate) -> Result<(), String> {
    if canceled.get() {
        return Err(t("请求已取消。", "Request canceled.").into());
    }
    Ok(())
}

fn download_error(t: Translate) -> &'static str {
    t(
        "官网下载未完成，请检查网络和磁盘空间，或选择可信的单个 APK。",
        "Publisher download failed. Check network and disk space, or choose a trusted single APK.",
    )
}

async fn download(
    root: &Path,
    game: Game,
    canceled: &Cell<bool>,
    progress: &dyn Fn(Progress),
    t: Translate,
) -> Result<TempDir, String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let error = download_error(t);
    let dir = tempfile::Builder::new()
        .prefix(".modavd-game-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(root)
        .map_err(|_| error)?;
    let path = dir.path().join(APK);
    let file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| error)?;
    let mut url = game.url().to_owned();
    for _ in 0..3 {
        active(canceled, t)?;
        progress(Progress::Downloading(0));
        let mut cmd = Command::new("/usr/bin/curl");
        cmd.env_clear()
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "-q",
                "--globoff",
                "--silent",
                "--fail",
                "--proto",
                "=https",
                "--connect-timeout",
                "20",
                "--max-time",
                "3600",
                "--max-filesize",
            ])
            .arg(MAX_APK.to_string())
            .args(["--write-out", "%{http_code}\n%{redirect_url}", "--output"])
            .arg(&path)
            .args(["--", &url]);
        let response = cmd.output();
        tokio::pin!(response);
        let output = loop {
            tokio::select! {
                result = &mut response => break result.map_err(|_| error)?,
                _ = tokio::time::sleep(Duration::from_millis(400)) => {
                    active(canceled, t)?;
                    let bytes = file.metadata().map_err(|_| error)?.len();
                    if bytes > MAX_APK { return Err(error.into()); }
                    progress(Progress::Downloading(bytes));
                }
            }
        };
        active(canceled, t)?;
        if !output.status.success() {
            return Err(error.into());
        }
        let (code, location) = std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(|s| s.split_once('\n'))
            .ok_or(error)?;
        match code {
            "200" if location.is_empty() => {
                let bytes = file.metadata().map_err(|_| error)?.len();
                if !(1..=MAX_APK).contains(&bytes) {
                    return Err(error.into());
                }
                return Ok(dir);
            }
            "301" | "302" | "303" | "307" | "308" if game.redirect(location) => {
                file.set_len(0).map_err(|_| error)?;
                url = location.to_owned();
            }
            _ => return Err(error.into()),
        }
    }
    Err(error.into())
}

impl Manager {
    pub(super) async fn prepare_android(
        &self,
        shortcut: &Shortcut,
        source: &Source,
        before: &Instance,
        canceled: &Cell<bool>,
        progress: &dyn Fn(Progress),
        t: Translate,
    ) -> Result<(), String> {
        let changed = t(
            "实例已变化，请刷新后重新确认。",
            "Instance changed. Refresh and confirm again.",
        );
        let game = Game::for_package(&shortcut.target).ok_or(changed)?;
        let id = shortcut.index;
        let live = if before.phase() == Phase::Offline {
            progress(Progress::Starting);
            let start = Action::Start(id);
            let reply: Value = self.run(&arguments(&start, Some(before)), t).await?;
            outcome(&start, &reply, t)?;
            let now: Instance =
                serde_json::from_value(reply["instance"].clone()).map_err(|_| changed)?;
            if now.name != before.name
                || now.title != before.title
                || now.engine != before.engine
                || now.config != before.config
            {
                return Err(changed.into());
            }
            self.revalidate(&now, t).await?
        } else {
            before.clone()
        };
        if !live.supported() || live.phase() != Phase::Online || live.index != id {
            return Err(changed.into());
        }
        active(canceled, t)?;
        progress(Progress::Checking);
        // The package comes exclusively from Game's closed table.
        let probe = format!(
            "pm list packages --user 0 {} && echo {MARKER}",
            game.package()
        );
        let data: Value = self
            .run(
                &[
                    "shell".into(),
                    id.to_string().into(),
                    "--timeout".into(),
                    "20".into(),
                    probe.into(),
                ],
                t,
            )
            .await?;
        active(canceled, t)?;
        if !installed(&data, game).ok_or(t(
            "无法确认游戏安装状态，已停止。",
            "Stopped. Could not verify installation status.",
        ))? {
            let options: Value = self.run(&["help".into(), "install".into()], t).await?;
            if !supports_install(&options) {
                return Err(t(
                    "随附管理器不支持保护已有应用的安装模式，请更新 ModAVD。",
                    "Update ModAVD to a Manager supporting first installs without replacement.",
                )
                .into());
            }
            active(canceled, t)?;
            let temporary;
            let path = match source {
                Source::Official => {
                    temporary = download(&self.root, game, canceled, progress, t).await?;
                    temporary.path().join(APK)
                }
                Source::Local(path) => {
                    if !path.is_absolute()
                        || !path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
                        || !fs::symlink_metadata(path)
                            .is_ok_and(|s| s.is_file() && (1..=MAX_APK).contains(&s.len()))
                    {
                        return Err(t(
                            "请选择可信的单个 APK 文件。",
                            "Choose a trusted single APK.",
                        )
                        .into());
                    }
                    path.clone()
                }
            };
            active(canceled, t)?;
            self.revalidate(&live, t).await?;
            active(canceled, t)?;
            progress(Progress::Installing);
            let data: Value = self
                .run(
                    &[
                        "install".into(),
                        id.to_string().into(),
                        path.as_os_str().to_owned(),
                        "--new-package".into(),
                        game.package().into(),
                    ],
                    t,
                )
                .await?;
            if data["index"] != id
                || data["package"] != game.package()
                || data["output"] != "Success"
            {
                return Err(t(
                    "未确认安装结果，请核对实例后再试。",
                    "Install unconfirmed. Check the instance before retrying.",
                )
                .into());
            }
        }
        active(canceled, t)?;
        self.revalidate(&live, t).await?;
        Ok(())
    }
}
