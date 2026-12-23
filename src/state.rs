use crate::model::Action;
use crate::{
    demo,
    manager::Manager,
    model::*,
    preferences::{self, Launch},
};
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::sleep};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Instances,
    Environment,
    Preferences,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Panel {
    Editor(Option<Instance>),
    Details(Instance),
    Confirm(Instance, Action),
    Preview(Instance),
}
impl Panel {
    pub fn instance(&self) -> Option<&Instance> {
        match self {
            Self::Editor(i) => i.as_ref(),
            Self::Details(i) | Self::Confirm(i, _) | Self::Preview(i) => Some(i),
        }
    }
}

pub struct State {
    pub prefs: Preferences,
    file: Option<PathBuf>,
    pub manager: Option<Manager>,
    pub version: String,
    pub page: Page,
    pub panel: Option<Panel>,
    pub inventory: Inventory,
    pub check: Option<Result<Check, String>>,
    pub usage: Option<Result<Usage, String>>,
    pub pending: Option<Action>,
    pub loading: bool,
    pub scanning: bool,
    pub connecting: bool,
    pub fault: Option<String>,
    pub notice: Option<(bool, String)>,
    notice_id: u64,
    // Reject stale responses after a workspace switch or completed write.
    revision: u64,
}

impl State {
    pub fn new(launch: Launch) -> Self {
        let manager = launch.prefs.workspace.clone().map(Manager::new);
        let inventory = if manager.is_some() {
            Inventory::default()
        } else {
            demo::inventory()
        };
        Self {
            prefs: launch.prefs,
            file: launch.file,
            manager,
            inventory,
            version: String::new(),
            page: Page::Home,
            panel: None,
            check: None,
            usage: None,
            pending: None,
            loading: false,
            scanning: false,
            connecting: false,
            fault: None,
            notice: None,
            notice_id: 0,
            revision: 0,
        }
    }
    pub fn tr(&self) -> Translate {
        self.prefs.tr()
    }
    pub fn demo(&self) -> bool {
        self.manager.is_none()
    }
    pub fn current(&self) -> Option<&Instance> {
        self.inventory.current(self.prefs.selected)
    }
    pub fn start_mode(&self) -> StartMode {
        self.manager
            .as_ref()
            .map_or(StartMode::Headless, |m| m.start_mode(self.prefs.start_mode))
    }
    pub fn unlocked(&self) -> bool {
        self.pending.is_none() && self.fault.is_none() && !self.connecting
    }
    pub fn refresh_seconds(&self) -> Option<u64> {
        if self.demo() || self.connecting {
            return None;
        }
        if self.pending.is_some() {
            return Some(2);
        }
        if self.fault.is_some() || self.prefs.manual_refresh {
            return None;
        }
        Some(
            if self
                .inventory
                .instances
                .iter()
                .any(|i| i.phase().transitional())
            {
                2
            } else {
                6
            },
        )
    }
    pub fn setup_needed(&self) -> bool {
        self.check
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .is_some_and(|c| {
                c.engines.iter().any(|e| {
                    e.kind == "next"
                        && !e.ready
                        && e.missing.as_ref().is_some_and(|items| !items.is_empty())
                })
            })
    }
    pub fn new_enabled(&self) -> bool {
        self.unlocked() && self.inventory.can_create() && !self.setup_needed()
    }
    pub fn status_of(&self, i: &Instance) -> Phase {
        match self.pending.as_ref().filter(|p| p.id() == Some(i.index)) {
            Some(Action::Start(_)) => Phase::Starting,
            Some(Action::Stop(_)) => Phase::Stopping,
            Some(Action::Resume(_)) => Phase::Creating,
            Some(_) => Phase::Busy,
            _ => i.phase(),
        }
    }
    fn save(&mut self) {
        if let Some(file) = &self.file
            && preferences::save(file, &self.prefs).is_err()
        {
            self.notice_id += 1;
            self.notice = Some((
                true,
                (self.tr())(
                    "偏好设置仅在本次生效，无法写入本机。",
                    "Preferences could not be saved.",
                )
                .into(),
            ));
        }
    }
    fn invalidate(&mut self) {
        self.revision += 1;
        self.loading = false;
        self.scanning = false;
        self.check = None;
        self.usage = None;
    }
    fn replace_list(&mut self, list: Inventory) {
        self.inventory = list;
        self.prefs.selected = self.current().map(|i| i.index);
        self.fault = None;
    }
}

#[derive(Clone, Copy)]
pub struct Desk(pub Signal<State>);

pub fn desk() -> Desk {
    consume_context::<Desk>()
}

impl Desk {
    pub fn goto(mut self, page: Page) {
        {
            let mut s = self.0.write();
            if s.panel.is_some() {
                return;
            }
            s.page = page;
        }
        if page == Page::Environment {
            self.scan();
        }
    }
    pub fn select(mut self, id: Id) {
        let mut s = self.0.write();
        if s.inventory.get(id).is_none() {
            return;
        }
        s.prefs.selected = Some(id);
        s.page = Page::Home;
        if !s.demo() {
            s.save();
        }
    }
    pub fn step(self, delta: isize) {
        let id = {
            let s = self.0.peek();
            let rows = &s.inventory.instances;
            if s.page != Page::Home || s.panel.is_some() || rows.len() < 2 {
                return;
            }
            let pos = rows
                .iter()
                .position(|i| Some(i.index) == s.prefs.selected)
                .unwrap_or(0);
            rows[(pos as isize + delta).rem_euclid(rows.len() as isize) as usize].index
        };
        self.select(id);
    }
    pub fn settings(mut self, change: impl FnOnce(&mut Preferences)) {
        let mut s = self.0.write();
        change(&mut s.prefs);
        s.save();
    }
    pub fn toast(mut self, error: bool, message: impl Into<String>) {
        let id = {
            let mut s = self.0.write();
            s.notice_id += 1;
            s.notice = Some((error, message.into()));
            s.notice_id
        };
        if !error {
            spawn_forever(async move {
                sleep(Duration::from_secs(4)).await;
                if self.0.peek().notice_id == id {
                    self.0.write().notice = None;
                }
            });
        }
    }
    pub fn close(mut self) {
        let mut s = self.0.write();
        if s.pending.is_none() {
            s.panel = None;
            s.notice = None;
        }
    }
    pub fn show(mut self, panel: Panel) {
        let mut s = self.0.write();
        if s.pending.is_none() && !s.connecting {
            s.panel = Some(panel);
            s.notice = None;
        }
    }
    pub fn create(self) {
        if self.0.peek().new_enabled() {
            self.show(Panel::Editor(None));
        }
    }
    pub fn power(self, id: Id) {
        let Some(i) = self.0.peek().inventory.get(id).cloned() else {
            return;
        };
        if let Some(action) = i.power() {
            if matches!(action, Action::Stop(_)) {
                self.show(Panel::Confirm(i, action));
            } else {
                self.run(action);
            }
        }
    }
    pub fn mount(mut self, manager: Option<Manager>, inventory: Inventory, version: String) {
        let mut s = self.0.write();
        if s.pending.is_some() || s.connecting {
            return;
        }
        s.invalidate();
        s.prefs.workspace = manager.as_ref().map(|m| m.root.clone());
        s.prefs.selected = None;
        s.manager = manager;
        s.version = version;
        s.replace_list(inventory);
        s.page = Page::Home;
        s.panel = None;
        s.notice = None;
        s.save();
        let empty = !s.demo() && s.inventory.instances.is_empty();
        drop(s);
        if empty {
            self.scan();
        }
    }
    pub fn choose(mut self) {
        let t = {
            let mut s = self.0.write();
            if s.connecting || s.pending.is_some() || s.panel.is_some() {
                return;
            }
            s.connecting = true;
            s.tr()
        };
        spawn_forever(async move {
            let mut picker = rfd::AsyncFileDialog::new().set_title(t(
                "选择可信的 ModAVD 工作区",
                "Choose a trusted ModAVD folder",
            ));
            if let Some(root) = self
                .0
                .peek()
                .prefs
                .workspace
                .as_ref()
                .filter(|p| p.is_dir())
            {
                picker = picker.set_directory(root);
            }
            let Some(folder) = picker.pick_folder().await else {
                self.0.write().connecting = false;
                return;
            };
            let mut candidate = Manager::new(folder.path().to_path_buf());
            let result = candidate.connect(t).await;
            self.0.write().connecting = false;
            match result {
                Ok((version, list)) => self.mount(Some(candidate), list, version),
                Err(err) => self.toast(true, err),
            }
        });
    }
    pub fn refresh(mut self, user: bool) {
        let (mut manager, rev, t, version) = {
            let mut s = self.0.write();
            if s.loading || s.connecting {
                return;
            }
            let Some(m) = s.manager.clone() else {
                return;
            };
            s.loading = true;
            (m, s.revision, s.tr(), s.version.is_empty())
        };
        spawn_forever(async move {
            let result = if version {
                manager.connect(t).await.map(|(v, list)| (Some(v), list))
            } else {
                manager.list(t).await.map(|list| (None, list))
            };
            let mut s = self.0.write();
            if s.revision != rev {
                return;
            }
            s.loading = false;
            match result {
                Ok((ver, list)) => {
                    if let Some(v) = ver {
                        s.manager = Some(manager);
                        s.version = v;
                    }
                    s.replace_list(list);
                    let scan = (s.page == Page::Environment && user)
                        || (s.inventory.instances.is_empty() && (user || s.check.is_none()))
                        || (user && s.setup_needed());
                    drop(s);
                    if scan {
                        self.scan();
                    }
                    if user {
                        self.toast(false, t("已刷新实例状态", "Refreshed instance status"));
                    }
                }
                Err(err) => s.fault = Some(err),
            }
        });
    }
    pub fn scan(mut self) {
        let (m, rev, t) = {
            let mut s = self.0.write();
            let Some(m) = s.manager.clone() else {
                return;
            };
            if s.scanning {
                return;
            }
            s.scanning = true;
            (m, s.revision, s.tr())
        };
        spawn_forever(async move {
            let (check, usage) = tokio::join!(m.check(t), m.usage(t));
            let mut s = self.0.write();
            if s.revision != rev {
                return;
            }
            s.scanning = false;
            s.check = Some(check);
            s.usage = Some(usage);
        });
    }
    pub fn run(mut self, action: Action) {
        let (manager, before, mode, t) = {
            let mut s = self.0.write();
            if !s.unlocked() {
                return;
            }
            let t = s.tr();
            if !s.inventory.permits(&action)
                || (matches!(action, Action::Create(_)) && !s.new_enabled())
            {
                drop(s);
                self.toast(
                    true,
                    t(
                        "状态已变化，请刷新后重试。",
                        "State changed. Refresh and try again.",
                    ),
                );
                return;
            }
            let before = s
                .panel
                .as_ref()
                .and_then(Panel::instance)
                .cloned()
                .or_else(|| action.id().and_then(|id| s.inventory.get(id)).cloned());
            if before.as_ref().map(|i| i.index) != action.id() {
                return;
            }
            s.pending = Some(action.clone());
            s.notice = None;
            (s.manager.clone(), before, s.prefs.start_mode, t)
        };
        spawn_forever(async move {
            let outcome = if let Some(m) = &manager {
                m.apply(&action, before.as_ref(), mode, t).await
            } else {
                sleep(Duration::from_millis(520)).await;
                demo::apply(&mut self.0.write().inventory, &action, t)
            };
            let (msg, error, rescan) = {
                let mut s = self.0.write();
                s.pending = None;
                s.invalidate();
                let mut rescan = s.page == Page::Environment;
                match outcome {
                    Ok(out) => {
                        s.panel = None;
                        if matches!(action, Action::Create(_)) {
                            s.page = Page::Home;
                            rescan = false;
                        }
                        if let Action::Delete(id) = action {
                            // Do not let a deleted ID become selected again when
                            // another device eventually occupies the same slot.
                            s.inventory.instances.retain(|row| row.index != id);
                            s.prefs.selected = s.current().map(|i| i.index);
                        } else if let Some(id) = out.selected {
                            s.prefs.selected = Some(id);
                        }
                        if manager.is_none() {
                            s.prefs.selected = s.current().map(|i| i.index);
                            (
                                t(
                                    "已更新演示实例，未操作本机。",
                                    "Demo updated. Your Mac was not changed.",
                                )
                                .to_owned(),
                                false,
                                rescan,
                            )
                        } else {
                            s.save();
                            (action.success(t, out.next_boot).to_owned(), false, rescan)
                        }
                    }
                    Err(err) => (err, true, rescan),
                }
            };
            self.toast(error, msg);
            self.refresh(false);
            if rescan {
                self.scan();
            }
        });
    }
    pub fn pick_apk(self, instance: Instance) {
        let t = self.0.peek().tr();
        spawn_forever(async move {
            let file = rfd::AsyncFileDialog::new()
                .set_title(t("选择要安装的 APK", "Select APK to install"))
                .add_filter("Android APK", &["apk"])
                .pick_file()
                .await;
            if let Some(file) = file {
                let action = Action::Install(instance.index, file.path().to_path_buf());
                self.show(Panel::Confirm(instance, action));
            }
        });
    }
    pub fn reveal(self, path: PathBuf) {
        spawn_forever(async move {
            if !path.is_dir()
                || !Command::new("/usr/bin/open")
                    .arg("--")
                    .arg(path)
                    .status()
                    .await
                    .is_ok_and(|s| s.success())
            {
                let t = self.0.peek().tr();
                self.toast(
                    true,
                    t(
                        "无法在 Finder 中打开目录。",
                        "Cannot open this folder in Finder.",
                    ),
                );
            }
        });
    }
    pub fn copy(self, text: String) {
        let t = self.0.peek().tr();
        spawn_forever(async move {
            let result = async {
                let mut child = Command::new("/usr/bin/pbcopy")
                    .stdin(Stdio::piped())
                    .spawn()?;
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(text.as_bytes())
                    .await?;
                child.wait().await
            }
            .await;
            if result.is_ok_and(|s| s.success()) {
                self.toast(false, t("已复制", "Copied"));
            } else {
                self.toast(true, t("无法写入剪贴板。", "Unable to write to clipboard."));
            }
        });
    }
}
