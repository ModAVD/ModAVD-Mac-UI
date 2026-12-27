#![forbid(unsafe_code)]
mod controls;
mod demo;
mod game_panel;
mod games;
mod home;
mod manager;
mod menu;
mod minimal;
mod model;
mod panels;
mod preferences;
mod sections;
mod state;

use controls::Icon;
use dioxus::prelude::*;
use dioxus_desktop::{
    Config, LogicalPosition, LogicalSize, WindowBuilder,
    tao::platform::macos::WindowBuilderExtMacOS,
};
use preferences::Launch;
use state::*;
use std::time::Duration;

fn main() {
    manager::pin_cli_at_launch();
    let window = WindowBuilder::new()
        .with_title("ModAVD")
        .with_title_hidden(true)
        .with_titlebar_transparent(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(17., 26.))
        .with_automatic_window_tabbing(false)
        .with_inner_size(LogicalSize::new(1220., 780.))
        .with_min_inner_size(LogicalSize::new(880., 595.));
    let config = Config::new()
        .with_window(window)
        .with_menu(None)
        .with_background_color((248, 250, 255, 255))
        .with_disable_context_menu(true)
        .with_navigation_handler(|_| false)
        .with_custom_head(format!(
            "<meta charset=\"utf-8\"><style>{}\n{}\n{}\n{}</style>",
            include_str!("../assets/base.css"),
            include_str!("../assets/home.css"),
            include_str!("../assets/sections.css"),
            include_str!("../assets/minimal.css")
        ));
    dioxus_desktop::launch::launch_virtual_dom(VirtualDom::new(app), config);
}

fn app() -> Element {
    let store = use_signal(|| State::new(Launch::read()));
    let d = use_context_provider(|| Desk(store));
    menu::use_menu(d);
    let focus = use_memo(move || {
        let s = store.read();
        (s.panel.is_some(), s.page, s.prefs.selected)
    });
    use_effect(move || {
        if !focus().0 {
            // Removing a modal can leave the document body
            // focused. Restore arrow navigation without stealing input focus.
            let _ = document::eval(
                "if(document.activeElement===document.body)document.getElementById('app')?.focus({preventScroll:true})",
            );
        }
    });
    use_future(move || async move {
        d.refresh(false);
    });
    // Restart the timer when a job begins or ends. Demo and manual mode
    // have no idle polling. An in-flight command still reports progress.
    let interval = use_memo(move || store.read().refresh_seconds());
    use_resource(move || async move {
        if let Some(seconds) = interval() {
            loop {
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                if !dioxus_desktop::window().is_minimized() {
                    d.refresh(false);
                }
            }
        }
    });

    render_workspace(d)
}

// Keep rendering independent of the native window and the Manager process.
fn render_workspace(d: Desk) -> Element {
    let mut store = d.0;
    let s = store.read();
    let t = s.tr();
    let theme = if s.prefs.dark { "night" } else { "day" };
    let motion = if s.prefs.reduce_motion {
        "still"
    } else {
        "motion"
    };
    let lang = if s.prefs.english { "en" } else { "zh-CN" };
    rsx! {
        div {
            class: "app {theme} {motion} minimal",
            lang,
            tabindex: "-1",
            id: "app",
            onmounted: move |e| async move {
                let _ = e.set_focus(true).await;
            },
            onkeydown: move |e| {
                if store.peek().panel.is_some() {
                    if e.key() == Key::Escape {
                        e.prevent_default();
                        d.close();
                    }
                    return;
                }
                if e.modifiers().is_empty() {
                    match e.key() {
                        Key::ArrowLeft => d.step(-1),
                        Key::ArrowRight => d.step(1),
                        Key::ArrowUp | Key::ArrowDown
                            if store.peek().page == Page::Home => {
                                e.prevent_default();
                                d.step(if e.key() == Key::ArrowUp { -1 } else { 1 });
                            }
                        Key::Escape => store.write().notice = None,
                        _ => {}
                    }
                }
            },
            Header {}
            if let Some(error) = s
                .fault
                .as_ref()
                .filter(|_| s.page != Page::Home || s.current().is_some())
            {
                div { class: "fault", role: "alert",
                    Icon { name: "alert" }
                    span { "{error}" }
                    button { onclick: move |_| d.refresh(true), {t("重试", "Retry")} }
                    button { onclick: move |_| d.choose(), {t("选择工作区", "Choose folder")} }
                }
            }
            match s.page {
                Page::Home => rsx! {
                    minimal::Launchpad {}
                },
                Page::Instances => rsx! {
                    sections::Instances {}
                },
                Page::Environment => rsx! {
                    sections::Environment {}
                },
                Page::Preferences => rsx! {
                    sections::PreferencesPage {}
                },
            }
            Footer {}
            if let Some(panel) = s.panel.clone() {
                panels::Overlay { panel }
            } else {
                Notice {}
            }
        }
    }
}

#[component]
fn Header() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let tabs = [
        (Page::Home, t("启动台", "Launchpad")),
        (Page::Instances, t("实例管理", "Instances")),
        (Page::Environment, t("运行环境", "Environment")),
    ];
    rsx! {
        header {
            class: "header",
            onmousedown: move |_| dioxus_desktop::window().drag(),
            div { class: "brand", aria_label: "ModAVD",
                svg {
                    view_box: "0 0 48 34",
                    fill: "currentColor",
                    "aria-hidden": "true",
                    path { d: "M0 32 12 2h10l3 14L38 2h10L36 32H26l6-15-12 13-3-13-6 15Z" }
                    path { fill: "var(--cyan)", d: "M39 32 45 17h3l-6 15Z" }
                }
                strong { "ModAVD" }
            }
            nav { class: "tabs", onmousedown: move |e| e.stop_propagation(),
                for (page, title) in tabs {
                    button {
                        class: if s.page == page { "tab selected" } else { "tab" },
                        aria_current: if s.page == page { "page" } else { "false" },
                        onclick: move |_| d.goto(page),
                        span { "{title}" }
                    }
                }
            }
            div {
                class: "header-tools",
                onmousedown: move |e| e.stop_propagation(),
                if !s.demo() {
                    button {
                        class: "square refresh",
                        class: if s.loading { "spinning" },
                        title: t("刷新  ⌘R", "Refresh  ⌘R"),
                        aria_label: t("刷新", "Refresh"),
                        disabled: s.loading,
                        onclick: move |_| d.refresh(true),
                        Icon { name: "refresh" }
                    }
                }
                button {
                    class: "square",
                    class: if s.page == Page::Preferences { "active" },
                    title: t("偏好设置  ⌘,", "Preferences  ⌘,"),
                    aria_label: t("偏好设置", "Preferences"),
                    onclick: move |_| d.goto(Page::Preferences),
                    Icon { name: "gear" }
                }
                if s.setup_needed() && s.fault.is_none() {
                    button {
                        class: "btn black add",
                        onclick: move |_| d.goto(Page::Environment),
                        Icon { name: "alert" }
                        {t("检查环境", "Run checks")}
                    }
                } else {
                    button {
                        class: "btn black add",
                        disabled: !s.new_enabled(),
                        title: if s.inventory.free_slot().is_none() { t("实例已满，最多 9 台", "No slots left. Maximum 9 instances.") } else { t("新建实例  ⌘N", "New instance  ⌘N") },
                        onclick: move |_| d.create(),
                        Icon { name: "plus" }
                        {t("新建实例", "New instance")}
                    }
                }
            }
        }
    }
}

#[component]
fn Footer() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let online = s.inventory.online();
    let total = s.inventory.instances.len();
    rsx! {
        footer { class: "footer",
            if let Some(m) = &s.manager {
                button {
                    class: "folder",
                    title: "{m.root.display()}",
                    onclick: move |_| d.goto(Page::Preferences),
                    Icon { name: "folder" }
                    span { {m.root.file_name().unwrap_or_default().to_string_lossy().to_string()} }
                    Icon { name: "swap" }
                }
            } else {
                span { class: "demo-label",
                    Icon { name: "demo" }
                    {t("演示模式", "Demo mode")}
                }
                span { class: "demo-note",
                    {t("仅在本次会话有效", "Changes last for this session")}
                }
                button {
                    class: "link",
                    disabled: s.pending.is_some() || s.loading,
                    onclick: move |_| d.choose(),
                    {t("连接工作区", "Connect workspace")}
                    Icon { name: "arrow-up" }
                }
            }
            div { class: "footer-end",
                if let Some(action) = &s.pending {
                    span { class: "working",
                        i { class: "spinner" }
                        {action.pending(t)}
                    }
                    if !s.demo() && action.observes_boot() {
                        button {
                            class: "link",
                            title: t("停止等待，已发出的操作由管理器继续处理", "Stop waiting. Manager finishes dispatched work."),
                            onclick: move |_| d.cancel_wait(),
                            {t("取消等待", "Stop waiting")}
                        }
                    }
                } else if s.loading && !s.demo() && s.version.is_empty() {
                    span { class: "working",
                        i { class: "spinner" }
                        {t("正在连接", "Connecting")}
                    }
                } else if s.fault.is_none() {
                    span { class: "tally",
                        i { class: if online > 0 { "dot on" } else { "dot" } }
                        "{online} / {total} "
                        {t("运行中", "running")}
                    }
                }
                span { class: "divider" }
                span { class: "platform", "macOS  /  ARM64" }
                if !s.version.is_empty() {
                    span { class: "version", "M {s.version}" }
                }
            }
        }
    }
}

#[component]
pub fn Notice() -> Element {
    let Desk(mut store) = desk();
    let s = store.read();
    let t = s.tr();
    rsx! {
        if let Some((error, msg)) = &s.notice {
            div {
                class: "notice",
                class: if *error { "failed" },
                role: if *error { "alert" } else { "status" },
                if *error {
                    Icon { name: "alert" }
                } else {
                    Icon { name: "check" }
                }
                span { "{msg}" }
                button {
                    class: "square",
                    aria_label: t("关闭提示", "Dismiss"),
                    onclick: move |_| store.write().notice = None,
                    Icon { name: "close" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
