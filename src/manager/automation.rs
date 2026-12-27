//! Export local, per-instance ADB settings. Never look for Maa installations,
//! edit profiles in place, or inherit the desktop's default ADB server.
use super::*;
use serde_json::json;
use std::{
    fmt::Write as _,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
};

const SCRIPT: &str = include_str!("maa-adb.sh");

fn stamp(st: &fs::Metadata) -> String {
    format!(
        "{}:{}:{}:{}.{:09}",
        st.dev(),
        st.ino(),
        st.len(),
        st.mtime(),
        st.mtime_nsec()
    )
}

// Some MaaCore profiles substitute [Adb] into a shell command verbatim.
fn safe_destination(path: &Path) -> bool {
    path.is_absolute()
        && path
            .to_str()
            .is_some_and(|s| s.chars().all(|c| c.is_alphanumeric() || "/_.-".contains(c)))
}

fn assign(script: &mut String, key: &str, value: &str) -> Option<()> {
    if value.chars().any(char::is_control) {
        return None;
    }
    writeln!(script, "{key}='{}'", value.replace('\'', "'\\''")).ok()
}

fn field(meta: &Value, key: &str) -> Option<String> {
    match meta.get(key) {
        None => Some(String::new()),
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.as_u64()?.to_string()),
        _ => None,
    }
}

struct Binding {
    script: String,
    port: u16,
    serial: String,
    slot: Id,
    adb: PathBuf,
}

impl Binding {
    fn read(root: &Path, list: &Inventory, device: &Instance) -> Option<Self> {
        let slot = device.index;
        let private = list.adb_server_port;
        let port = list.script_adb_server_port;
        let base = list.port_base;
        if !device.supported()
            || device.phase() != Phase::Online
            || list.get(slot) != Some(device)
            || private == port
            || [port, private].iter().any(|p| *p < 1024 || *p == 5037)
            || base < 1024
        {
            return None;
        }
        let console = base.checked_add((slot * 10) as u16)?;
        let serial = format!("emulator-{console}");
        if device.serial != serial
            || device.adb_address != format!("127.0.0.1:{}", console.checked_add(1)?)
        {
            return None;
        }

        let (dev, ino) = directory_identity(root)?;
        let config = root.join("mas-avd.json");
        let st = fs::symlink_metadata(&config).ok()?;
        if !st.is_file() || st.len() > 4 * 1024 * 1024 {
            return None;
        }
        let meta: Value = serde_json::from_slice(&fs::read(&config).ok()?).ok()?;
        let instance = &meta["instances"][slot.to_string()];
        let created = instance["createdAt"].as_str()?;
        if created.is_empty() || instance["engine"] != "next" {
            return None;
        }
        let sdk = field(&meta, "sdkRoot")?;
        let dir = if sdk.trim().is_empty() {
            root.join("sdk")
        } else {
            root.join(sdk.trim())
        };
        let adb = dir.join("platform-tools/adb").canonicalize().ok()?;
        if adb != list.adb_exe || adb.file_name()? != "adb" {
            return None;
        }
        let binary = fs::symlink_metadata(&adb).ok()?;
        if !binary.is_file() || binary.mode() & 0o111 == 0 {
            return None;
        }

        let mut vars = String::new();
        assign(&mut vars, "root", root.to_str()?)?;
        assign(&mut vars, "root_id", &format!("{dev}:{ino}"))?;
        assign(&mut vars, "adb", adb.to_str()?)?;
        assign(&mut vars, "adb_id", &stamp(&binary))?;
        assign(&mut vars, "meta_id", &stamp(&st))?;
        assign(&mut vars, "serial", &serial)?;
        assign(&mut vars, "slot", &slot.to_string())?;
        assign(&mut vars, "port", &port.to_string())?;
        assign(&mut vars, "created", created)?;
        assign(&mut vars, "sdk_field", &sdk)?;
        for (key, variable, expected) in [
            ("portBase", "base_field", base),
            ("adbServerPort", "private_field", private),
            ("scriptAdbServerPort", "script_field", port),
        ] {
            let raw = field(&meta, key)?;
            if meta.get(key).is_some() && raw.parse::<u16>().ok() != Some(expected) {
                return None;
            }
            assign(&mut vars, variable, &raw)?;
        }
        let script = SCRIPT.replacen("# @binding@", &vars, 1);
        Some(Self {
            script,
            port,
            serial,
            slot,
            adb,
        })
    }

    async fn online(&self) -> bool {
        let mut cmd = Command::new(&self.adb);
        cmd.env_clear()
            .env("ADB_LOCAL_TRANSPORT_MAX_PORT", "5554")
            .args([
                "-H",
                "127.0.0.1",
                "-P",
                &self.port.to_string(),
                "-s",
                &self.serial,
                "get-state",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        matches!(timeout(Duration::from_secs(5),cmd.output()).await, Ok(Ok(out)) if out.status.success() && out.stdout==b"device\n")
    }

    fn write(&self, parent: &Path, t: Translate) -> Result<PathBuf, String> {
        let failed = t(
            "无法写入，请检查目录权限和剩余空间。",
            "Cannot write the export. Check permissions and free space.",
        );
        let parent = parent.canonicalize().map_err(|_| failed)?;
        if !safe_destination(&parent) {
            return Err(t("请选择路径中只有文字、数字、点、下划线和连字符的目录，避免脚本误读。","For shell compatibility, choose a path with only letters, digits, dots, underscores and hyphens.").into());
        }
        let name = format!("modavd-{}-{}", self.port, self.slot);
        let destination = parent.join(&name);
        let adb = destination.join("adb");
        let profile = json!({
            "connection":{"preset":"ADB","adb_path":adb,"address":self.serial,"config":"CompatMac"},
            "instance_options":{"touch_mode":"ADB"}
        });
        let framework = json!({
            "controller":{"name":"ADB"},
            "adb":{"name":format!("ModAVD {}",self.slot),"adb_path":adb,"address":self.serial}
        });
        let text = t(
            "仅在本机使用。保留此目录，启动对应实例后再连接。此入口允许控制所选 Android 实例，请只交给可信工具。\n使用 maa-cli 时，将下列 profile 复制到 maa dir config 所示目录下的 profiles 文件夹，避免覆盖已有文件。使用 -p 和下列名称选择它。\n使用 MaaEnd 或 M9A 时，新建 ADB 控制器配置，填入下方 ADB 路径和地址。MaaFramework.json 仅供对照，不要覆盖整份配置。建议使用 Encode 截图和 AdbShell 输入。\n工作区、端口或 SDK 变化后请重新导出。",
            "Keep this folder on this Mac. Start the instance first. Give ADB access only to trusted tools.\nFor maa-cli, copy the profile below into profiles under the directory printed by maa dir config. Avoid overwrites. Select it with -p and the name below.\nFor MaaEnd or M9A, create a new ADB connection using the path and address below. MaaFramework.json is a reference only. Keep your existing configuration. Use Encode capture and AdbShell input where available.\nRe-export after workspace, port or SDK changes.",
        );
        let readme = format!(
            "{text}\n\n{name}.json\n-p {name}\nADB = {}\nAddress = {}\n",
            adb.display(),
            self.serial
        );
        let profile_file = format!("{name}.json");
        let files = [
            (
                profile_file.as_str(),
                serde_json::to_string_pretty(&profile).map_err(|_| failed)?,
                0o600,
            ),
            (
                "MaaFramework.json",
                serde_json::to_string_pretty(&framework).map_err(|_| failed)?,
                0o600,
            ),
            ("README.txt", readme, 0o600),
            ("adb", self.script.clone(), 0o700),
        ];
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&destination)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    t(
                        "同名连接已存在，请选择其他目录。",
                        "Connection already exists. Choose another folder.",
                    )
                } else {
                    failed
                }
            })?;
        let mut created = Vec::new();
        let result: io::Result<()> = (|| {
            for (file, body, mode) in files {
                let path = destination.join(file);
                let mut output = fs::OpenOptions::new()
                    .mode(mode)
                    .write(true)
                    .create_new(true)
                    .open(&path)?;
                created.push(path);
                output.write_all(body.as_bytes())?;
            }
            Ok(())
        })();
        if result.is_err() {
            for path in created {
                let _ = fs::remove_file(path);
            }
            let _ = fs::remove_dir(&destination);
            return Err(failed.into());
        }
        Ok(destination)
    }
}

impl Manager {
    pub async fn export_maa(
        &self,
        before: &Instance,
        parent: &Path,
        t: Translate,
    ) -> Result<PathBuf, String> {
        let offline = t(
            "请确认实例和脚本 ADB 服务已就绪，刷新后重试。",
            "Check that Android and the script ADB server are ready, refresh and try again.",
        );
        let list = self.list(t).await?;
        let binding = Binding::read(&self.root, &list, before).ok_or(offline)?;
        let servers: Value = self.run(&["servers".into()], t).await?;
        if servers["adb_server_up"] != true
            || servers["script_adb_server_up"] != true
            || servers["script_adb_server_port"] != binding.port
            || servers["adb_server_port"] != list.adb_server_port
            || !binding.online().await
        {
            return Err(offline.into());
        }
        let now = self.revalidate(before, t).await?;
        if now.serial != before.serial
            || now.adb_address != before.adb_address
            || !Binding::read(&self.root, &list, before)
                .is_some_and(|current| current.script == binding.script)
        {
            return Err(offline.into());
        }
        binding.write(parent, t)
    }
}

#[cfg(test)]
mod tests;
