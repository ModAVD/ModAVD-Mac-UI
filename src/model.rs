use crate::games::{Game, SavedGame, Shortcut, Source};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type Translate = fn(&'static str, &'static str) -> &'static str;
pub type Id = u32;

pub fn valid_id(id: Id) -> bool {
    id <= 9 && id != 5
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub workspace: Option<PathBuf>,
    pub selected: Option<Id>,
    pub english: bool,
    pub dark: bool,
    pub start_mode: StartMode,
    pub reduce_motion: bool,
    pub manual_refresh: bool,
    #[serde(default, deserialize_with = "crate::games::load_shortcuts")]
    pub games: Vec<SavedGame>,
}

impl Preferences {
    pub fn tr(&self) -> Translate {
        if self.english { |_, en| en } else { |zh, _| zh }
    }
}

// Presentation and Android launch mode are independent, even during a boot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartMode {
    Headless,
    #[default]
    Windowed,
}

impl StartMode {
    pub fn label(self, t: Translate) -> &'static str {
        match self {
            Self::Headless => t("无头模式", "Headless"),
            Self::Windowed => t("窗口模式", "Windowed"),
        }
    }

    pub fn description(self, t: Translate) -> &'static str {
        match self {
            Self::Headless => t(
                "Android 在后台运行，开机后可在详情中查看截图。",
                "Android runs in the background. Open details for screenshots after startup.",
            ),
            Self::Windowed => t(
                "窗口可独立使用。隐藏不解除连接，关闭窗口不关机。",
                "The independent window stays attached when hidden. Closing it leaves Android running.",
            ),
        }
    }
}

// Only a subset of the Manager protocol is needed. Missing capabilities are
// deliberately treated as unavailable, never inferred from a display name.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Engine {
    pub kind: String,
    pub known: bool,
    pub boot: bool,
    pub resume: bool,
    pub memory_choices: Vec<u32>,
    pub cpu_choices: Vec<u32>,
    pub fps_choices: Vec<u32>,
    pub default_memory_mb: u32,
    pub default_cpu: u32,
    pub default_fps: u32,
}

impl Engine {
    pub fn supported(&self) -> bool {
        self.known && self.boot
    }
    pub fn defaults(&self) -> Profile {
        Profile {
            memory_mb: self.default_memory_mb,
            cpu: self.default_cpu,
            fps: self.default_fps,
            resolution: 1080,
            orientation: "landscape".into(),
            dpi_setting: 0,
            data_partition_gb: 0,
            data_disk_mode: "auto".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub memory_mb: u32,
    pub cpu: u32,
    pub fps: u32,
    pub resolution: u32,
    pub orientation: String,
    pub dpi_setting: u32,
    pub data_partition_gb: u32,
    pub data_disk_mode: String,
}

impl Profile {
    pub fn orientation_label(&self, t: Translate) -> &'static str {
        match self.orientation.as_str() {
            "landscape" => t("横屏", "Landscape"),
            "portrait" => t("竖屏", "Portrait"),
            _ => "—",
        }
    }

    pub fn density_label(&self, t: Translate) -> String {
        if self.dpi_setting == 0 {
            t("自动", "Auto").into()
        } else {
            format!("{} DPI", self.dpi_setting)
        }
    }

    pub fn storage_label(&self, t: Translate) -> String {
        match (self.data_partition_gb, self.data_disk_mode.as_str()) {
            (0, "auto") => t("自动扩盘", "Auto").to_owned(),
            (0, _) => "—".to_owned(),
            (n, "auto") => format!("{n} GB · {}", t("自动扩盘", "Auto")),
            (n, _) => format!("{n} GB"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Instance {
    pub index: Id,
    pub name: String,
    pub title: String,
    pub status: String,
    pub running: bool,
    pub window: bool,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub engine_caps: Engine,
    #[serde(default)]
    pub creation_error: String,
    #[serde(default)]
    pub creation_progress: u32,
    #[serde(default)]
    pub boot_progress: u32,
    #[serde(default)]
    pub busy: String,
    pub config: Profile,
    pub adb_address: String,
    pub serial: String,
    #[serde(default)]
    pub started_at: String,
    #[serde(default)]
    pub pid: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Offline,
    Online,
    Starting,
    Stopping,
    Creating,
    Failed,
    Busy,
    Unavailable,
}

impl Phase {
    pub fn title(self, t: Translate) -> &'static str {
        match self {
            Self::Offline => t("已关机", "Offline"),
            Self::Online => t("运行中", "Running"),
            Self::Starting => t("开机中", "Starting"),
            Self::Stopping => t("关机中", "Stopping"),
            Self::Creating => t("初始化中", "Setting up"),
            Self::Failed => t("初始化失败", "Setup failed"),
            Self::Busy => t("忙碌", "Busy"),
            Self::Unavailable => t("状态未知", "Unknown"),
        }
    }

    pub fn transitional(self) -> bool {
        matches!(
            self,
            Self::Creating | Self::Starting | Self::Stopping | Self::Busy
        )
    }

    pub fn style(self) -> &'static str {
        match self {
            Self::Offline => "off",
            Self::Online => "on",
            Self::Failed | Self::Unavailable => "error",
            _ => "pending",
        }
    }
}

impl Instance {
    pub fn mode_label(&self, preferred: StartMode, t: Translate) -> &'static str {
        if self.running && self.window {
            // The grant survives hiding and a stream reconnect.
            t("窗口已连接", "Window attached")
        } else {
            self.mode(preferred).label(t)
        }
    }

    pub fn mode(&self, next_boot: StartMode) -> StartMode {
        if self.running {
            if self.window {
                StartMode::Windowed
            } else {
                StartMode::Headless
            }
        } else {
            next_boot
        }
    }

    pub fn label(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.name
        } else {
            &self.title
        }
    }
    pub fn phase(&self) -> Phase {
        match (self.status.as_str(), self.busy.as_str()) {
            ("creating", _) => Phase::Creating,
            (_, "stopping") => Phase::Stopping,
            (_, "starting") => Phase::Starting,
            (_, busy) if !busy.is_empty() => Phase::Busy,
            ("create_failed", _) => Phase::Failed,
            ("starting", _) => Phase::Starting,
            ("offline", _) if !self.running => Phase::Offline,
            ("online", _) if self.running => Phase::Online,
            _ => Phase::Unavailable,
        }
    }
    pub fn supported(&self) -> bool {
        valid_id(self.index)
            && self.name == format!("mas_{}", self.index)
            && self.engine == "next"
            && self.engine_caps.supported()
    }

    pub fn can_edit(&self) -> bool {
        self.supported() && matches!(self.phase(), Phase::Online | Phase::Offline)
    }
    pub fn can_delete(&self) -> bool {
        self.supported() && !self.running && matches!(self.phase(), Phase::Offline | Phase::Failed)
    }

    pub fn power(&self) -> Option<Action> {
        if !self.supported() {
            return None;
        }
        match self.phase() {
            Phase::Offline => Some(Action::Start(self.index)),
            Phase::Starting if self.busy.is_empty() => Some(Action::Start(self.index)),
            Phase::Online => Some(Action::Stop(self.index)),
            Phase::Failed if self.engine_caps.resume => Some(Action::Resume(self.index)),
            _ => None,
        }
    }
    pub fn engine_label(&self) -> &str {
        match self.engine.as_str() {
            "next" => "Next",
            "" | "classic" => "Classic",
            other => other,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Inventory {
    pub instances: Vec<Instance>,
    #[serde(default)]
    pub engines: Vec<Engine>,
    pub adb_server_port: u16,
    pub script_adb_server_port: u16,
    pub root: String,
}

impl Inventory {
    pub fn engine(&self) -> Option<&Engine> {
        self.engines
            .iter()
            .find(|e| e.kind == "next" && e.supported())
    }
    pub fn get(&self, id: Id) -> Option<&Instance> {
        self.instances.iter().find(|i| i.index == id)
    }
    pub fn current(&self, id: Option<Id>) -> Option<&Instance> {
        id.and_then(|n| self.get(n))
            .or_else(|| self.instances.first())
    }
    pub fn online(&self) -> usize {
        self.instances
            .iter()
            .filter(|i| i.phase() == Phase::Online)
            .count()
    }
    // Match Manager's numbering. Slot 5 would overlap its private ADB ports.
    // The real allocator additionally checks the filesystem and port availability.
    pub fn free_slot(&self) -> Option<Id> {
        let first = self
            .instances
            .iter()
            .map(|i| i.index)
            .filter(|n| valid_id(*n))
            .max()
            .map_or(0, |n| n + 1);
        (first..=9)
            .chain(0..first)
            .find(|i| valid_id(*i) && self.get(*i).is_none())
    }
    pub fn can_create(&self) -> bool {
        self.engine().is_some() && self.free_slot().is_some()
    }
    pub fn permits(&self, action: &Action) -> bool {
        match action {
            Action::Open(id) => self.get(*id).is_some_and(|i| {
                i.supported()
                    && (i.phase() == Phase::Online || matches!(i.power(), Some(Action::Start(_))))
            }),
            Action::Window(id, _) => self
                .get(*id)
                .is_some_and(|i| i.supported() && i.phase() == Phase::Online && i.window),
            Action::Game(shortcut, source) => {
                shortcut.valid()
                    && (source.is_none() || Game::for_package(&shortcut.target).is_some())
                    && self.get(shortcut.index).is_some_and(Instance::can_edit)
            }
            Action::Create(form) => self.can_create() && form.valid(),
            Action::Edit(id, form) => form.valid() && self.get(*id).is_some_and(Instance::can_edit),
            Action::Delete(id) => self.get(*id).is_some_and(Instance::can_delete),
            Action::Settings(id) | Action::Install(id, _) => self
                .get(*id)
                .is_some_and(|i| i.supported() && i.phase() == Phase::Online),
            _ => {
                action
                    .id()
                    .and_then(|n| self.get(n))
                    .and_then(Instance::power)
                    .as_ref()
                    == Some(action)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    Show,
    Hide,
    Detach,
}

impl WindowCommand {
    pub fn argument(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Hide => "hide",
            Self::Detach => "detach",
        }
    }

    pub fn label(self, t: Translate) -> &'static str {
        match self {
            Self::Show => t("显示", "Show"),
            Self::Hide => t("隐藏", "Hide"),
            Self::Detach => t("分离", "Detach"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub title: String,
    pub profile: Profile,
    pub storage: u32, // Zero means the Manager's automatic disk size.
}

impl Form {
    pub fn valid(&self) -> bool {
        let p = &self.profile;
        !self.title.trim().is_empty()
            && !self.title.contains([
                '\0', '\n', '\r', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}',
                '\u{2029}',
            ])
            && p.cpu > 0
            && p.memory_mb > 0
            && p.fps > 0
            && matches!(p.resolution, 1080 | 720)
            && matches!(p.orientation.as_str(), "landscape" | "portrait")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Start(Id),
    Open(Id),
    Window(Id, WindowCommand),
    Settings(Id),
    Game(Shortcut, Option<Source>),
    Stop(Id),
    Create(Form),
    Resume(Id),
    Edit(Id, Form),
    Install(Id, PathBuf),
    Delete(Id),
}

impl Action {
    pub fn needs_display(&self) -> bool {
        matches!(self, Self::Open(_) | Self::Window(_, _) | Self::Settings(_))
            || matches!(self, Self::Game(game, _) if game.mode == StartMode::Windowed)
    }
    pub fn observes_boot(&self) -> bool {
        self.needs_display() || matches!(self, Self::Start(_) | Self::Stop(_) | Self::Game(_, _))
    }
    pub fn id(&self) -> Option<Id> {
        match self {
            Self::Start(id)
            | Self::Open(id)
            | Self::Window(id, _)
            | Self::Settings(id)
            | Self::Stop(id)
            | Self::Resume(id)
            | Self::Edit(id, _)
            | Self::Delete(id)
            | Self::Install(id, _) => Some(*id),
            Self::Create(_) => None,
            Self::Game(game, _) => Some(game.index),
        }
    }
    pub fn pending(&self, t: Translate) -> &'static str {
        match self {
            Self::Game(_, Some(_)) => t("正在准备安卓版", "Preparing Android edition"),
            Self::Game(_, None) => t("正在启动游戏", "Launching game"),
            Self::Start(_) => t("正在开机", "Starting Android"),
            Self::Open(_) => t("正在连接窗口", "Opening window"),
            Self::Window(_, WindowCommand::Show) => t("正在显示窗口", "Showing window"),
            Self::Window(_, WindowCommand::Hide) => t("正在隐藏窗口", "Hiding window"),
            Self::Window(_, WindowCommand::Detach) => t("正在分离窗口", "Detaching window"),
            Self::Settings(_) => t("正在打开 Android 设置", "Opening Android Settings"),
            Self::Stop(_) => t("正在同步并关机", "Syncing and stopping"),
            Self::Resume(_) | Self::Create(_) => t("正在初始化实例", "Initializing instance"),
            Self::Edit(_, _) => t("正在保存", "Saving changes"),
            Self::Delete(_) => t("正在删除", "Deleting instance"),
            Self::Install(_, _) => t("正在安装 APK", "Installing APK"),
        }
    }
    pub fn success(&self, t: Translate, next_boot: bool) -> &'static str {
        match self {
            Self::Game(_, _) => t("游戏已启动", "Game launched"),
            Self::Start(_) => t("Android 已就绪", "Android is ready"),
            Self::Open(_) => t("窗口已连接", "Window attached"),
            Self::Window(_, WindowCommand::Show) => t("已请求显示窗口", "Window display requested"),
            Self::Window(_, WindowCommand::Hide) => t(
                "已隐藏窗口，Android 仍在运行",
                "Window hidden. Android is still running",
            ),
            Self::Window(_, WindowCommand::Detach) => t(
                "已分离窗口，Android 仍在运行",
                "Window detached. Android is still running",
            ),
            Self::Settings(_) => t("Android 设置已启动", "Android Settings launched"),
            Self::Stop(_) => t("实例已关机", "Instance stopped"),
            Self::Resume(_) | Self::Create(_) => {
                t("实例已就绪，可以开机", "Instance ready to start")
            }
            Self::Edit(_, _) if next_boot => t("已保存，下次开机生效", "Saved for the next boot"),
            Self::Edit(_, _) => t("已保存实例配置", "Configuration saved"),
            Self::Delete(_) => t("实例已删除", "Instance deleted"),
            Self::Install(_, _) => t("APK 已安装", "APK installed"),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Check {
    pub ready: bool,
    pub items: Vec<CheckItem>,
    #[serde(default)]
    pub components: Vec<ComponentInfo>,
    #[serde(default, rename = "engine_checks")]
    pub engines: Vec<EngineCheck>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EngineCheck {
    pub kind: String,
    pub ready: bool,
    #[serde(default)]
    pub missing: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CheckItem {
    pub id: String,
    pub title: String,
    pub ok: Option<bool>,
    pub blocking: bool,
    pub reason: String,
    pub advice: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ComponentInfo {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub optional: bool,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Usage {
    pub total_bytes: u64,
    pub free_bytes: Option<u64>,
    pub instances_bytes: u64,
    pub components_bytes: u64,
    pub cache_bytes: u64,
    pub logs_bytes: u64,
    pub other_bytes: u64,
    pub unreadable: u64,
    pub skipped_links: u64,
}

pub fn gb(mb: u32) -> String {
    if mb == 0 {
        "—".into()
    } else {
        format!("{:.2}", mb as f64 / 1024.)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}
pub fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / 1073741824.0)
    } else if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}
