use crate::{
    controls::Icon,
    games::{self, Game, Shortcut, Source},
    model::{Action, *},
    state::*,
};
use dioxus::prelude::*;
use std::path::PathBuf;

#[component]
pub fn GameBar(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let id = instance.index;
    let disabled = !s.available(id) || !instance.can_edit();
    let saved: Vec<_> = s
        .games()
        .filter(|g| g.shortcut.index == id)
        .cloned()
        .collect();
    rsx! {
        section { class: "game-bar",
            div { class: "game-heading",
                h2 { {t("游戏", "Games")} }
                button { class: "link", disabled,
                    onclick: move |_| d.show(Panel::Games(instance.clone())),
                    {t("PlayCover 迁移检查与快捷方式", "PlayCover check and shortcuts")}
                }
            }
            for item in saved {
                {
                    let game = item.shortcut.clone();
                    let needs_window = game.mode == StartMode::Windowed && !s.has_display();
                    let label = game.label(t).to_owned();
                    rsx! {
                        div { class: "game-entry", key: "{game.target}",
                            button { class: "game-play", title: "{game.target}", disabled: disabled || needs_window,
                                onclick: move |_| d.run(Action::Game(game.clone(), None)),
                                Icon { name: "play" }
                                strong { "{label}" }
                                span {
                                    if needs_window { {t("窗口不可用", "Window unavailable")} }
                                    else { {item.shortcut.mode.label(t)} }
                                }
                            }
                            button { class: "square",
                                disabled: !s.unlocked(),
                                title: t("移除快捷方式，保留游戏", "Remove shortcut and keep the game"),
                                aria_label: format!("{} {}", t("移除快捷方式", "Remove shortcut"), label),
                                onclick: move |_| d.forget(&item),
                                Icon { name: "close" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Games(instance: Instance) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let id = instance.index;
    let mut manual = use_signal(|| false);
    let mut mode = use_signal(|| s.start_mode());
    let mut target = use_signal(String::new);
    let busy = s.pending.is_some();
    let enabled = s.available(id) && s.inventory.get(id).is_some_and(Instance::can_edit);
    let shortcut = Shortcut {
        index: id,
        target: target().trim().to_owned(),
        mode: mode(),
    };
    let missing = s
        .games()
        .any(|g| s.inventory.get(g.shortcut.index).is_none());
    rsx! {
        div { class: "sheet-body game-sheet",
            div { class: "segmented", role: "group", aria_label: t("游戏来源", "Game source"),
                button { disabled: busy, aria_pressed: !manual(), onclick: move |_| manual.set(false),
                    "PlayCover"
                }
                button { disabled: busy, aria_pressed: manual(), onclick: move |_| manual.set(true),
                    {t("已安装的安卓游戏", "Installed Android game")}
                }
            }
            if missing {
                p { class: "issue", {t("原实例已不存在，请重新选择实例并添加游戏。", "Original instance missing. Select an instance and add the game again.")} }
            }
            if manual() {
                label { class: "game-target",
                    {t("包名或包名/Activity", "Package or package/Activity")}
                    input { r#type: "text", placeholder: "com.example.game", spellcheck: "false",
                        value: "{target}", disabled: busy, oninput: move |event| target.set(event.value())
                    }
                }
                if !target().is_empty() && !shortcut.valid() {
                    p { class: "issue", {t("请检查包名和 Activity，例如 com.example.game/.Main", "Check the package and Activity, e.g. com.example.game/.Main")} }
                }
                p { class: "hint", {t("在本实例启动已安装的游戏，成功后添加快捷方式。", "Launch an installed game on this instance and save its shortcut on success.")} }
            } else {
                PlayCover { id, mode: mode(), enabled }
            }
            if !busy {
                div { class: "game-heading",
                    strong { {t("启动方式", "Start mode")} }
                    div { class: "segmented", role: "group", aria_label: t("启动方式", "Start mode"),
                        for option in [StartMode::Windowed, StartMode::Headless] {
                            button { disabled: option == StartMode::Windowed && !s.has_display(),
                                aria_pressed: mode() == option,
                                onclick: move |_| mode.set(option),
                                {option.label(t)}
                            }
                        }
                    }
                }
                if s.temporary() {
                    p { class: "hint", {t("临时工作区启动参数已启用，快捷方式仅本次有效。", "Explicit workspace launch. Shortcuts last for this session.")} }
                }
            }
        }
        div { class: "sheet-actions",
            if let Some(action) = &s.pending {
                span { class: "hint", role: "status", i { class: "spinner" }
                    {s.progress.map_or_else(|| action.pending(t).to_owned(), |p| p.label(t))}
                }
                button { class: "text-btn", onclick: move |_| d.cancel_wait(),
                    {t("取消等待", "Stop waiting")}
                }
            } else {
                button { class: "text-btn", onclick: move |_| d.close(), {t("关闭", "Close")} }
                if manual() {
                    button { class: "btn primary", disabled: !enabled || !shortcut.valid(),
                        onclick: move |_| d.run(Action::Game(shortcut.clone(), None)),
                        {t("启动并添加", "Launch and add")}
                    }
                }
            }
        }
    }
}

#[component]
fn PlayCover(id: Id, mode: StartMode, enabled: bool) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let mut discovery = use_resource(move || async {
        tokio::task::spawn_blocking(|| {
            let home = std::env::var_os("HOME").map(PathBuf::from).ok_or(())?;
            games::discover(&home)
        })
        .await
        .unwrap_or(Err(()))
    });
    rsx! {
        match &*discovery.read() {
            Some(Ok(found)) if !found.is_empty() => rsx! {
                Selection { games: found.clone(), id, mode, enabled }
            },
            Some(result) => rsx! {
                p { class: "hint",
                    if result.is_err() {
                        {t("无法读取 PlayCover 应用目录，请检查访问权限。", "Check access to the PlayCover applications folder.")}
                    } else {
                        {t("未发现支持的国服客户端。当前可识别明日方舟、终末地和重返未来：1999。", "No supported CN client found. Supported games are Arknights, Endfield and Reverse: 1999.")}
                    }
                }
                button { class: "link", disabled: !enabled, onclick: move |_| discovery.restart(),
                    {t("重新检查", "Check again")}
                }
            },
            None => rsx! { p { role: "status", {t("正在核对已知游戏的应用标识…", "Checking known game identifiers…")} } },
        }
    }
}

// Consent belongs to one selection in this sheet only. Never restore it
// from preferences or let a late file picker authorize another title.
#[derive(Clone)]
struct Choice {
    game: Game,
    separate: Option<Source>,
}

impl Choice {
    fn new(game: Game) -> Self {
        Self {
            game,
            separate: None,
        }
    }

    fn action(&self, game: Game, index: Id, mode: StartMode) -> Option<Action> {
        if game != self.game {
            return None;
        }
        let source = self.separate.clone()?;
        let shortcut = Shortcut {
            index,
            mode,
            target: game.package().to_owned(),
        };
        Some(Action::Game(shortcut, Some(source)))
    }
}

#[component]
fn Selection(games: Vec<Game>, id: Id, mode: StartMode, enabled: bool) -> Element {
    let d = desk();
    let s = d.0.read();
    let t = s.tr();
    let mut choice = use_signal(|| Choice::new(games[0]));
    let mut choosing = use_signal(|| false);
    let Choice { game, separate } = choice();
    let name = game.name(t);
    let disabled = !enabled || choosing();
    rsx! {
        div { class: "game-options", role: "group", aria_label: t("PlayCover 中的游戏", "PlayCover games"),
            for entry in games {
                button { class: "game-choice", disabled, aria_pressed: entry == game,
                    onclick: move |_| {
                        choice.set(Choice::new(entry));
                    },
                    strong { {entry.name(t)} }
                    span { {t("国服", "CN")} }
                }
            }
        }
        div { class: "game-note",
            strong { {t("保留当前会话", "Keep current session")} }
            p { {game.handoff_status(t)} }
            p { {t("ModAVD 不会读取或改写原游戏的登录信息和本地存档。", "ModAVD leaves the original sign-in data and local saves untouched.")} }
        }
        label { class: "game-consent",
            input { r#type: "checkbox", checked: separate.is_some(), disabled,
                onchange: move |event| {
                    if choice.peek().game == game {
                        choice.write().separate = event.checked().then_some(Source::Official);
                    }
                }
            }
            {t("另装安卓版，接受需要重新登录", "Use the Android edition separately. Sign-in may be required.")}
        }
        if let Some(source) = &separate {
            p { class: "hint",
                {t("已有同包名游戏将直接打开。否则从官网或所选 APK 安装，可能下载数 GB。进度取决于原账号和区服，无法复制本地存档。", "Opens an existing installation or installs from the publisher or your APK. May download several GB. Use the original account and server. Local saves are not copied.")}
            }
            div { class: "game-file",
                div {
                    strong { "{name}" }
                    small { "{game.package()}" }
                    if let Source::Local(path) = source {
                        small { {path.file_name().unwrap_or_default().to_string_lossy().to_string()} }
                    } else {
                        small { "{game.publisher()}" }
                    }
                }
                if matches!(source, Source::Local(_)) {
                    button { class: "link", disabled, onclick: move |_| choice.write().separate = Some(Source::Official),
                        {t("改用官网", "Use publisher")}
                    }
                } else {
                    button { class: "link", disabled, onclick: move |_| {
                        choosing.set(true);
                        spawn(async move {
                            let file = rfd::AsyncFileDialog::new()
                                .set_title(t("选择可信的官方单包 APK", "Choose a trusted official single APK"))
                                .add_filter("Android APK", &["apk"]).pick_file().await;
                            if let Some(file) = file {
                                let mut current = choice.write();
                                if current.game == game && current.separate.is_some() {
                                    current.separate = Some(Source::Local(file.path().to_owned()));
                                }
                            }
                            choosing.set(false);
                        });
                    }, {t("选择本地 APK", "Choose local APK")} }
                }
            }
            if s.pending.is_none() {
                button { class: "btn primary", disabled,
                    onclick: move |_| {
                        if !choosing() && let Some(action) = choice.peek().action(game, id, mode) {
                            d.run(action);
                        }
                    },
                    {t("安装或打开安卓版", "Install or open Android edition")}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Launch;

    #[test]
    fn strict_session_mode_never_starts_an_android_install() {
        for game in Game::ALL {
            let mut choice = Choice::new(game);
            assert!(choice.action(game, 0, StartMode::Headless).is_none());
            choice.separate = Some(Source::Official);
            for other in Game::ALL {
                let action = choice.action(other, 0, StartMode::Headless);
                assert_eq!(action.is_some(), other == game);
                assert!(
                    Choice::new(other)
                        .action(other, 0, StartMode::Windowed)
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn game_check_has_no_default_install_button_in_either_language() {
        for english in [false, true] {
            let mut dom = VirtualDom::new_with_props(
                |english: bool| {
                    let store = use_signal(|| {
                        State::new(Launch {
                            prefs: Preferences {
                                english,
                                ..Default::default()
                            },
                            file: None,
                        })
                    });
                    use_context_provider(|| Desk(store));
                    rsx! { Selection { games: Game::ALL.to_vec(), id: 0, mode: StartMode::Windowed, enabled: true } }
                },
                english,
            );
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert!(html.contains(if english {
                "Keep current session"
            } else {
                "保留当前会话"
            }));
            assert!(
                !html.contains("安装或打开安卓版")
                    && !html.contains("Install or open Android edition")
            );
            assert!(!html.contains("ak.hypergryph.com"));
        }
    }
}
