use crate::{
    demo,
    model::*,
    preferences::{self, Launch},
    state::State,
};
use std::{fs, os::unix::fs::PermissionsExt};

fn form() -> Form {
    Form {
        title: "测试机".into(),
        profile: demo::inventory().engine().unwrap().defaults(),
        storage: 16,
    }
}

#[test]
fn demo_lifecycle_is_local_and_preserves_the_disk_choice() {
    let t = Preferences::default().tr();
    let mut list = demo::inventory();
    let make = Action::Create(form());
    assert!(list.permits(&make));
    let id = demo::apply(&mut list, &make, t).unwrap().selected.unwrap();
    assert_eq!(id, 4);
    let row = list.get(id).unwrap();
    assert_eq!(row.config.data_partition_gb, 16);
    assert_eq!(row.config.data_disk_mode, "manual");
    assert_eq!(row.power(), Some(Action::Start(id)));
    demo::apply(&mut list, &Action::Start(id), t).unwrap();
    assert_eq!(list.online(), 2);
    assert!(!list.permits(&Action::Delete(id)));
    let mut edit = Form {
        profile: list.get(id).unwrap().config.clone(),
        ..form()
    };
    edit.profile.fps = 90;
    let update = Action::Edit(id, edit);
    assert!(list.permits(&update));
    assert!(demo::apply(&mut list, &update, t).unwrap().next_boot);
    assert_eq!(list.get(id).unwrap().config.fps, 90);
    assert!(demo::apply(&mut list, &Action::Install(id, "sample.apk".into()), t).is_err());
    demo::apply(&mut list, &Action::Stop(id), t).unwrap();
    assert!(list.permits(&Action::Delete(id)));
    demo::apply(&mut list, &Action::Delete(id), t).unwrap();
    assert_eq!(list, demo::inventory());
    assert_eq!(list.current(Some(id)), list.get(1));
}

#[test]
fn slot_allocation_respects_reserved_and_full_inventory() {
    let mut list = demo::inventory();
    list.instances.clear();
    let action = Action::Create(form());
    let t = Preferences::default().tr();
    for expected in [0, 1, 2, 3, 4, 6, 7, 8, 9] {
        assert_eq!(list.free_slot(), Some(expected));
        assert_eq!(
            demo::apply(&mut list, &action, t).unwrap().selected,
            Some(expected)
        );
    }
    assert_eq!(list.free_slot(), None);
    assert!(!list.permits(&action));
    assert!(demo::apply(&mut list, &action, t).is_err());
    list.instances.remove(3);
    assert_eq!(list.free_slot(), Some(3));
}

#[test]
fn unknown_unsupported_or_inconsistent_instances_stay_read_only() {
    let original = demo::inventory().instances.remove(0);
    for change in [
        |i: &mut Instance| i.engine_caps.known = false,
        |i: &mut Instance| i.engine_caps.boot = false,
        |i: &mut Instance| i.engine = "classic".into(),
        |i: &mut Instance| i.status = "unexpected".into(),
        |i: &mut Instance| i.name = "mas_7".into(),
        |i: &mut Instance| i.busy = "updating".into(),
        |i: &mut Instance| i.running = true,
        |i: &mut Instance| {
            i.index = 5;
            i.name = "mas_5".into();
        },
    ] {
        let mut row = original.clone();
        change(&mut row);
        assert!(
            !row.can_edit() && !row.can_delete() && row.power().is_none(),
            "{row:?}"
        );
    }
}

#[test]
fn creation_and_shutdown_have_priority_over_cached_online_state() {
    let mut row = demo::inventory().instances.remove(1);
    row.busy = "stopping".into();
    assert_eq!(row.phase(), Phase::Stopping);
    assert_eq!(row.power(), None);
    row.status = "creating".into();
    assert_eq!(row.phase(), Phase::Creating);
    row.busy.clear();
    row.running = false;
    row.status = "create_failed".into();
    assert_eq!(row.phase(), Phase::Failed);
    assert_eq!(row.power(), Some(Action::Resume(2)));
    row.engine_caps.resume = false;
    assert_eq!(row.power(), None);
    row.status = "starting".into();
    assert_eq!(row.power(), Some(Action::Start(2)));
    row.busy = "starting".into();
    assert_eq!(row.power(), None);
}

#[test]
fn reject_blank_multiline_and_invalid_profiles() {
    for separator in [
        '\0', '\r', '\n', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}', '\u{2029}',
    ] {
        let bad = Form {
            title: format!("a{separator}b"),
            ..form()
        };
        assert!(!bad.valid());
    }
    assert!(
        !Form {
            title: "  ".into(),
            ..form()
        }
        .valid()
    );
    let mut draft = form();
    draft.profile.orientation = "portrait".into();
    assert!(draft.valid());
    draft.profile.resolution = 200;
    assert!(!draft.valid());
    draft.profile = Profile::default();
    assert!(!draft.valid());
}

#[test]
fn missing_components_and_in_flight_work_disable_new_instances() {
    let mut state = State::new(Launch {
        prefs: Preferences::default(),
        file: None,
    });
    assert!(state.demo());
    assert!(state.new_enabled());
    state.pending = Some(Action::Start(1));
    assert!(!state.new_enabled());
    assert_eq!(
        state.status_of(state.inventory.get(1).unwrap()),
        Phase::Starting
    );
    assert_eq!(
        state.status_of(state.inventory.get(2).unwrap()),
        Phase::Online
    );
    state.pending = None;
    state.check=Some(Ok(serde_json::from_str(
        r#"{"ready":false,"items":[],"engine_checks":[{"kind":"next","ready":false,"missing":["system-image"]}]}"#
    ).unwrap()));
    assert!(!state.new_enabled());
    state.check = Some(Ok(serde_json::from_str(
        r#"{"ready":true,"items":[],"engine_checks":[{"kind":"next","ready":true}]}"#,
    )
    .unwrap()));
    assert!(state.new_enabled());
    state.fault = Some("detached".into());
    assert!(!state.unlocked());
}

#[test]
fn preferences_are_private_and_replaced_atomically() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("settings/mac-ui.json");
    let mut prefs = Preferences {
        workspace: Some(temp.path().join("Another folder")),
        ..Default::default()
    };
    preferences::save(&file, &prefs).unwrap();
    prefs.dark = true;
    prefs.start_mode = StartMode::Windowed;
    prefs.selected = Some(0);
    preferences::save(&file, &prefs).unwrap();
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        serde_json::from_slice::<Preferences>(&fs::read(&file).unwrap()).unwrap(),
        prefs
    );
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn legacy_settings_migrate_without_losing_the_selected_device() {
    let old = r#"{"english":true,"selected":2,"dark":true,"manual_refresh":true}"#;
    let prefs: Preferences = serde_json::from_str(old).unwrap();
    assert_eq!(prefs.start_mode, StartMode::Windowed);
    assert_eq!(prefs.selected, Some(2));
    assert!(prefs.dark && prefs.english && prefs.manual_refresh);
}

#[test]
fn storage_units_and_fractional_memory() {
    assert_eq!(gb(1536), "1.5");
    assert_eq!(gb(0), "—");
    assert_eq!(gb(4100), "4");
    assert_eq!(gb(4088), "3.99");
    assert_eq!(size(5 << 30), "5.0 GB");
    assert_eq!(size(5 << 20), "5.0 MB");
    assert_eq!(size(4096), "4 KB");
    assert_eq!(size(0), "0 B");
}

#[test]
fn refresh_rate_tracks_real_jobs_and_user_preferences() {
    let mut state = State::new(Launch {
        prefs: Preferences::default(),
        file: None,
    });
    assert_eq!(state.refresh_seconds(), None);
    let temp = tempfile::tempdir().unwrap();
    state.manager = Some(crate::manager::Manager::new(temp.path().to_path_buf()));
    assert_eq!(state.refresh_seconds(), Some(6));
    state.inventory.instances[0].busy = "starting".into();
    assert_eq!(state.refresh_seconds(), Some(2));
    state.prefs.manual_refresh = true;
    assert_eq!(state.refresh_seconds(), None);
    state.pending = Some(Action::Start(1));
    assert_eq!(state.refresh_seconds(), Some(2));
    state.pending = None;
    assert_eq!(state.refresh_seconds(), None);
}

fn snapshot(configure: fn(&mut State)) -> String {
    use crate::state::Desk;
    use dioxus::prelude::*;
    let mut dom = VirtualDom::new_with_props(
        |f: fn(&mut State)| {
            let store = use_signal(|| {
                let mut state = State::new(Launch {
                    prefs: Preferences::default(),
                    file: None,
                });
                f(&mut state);
                state
            });
            let desk = use_context_provider(|| Desk(store));
            crate::render_workspace(desk)
        },
        configure,
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn home_escapes_untrusted_titles_and_labels_demo_data() {
    let html = snapshot(|s| s.inventory.instances[0].title = "<b>Document</b>".into());
    assert!(html.contains("演示模式"));
    assert!(html.contains("连接工作区"));
    assert!(!html.contains("<b>Document</b>"));
    assert!(html.contains("&#60;b&#62;Document") || html.contains("&lt;b&gt;Document"));
}

#[test]
fn routes_render_in_both_languages_without_a_manager() {
    use crate::state::{Page, Panel};
    let home = snapshot(|s| s.prefs.english = true);
    assert!(home.contains("Demo mode") && home.contains("Start instance"));
    let instances = snapshot(|s| s.page = Page::Instances);
    assert!(instances.contains("搜索名称或编号") && instances.contains("主力机"));
    let environment = snapshot(|s| {
        s.page = Page::Environment;
        s.prefs.english = true;
    });
    assert!(environment.contains("Sample data") && environment.contains("Preflight checks"));
    let settings = snapshot(|s| s.page = Page::Preferences);
    assert!(settings.contains("自动刷新实例状态"));
    let create = snapshot(|s| s.panel = Some(Panel::Editor(None)));
    assert!(create.contains("创建实例") && create.contains("屏幕密度"));
}

#[test]
fn details_do_not_offer_apk_or_delete_for_live_demo_data() {
    let html = snapshot(|s| {
        let online = s.inventory.get(2).unwrap().clone();
        s.panel = Some(crate::state::Panel::Details(online));
    });
    assert!(html.contains("实例详情"));
    assert!(!html.contains("删除实例"));
    assert!(!html.contains(">安装 APK<"));
    assert!(html.contains("连接工作区后"));
}

#[test]
fn list_and_inspector_keep_live_controls() {
    let html = snapshot(|s| {
        s.prefs.dark = true;
        s.prefs.selected = Some(2);
        s.inventory.instances[1].title = "<i>Test</i>".into();
    });
    assert!(html.contains("night motion minimal"));
    assert_eq!(html.matches("class=\"device\"").count(), 3);
    assert!(!html.contains("<i>Test</i>"));
    assert!(html.contains("120 FPS") && html.contains("shutdown"));
    assert!(html.contains("实例详情") && html.contains("配置"));
    let table = snapshot(|s| {
        s.prefs.english = true;
        s.page = crate::state::Page::Instances;
    });
    assert!(table.contains("Name or number") && table.contains("Configure"));
    let next = snapshot(|s| {
        s.pending = Some(Action::Start(1));
        s.inventory.instances[0].boot_progress = 761;
    });
    assert!(next.contains("76%") && next.contains("正在开机"));
}

#[test]
fn shared_empty_and_read_only_views_keep_recovery_actions() {
    let empty = snapshot(|s| {
        s.inventory.instances.clear();
    });
    assert!(empty.contains("重置演示") && empty.contains("新建实例"));
    let fault = snapshot(|s| {
        s.inventory.instances.clear();
        s.fault = Some("Unreadable".to_string());
    });
    assert!(fault.contains("选择工作区") && fault.contains("重试"));
    let view = snapshot(|s| {
        s.inventory.instances[0].engine = "other".into();
    });
    assert!(view.contains("仅查看") && view.contains("实例详情"));
    assert!(!view.contains("启动实例") && !view.contains("配置"));
}

#[test]
fn actual_window_state_overrides_defaults() {
    let mut i = demo::inventory().instances.remove(1);
    assert_eq!(i.mode(StartMode::Windowed), StartMode::Headless);
    i.window = true;
    assert_eq!(i.mode(StartMode::Headless), StartMode::Windowed);
    i.running = false;
    assert_eq!(i.mode(StartMode::Headless), StartMode::Headless);
    let live = snapshot(|s| {
        s.prefs.selected = Some(2);
        s.inventory.instances[1].window = true;
    });
    assert!(live.contains("窗口已连接") && !live.contains("无头模式"));
    let limited = snapshot(|s| {
        s.prefs.start_mode = StartMode::Windowed;
    });
    assert!(limited.contains("无头模式") && !limited.contains("窗口模式"));
    let supported = snapshot(|s| {
        let mut manager = crate::manager::Manager::new("workspace".into());
        manager.window_supported = true;
        s.manager = Some(manager);
        s.page = crate::state::Page::Preferences;
    });
    assert!(supported.contains("默认启动方式") && supported.contains("窗口模式"));
    let current = snapshot(|s| {
        s.manager = Some(crate::manager::Manager::new("workspace".into()));
        s.page = crate::state::Page::Preferences;
    });
    assert!(current.contains("显示语言") && !current.contains("默认启动方式"));
}

#[test]
fn launchpad_actions_reflect_capability_and_the_grant_not_visibility() {
    fn connected(s: &mut State) {
        let mut m = crate::manager::Manager::new("workspace".into());
        m.window_supported = true;
        s.manager = Some(m);
    }
    let offline = snapshot(connected);
    assert!(offline.contains("启动并开窗") && offline.contains("无头启动"));
    let attached = snapshot(|s| {
        connected(s);
        s.prefs.selected = Some(2);
        s.inventory.instances[1].window = true;
    });
    for button in [
        "窗口已连接",
        "唤起窗口",
        "关机",
        "显示",
        "隐藏",
        "分离",
        "Android 设置",
        "截图",
    ] {
        assert!(attached.contains(button));
    }
    assert!(!attached.contains("已在前台"));
    let headless = snapshot(|s| {
        connected(s);
        s.prefs.english = true;
        s.prefs.selected = Some(2);
    });
    assert!(headless.contains("Open window") && headless.contains("Android Settings"));
    assert!(!headless.contains("window-controls"));
    let fallback = snapshot(|s| {
        s.manager = Some(crate::manager::Manager::new("workspace".into()));
        s.prefs.selected = Some(2);
    });
    assert!(fallback.contains("查看画面") && fallback.contains("关机"));
    assert!(!fallback.contains("打开窗口") && !fallback.contains("Android 设置"));
}

#[test]
fn invalid_shortcuts_do_not_reset_other_preferences() {
    let good = serde_json::json!({"workspace":[1,2],"shortcut":{
        "index":0,"mode":"headless","target":"example.game"
    }});
    let mut bad = good.clone();
    bad["shortcut"]["target"] = "--help".into();
    let value = serde_json::json!({"english":true,"games":[null,bad,good,good]});
    let prefs: Preferences = serde_json::from_value(value).unwrap();
    assert!(prefs.english);
    assert_eq!(prefs.games.len(), 1);
    assert_eq!(prefs.games[0].shortcut.target, "example.game");
}
