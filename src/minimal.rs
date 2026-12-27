use crate::{
    controls::*,
    home,
    model::{Action, *},
    state::*,
};
use dioxus::prelude::*;

#[component]
pub fn Launchpad() -> Element {
    let d = desk();
    let s = d.0.read();
    let Some(item) = s.current() else {
        return rsx! {
            main { class: "empty-launchpad",
                home::Welcome {}
                home::WorkspaceStrip {}
            }
        };
    };
    rsx! {
        main { class: "split",
            Devices {}
            Inspector { instance: item.clone() }
        }
    }
}

#[component]
fn Devices() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let rows = &s.inventory.instances;
    let selection = use_memo(move || d.0.read().current().map(|i| i.index));
    // Arrow navigation may wrap from the first device to one below the fold.
    // Keep keyboard focus with the selection only when the list already owns it.
    use_effect(move || {
        selection();
        let _ = document::eval(
            "const list=document.getElementById('devices');
             const selected=list?.querySelector('[aria-pressed=true]');
             if(selected){
                if(list.contains(document.activeElement)) selected.focus({preventScroll:true});
                selected.scrollIntoView({block:'nearest'});
             }",
        );
    });
    rsx! {
        aside { class: "devices",
            div { class: "device-heading",
                h2 { {t("我的实例", "My instances")} }
                span { "{rows.len()}" }
                if rows.len() > 1 {
                    button {
                        class: "square",
                        aria_label: t("上一个实例", "Previous instance"),
                        title: t("上一个实例  ←", "Previous instance  ←"),
                        onclick: move |_| d.step(-1),
                        Icon { name: "previous" }
                    }
                    button {
                        class: "square",
                        aria_label: t("下一个实例", "Next instance"),
                        title: t("下一个实例  →", "Next instance  →"),
                        onclick: move |_| d.step(1),
                        Icon { name: "next" }
                    }
                }
            }
            nav { id: "devices", aria_label: t("我的实例", "My instances"),
                for i in rows {
                    {
                        let id = i.index;
                        let selected = selection() == Some(id);
                        rsx! {
                            button {
                                key: "{id}",
                                class: "device",
                                aria_pressed: selected,
                                title: "{i.label()} · {i.name}",
                                onclick: move |_| d.select(id),
                                DeviceIcon { portrait: i.config.orientation == "portrait" }
                                span { class: "device-name",
                                    strong { "{i.label()}" }
                                    Status { phase: s.status_of(i) }
                                }
                                span { class: "device-number", "{id:02}" }
                            }
                        }
                    }
                }
            }
            button { class: "all-devices", onclick: move |_| d.goto(Page::Instances),
                Icon { name: "list" }
                {t("管理全部实例", "Manage all instances")}
                Icon { name: "next" }
            }
        }
    }
}

#[component]
fn Inspector(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let i = &instance;
    let phase = s.status_of(i);
    let mode = i.mode(s.start_mode());
    let p = &i.config;
    let edit = i.clone();
    let details = i.clone();
    let shot = i.clone();
    let live = phase == Phase::Online && i.supported() && !s.demo();
    let id = i.index;
    let windowed = s.has_display() && i.supported();
    let disabled = !s.available(id);
    let alternate = s.start_mode() == StartMode::Windowed;
    let alternate_icon = if alternate { "play" } else { "view" };
    let cpu = match p.cpu {
        0 => "—".into(),
        1 => t("1 核", "1 core").to_owned(),
        n => format!("{n} {}", t("核", "cores")),
    };
    let memory = if p.memory_mb == 0 {
        "—".into()
    } else {
        format!("{} GB", gb(p.memory_mb))
    };
    let fps = if p.fps == 0 {
        "—".into()
    } else {
        format!("{} FPS", p.fps)
    };
    let resolution = if p.resolution == 0 {
        "—".into()
    } else {
        format!("{}p · {}", p.resolution, p.orientation_label(t))
    };
    rsx! {
        article { class: "inspector",
            div { class: "device-summary",
                div { class: "device-title",
                    div {
                        h1 { title: "{i.label()}", "{i.label()}" }
                        Status { phase }
                    }
                    p {
                        span { "{i.name}" }
                        if i.supported() {
                            span { "Android 17" }
                            span { "{i.engine_label()}" }
                            span { title: mode.description(t), {i.mode_label(s.start_mode(),t)} }
                        } else {
                            span { "{i.engine_label()}" }
                            span { {t("仅查看", "Read only")} }
                        }
                    }
                }
                div { class: "device-actions",
                    if windowed && live {
                        button {
                            class: "btn primary",
                            disabled,
                            onclick: move |_| d.run(Action::Open(id)),
                            Icon { name: "view" }
                            if i.window { {t("唤起窗口", "Bring forward")} }
                            else { {t("打开窗口", "Open window")} }
                        }
                    } else if windowed && phase == Phase::Offline {
                        button {
                            class: "btn secondary",
                            disabled,
                            onclick: move |_| d.run(if alternate {Action::Start(id)} else {Action::Open(id)}),
                            Icon { name: alternate_icon }
                            if alternate { {t("无头启动", "Start headless")} }
                            else { {t("启动并开窗", "Start in window")} }
                        }
                    } else if live {
                        button {
                            class: "btn secondary",
                            disabled,
                            onclick: move |_| d.show(Panel::Preview(shot.clone())),
                            Icon { name: "view" }
                            {t("查看画面", "Screenshot")}
                        }
                    }
                    home::PowerButton { id: i.index }
                }
            }
            if live && windowed {
                WindowTools { id, attached: i.window }
            }
            if !s.demo() && i.supported() {
                crate::game_panel::GameBar { instance: i.clone() }
            }
            if phase == Phase::Failed && !i.creation_error.is_empty() {
                p { class: "issue", "{i.creation_error}" }
            }
            div { class: "spec-heading",
                h2 { {t("性能与存储", "Performance and storage")} }
                if i.can_edit() {
                    button {
                        class: "link",
                        disabled,
                        onclick: move |_| d.show(Panel::Editor(Some(edit.clone()))),
                        Icon { name: "tune" }
                        {t("配置", "Configure")}
                    }
                }
            }
            dl { class: "specs",
                Spec { icon: "chip", label: t("处理器", "CPU"), value: cpu }
                Spec { icon: "memory", label: t("内存", "Memory"), value: memory }
                Spec { icon: "disk", label: t("数据盘", "Storage"), value: p.storage_label(t) }
            }
            div { class: "spec-heading",
                h2 { {t("显示", "Display")} }
            }
            dl { class: "specs",
                Spec { icon: "view", label: t("分辨率", "Resolution"), value: resolution }
                Spec { icon: "speed", label: t("帧率", "Frame rate"), value: fps }
                Spec { icon: "density", label: t("屏幕密度", "Density"), value: p.density_label(t) }
            }
            button {
                class: "open-details",
                disabled: s.pending.is_some(),
                onclick: move |_| d.show(Panel::Details(details.clone())),
                Icon { name: "info" }
                {t("实例详情", "Instance details")}
                if !s.demo() && !i.adb_address.is_empty() {
                    span { "ADB  {i.adb_address}" }
                }
                Icon { name: "next" }
            }
        }
    }
}

#[component]
fn WindowTools(id: Id, attached: bool) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let disabled = !s.available(id);
    let Some(instance) = s.inventory.get(id).cloned() else {
        return rsx! {};
    };
    rsx! {
        div { class: "window-tools", role: "group", aria_label: t("独立窗口", "Independent window"),
            if attached {
                div { class: "window-controls",
                    for command in [WindowCommand::Show, WindowCommand::Hide, WindowCommand::Detach] {
                        button {
                            disabled,
                            title: match command {
                                WindowCommand::Show => t("显示独立窗口", "Show the independent window"),
                                WindowCommand::Hide => t("隐藏窗口并保持连接", "Hide and keep the window attached"),
                                WindowCommand::Detach => t("关闭窗口，Android 继续运行", "Close the window and leave Android running"),
                            },
                            onclick: move |_| d.run(Action::Window(id,command)),
                            Icon { name: command.argument() }
                            {command.label(t)}
                        }
                    }
                }
            } else {
                span { class: "headless-note", {t("可直接开窗，无需重启", "Open a window without restarting")} }
            }
            div { class: "guest-controls",
                button {
                    disabled,
                    onclick: move |_| d.run(Action::Settings(id)),
                    title: t("在独立窗口中打开 Android 设置", "Open Android Settings in a window"),
                    Icon { name: "gear" }
                    {t("Android 设置", "Android Settings")}
                }
                button {
                    disabled,
                    title: t("查看只读截图", "View a still screenshot"),
                    onclick: move |_| d.show(Panel::Preview(instance.clone())),
                    Icon { name: "camera" }
                    {t("截图", "Screenshot")}
                }
            }
        }
    }
}

#[component]
fn Spec(icon: &'static str, label: &'static str, value: String) -> Element {
    rsx! {
        div {
            dt {
                Icon { name: icon }
                "{label}"
            }
            dd { "{value}" }
        }
    }
}
