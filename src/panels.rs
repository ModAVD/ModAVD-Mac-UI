use crate::{
    Notice,
    controls::*,
    model::{Action, *},
    state::*,
};
use dioxus::prelude::*;

#[component]
pub fn Overlay(panel: Panel) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let busy = s.pending.is_some();
    let title = match &panel {
        Panel::Editor(None) => t("新建实例", "New instance"),
        Panel::Editor(Some(_)) => t("实例配置", "Configure instance"),
        Panel::Details(_) => t("实例详情", "Instance details"),
        Panel::Preview(_) => t("画面预览", "Screenshot"),
        Panel::Confirm(_, Action::Stop(_)) => t("关闭实例", "Shut down"),
        Panel::Confirm(_, Action::Install(_, _)) => t("安装 APK", "Install APK"),
        Panel::Confirm(_, _) => t("删除实例", "Delete instance"),
    };
    let wide = matches!(&panel, Panel::Preview(_));
    let compact = matches!(&panel, Panel::Confirm(_, _));
    rsx! {
        dialog {
            class: "sheet",
            class: if wide { "wide" },
            class: if compact { "compact" },
            id: "sheet",
            aria_labelledby: "sheet-title",
            onmounted: move |_| {
                // Native focus trapping, top layer, and focus restoration.
                let _ = document::eval(
                    "const sheet=document.getElementById('sheet'); if(sheet){sheet.addEventListener('cancel',e=>e.preventDefault());sheet.showModal()}",
                );
            },
            div { class: "sheet-head",
                div { class: "sheet-title",
                    h2 { id: "sheet-title", "{title}" }
                    if let Some(i) = panel.instance() {
                        span { class: "sheet-id", "{i.name}" }
                    }
                }
                button {
                    class: "square",
                    title: t("关闭  Esc", "Close  Esc"),
                    aria_label: t("关闭面板", "Close dialog"),
                    disabled: busy,
                    onclick: move |_| d.close(),
                    Icon { name: "close" }
                }
            }
            match panel {
                Panel::Editor(original) => rsx! {
                    Editor { original }
                },
                Panel::Details(instance) => rsx! {
                    Details { instance }
                },
                Panel::Preview(instance) => rsx! {
                    Preview { instance }
                },
                Panel::Confirm(instance, action) => rsx! {
                    Confirm { instance, action }
                },
            }
            Notice {}
        }
    }
}

#[component]
fn Pick(
    label: &'static str,
    value: u32,
    options: Vec<(u32, String)>,
    onchange: EventHandler<u32>,
) -> Element {
    rsx! {
        label { class: "field",
            span { "{label}" }
            div { class: "select-box",
                select {
                    value: "{value}",
                    onchange: move |e| {
                        if let Ok(n) = e.value().parse::<u32>() {
                            onchange.call(n);
                        }
                    },
                    for (number, text) in options {
                        option { value: "{number}", selected: number == value, "{text}" }
                    }
                }
                Icon { name: "down" }
            }
        }
    }
}

fn choices(values: &[u32], selected: u32, format: impl Fn(u32) -> String) -> Vec<(u32, String)> {
    let mut all = values.to_vec();
    if !all.contains(&selected) {
        all.push(selected);
        all.sort_unstable();
    }
    all.into_iter().map(|n| (n, format(n))).collect()
}

#[component]
fn Editor(original: Option<Instance>) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let editing = original.is_some();
    let busy = s.pending.is_some();
    let engine = original
        .as_ref()
        .map(|i| i.engine_caps.clone())
        .or_else(|| s.inventory.engine().cloned())
        .unwrap_or_default();
    let initial = Form {
        title: original
            .as_ref()
            .map(|i| i.label().to_owned())
            .unwrap_or_default(),
        profile: original
            .as_ref()
            .map(|i| i.config.clone())
            .unwrap_or_else(|| engine.defaults()),
        storage: 0,
    };
    let mut draft = use_signal(|| initial.clone());
    let curr = draft.read();
    let p = &curr.profile;
    let id = original.as_ref().map(|i| i.index);
    let ready = s.unlocked() && (editing || s.new_enabled()) && curr.valid() && *curr != initial;
    let cpu = choices(&engine.cpu_choices, p.cpu, |n| {
        format!("{n} {}", t("核", "cores"))
    });
    let memory = choices(&engine.memory_choices, p.memory_mb, |n| {
        format!("{} GB", gb(n))
    });
    let fps = choices(&engine.fps_choices, p.fps, |n| format!("{n} FPS"));
    let dpi = choices(&[0, 160, 240, 280, 320, 400, 480], p.dpi_setting, |n| {
        if n == 0 {
            t("自动", "Auto").into()
        } else {
            format!("{n} DPI")
        }
    });
    let resolution = if p.orientation == "portrait" {
        vec![(1080, "1080 × 1920".into()), (720, "720 × 1280".into())]
    } else {
        vec![(1080, "1920 × 1080".into()), (720, "1280 × 720".into())]
    };
    let orientation = vec![
        (0, t("横屏", "Landscape").into()),
        (1, t("竖屏", "Portrait").into()),
    ];
    let storage = choices(&[0, 16, 32, 64, 128, 256, 512], 0, |n| {
        if n == 0 {
            t("自动扩盘", "Auto").into()
        } else {
            format!("{n} GB")
        }
    });
    let hint = if s.demo() {
        t(
            "演示模式下只修改样例，不写入工作区。",
            "Demo only. No workspace files will be changed.",
        )
    } else if !editing {
        t(
            "首次启动会初始化 Android，完成后自动关机。",
            "Android will initialize once and shut down after setup.",
        )
    } else if original.as_ref().is_some_and(|i| i.running) {
        t(
            "新配置会在下次开机时生效。",
            "Changes take effect on the next boot.",
        )
    } else {
        t(
            "配置将应用到这台实例。",
            "Changes apply to this instance only.",
        )
    };
    rsx! {
        form {
            class: "sheet-form",
            onsubmit: move |ev| {
                ev.prevent_default();
                if ready {
                    let data = draft.peek().clone();
                    let action = match id {
                        Some(i) => Action::Edit(i, data),
                        None => Action::Create(data),
                    };
                    d.run(action);
                }
            },
            fieldset { class: "sheet-body fields", disabled: busy,
                label { class: "field full",
                    span { {t("实例名称", "Instance name")} }
                    input {
                        r#type: "text",
                        autocomplete: "off",
                        placeholder: t("输入实例名称", "Enter a name"),
                        required: true,
                        value: "{curr.title}",
                        autofocus: true,
                        oninput: move |e| draft.write().title = e.value(),
                    }
                }
                Pick {
                    label: t("处理器", "CPU"),
                    value: p.cpu,
                    options: cpu,
                    onchange: move |n| draft.write().profile.cpu = n,
                }
                Pick {
                    label: t("内存", "Memory"),
                    value: p.memory_mb,
                    options: memory,
                    onchange: move |n| draft.write().profile.memory_mb = n,
                }
                Pick {
                    label: t("分辨率", "Resolution"),
                    value: p.resolution,
                    options: resolution,
                    onchange: move |n| draft.write().profile.resolution = n,
                }
                Pick {
                    label: t("帧率", "Frame rate"),
                    value: p.fps,
                    options: fps,
                    onchange: move |n| draft.write().profile.fps = n,
                }
                Pick {
                    label: t("屏幕方向", "Orientation"),
                    value: u32::from(p.orientation == "portrait"),
                    options: orientation,
                    onchange: move |n| {
                        draft.write().profile.orientation = if n == 1 { "portrait" } else { "landscape" }
                            .into();
                    },
                }
                Pick {
                    label: t("屏幕密度", "Density"),
                    value: p.dpi_setting,
                    options: dpi,
                    onchange: move |n| draft.write().profile.dpi_setting = n,
                }
                if !editing {
                    Pick {
                        label: t("数据盘", "Storage"),
                        value: curr.storage,
                        options: storage,
                        onchange: move |n| draft.write().storage = n,
                    }
                    div { class: "field",
                        span { {t("引擎", "Engine")} }
                        div { class: "fixed-value", "Next  ·  Android 17" }
                    }
                }
                p { class: "hint full",
                    Icon { name: "info" }
                    "{hint}"
                }
                if s.has_display() && p.orientation == "portrait" {
                    p { class: "hint full",
                        Icon { name: "view" }
                        {t("独立窗口可能横向显示竖屏内容。需要正向显示时请选择横屏。",
                           "Portrait content may appear sideways in the independent window. Use landscape to keep it upright.")}
                    }
                }
                if let Some(job) = &s.pending {
                    Progress { action: job.clone() }
                }
            }
            div { class: "sheet-actions",
                button {
                    class: "text-btn",
                    r#type: "button",
                    disabled: busy,
                    onclick: move |_| d.close(),
                    {t("取消", "Cancel")}
                }
                button {
                    class: "btn primary",
                    r#type: "submit",
                    disabled: !ready,
                    if busy {
                        i { class: "spinner" }
                    } else if editing {
                        Icon { name: "check" }
                    } else {
                        Icon { name: "plus" }
                    }
                    if editing {
                        {t("保存配置", "Save changes")}
                    } else {
                        {t("创建实例", "Create instance")}
                    }
                }
            }
        }
    }
}

#[component]
fn Progress(action: Action) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let mut matches = s
        .inventory
        .instances
        .iter()
        .filter(|i| i.phase() == Phase::Creating && action.id().is_none_or(|id| id == i.index));
    let percent = matches
        .next()
        .map(|i| i.creation_progress.min(100))
        .filter(|_| matches.next().is_none());
    rsx! {
        div { class: "progress full", role: "status",
            span {
                i { class: "spinner" }
                {action.pending(t)}
            }
            if let Some(n) = percent {
                b { "{n}%" }
                progress { max: "100", value: "{n}" }
            }
        }
    }
}

#[component]
fn Confirm(instance: Instance, action: Action) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let busy = s.pending.is_some();
    let mut confirmation = use_signal(String::new);
    let destructive = matches!(&action, Action::Delete(_));
    let (label, body) = match &action {
        Action::Stop(_) => (
            t("确认关机", "Shut down"),
            t(
                "请先保存应用内的进度。管理器会同步数据，再关闭 Android。",
                "Save your work first. Manager will sync data before stopping Android.",
            ),
        ),
        Action::Install(_, _) => (
            t("确认安装", "Install"),
            t(
                "仅安装来源可信的 APK。同包名的已有应用可能被更新。",
                "Install only trusted APKs. An existing app may be updated.",
            ),
        ),
        _ => (
            t("永久删除", "Delete permanently"),
            t(
                "该实例的应用、存档和登录数据都将永久删除。输入下方实例标识以确认。",
                "Apps, saves and accounts on this instance will be permanently deleted. Type the ID below to confirm.",
            ),
        ),
    };
    let allowed = !destructive || *confirmation.read() == instance.name;
    rsx! {
        div { class: "sheet-body confirmation",
            h3 { "{instance.label()}" }
            if s.demo() {
                p { class: "demo-label",
                    {t("演示模式 · 仅影响样例", "Demo mode · Sample data only")}
                }
            }
            p { "{body}" }
            if destructive {
                label { class: "field",
                    span { "{instance.name}" }
                    input {
                        disabled: busy,
                        autocomplete: "off",
                        spellcheck: "false",
                        value: "{confirmation}",
                        oninput: move |e| confirmation.set(e.value()),
                    }
                }
            }
            if let Action::Install(_, path) = &action {
                code { {path.display().to_string()} }
            }
        }
        div { class: "sheet-actions",
            if busy && action.observes_boot() && !s.demo() {
                button {
                    class: "text-btn",
                    onclick: move |_| d.cancel_wait(),
                    title: t("停止等待，已发出的操作由管理器继续处理", "Stop waiting. Manager finishes dispatched work."),
                    {t("取消等待", "Stop waiting")}
                }
            } else {
                button {
                    class: "text-btn",
                    disabled: busy,
                    onclick: move |_| d.close(),
                    {t("取消", "Cancel")}
                }
            }
            button {
                class: if destructive { "btn danger" } else { "btn primary" },
                disabled: !s.unlocked() || !allowed,
                onclick: move |_| d.run(action.clone()),
                if busy {
                    i { class: "spinner" }
                    {action.pending(t)}
                } else {
                    "{label}"
                }
            }
        }
    }
}

#[component]
fn Details(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let i = s
        .inventory
        .get(instance.index)
        .cloned()
        .unwrap_or_else(|| instance.clone());
    let exists = s.inventory.get(instance.index).is_some() && s.unlocked();
    let id = i.index;
    let camera = i.clone();
    let deletion = i.clone();
    let install = i.clone();
    let edit = i.clone();
    let address = i.adb_address.clone();
    let started = i
        .started_at
        .get(..19)
        .unwrap_or(&i.started_at)
        .replace('T', " ");
    let available = exists && !s.demo() && i.phase() == Phase::Online && i.supported();
    let p = &i.config;
    let dpi = p.density_label(t);
    let orientation = p.orientation_label(t);
    let storage = p.storage_label(t);
    rsx! {
        div { class: "sheet-body detail",
            div { class: "detail-title",
                h3 { "{i.label()}" }
                Status { phase: i.phase() }
            }
            if !i.creation_error.is_empty() {
                p { class: "issue", "{i.creation_error}" }
            }
            dl { class: "pairs",
                div {
                    dt { {t("实例标识", "Device ID")} }
                    dd {
                        "{i.name}  ·  {i.engine_label()}"
                        if i.supported() {
                            "  ·  {i.mode_label(s.start_mode(),t)}"
                        }
                    }
                }
                div {
                    dt { {t("显示", "Display")} }
                    dd { "{orientation}  ·  {p.resolution}p  ·  {p.fps} FPS  ·  {dpi}" }
                }
                div {
                    dt { {t("资源", "Resources")} }
                    dd { "{p.cpu} CPU  ·  {gb(p.memory_mb)} GB" }
                }
                div {
                    dt { {t("数据盘", "Storage")} }
                    dd { "{storage}" }
                }
                if i.pid > 0 {
                    div {
                        dt { {t("启动时间", "Started")} }
                        dd { title: "{i.started_at}", "{started}  ·  PID {i.pid}" }
                    }
                }
                if !s.demo() {
                    div {
                        dt { {t("设备序列号", "Serial")} }
                        dd { "{i.serial}" }
                    }
                    div {
                        dt { {t("ADB 地址", "ADB address")} }
                        dd { "{i.adb_address}" }
                        if !address.is_empty() {
                            button {
                                class: "square",
                                title: t("复制地址", "Copy address"),
                                aria_label: t("复制地址", "Copy address"),
                                onclick: move |_| d.copy(address.clone()),
                                Icon { name: "copy" }
                            }
                        }
                    }
                    div {
                        dt { {t("私有端口 / 脚本端口", "Private / script port")} }
                        dd { "{s.inventory.adb_server_port} / {s.inventory.script_adb_server_port}" }
                    }
                }
            }
            if available {
                div { class: "detail-actions", key: "{i.index}/{i.started_at}/{i.serial}",
                    button {
                        class: "btn secondary",
                        onclick: move |_| d.show(Panel::Preview(camera.clone())),
                        Icon { name: "view" }
                        {t("查看画面", "Screenshot")}
                    }
                    button {
                        class: "btn secondary",
                        onclick: move |_| d.pick_apk(install.clone()),
                        Icon { name: "install" }
                        {t("安装 APK", "Install APK")}
                    }
                }
                MaaExport { instance: i.clone() }
            } else if s.demo() {
                p { class: "hint",
                    Icon { name: "info" }
                    {
                        t(
                            "连接工作区后，可以查看运行画面和安装 APK。",
                            "Connect a workspace for screenshots and APK installation.",
                        )
                    }
                }
            } else if !i.supported() {
                p { class: "hint",
                    Icon { name: "info" }
                    {
                        t(
                            "此引擎在当前 Mac 上仅可查看。",
                            "This engine is read-only on this Mac.",
                        )
                    }
                }
            } else if i.phase() == Phase::Offline {
                p { class: "hint",
                    Icon { name: "info" }
                    {
                        t(
                            "开机后可查看画面和安装 APK。",
                            "Start Android to take screenshots and install APKs.",
                        )
                    }
                }
            }
        }
        div { class: "sheet-actions",
            if exists && i.can_delete() {
                button {
                    class: "danger-link",
                    onclick: move |_| d.show(Panel::Confirm(deletion.clone(), Action::Delete(id))),
                    Icon { name: "trash" }
                    {t("删除实例", "Delete instance")}
                }
            }
            if exists && i.can_edit() {
                button {
                    class: "btn primary",
                    onclick: move |_| d.show(Panel::Editor(Some(edit.clone()))),
                    Icon { name: "tune" }
                    {t("实例配置", "Configure")}
                }
            } else {
                button { class: "btn primary", onclick: move |_| d.close(), {t("关闭", "Close")} }
            }
        }
    }
}

#[component]
fn Preview(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let target = instance.clone();
    let mut shot = use_resource(move || {
        let m = d.0.peek().manager.clone();
        let i = target.clone();
        async move {
            let manager =
                m.ok_or_else(|| t("请先连接工作区。", "Connect a workspace first.").to_owned())?;
            manager.screenshot(&i, t).await
        }
    });
    let pending = shot.state()() == UseResourceState::Pending;
    rsx! {
        div { class: "sheet-body preview",
            match &*shot.read() {
                Some(Ok(data)) => rsx! {
                    img { src: "{data}", alt: "{instance.label()}" }
                },
                Some(Err(err)) => rsx! {
                    p { "{err}" }
                },
                None => rsx! {
                    i { class: "spinner" }
                },
            }
        }
        div { class: "sheet-actions",
            span { class: "hint", {t("按需截图 · 只读", "Single frame · Read only")} }
            button {
                class: "text-btn",
                onclick: move |_| d.show(Panel::Details(instance.clone())),
                {t("返回详情", "Details")}
            }
            button {
                class: "btn primary",
                disabled: pending,
                onclick: move |_| shot.restart(),
                Icon { name: "refresh" }
                {t("刷新画面", "Refresh")}
            }
        }
    }
}

#[component]
fn MaaExport(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let Some(manager) = s.manager.clone() else {
        return rsx! {};
    };
    let mut busy = use_signal(|| false);
    let mut result = use_signal(|| None::<Result<std::path::PathBuf, String>>);
    let id = instance.index;
    let serial = instance.serial.clone();
    let disabled = busy() || !s.available(id);
    rsx! {
        section { class: "maa-export",
            div { class: "detail-title",
                strong { "maa-cli · MaaEnd · M9A" }
                button { class: "link", disabled,
                    onclick: move |_| {
                        let before = instance.clone();
                        let manager = manager.clone();
                        busy.set(true);
                        spawn(async move {
                            let folder = rfd::AsyncFileDialog::new()
                                .set_title(t("选择私有目录来保存 Maa 连接", "Choose a private folder for the Maa connection"))
                                .pick_folder().await;
                            if let Some(folder) = folder {
                                let valid = {
                                    let latest = d.0.peek();
                                    latest.available(id) && latest.inventory.get(id)==Some(&before)
                                        && latest.manager.as_ref().is_some_and(|m| m.root==manager.root)
                                };
                                let update = if valid {
                                    manager.export_maa(&before,folder.path(),t).await
                                } else {
                                    Err(t("实例已变化，请刷新后重试。","Instance changed. Refresh and try again.").to_owned())
                                };
                                result.set(Some(update));
                            }
                            busy.set(false);
                        });
                    },
                    if busy() { {t("正在核对…", "Checking…")} }
                    else { {t("导出连接", "Export connection")} }
                }
            }
            p { {t("仅为当前实例生成连接文件。只交给可信工具，ADB 可控制此实例。", "Creates connection files for this instance. Share only with trusted tools as ADB can control Android.")} }
            if let Some(status) = result() {
                match status {
                    Err(message) => rsx!{ p { class: "issue", role: "alert", "{message}" } },
                    Ok(path) => {
                        let adb = path.join("adb").to_string_lossy().into_owned();
                        rsx! {
                            p { class: "folder-path", role: "status", "{adb}" }
                            div { class: "maa-links",
                                button { class: "link", onclick:move |_| d.reveal(path.clone()), {t("打开目录","Open folder")} }
                                button { class: "link", onclick:move |_| d.copy(adb.clone()), {t("复制 ADB 路径","Copy ADB path")} }
                                button { class: "link", onclick:move |_| d.copy(serial.clone()), {t("复制序列号","Copy serial")} }
                            }
                        }
                    },
                }
            }
        }
    }
}
