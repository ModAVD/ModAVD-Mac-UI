use super::*;
use crate::demo;
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt};

fn t(_: &'static str, en: &'static str) -> &'static str {
    en
}

fn headless_args(action: &Action, previous: Option<&Instance>) -> Vec<OsString> {
    arguments(action, previous, StartMode::Headless)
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
            "In use\nTry later\nbusy"
        );
    }
}

#[test]
fn unchanged_fields_are_omitted_and_titles_cannot_add_options() {
    let row = demo::inventory().instances.remove(0);
    let mut change = draft(&row.title);
    change.profile.fps = 90;
    let edit = Action::Edit(row.index, change);
    assert_eq!(headless_args(&edit, Some(&row)), ["set", "1", "--fps=90"]);
    let name = "--yes --root=unrelated 窗口 \"dev\"";
    let create = Action::Create(draft(name));
    let args = headless_args(&create, None);
    assert_eq!(args[0], "create");
    assert!(args.contains(&"--engine=next".into()));
    assert!(args.contains(&"--data-gb=auto".into()));
    assert!(args.contains(&format!("--title={name}").into()));
    assert!(!args.contains(&"--yes".into()));
    assert_eq!(
        headless_args(&Action::Install(2, "a b.apk".into()), None),
        ["install", "2", "a b.apk"]
    );
}

#[test]
fn power_arguments_use_headless_boot_and_synchronised_stop() {
    assert_eq!(
        headless_args(&Action::Start(2), None),
        ["start", "2", "--headless"]
    );
    assert_eq!(
        headless_args(&Action::Resume(2), None),
        ["create", "--resume", "2"]
    );
    assert_eq!(headless_args(&Action::Stop(2), None), ["stop", "2"]);
    assert_eq!(
        headless_args(&Action::Delete(2), None),
        ["delete", "2", "--yes"]
    );
    let stop = Action::Stop(2);
    for data in [
        json!({"index":2,"synced":true,"method":"graceful"}),
        json!({"index":2,"synced":true,"method":"sync_kill"}),
        json!({"index":2,"synced":false,"method":"already_offline"}),
    ] {
        assert!(outcome(&stop, &data, t).is_ok());
    }
    for data in [
        json!({"index":2,"synced":false,"method":"console_kill"}),
        json!({"index":3,"synced":true}),
        json!({"index":2}),
    ] {
        assert!(outcome(&stop, &data, t).is_err());
    }
}

#[test]
fn check_result_index_in_both_manager_response_shapes() {
    let make = Action::Create(draft("Launch"));
    let id = outcome(&make, &json!({"index":0}), t).unwrap().selected;
    assert_eq!(id, Some(0));
    for data in [json!({}), json!({"index":5}), json!({"index":10})] {
        assert!(outcome(&make, &data, t).is_err());
    }
    let edit = Action::Edit(2, draft("Update"));
    let data = json!({"instance":{"index":2},"applies_next_boot":true});
    assert!(outcome(&edit, &data, t).unwrap().next_boot);
    assert!(outcome(&Action::Start(2), &data, t).is_ok());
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
fn only_a_cold_start_requests_a_specific_mode() {
    let mut i = demo::inventory().instances.remove(0);
    let action = Action::Start(i.index);
    assert_eq!(
        arguments(&action, Some(&i), StartMode::Windowed),
        ["start", "1", "--window"]
    );
    assert_eq!(
        headless_args(&action, Some(&i)),
        ["start", "1", "--headless"]
    );
    i.status = "starting".into();
    i.running = true;
    assert_eq!(
        arguments(&action, Some(&i), StartMode::Windowed),
        ["start", "1"]
    );
    i.window = true;
    assert_eq!(headless_args(&action, Some(&i)), ["start", "1"]);
}

#[test]
fn manager_is_always_the_bundled_sibling() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let m = Manager::new(root.into());
    assert!(m.command(t).is_err());
    fs::create_dir(root.join("sdk")).unwrap();
    fs::create_dir(root.join("tools")).unwrap();
    fs::write(root.join("tools/modavd"), b"untrusted").unwrap();
    let cmd = m.command(t).unwrap();
    let exe = std::env::current_exe().unwrap().with_file_name("modavd");
    assert_eq!(cmd.as_std().get_program(), exe);
    let args = cmd.as_std().get_args().collect::<Vec<_>>();
    assert_eq!(args[0], "--root");
    assert_eq!(args[1], root.canonicalize().unwrap());
    assert_eq!(args[2], "--quiet");
}

#[tokio::test(flavor = "current_thread")]
async fn stale_confirmations_never_reach_a_write() {
    // The mock CLI will leave a marker if anything except info is invoked.
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("Test root");
    fs::create_dir_all(root.join("sdk")).unwrap();
    let program = temp.path().join("test manager");
    let response = json!({"ok":true,"data":{
        "index":1, "name":"mas_1","status":"offline","running":false,"engine":"next",
        "title":"Replaced", "engine_caps":{"known":true,"boot":true},
        "config":{"cpu":4,"memory_mb":4096,"fps":60,"resolution":1080,"orientation":"landscape","data_disk_mode":"auto"},
        "adb_address":"","serial":""
    }});
    let script = format!(
        "#!/bin/sh\nif [ \"$5\" = info ]; then\n  printf '%s\\n' '{response}'\nelse\n  touch \"$2/write-attempt\"\nfi\n"
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let manager = Manager {
        root,
        program,
        window_supported: false,
    };
    let old = demo::inventory().instances.remove(0);
    let result = manager
        .apply(&Action::Delete(1), Some(&old), StartMode::Headless, t)
        .await;
    assert!(matches!(result,Err(msg) if msg.contains("changed")));
    assert!(!manager.root.join("write-attempt").exists());
}
