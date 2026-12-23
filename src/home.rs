use crate::{controls::*, model::*, state::*};
use dioxus::prelude::*;

#[component]
pub(super) fn Welcome() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let loading = s.version.is_empty() && s.loading;
    let setup = s.setup_needed() || (!s.demo() && s.inventory.engine().is_none());
    let (title, body) = if let Some(err) = s.fault.as_deref() {
        (t("连接失败", "Unavailable"), err)
    } else if loading {
        (
            t("正在连接", "Connecting"),
            t(
                "正在读取实例和引擎配置。",
                "Reading instances and engine settings.",
            ),
        )
    } else if setup {
        (
            t("环境未就绪", "Setup needed"),
            t(
                "缺少 Next 组件。请查看缺项或切换工作区。",
                "Required Next components are missing. See which ones or choose a configured workspace.",
            ),
        )
    } else {
        (
            t("新建实例", "New instance"),
            t(
                "从 Android 17 开始。首次初始化后，实例会自动关机。",
                "Start with Android 17. Your device will shut down after setup.",
            ),
        )
    };
    rsx! {
        div { class: "intro",
            h1 { "{title}" }
            p { role: if s.fault.is_some() { "alert" } else { "status" }, "{body}" }
            div { class: "actions",
                if s.fault.is_some() {
                    button { class: "btn primary", onclick: move |_| d.choose(),
                        Icon { name: "folder" }
                        {t("选择工作区", "Choose folder")}
                    }
                    button { class: "text-btn", onclick: move |_| d.refresh(true),
                        Icon { name: "refresh" }
                        {t("重试", "Retry")}
                    }
                } else if loading {
                    i { class: "spinner" }
                } else if setup {
                    button {
                        class: "btn primary",
                        onclick: move |_| d.goto(Page::Environment),
                        Icon { name: "alert" }
                        {t("查看缺项", "Review checks")}
                    }
                    button { class: "text-btn", onclick: move |_| d.choose(),
                        {t("切换工作区", "Switch workspace")}
                        Icon { name: "arrow-up" }
                    }
                } else {
                    button {
                        class: "btn primary",
                        disabled: !s.new_enabled(),
                        onclick: move |_| d.create(),
                        Icon { name: "plus" }
                        {t("新建实例", "New instance")}
                    }
                    if s.demo() {
                        button {
                            class: "text-btn",
                            onclick: move |_| d.mount(None, crate::demo::inventory(), String::new()),
                            {t("重置演示", "Reset demo")}
                        }
                    } else {
                        button {
                            class: "text-btn",
                            onclick: move |_| d.goto(Page::Environment),
                            {t("检查环境", "Run checks")}
                            Icon { name: "arrow-up" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn PowerButton(id: Id) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let Some(instance) = s.inventory.get(id).filter(|i| i.supported()) else {
        return rsx! {};
    };
    let phase = s.status_of(instance);
    let (icon, label) = match phase {
        Phase::Online => ("power", t("关机", "Shut down")),
        Phase::Failed => ("refresh", t("重试初始化", "Retry setup")),
        Phase::Starting if instance.busy.is_empty() && s.pending.is_none() => {
            ("refresh", t("继续启动", "Resume"))
        }
        Phase::Offline if s.start_mode() == StartMode::Windowed => {
            ("view", t("启动并开窗", "Start in window"))
        }
        Phase::Offline if s.has_display() => ("play", t("无头启动", "Start headless")),
        Phase::Offline => ("play", t("启动实例", "Start instance")),
        _ => ("refresh", phase.title(t)),
    };
    let progress = match phase {
        Phase::Creating => instance.creation_progress.min(100),
        Phase::Starting => (instance.boot_progress / 10).min(100),
        _ => 0,
    };
    rsx! {
        button {
            class: "btn primary",
            class: if phase == Phase::Online { "shutdown" },
            disabled: !s.available(id) || instance.power().is_none(),
            onclick: move |_| d.power(id),
            if phase.transitional() && (s.pending.is_some() || instance.power().is_none()) {
                i { class: "spinner" }
            } else {
                Icon { name: icon }
            }
            "{label}"
            if progress > 0 {
                span { "{progress}%" }
            }
        }
    }
}

#[component]
pub(super) fn WorkspaceStrip() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let Some(m) = &s.manager else { return rsx! {} };
    let path = m.root.display().to_string();
    let title = if s.fault.is_some() {
        t("上次选择的目录", "Last folder")
    } else {
        t("当前工作区", "Workspace")
    };
    rsx! {
        section { class: "shelf",
            div { class: "workspace-strip",
                Icon { name: "folder" }
                div {
                    strong { "{title}" }
                    p { title: "{path}", "{path}" }
                }
                button {
                    class: "link",
                    onclick: move |_| d.goto(Page::Preferences),
                    {t("工作区设置", "Workspace settings")}
                    Icon { name: "arrow-up" }
                }
            }
        }
    }
}
