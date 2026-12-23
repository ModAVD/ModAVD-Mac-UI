//! AppKit owns command-key dispatch, including when focus is inside WebKit.
use crate::{
    model::Translate,
    state::{Desk, Page},
};
use dioxus::prelude::*;
use dioxus_desktop::muda::{
    Menu, MenuItem, PredefinedMenuItem as System, Submenu,
    accelerator::{Accelerator, CMD_OR_CTRL, Code as Shortcut},
};

fn item(id: &str, title: &str, key: Shortcut) -> MenuItem {
    MenuItem::with_id(
        id,
        title,
        true,
        Some(Accelerator::new(Some(CMD_OR_CTRL), key)),
    )
}

fn build(t: Translate) -> Menu {
    let app = Submenu::with_items(
        "ModAVD",
        true,
        &[
            &System::about(Some(t("关于 ModAVD", "About ModAVD")), None),
            &System::separator(),
            &item("settings", t("偏好设置…", "Settings…"), Shortcut::Comma),
            &System::separator(),
            &System::services(Some(t("服务", "Services"))),
            &System::separator(),
            &System::hide(Some(t("隐藏 ModAVD", "Hide ModAVD"))),
            &System::hide_others(Some(t("隐藏其他", "Hide Others"))),
            &System::show_all(Some(t("全部显示", "Show All"))),
            &System::separator(),
            &System::quit(Some(t("退出 ModAVD", "Quit ModAVD"))),
        ],
    )
    .expect("App menu");
    let file = Submenu::with_items(
        t("文件", "File"),
        true,
        &[
            &item("new", t("新建实例…", "New Instance…"), Shortcut::KeyN),
            &item("open", t("选择工作区…", "Open Workspace…"), Shortcut::KeyO),
            &System::separator(),
            &System::close_window(Some(t("关闭窗口", "Close Window"))),
        ],
    )
    .expect("File menu");
    let edit = Submenu::with_items(
        t("编辑", "Edit"),
        true,
        &[
            &System::undo(Some(t("撤销", "Undo"))),
            &System::redo(Some(t("重做", "Redo"))),
            &System::separator(),
            &System::cut(Some(t("剪切", "Cut"))),
            &System::copy(Some(t("复制", "Copy"))),
            &System::paste(Some(t("粘贴", "Paste"))),
            &System::select_all(Some(t("全选", "Select All"))),
        ],
    )
    .expect("Edit menu");
    let view = Submenu::with_items(
        t("显示", "View"),
        true,
        &[
            &item("home", t("启动台", "Launchpad"), Shortcut::Digit1),
            &item("instances", t("实例管理", "Instances"), Shortcut::Digit2),
            &item(
                "environment",
                t("运行环境", "Environment"),
                Shortcut::Digit3,
            ),
            &System::separator(),
            &item("refresh", t("刷新状态", "Refresh Status"), Shortcut::KeyR),
            &System::separator(),
            &System::fullscreen(Some(t("切换全屏", "Toggle Full Screen"))),
        ],
    )
    .expect("View menu");
    let window = Submenu::with_items(
        t("窗口", "Window"),
        true,
        &[
            &System::minimize(Some(t("最小化", "Minimize"))),
            &System::maximize(Some(t("缩放", "Zoom"))),
            &System::separator(),
            &System::bring_all_to_front(Some(t("前置全部窗口", "Bring All to Front"))),
        ],
    )
    .expect("Window menu");
    let menu = Menu::with_items(&[&app, &file, &edit, &view, &window]).expect("Menu bar");
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    menu
}

pub fn use_menu(d: Desk) {
    let english = use_memo(move || d.0.read().prefs.english);
    let mut installed = use_signal(|| None::<Menu>);
    use_effect(move || {
        english();
        installed.set(Some(build(d.0.peek().tr())));
    });
    let availability = use_memo(move || {
        let s = d.0.read();
        (
            s.panel.is_none() && !s.connecting,
            s.new_enabled(),
            s.pending.is_none(),
            !s.demo() && !s.loading,
        )
    });
    use_effect(move || {
        let (free, create, open, refresh) = availability();
        if let Some(menu) = installed.read().as_ref() {
            for group in menu.items() {
                let Some(submenu) = group.as_submenu() else {
                    continue;
                };
                for entry in submenu.items() {
                    if let Some(i) = entry.as_menuitem() {
                        i.set_enabled(
                            free && match i.id().0.as_str() {
                                "new" => create,
                                "open" => open,
                                "refresh" => refresh,
                                _ => true,
                            },
                        );
                    }
                }
            }
        }
    });
    dioxus_desktop::use_muda_event_handler(move |event| {
        if d.0.peek().panel.is_some() || d.0.peek().connecting {
            return;
        }
        match event.id().0.as_str() {
            "home" => d.goto(Page::Home),
            "instances" => d.goto(Page::Instances),
            "environment" => d.goto(Page::Environment),
            "settings" => d.goto(Page::Preferences),
            "new" => d.create(),
            "open" => d.choose(),
            "refresh" => d.refresh(true),
            _ => {}
        }
    });
}
