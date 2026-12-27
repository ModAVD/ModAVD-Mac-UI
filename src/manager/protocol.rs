//! Protocol 2 replies. Never echo the CLI's diagnostic strings or a raw payload.
use crate::model::*;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

pub(super) const SETTINGS: &str = "com.android.settings";

#[derive(Deserialize)]
struct Envelope {
    ok: bool,
    data: Option<Value>,
    error: Option<Failure>,
}

#[derive(Deserialize)]
struct Failure {
    code: String,
    #[serde(default)]
    details: Value,
}

impl Failure {
    fn message(&self, t: Translate) -> &'static str {
        match self.details["reason"].as_str().unwrap_or(&self.code) {
            "display_unavailable" | "untrusted_peer" => t(
                "窗口绑定或签名不可用。仍可无头运行或正常关机。",
                "Window binding or signature unavailable. Headless use and shutdown remain available.",
            ),
            "unsafe_rendezvous" | "socket_path_too_long" => t(
                "无法建立安全的本地窗口连接。请检查系统临时目录。",
                "Cannot establish a secure window connection. Check the system temporary directory.",
            ),
            "stale_session" | "window_control_failed" => t(
                "未能确认窗口会话。请检查实例状态后重新唤起。",
                "Window session unconfirmed. Check the device state before reopening.",
            ),
            "timeout" => timed_out(t),
            "canceled" => t(
                "请求已取消。请核对实例状态。",
                "Request canceled. Check the device state.",
            ),
            "busy" | "locked" | "starting" | "stopping" => t(
                "实例正在处理其他操作，请稍后再试。",
                "The instance is busy. Try again later.",
            ),
            "port_conflict" | "port_in_use" | "port_other_root" => t(
                "实例端口被占用，请检查工作区端口配置。",
                "An instance port is in use. Check the workspace port settings.",
            ),
            "not_ready" | "precheck_failed" | "insufficient_memory" => t(
                "启动条件未满足，请查看运行环境。",
                "Review the preflight checks under Environment.",
            ),
            "usage" | "invalid_argument" => t(
                "管理器未接受这些参数，请检查配置。",
                "Manager rejected the options. Check the configuration.",
            ),
            "not_found" => t(
                "实例不存在，请刷新。",
                "Instance not found. Refresh the list.",
            ),
            "app_launch_failed" | "app_not_installed" => game_failed(t),
            "package_mismatch" => t(
                "所选 APK 与游戏包名不符，未安装。",
                "APK package mismatch. Nothing installed.",
            ),
            "package_already_installed" => t(
                "游戏已安装，未覆盖。请重新打开游戏。",
                "Already installed. No replacement was made. Reopen the game.",
            ),
            "unsupported" => t("此操作暂不可用。", "This operation is unavailable."),
            _ => t(
                "操作未完成，请核对实例状态。",
                "Operation incomplete. Check the instance state.",
            ),
        }
    }
}

pub(super) fn timed_out(t: Translate) -> &'static str {
    t(
        "等待超时，操作可能仍在进行。请核对状态。",
        "Timed out. The operation may still be running. Check its status.",
    )
}

fn app_failed(t: Translate) -> &'static str {
    t(
        "未能打开 Android 设置，请核对实例状态。",
        "Could not launch Android Settings. Check the instance state.",
    )
}

fn game_failed(t: Translate) -> &'static str {
    t(
        "游戏未启动，请确认已安装对应版本并检查实例状态。",
        "Game did not start. Check the installed edition and instance status.",
    )
}

fn invalid(t: Translate) -> &'static str {
    t(
        "管理器回执缺失或不匹配，请核对实例状态。",
        "Missing or inconsistent Manager response. Check the instance state.",
    )
}

pub(super) fn decode<T: DeserializeOwned>(
    bytes: &[u8],
    success: bool,
    t: Translate,
) -> Result<T, String> {
    let reply: Envelope = serde_json::from_slice(bytes).map_err(|_| invalid(t))?;
    if let Some(err) = reply.error {
        return Err(err.message(t).into());
    }
    let data = reply.data.ok_or(invalid(t))?;
    if !reply.ok || !success {
        // play can return ok=true *and* a nonzero exit when Android refused the launch.
        if data["app"]["ok"] == false {
            return Err(if data["app"]["package"] == SETTINGS {
                app_failed(t)
            } else {
                game_failed(t)
            }
            .into());
        }
        return Err(invalid(t).into());
    }
    serde_json::from_value(data).map_err(|_| invalid(t).into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GuestDraw {
    Drawn,
    Timeout,
    Unavailable,
}

pub struct Outcome {
    pub selected: Option<Id>,
    pub next_boot: bool,
    pub guest: Option<GuestDraw>,
}

impl Outcome {
    pub fn feedback(&self, action: &Action, t: Translate) -> (bool, &'static str) {
        if matches!(action, Action::Game(_, _)) {
            return match self.guest {
                Some(GuestDraw::Timeout) => (
                    true,
                    t(
                        "游戏已启动，等待 Android 绘制超时。",
                        "Game launched. Android drawing timed out.",
                    ),
                ),
                Some(GuestDraw::Unavailable) => (
                    true,
                    t(
                        "游戏已启动，无法确认 Android 绘制状态。",
                        "Game launched. Android drawing status unavailable.",
                    ),
                ),
                Some(GuestDraw::Drawn) => (
                    false,
                    t(
                        "Android 已绘制游戏画面",
                        "Android rendered the game in the guest",
                    ),
                ),
                None => (false, action.success(t, false)),
            };
        }
        match self.guest {
            Some(GuestDraw::Drawn) => (
                false,
                t(
                    "Android 设置已在客体中绘制",
                    "Android rendered Settings in the guest",
                ),
            ),
            Some(GuestDraw::Timeout) => (
                true,
                t(
                    "已启动设置，等待 Android 绘制超时。",
                    "Settings launched. Android drawing timed out.",
                ),
            ),
            Some(GuestDraw::Unavailable) => (
                true,
                t(
                    "已启动设置，无法确认 Android 绘制状态。",
                    "Settings launched. Android drawing status is unavailable.",
                ),
            ),
            None => (false, action.success(t, self.next_boot)),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Status {
    pub index: Id,
    pub running: bool,
    pub window: bool,
    pub status: String,
}

impl Status {
    pub fn matches(&self, i: &Instance) -> bool {
        self.index == i.index
            && self.running == i.running
            && self.window == i.window
            && self.status == i.status
    }

    // A show/hide receipt is a point-in-time acknowledgement. The durable
    // window flag only describes a grant; it cannot tell us what is in front.
    pub fn confirm(&self, action: &Action, list: &Inventory, t: Translate) -> Result<(), String> {
        let expected = match action {
            Action::Stop(_) => !self.running && !self.window && self.status == "offline",
            Action::Window(_, WindowCommand::Detach) => self.running && !self.window,
            Action::Start(_) => self.running,
            Action::Game(_, _) => self.running && (!action.needs_display() || self.window),
            _ => self.running && self.window,
        };
        if action.id() == Some(self.index)
            && expected
            && list.get(self.index).is_some_and(|i| self.matches(i))
        {
            Ok(())
        } else {
            Err(t(
                "实例状态已变化，未确认本次操作。",
                "The instance changed. Operation not confirmed.",
            )
            .into())
        }
    }
}

pub(super) fn outcome(action: &Action, data: &Value, t: Translate) -> Result<Outcome, String> {
    let instance = match action {
        Action::Start(_)
        | Action::Open(_)
        | Action::Settings(_)
        | Action::Game(_, _)
        | Action::Edit(_, _) => &data["instance"],
        _ => data,
    };
    let id = serde_json::from_value::<Id>(instance["index"].clone())
        .ok()
        .filter(|i| valid_id(*i) && action.id().is_none_or(|old| old == *i))
        .ok_or(invalid(t))?;
    let mut guest = None;
    let valid = match action {
        Action::Start(_) | Action::Open(_) | Action::Settings(_) | Action::Game(_, _) => {
            let expected = match action {
                Action::Settings(_) => Some(SETTINGS),
                Action::Game(game, _) => Some(game.package()),
                _ => None,
            };
            if let Some(package) = expected
                && (data["app"]["package"] != package || data["app"]["ok"] != true)
            {
                return Err(if matches!(action, Action::Settings(_)) {
                    app_failed(t)
                } else {
                    game_failed(t)
                }
                .into());
            }
            if expected.is_some() && action.needs_display() {
                guest = Some(
                    serde_json::from_value(data["game"]["window"].clone())
                        .map_err(|_| invalid(t))?,
                );
            }
            instance["running"] == true
                && data["launched"].is_boolean()
                && instance["window"].is_boolean()
                && (!action.needs_display() || instance["window"] == true)
        }
        Action::Window(_, command) => {
            data["windows"] == 1
                && data["visible"] == (*command == WindowCommand::Show)
                && match command {
                    WindowCommand::Detach => data["detached"] == true,
                    _ => data.get("detached").is_none_or(|v| v == false),
                }
        }
        Action::Stop(_) => {
            if data["synced"] != true || data["method"] != "emu_kill" {
                return Err(t(
                    "未确认同步关机，请检查实例状态。",
                    "Synchronized shutdown unconfirmed. Check the instance state.",
                )
                .into());
            }
            true
        }
        Action::Resume(_) | Action::Create(_) => {
            data["running"] == false && data["status"] == "offline" && data["window"] == false
        }
        Action::Edit(_, _) => data["applies_next_boot"].is_boolean(),
        Action::Delete(_) => data["name"] == format!("mas_{id}"),
        Action::Install(_, _) => data["package"].is_string() && data["output"].is_string(),
    };
    if !valid {
        return Err(invalid(t).into());
    }
    Ok(Outcome {
        selected: Some(id),
        next_boot: data["applies_next_boot"] == true,
        guest,
    })
}
