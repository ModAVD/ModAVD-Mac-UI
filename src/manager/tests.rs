use super::*;
use crate::demo;
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt};

fn t(_: &'static str, en: &'static str) -> &'static str {
    en
}

fn draft(title: &str) -> Form {
    Form {
        title: title.to_owned(),
        profile: demo::inventory().engine().unwrap().defaults(),
        storage: 0,
    }
}

#[test]
fn only_accept_successful_typed_envelopes() {
    let ok = br#"{"ok":true,"data":12}"#;
    assert_eq!(decode::<u32>(ok, true, t).unwrap(), 12);
    assert!(decode::<Value>(ok, false, t).is_err());
    assert!(decode::<Inventory>(ok, true, t).is_err());
    assert!(decode::<Value>(b"plain text", true, t).is_err());
    assert!(decode::<Value>(br#"{"ok":true}"#, true, t).is_err());
    let err = br#"{"ok":false,"error":{"code":"busy","message":"In use","advice":"Try later"}}"#;
    for success in [true, false] {
        assert_eq!(
            decode::<Value>(err, success, t).unwrap_err(),
            "The instance is busy. Try again later."
        );
    }
}

#[test]
fn unchanged_fields_are_omitted_and_titles_cannot_add_options() {
    let row = demo::inventory().instances.remove(0);
    let mut change = draft(&row.title);
    change.profile.fps = 90;
    let edit = Action::Edit(row.index, change);
    assert_eq!(arguments(&edit, Some(&row)), ["set", "1", "--fps=90"]);
    let name = "--yes --root=unrelated 窗口 \"dev\"";
    let create = Action::Create(draft(name));
    let args = arguments(&create, None);
    assert_eq!(args[0], "create");
    assert!(args.contains(&"--engine=next".into()));
    assert!(args.contains(&"--data-gb=auto".into()));
    assert!(args.contains(&format!("--title={name}").into()));
    assert!(!args.contains(&"--yes".into()));
    assert_eq!(
        arguments(&Action::Install(2, "a b.apk".into()), None),
        ["install", "2", "a b.apk"]
    );
}

#[test]
fn power_arguments_use_headless_boot_and_synchronised_stop() {
    assert_eq!(
        arguments(&Action::Start(2), None),
        ["start", "2", "--headless"]
    );
    assert_eq!(
        arguments(&Action::Resume(2), None),
        ["create", "--resume", "2"]
    );
    assert_eq!(arguments(&Action::Stop(2), None), ["stop", "2"]);
    assert_eq!(
        arguments(&Action::Delete(2), None),
        ["delete", "2", "--yes"]
    );
    let stop = Action::Stop(2);
    assert!(
        outcome(
            &stop,
            &json!({"index":2,"synced":true,"method":"emu_kill"}),
            t
        )
        .is_ok()
    );
    for data in [
        json!({"index":2,"synced":false,"method":"console_kill"}),
        json!({"index":2,"synced":true,"method":"graceful"}),
        json!({"index":2,"synced":true,"method":"sync_kill"}),
        json!({"index":2,"synced":true,"method":"already_offline"}),
        json!({"index":2,"synced":false,"method":"emu_kill"}),
        json!({"index":3,"synced":true,"method":"emu_kill"}),
        json!({"index":2}),
    ] {
        assert!(outcome(&stop, &data, t).is_err());
    }
}

#[test]
fn check_result_index_in_both_manager_response_shapes() {
    let make = Action::Create(draft("Launch"));
    let id = outcome(
        &make,
        &json!({"index":0,"running":false,"status":"offline","window":false}),
        t,
    )
    .unwrap()
    .selected;
    assert_eq!(id, Some(0));
    for data in [json!({}), json!({"index":5}), json!({"index":10})] {
        assert!(outcome(&make, &data, t).is_err());
    }
    let edit = Action::Edit(2, draft("Update"));
    let data = json!({"instance":{"index":2},"applies_next_boot":true});
    assert!(outcome(&edit, &data, t).unwrap().next_boot);
    assert!(outcome(&Action::Start(2), &data, t).is_err());
    assert!(outcome(&Action::Start(1), &data, t).is_err());
}

#[test]
fn window_support_comes_only_from_the_start_options() {
    for help in [
        json!(null),
        json!({"commands":[{"name":"start","details":"--window","options":[{"flag":"--headless"}]}]}),
        json!({"commands":[{"name":"other","options":[{"flag":"--window"}]}]}),
        json!({"commands":[{"name":"start","options":[{"flag":"--window-title"}]}]}),
    ] {
        assert!(!advertises_window(&help));
    }
    let help = json!({"commands":[{"name":"start","options":[{"flag":"--headless"},{"flag":"--window"}]}]});
    assert!(advertises_window(&help));
    let mut manager = Manager::new("test".into());
    assert_eq!(manager.start_mode(StartMode::Windowed), StartMode::Headless);
    manager.window_supported = true;
    assert_eq!(manager.start_mode(StartMode::Headless), StartMode::Headless);
    assert_eq!(manager.start_mode(StartMode::Windowed), StartMode::Windowed);
}

#[test]
fn explicit_modes_and_commands_are_exact_argv() {
    let mut i = demo::inventory().instances.remove(0);
    for status in ["starting", "online", "offline"] {
        i.status = status.into();
        i.running = status != "offline";
        assert_eq!(
            arguments(&Action::Open(i.index), Some(&i)),
            ["start", "1", "--window"]
        );
        assert_eq!(
            arguments(&Action::Start(i.index), Some(&i)),
            ["start", "1", "--headless"]
        );
    }
    for command in [
        WindowCommand::Show,
        WindowCommand::Hide,
        WindowCommand::Detach,
    ] {
        assert_eq!(
            arguments(&Action::Window(1, command), None),
            ["window", "1", command.argument()]
        );
    }
    assert_eq!(
        arguments(&Action::Settings(1), None),
        ["play", "1", "com.android.settings"]
    );
}

#[test]
fn only_the_real_bundled_cli_runs_from_the_selected_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let m = Manager::new(root.clone());
    assert!(m.command(t).is_err());
    assert!(m.cli.is_none());
    fs::create_dir(root.join("sdk")).unwrap();
    fs::create_dir(root.join("tools")).unwrap();
    fs::write(root.join("tools/modavd"), b"untrusted").unwrap();
    let program = root.join("test manager");
    fs::write(&program, b"mock").unwrap();
    let candidate = Manager::at(root.clone(), program.clone());
    let cmd = candidate.command(t).unwrap();
    let c = cmd.as_std();
    assert_eq!(c.get_program(), program);
    assert_eq!(c.get_current_dir(), Some(root.as_path()));
    assert_eq!(
        c.get_args().collect::<Vec<_>>(),
        ["--root", ".", "--quiet", "--json"]
    );
    assert!(
        c.get_envs().any(|(key, value)| key == "MODAVD_NEXT_DISPLAY"
            && value == Some(OsStr::new("NextDisplay.app")))
    );
    fs::rename(&program, root.join("old")).unwrap();
    std::os::unix::fs::symlink(root.join("tools/modavd"), &program).unwrap();
    assert!(candidate.command(t).is_err());
    assert!(Manager::at(root.clone(), program).command(t).is_err());
    let sealed = root.join("app.app/Contents/MacOS");
    fs::create_dir_all(sealed.join("sdk")).unwrap();
    assert!(!workspace(&sealed));
}

#[test]
fn only_a_packaged_desktop_can_resolve_its_signed_tool_layout() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::write(root.join("modavd"), b"unrelated sibling").unwrap();
    assert!(Cli::bundled(&root.join("modavd-macos")).is_none());
    let contents = root.join("Local Build.app/Contents");
    let ui = contents.join("MacOS/modavd-macos");
    let dev = contents.join("Resources/Tools/modavd");
    let release = contents.join("MacOS/modavd");
    for file in [&ui, &dev, &release] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"fixture").unwrap();
    }
    assert!(Cli::bundled(&ui).is_none());
    fs::write(contents.join("Info.plist"), b"fixture").unwrap();
    let expected = if cfg!(feature = "local-peer") {
        dev
    } else {
        release
    };
    assert_eq!(Cli::bundled(&ui).unwrap().path, expected);
    fs::remove_file(&expected).unwrap();
    assert!(Cli::bundled(&ui).is_none());
}

#[test]
fn switching_roots_cannot_adopt_a_changed_or_replaced_cli() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().canonicalize().unwrap();
    let program = dir.join("modavd");
    fs::write(&program, b"initial").unwrap();
    let cli = Cli::read(&program).unwrap();
    for root in ["A", "B"] {
        fs::create_dir_all(dir.join(root).join("sdk")).unwrap();
    }
    let first = Manager::for_workspace(dir.join("A"), Some(cli.clone()));
    assert!(first.command(t).is_ok());
    fs::rename(&program, dir.join("previous")).unwrap();
    fs::write(&program, b"replacement").unwrap();
    let second = Manager::for_workspace(dir.join("B"), Some(cli));
    assert!(first.command(t).is_err());
    assert!(second.command(t).is_err());
    let mut modified = Cli::read(&program).unwrap();
    modified.changed.0 -= 1;
    assert!(
        Manager::for_workspace(dir.join("B"), Some(modified))
            .command(t)
            .is_err()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn stale_confirmations_never_reach_a_write() {
    // The mock CLI will leave a marker if anything except info is invoked.
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("Test root");
    fs::create_dir_all(root.join("sdk")).unwrap();
    let program = temp.path().join("test manager");
    let response = json!({"ok":true,"data":{
        "index":1, "name":"mas_1","status":"offline","running":false,"window":false,"engine":"next",
        "title":"Replaced", "engine_caps":{"known":true,"boot":true},
        "config":{"cpu":4,"memory_mb":4096,"fps":60,"resolution":1080,"orientation":"landscape","data_disk_mode":"auto"},
        "adb_address":"","serial":""
    }});
    let script = format!(
        "#!/bin/sh\nif [ \"$5\" = info ]; then\n  printf '%s\\n' '{response}'\nelse\n  touch \"$2/write-attempt\"\nfi\n"
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let manager = Manager::at(root, program.canonicalize().unwrap());
    let old = demo::inventory().instances.remove(0);
    let result = manager
        .apply(
            &Action::Delete(1),
            Some(&old),
            &Cell::new(false),
            &|_| {},
            t,
        )
        .await;
    assert!(matches!(result,Err(msg) if msg.contains("changed")));
    assert!(!manager.root.join("write-attempt").exists());
}

#[test]
fn local_binding_passes_only_well_formed_labels_and_release_drops_them() {
    let test_label = format!("{:016x}", std::process::id());
    for development in [false, true] {
        for value in [
            None,
            Some(""),
            Some("not a label"),
            Some("../not-a-label"),
            Some("ABCDEF"),
            Some(test_label.as_str()),
        ] {
            let mut cmd = Command::new("unused");
            cmd.env(LABEL_ENV, "inherited")
                .env("MODAVD_NEXT_DISPLAY", "../invalid");
            bind(&mut cmd, value.map(OsStr::new), development);
            let mut vars = cmd.as_std().get_envs();
            assert!(
                cmd.as_std()
                    .get_envs()
                    .any(|(key, v)| key == "MODAVD_NEXT_DISPLAY"
                        && v == Some(OsStr::new("NextDisplay.app")))
            );
            let passed = vars.find(|(key, _)| *key == LABEL_ENV).and_then(|(_, v)| v);
            assert!(passed.is_some() == (development && value == Some(test_label.as_str())));
            assert!(cmd.as_std().get_args().next().is_none());
        }
    }
}

#[test]
fn redacted_errors_cover_protocol_codes_and_unrecognized_details() {
    for (code, reason, expected) in [
        ("unsupported", "display_unavailable", "signature"),
        ("launch_failed", "untrusted_peer", "signature"),
        ("launch_failed", "stale_session", "session"),
        ("launch_failed", "window_control_failed", "session"),
        ("launch_failed", "socket_path_too_long", "temporary"),
        ("launch_failed", "unsafe_rendezvous", "temporary"),
        ("timeout", "timeout", "Timed out"),
        ("canceled", "canceled", "canceled"),
        ("busy", "locked", "busy"),
        ("whatever", "not-a-printed-value", "incomplete"),
    ] {
        let v = json!({"ok":false,"error":{"code":code,"message":"not-a-printed-value",
            "advice":"not-a-printed-value","details":{"reason":reason}}});
        let message = decode::<Value>(&serde_json::to_vec(&v).unwrap(), false, t).unwrap_err();
        assert!(message.contains(expected) && !message.contains("not-a-printed-value"));
    }
}

fn started(window: bool, launched: bool) -> Value {
    json!({"instance":{"index":2,"running":true,"window":window},"launched":launched})
}

#[test]
fn cold_start_and_reactivation_require_an_active_grant_but_no_pid() {
    for launched in [true, false] {
        let attached = started(true, launched);
        assert!(outcome(&Action::Open(2), &attached, t).is_ok());
        assert!(outcome(&Action::Open(2), &started(false, launched), t).is_err());
        assert!(outcome(&Action::Start(2), &attached, t).is_ok());
        assert!(outcome(&Action::Start(2), &started(false, launched), t).is_ok());
    }
    for data in [
        json!({"instance":{"index":2,"running":true,"window":true}}),
        json!({"instance":{"index":2,"running":true,"window_pid":1},"launched":false}),
        json!({"instance":{"index":2,"running":false,"window":true},"launched":true}),
        json!({"instance":{"index":2,"window":true},"launched":false}),
        json!({"instance":{"index":2,"running":true,"window":"true"},"launched":true}),
        json!({"instance":{"index":7,"running":true,"window":true},"launched":false}),
    ] {
        assert!(outcome(&Action::Open(2), &data, t).is_err());
    }
}

#[test]
fn show_hide_and_detach_validate_counts_and_keep_grant_separate_from_visibility() {
    for op in [
        WindowCommand::Show,
        WindowCommand::Hide,
        WindowCommand::Detach,
    ] {
        let action = Action::Window(2, op);
        let mut data = json!({"index":2,"visible":op==WindowCommand::Show,"windows":1});
        if op == WindowCommand::Detach {
            assert!(outcome(&action, &data, t).is_err());
            data["detached"] = true.into();
        }
        assert!(outcome(&action, &data, t).is_ok());
        for key in ["index", "visible", "windows"] {
            let mut bad = data.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(outcome(&action, &bad, t).is_err());
        }
        for (key, wrong) in [
            ("windows", json!(0)),
            ("windows", json!(2)),
            ("visible", json!(op != WindowCommand::Show)),
            ("index", json!(9)),
        ] {
            let mut bad = data.clone();
            bad[key] = wrong;
            assert!(outcome(&action, &bad, t).is_err());
        }
        let mut list = demo::inventory();
        let i = &mut list.instances[1];
        i.window = op != WindowCommand::Detach;
        let mut status = Status {
            index: 2,
            running: true,
            status: "online".into(),
            window: i.window,
        };
        assert!(status.confirm(&action, &list, t).is_ok());
        status.window = !status.window;
        assert!(status.confirm(&action, &list, t).is_err());
    }
}

#[test]
fn stop_only_succeeds_with_a_matching_offline_observation() {
    let list = demo::inventory();
    let mut status = Status {
        index: 1,
        running: false,
        status: "offline".into(),
        window: false,
    };
    assert!(status.confirm(&Action::Stop(1), &list, t).is_ok());
    assert!(status.confirm(&Action::Stop(2), &list, t).is_err());
    status.running = true;
    assert!(status.confirm(&Action::Stop(1), &list, t).is_err());
    status.index = 2;
    status.status = "online".into();
    assert!(status.confirm(&Action::Stop(2), &list, t).is_err());
    assert!(
        serde_json::from_value::<Status>(json!({"index":1,"status":"offline","running":false}))
            .is_err()
    );
}

#[test]
fn settings_launch_and_guest_drawing_are_independent_checks() {
    use protocol::GuestDraw::*;
    let action = Action::Settings(2);
    let mut data = started(true, false);
    data["app"] = json!({"package":SETTINGS,"ok":true});
    assert!(outcome(&action, &data, t).is_err());
    for (state, expected) in [
        ("drawn", Drawn),
        ("timeout", Timeout),
        ("unavailable", Unavailable),
    ] {
        data["game"] = json!({"window":state});
        let out = outcome(&action, &data, t).unwrap();
        assert_eq!(out.guest, Some(expected));
        let (warning, text) = out.feedback(&action, t);
        assert_eq!(warning, expected != Drawn);
        assert!(!text.contains("visible"));
    }
    data["game"] = json!({"window":"unknown"});
    assert!(outcome(&action, &data, t).is_err());
    data["game"] = json!({"window":"drawn"});
    data["app"] = json!({"ok":false,"package":SETTINGS});
    assert!(outcome(&action, &data, t).is_err());
    let reply = serde_json::to_vec(&json!({"ok":true,"data":data})).unwrap();
    assert!(
        decode::<Value>(&reply, false, t)
            .unwrap_err()
            .contains("Android Settings")
    );
    data["app"] = json!({"ok":true,"package":"other"});
    assert!(outcome(&action, &data, t).is_err());
    data["app"] = json!({"package":SETTINGS});
    assert!(outcome(&action, &data, t).is_err());
}

#[test]
fn screenshot_requires_success_and_a_complete_png() {
    let png = BASE64_STANDARD.encode(b"\x89PNG\r\n\x1a\nIEND\xaeB\x60\x82");
    let mut data = json!({"exit_code":0,"output":format!("{png}\r\n")});
    assert!(
        preview(&data)
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    data["exit_code"] = 1.into();
    assert!(preview(&data).is_none());
    for junk in ["", "not base64", "YWJj"] {
        assert!(preview(&json!({"exit_code":0,"output":junk})).is_none());
    }
}

#[tokio::test(flavor = "current_thread")]
async fn timeout_does_not_terminate_or_retry_the_command() {
    let temp = tempfile::tempdir().unwrap();
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "sleep 0.15; printf x >> finished"])
        .current_dir(temp.path())
        .stdout(Stdio::piped());
    let reply = execute::<Value>(command, 512, Duration::from_millis(30), t).await;
    assert!(reply.unwrap_err().contains("Timed out"));
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(fs::read(temp.path().join("finished")).unwrap(), b"x");
}

// Fixed redacted replies. The mock accepts only the same options and cwd as
// the packaged CLI. Trace records are command verbs, never output or arguments.
fn mock() -> (tempfile::TempDir, Manager) {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().canonicalize().unwrap();
    let root = p.join("workspace with spaces");
    fs::create_dir_all(root.join("sdk")).unwrap();
    let program = p.join("cli");
    fs::write(
        &program,
        r#"#!/bin/sh
set -e
test "$1" = --root && test "$2" = . && test "$3" = --quiet && test "$4" = --json || exit 2
test "$MODAVD_NEXT_DISPLAY" = NextDisplay.app || exit 2
test -d sdk || exit 2
echo "$5" >> trace
cat "$5"
if test -f "$5.failure"; then exit 4; fi
"#,
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    (tmp, Manager::at(root, program))
}

fn fixture(m: &Manager, command: &str, payload: Value) {
    let json = serde_json::to_vec(&json!({"ok":true,"data":payload})).unwrap();
    fs::write(m.root.join(command), json).unwrap();
}

fn fixture_device(m: &Manager, running: bool, window: bool) {
    let i = json!({"index":2,"name":"mas_2","title":"Test","engine":"next","engine_caps":{"known":true,"boot":true},
        "config":{},"serial":"","adb_address":"","status":if running {"online"}else{"offline"},"running":running,"window":window});
    fixture(
        m,
        "list",
        json!({"root":m.root,"instances":[i],"adb_server_port":1,"script_adb_server_port":2}),
    );
    fixture(m, "status", i.clone());
    fixture(m, "info", i);
}

#[tokio::test(flavor = "current_thread")]
async fn capability_may_disappear_and_return_without_losing_headless_access() {
    let (_tmp, mut m) = mock();
    fixture_device(&m, false, false);
    fixture(&m, "version", json!({"protocol":2,"version":"0.1.0"}));
    fs::write(m.root.join("help"), b"invalid").unwrap();
    let (_, list) = m.connect(t).await.unwrap();
    assert!(!m.window_supported);
    assert_eq!(m.start_mode(StartMode::Windowed), StartMode::Headless);
    assert!(
        m.apply(&Action::Open(2), list.get(2), &Cell::new(false), &|_| {}, t)
            .await
            .is_err()
    );
    assert!(
        !fs::read_to_string(m.root.join("trace"))
            .unwrap()
            .lines()
            .any(|v| v == "start")
    );
    fixture(
        &m,
        "help",
        json!({"commands":[{"name":"start","options":[{"flag":"--window"}]}]}),
    );
    m.refresh(t).await.unwrap();
    assert!(m.window_supported);
    fs::write(m.root.join("help.failure"), b"").unwrap();
    m.refresh(t).await.unwrap();
    assert!(!m.window_supported);
}

#[tokio::test(flavor = "current_thread")]
async fn missing_window_receipt_reconciles_a_running_guest_once() {
    let (_tmp, mut m) = mock();
    m.window_supported = true;
    fixture_device(&m, false, false);
    let old = m.list(t).await.unwrap();
    let info = fs::read(m.root.join("info")).unwrap();
    fixture_device(&m, true, false);
    fs::write(m.root.join("info"), info).unwrap();
    fs::write(m.root.join("start"), b"").unwrap();
    fixture(&m, "help", json!({"commands":[]}));
    let (out, list) = m
        .perform(&Action::Open(2), old.get(2), &Cell::new(false), &|_| {}, t)
        .await;
    assert!(out.is_err());
    let list = list.unwrap();
    assert_eq!(list.get(2).unwrap().phase(), Phase::Online);
    assert!(!list.get(2).unwrap().window);
    assert!(list.permits(&Action::Stop(2)));
    assert!(!m.window_supported);
    let trace = fs::read_to_string(m.root.join("trace")).unwrap();
    assert!(trace.starts_with("list\ninfo\nstart\nstatus\n"));
    assert_eq!(trace.lines().filter(|&verb| verb == "list").count(), 2);
    assert_eq!(trace.lines().filter(|&verb| verb == "start").count(), 1);
    assert!(!trace.contains("stop"));
}

#[tokio::test(flavor = "current_thread")]
async fn hidden_is_still_attached_and_user_close_reenables_open() {
    let (_tmp, mut m) = mock();
    fixture_device(&m, true, true);
    fixture(
        &m,
        "help",
        json!({"commands":[{"name":"start","options":[{"flag":"--window"}]}]}),
    );
    let list = m.refresh(t).await.unwrap();
    fixture(&m, "window", json!({"index":2,"windows":1,"visible":false}));
    let (out, list) = m
        .perform(
            &Action::Window(2, WindowCommand::Hide),
            list.get(2),
            &Cell::new(false),
            &|_| {},
            t,
        )
        .await;
    assert!(out.is_ok() && list.unwrap().get(2).unwrap().window);
    fixture_device(&m, true, false);
    let list = m.refresh(t).await.unwrap();
    assert!(list.permits(&Action::Open(2)));
    assert!(!list.permits(&Action::Window(2, WindowCommand::Hide)));
    assert!(list.permits(&Action::Stop(2)));
    assert!(!m.status(2, t).await.unwrap().window);
    assert!(m.status(1, t).await.is_err());
}

fn game_action(mode: StartMode, source: Option<crate::games::Source>) -> Action {
    Action::Game(
        crate::games::Shortcut {
            index: 2,
            target: crate::games::Game::Reverse.package().into(),
            mode,
        },
        source,
    )
}

#[test]
fn shortcut_checks_the_package_and_only_requires_guest_draw_for_play() {
    let package = crate::games::Game::Reverse.package();
    let windowed = game_action(StartMode::Windowed, None);
    let headless = game_action(StartMode::Headless, None);
    assert_eq!(arguments(&windowed, None), ["play", "2", package]);
    assert_eq!(
        arguments(&headless, None),
        ["start", "2", "--headless", "--launch", package]
    );
    let mut data = json!({"instance":{"index":2,"running":true,"window":true},
        "app":{"package":package,"ok":true},"launched":false});
    assert!(outcome(&headless, &data, t).is_ok());
    assert!(outcome(&windowed, &data, t).is_err());
    data["game"] = json!({"window":"drawn"});
    let out = outcome(&windowed, &data, t).unwrap();
    assert!(out.feedback(&windowed, t).1.contains("game"));
    data["instance"]["window"] = false.into();
    assert!(outcome(&windowed, &data, t).is_err());
    assert!(outcome(&headless, &data, t).is_ok());
    data["app"]["package"] = "other.game".into();
    assert!(outcome(&headless, &data, t).is_err());
    data["app"]["ok"] = false.into();
    let bytes = serde_json::to_vec(&json!({"ok":true,"data":data})).unwrap();
    assert!(
        decode::<Value>(&bytes, false, t)
            .unwrap_err()
            .contains("Game did not start")
    );
}

fn fixture_game(m: &Manager, present: bool) {
    fixture_device(m, true, false);
    let pkg = crate::games::Game::Reverse.package();
    let name = if present {
        pkg.to_string()
    } else {
        format!("{pkg}.other")
    };
    fixture(
        m,
        "shell",
        json!({"exit_code":0,"output":format!("package:{name}\r\nmodavd-query-complete\r\n")}),
    );
    fixture(
        m,
        "help",
        json!({"commands":[{"name":"install","options":[{"flag":"--new-package NAME"}]}]}),
    );
    fixture(
        m,
        "install",
        json!({"index":2,"package":pkg,"output":"Success"}),
    );
    fixture(
        m,
        "start",
        json!({"instance":{"index":2,"running":true,"window":false},
        "app":{"package":pkg,"ok":true},"launched":false}),
    );
}

fn local_game(m: &Manager) -> Action {
    let apk = m.root.join("official game.apk");
    fs::write(&apk, b"mocked CLI input").unwrap();
    game_action(StartMode::Headless, Some(crate::games::Source::Local(apk)))
}

fn trace(m: &Manager) -> Vec<String> {
    fs::read_to_string(m.root.join("trace"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn import_reuses_only_exact_packages_and_never_downloads_for_installed_games() {
    for present in [true, false] {
        let (_temp, mut m) = mock();
        fixture_game(&m, present);
        let old = m.list(t).await.unwrap();
        let action = if present {
            game_action(StartMode::Headless, Some(crate::games::Source::Official))
        } else {
            local_game(&m)
        };
        let (result, after) = m
            .perform(&action, old.get(2), &Cell::new(false), &|_| {}, t)
            .await;
        assert!(result.is_ok() && after.unwrap().get(2).unwrap().running);
        let verbs = trace(&m);
        assert_eq!(
            verbs.iter().filter(|v| *v == "install").count(),
            usize::from(!present)
        );
        assert_eq!(verbs.iter().filter(|v| *v == "start").count(), 1);
        assert!(verbs.contains(&"status".to_owned()));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn import_stops_on_ambiguous_probe_old_cli_or_mismatched_receipt() {
    for (verb, data) in [
        ("shell", json!({"exit_code":0,"output":""})),
        (
            "shell",
            json!({"exit_code":0,"output":"error\nmodavd-query-complete\n"}),
        ),
        (
            "shell",
            json!({"exit_code":1,"output":"modavd-query-complete\n"}),
        ),
        (
            "help",
            json!({"commands":[{"name":"install","options":[{"flag":"--new-package-unsafe"}]}]}),
        ),
        (
            "install",
            json!({"index":2,"package":"com.example.other","output":"Success"}),
        ),
        (
            "install",
            json!({"index":1,"package":crate::games::Game::Reverse.package(),"output":"Success"}),
        ),
        (
            "install",
            json!({"index":2,"package":crate::games::Game::Reverse.package(),"output":"Failure"}),
        ),
    ] {
        let (_temp, m) = mock();
        fixture_game(&m, false);
        fixture(&m, verb, data);
        let old = m.list(t).await.unwrap();
        let result = m
            .apply(&local_game(&m), old.get(2), &Cell::new(false), &|_| {}, t)
            .await;
        assert!(result.is_err());
        let verbs = trace(&m);
        assert_eq!(
            verbs.iter().filter(|v| *v == "install").count(),
            usize::from(verb == "install")
        );
        assert!(!verbs.iter().any(|v| v == "start" || v == "play"));
    }
}

#[tokio::test(flavor = "current_thread")]
async fn cancellation_and_replaced_session_prevent_later_mutations() {
    for cancel in [false, true] {
        let (_temp, m) = mock();
        fixture_game(&m, false);
        let old = m.list(t).await.unwrap();
        let canceled = Cell::new(false);
        let notify = |step| {
            if step == Progress::Checking {
                if cancel {
                    canceled.set(true);
                } else {
                    fixture_device(&m, true, true);
                }
            }
        };
        assert!(
            m.apply(&local_game(&m), old.get(2), &canceled, &notify, t)
                .await
                .is_err()
        );
        assert!(!trace(&m).iter().any(|v| v == "install" || v == "start"));
    }
}
