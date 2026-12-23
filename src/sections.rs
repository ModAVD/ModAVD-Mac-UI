use crate::{controls::*, demo, model::*, state::*};
use dioxus::prelude::*;

#[component]
fn Heading(title: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "section-head",
            div { class: "section-brand",
                h1 { "{title}" }
            }
            div { class: "head-end", {children} }
        }
    }
}

#[component]
pub fn Instances() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let mut query = use_signal(String::new);
    let mut filter = use_signal(|| 0);
    let key = query.read().trim().to_lowercase();
    let current = filter();
    let rows: Vec<_> = s
        .inventory
        .instances
        .iter()
        .filter(|i| {
            (current == 0
                || (current == 1 && s.status_of(i) == Phase::Online)
                || (current == 2 && s.status_of(i) == Phase::Offline))
                && (i.label().to_lowercase().contains(&key)
                    || i.name.to_lowercase().contains(&key)
                    || format!("{:02}", i.index).contains(&key))
        })
        .collect();
    let filters = [
        t("全部", "All"),
        t("运行中", "Running"),
        t("已关机", "Offline"),
    ];
    rsx! {
        main { class: "inner",
            Heading {
                title: t("实例管理", "Instances"),
                label { class: "search",
                    Icon { name: "search" }
                    input {
                        r#type: "search",
                        placeholder: t("搜索名称或编号", "Name or number"),
                        aria_label: t("搜索名称或编号", "Name or number"),
                        value: "{query}",
                        oninput: move |e| query.set(e.value()),
                    }
                }
            }
            div { class: "management",
                div { class: "filter",
                    for (n, name) in filters.into_iter().enumerate() {
                        button {
                            class: if current == n { "chosen" } else { "" },
                            aria_pressed: current == n,
                            onclick: move |_| filter.set(n),
                            "{name}"
                        }
                    }
                    span { class: "mono", "{rows.len():02} / {s.inventory.instances.len():02}" }
                }
                if !rows.is_empty() {
                    div { class: "table-wrap",
                        table {
                            thead {
                                tr {
                                    th { {t("实例", "Instance")} }
                                    th { {t("状态", "State")} }
                                    th { {t("处理器 / 内存", "CPU / Memory")} }
                                    th { {t("分辨率 / 帧率", "Display / FPS")} }
                                    th { {t("操作", "Actions")} }
                                }
                            }
                            tbody {
                                for i in rows {
                                    InstanceRow { key: "{i.index}", instance: i.clone() }
                                }
                            }
                        }
                    }
                } else if s.inventory.instances.is_empty() && s.fault.is_some() {
                    div { class: "blank",
                        Icon { name: "alert" }
                        p { {t("无法读取实例列表。", "Could not read the instance list.")} }
                    }
                } else if s.inventory.instances.is_empty() && s.setup_needed() {
                    div { class: "blank",
                        Icon { name: "chip" }
                        p {
                            {
                                t("需要先补齐 Next 组件。", "Install the missing Next components first.")
                            }
                        }
                        button {
                            class: "btn primary",
                            onclick: move |_| d.goto(Page::Environment),
                            {t("查看缺项", "Review checks")}
                            Icon { name: "arrow-up" }
                        }
                    }
                } else if s.inventory.instances.is_empty() {
                    div { class: "blank",
                        Icon { name: "demo" }
                        p {
                            {t("当前工作区还没有实例。", "No instances in this workspace.")}
                        }
                        button {
                            class: "btn primary",
                            disabled: !s.new_enabled(),
                            onclick: move |_| d.create(),
                            Icon { name: "plus" }
                            {t("新建实例", "New instance")}
                        }
                    }
                } else {
                    div { class: "blank",
                        Icon { name: "search" }
                        p { {t("没有符合条件的实例。", "No matching instances.")} }
                        button {
                            class: "text-btn",
                            onclick: move |_| {
                                filter.set(0);
                                query.set(String::new());
                            },
                            {t("清除筛选", "Clear filters")}
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn InstanceRow(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let i = &instance;
    let id = i.index;
    let phase = s.status_of(i);
    let details = instance.clone();
    let config = instance.clone();
    let title = i.label();
    let (power, icon) = match phase {
        Phase::Online => (t("关机", "Stop"), "power"),
        Phase::Starting if i.busy.is_empty() && s.pending.is_none() => {
            (t("继续", "Resume"), "refresh")
        }
        Phase::Failed => (t("重试", "Retry"), "refresh"),
        Phase::Offline if s.start_mode() == StartMode::Windowed => (t("开窗", "Window"), "view"),
        Phase::Offline => (t("开机", "Start"), "play"),
        _ => (phase.title(t), "refresh"),
    };
    rsx! {
        tr {
            td {
                button {
                    class: "row-name",
                    title: "{title}",
                    onclick: move |_| d.select(id),
                    DeviceIcon { portrait: i.config.orientation == "portrait" }
                    span {
                        strong { "{title}" }
                        small {
                            "{id:02}  /  {i.engine_label()}"
                            if i.supported() && (i.window || s.manager.as_ref().is_some_and(|m| m.window_supported)) {
                                "  ·  {i.mode_label(s.start_mode(),t)}"
                            }
                        }
                    }
                }
            }
            td {
                Status { phase }
            }
            td {
                "{i.config.cpu} "
                {t("核", "cores")}
                span { class: "sep", " / " }
                "{gb(i.config.memory_mb)} GB"
            }
            td {
                "{i.config.resolution}p"
                span { class: "sep", " / " }
                "{i.config.fps} FPS"
            }
            td {
                div { class: "row-tools",
                    if i.supported() {
                        button {
                            class: "btn primary row-power",
                            class: if phase == Phase::Online { "shutdown" },
                            disabled: !s.available(id) || i.power().is_none(),
                            onclick: move |_| d.power(id),
                            Icon { name: icon }
                            "{power}"
                        }
                    }
                    if i.can_edit() {
                        button {
                            class: "square",
                            title: t("配置", "Configure"),
                            aria_label: "{title} · {t(\"配置\",\"Configure\")}",
                            disabled: !s.unlocked(),
                            onclick: move |_| d.show(Panel::Editor(Some(config.clone()))),
                            Icon { name: "tune" }
                        }
                    }
                    button {
                        class: "square",
                        title: t("详情", "Details"),
                        aria_label: "{title} · {t(\"详情\",\"Details\")}",
                        disabled: s.pending.is_some(),
                        onclick: move |_| d.show(Panel::Details(details.clone())),
                        Icon { name: "more" }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Environment() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let sample = s.demo().then(demo::environment);
    let checks = sample
        .as_ref()
        .map(|(c, _)| Ok(c))
        .or_else(|| s.check.as_ref().map(|r| r.as_ref()));
    let usage = sample
        .as_ref()
        .map(|(_, u)| Ok(u))
        .or_else(|| s.usage.as_ref().map(|r| r.as_ref()));
    rsx! {
        main { class: "inner",
            Heading {
                title: t("运行环境", "Environment"),
                if s.demo() {
                    span { class: "sample", {t("以下为演示数据", "Sample data")} }
                    button { class: "link", onclick: move |_| d.choose(),
                        {t("连接工作区", "Connect workspace")}
                        Icon { name: "arrow-up" }
                    }
                } else {
                    button {
                        class: "btn secondary",
                        disabled: s.scanning,
                        onclick: move |_| d.scan(),
                        if s.scanning {
                            i { class: "spinner" }
                            {t("正在检查", "Checking")}
                        } else {
                            Icon { name: "refresh" }
                            {t("重新检查", "Run checks")}
                        }
                    }
                }
            }
            div { class: "environment",
                match checks {
                    Some(Ok(check)) => rsx! {
                        div { class: "checks",
                            div { class: "area-heading",
                                h2 { {t("开机检查", "Preflight checks")} }
                                span { class: if check.ready { "good" } else { "issue" },
                                    if check.ready {
                                        Icon { name: "check" }
                                        {t("已就绪", "Ready")}
                                    } else {
                                        Icon { name: "alert" }
                                        {t("需要处理", "Needs attention")}
                                    }
                                }
                            }
                            for item in &check.items {
                                details { key: "{item.id}", open: item.ok != Some(true) && item.blocking,
                                    summary {
                                        span { class: if item.ok == Some(true) { "result good" } else if item.blocking { "result issue" } else { "result" },
                                            if item.ok == Some(true) {
                                                Icon { name: "check" }
                                            } else {
                                                Icon { name: "alert" }
                                            }
                                        }
                                        strong { {check_title(item, t)} }
                                        span { class: "check-tag",
                                            if item.ok == Some(true) {
                                                {t("通过", "Passed")}
                                            } else if item.ok.is_none() {
                                                {t("未确定", "Unknown")}
                                            } else if item.blocking {
                                                {t("未通过", "Failed")}
                                            } else {
                                                {t("提示", "Notice")}
                                            }
                                        }
                                        Icon { name: "down" }
                                    }
                                    div { class: "explain",
                                        p { "{item.reason}" }
                                        if !item.advice.is_empty() {
                                            p { "{item.advice}" }
                                        }
                                    }
                                }
                            }
                        }
                    },
                    Some(Err(err)) => rsx! {
                        p { class: "issue", "{err}" }
                    },
                    None => rsx! {
                        div { class: "blank",
                            i { class: "spinner" }
                            {t("正在检查运行环境", "Running preflight checks")}
                        }
                    },
                }
                div { class: "resources",
                    if let Some(Ok(c)) = checks {
                        div { class: "area-heading",
                            h2 { {t("必要组件", "Required components")} }
                        }
                        dl { class: "pairs",
                            for item in c.components.iter().filter(|i| !i.optional) {
                                div {
                                    dt { {component_title(item, t)} }
                                    dd { class: if !item.installed { "issue" },
                                        if item.installed {
                                            if item.version.is_empty() {
                                                {t("已安装", "Installed")}
                                            } else {
                                                "{item.version}"
                                            }
                                        } else {
                                            {t("缺失", "Missing")}
                                        }
                                    }
                                }
                            }
                        }
                    }
                    match usage {
                        Some(Ok(u)) => rsx! {
                            Storage { usage: u.clone() }
                        },
                        Some(Err(err)) => rsx! {
                            p { class: "issue", "{err}" }
                        },
                        None => rsx! {
                            span { class: "spinner" }
                        },
                    }
                }
            }
        }
    }
}

fn check_title(i: &CheckItem, t: Translate) -> &str {
    match i.id.as_str() {
        "path" => t("目录路径", "Workspace path"),
        "ports" => t("端口段", "Port range"),
        "components" => t("组件", "Components"),
        "emulator" => t("模拟器版本", "Emulator version"),
        "acceleration" => t("硬件虚拟化", "Hardware virtualization"),
        "vulkan" => t("图形加速", "Graphics acceleration"),
        "disk" => t("磁盘空间", "Disk space"),
        "guest-architecture" => t("客体架构", "Guest architecture"),
        _ => &i.title,
    }
}
fn component_title(i: &ComponentInfo, t: Translate) -> &str {
    match i.id.as_str() {
        "emulator" => "Android Emulator Preview",
        "emulator-sdk" => "Android Emulator SDK",
        "system-image" => t("Android 17 系统镜像", "Android 17 system image"),
        "platform-tools" => "Platform Tools (ADB)",
        _ => &i.name,
    }
}

#[component]
fn Storage(usage: Usage) -> Element {
    let d = desk();
    let t = d.0.read().tr();
    let u = usage;
    let parts = [
        ("blue", t("实例", "Instances"), u.instances_bytes),
        ("ink", t("组件", "Components"), u.components_bytes),
        (
            "cyan",
            t("缓存与日志", "Cache & logs"),
            u.cache_bytes + u.logs_bytes,
        ),
        ("rule", t("其他", "Other"), u.other_bytes),
    ];
    rsx! {
        section { class: "storage",
            div { class: "area-heading",
                h2 { {t("工作区占用", "Storage used")} }
                strong { "{size(u.total_bytes)}" }
            }
            div { class: "usage-bar",
                for (color, _, value) in parts {
                    i { style: "background:var(--{color});flex:{value}" }
                }
            }
            div { class: "legend",
                for (color, label, value) in parts {
                    div {
                        i { style: "background:var(--{color})" }
                        span { "{label}" }
                        b { "{size(value)}" }
                    }
                }
            }
            if let Some(free) = u.free_bytes {
                p { class: "hint",
                    {t("磁盘可用空间", "Free space")}
                    "　{size(free)}"
                }
            }
            if u.unreadable + u.skipped_links > 0 {
                p { class: "hint",
                    {
                        t("已跳过链接或不可读取的项目", "Unreadable items or links skipped")
                    }
                    "  {u.unreadable+u.skipped_links}"
                }
            }
        }
    }
}

#[component]
pub fn PreferencesPage() -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let p = &s.prefs;
    let folder = s.manager.as_ref().map(|m| m.root.clone());
    let busy = s.pending.is_some() || s.connecting;
    rsx! {
        main { class: "inner",
            Heading {
                title: t("偏好设置", "Preferences"),
                span { class: "mono", "MODAVD   /   macOS" }
            }
            div { class: "preferences",
                div {
                    div { class: "area-heading",
                        h2 { {t("工作区", "Workspace")} }
                    }
                    div { class: "workspace",
                        if let Some(root) = folder {
                            p { class: "folder-path", "{root.display()}" }
                            button {
                                class: "link",
                                onclick: move |_| d.reveal(root.clone()),
                                {t("在 Finder 中打开", "Open in Finder")}
                                Icon { name: "arrow-up" }
                            }
                        } else {
                            h3 { {t("演示模式", "Demo mode")} }
                            p {
                                {
                                    t(
                                        "当前实例仅用于体验界面。选择已有的 ModAVD 目录以管理本地实例。",
                                        "Choose an existing ModAVD folder to manage real instances. These samples are temporary.",
                                    )
                                }
                            }
                        }
                        p { class: "hint",
                            {
                                t(
                                    "仅选择可信的工作区。开机时会运行目录中的模拟器和工具。",
                                    "Use a trusted folder. Manager runs the emulator and tools inside it.",
                                )
                            }
                        }
                        div { class: "workspace-actions",
                            button {
                                class: "btn primary",
                                disabled: busy,
                                onclick: move |_| d.choose(),
                                Icon { name: "folder" }
                                if s.demo() {
                                    {t("连接工作区", "Connect workspace")}
                                } else {
                                    {t("切换工作区", "Switch workspace")}
                                }
                            }
                            if !s.demo() {
                                button {
                                    class: "text-btn",
                                    disabled: busy,
                                    onclick: move |_| d.mount(None, demo::inventory(), String::new()),
                                    {t("断开连接", "Disconnect")}
                                }
                            }
                        }
                        if !s.demo() {
                            p { class: "hint",
                                {
                                    t(
                                        "切换或断开工作区不会关闭正在运行的实例。",
                                        "Switching or disconnecting leaves running instances on.",
                                    )
                                }
                            }
                        }
                    }
                    div { class: "shortcuts",
                        for (label, key) in [
                            (t("选择工作区", "Open workspace"), "⌘ O"),
                            (t("新建实例", "New instance"), "⌘ N"),
                            (t("刷新", "Refresh"), "⌘ R"),
                            (t("切换页面", "Switch view"), "⌘ 1 – 3"),
                            (t("切换实例", "Switch instance"), "←  →"),
                        ]
                        {
                            div {
                                span { "{label}" }
                                kbd { "{key}" }
                            }
                        }
                    }
                }
                div {
                    div { class: "area-heading",
                        h2 { {t("界面", "Interface")} }
                    }
                    div { class: "setting",
                        strong { {t("显示语言", "Language")} }
                        div { class: "segmented",
                            button {
                                aria_pressed: !p.english,
                                onclick: move |_| d.settings(|p| p.english = false),
                                "简体中文"
                            }
                            button {
                                aria_pressed: p.english,
                                onclick: move |_| d.settings(|p| p.english = true),
                                "English"
                            }
                        }
                    }
                    div { class: "setting",
                        strong { {t("外观", "Appearance")} }
                        div { class: "segmented",
                            button {
                                aria_pressed: !p.dark,
                                onclick: move |_| d.settings(|p| p.dark = false),
                                {t("浅色", "Light")}
                            }
                            button {
                                aria_pressed: p.dark,
                                onclick: move |_| d.settings(|p| p.dark = true),
                                {t("深色", "Dark")}
                            }
                        }
                    }
                    div { class: "setting",
                        strong { {t("减少动态效果", "Reduce motion")} }
                        button {
                            class: "toggle",
                            role: "switch",
                            aria_checked: p.reduce_motion,
                            aria_label: t("减少动态效果", "Reduce motion"),
                            onclick: move |_| d.settings(|p| p.reduce_motion = !p.reduce_motion),
                            i {}
                        }
                    }
                    div { class: "setting",
                        strong { {t("自动刷新实例状态", "Auto-refresh instances")} }
                        button {
                            class: "toggle",
                            role: "switch",
                            aria_checked: !p.manual_refresh,
                            aria_label: t("自动刷新实例状态", "Auto-refresh instances"),
                            onclick: move |_| d.settings(|p| p.manual_refresh = !p.manual_refresh),
                            i {}
                        }
                    }
                    if s.has_display() {
                        div { class: "setting",
                            strong { {t("默认启动方式", "Start mode")} }
                            div { class: "segmented", role: "group", aria_label: t("默认启动方式", "Start mode"),
                                for mode in [StartMode::Windowed, StartMode::Headless] {
                                    button {
                                        aria_pressed: s.start_mode() == mode,
                                        title: mode.description(t),
                                        disabled: busy,
                                        onclick: move |_| d.settings(|p| p.start_mode = mode),
                                        {mode.label(t)}
                                    }
                                }
                            }
                        }
                    } else if !s.demo() {
                        p { class: "hint",
                            Icon { name: "info" }
                            {t("当前未检测到可用的窗口绑定，仍可无头运行和截图。","No verified window binding. Headless mode and screenshots remain available.")}
                        }
                    }
                    p { class: "hint",
                        Icon { name: "info" }
                        {
                            t(
                                "退出管理器后，已开机的实例和独立窗口仍可使用。",
                                "Devices and independent windows stay active when you quit Manager.",
                            )
                        }
                    }
                }
            }
        }
    }
}
