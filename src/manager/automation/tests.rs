use super::*;
use std::{os::unix::fs::PermissionsExt, process::Command};

fn english(_: &'static str, en: &'static str) -> &'static str {
    en
}

const FAKE: &str = r#"#!/bin/sh
set -eu
test -z "${ADB_SERVER_SOCKET-}${ANDROID_ADB_SERVER_PORT-}${ANDROID_ADB_SERVER_ADDRESS-}${ANDROID_SERIAL-}"
test "$ADB_LOCAL_TRANSPORT_MAX_PORT" = 5554
test "$1 $2 $3 $4 $5 $6" = "-H 127.0.0.1 -P 21349 -s emulator-21320"
shift 6
case "$1" in
    devices) printf 'List of devices attached\nemulator-21320 device\nemulator-21300 device\n' ;;
    get-state) echo device ;;
    shell|exec-out) printf '%s' "$2" ;;
    *) exit 7 ;;
esac
"#;

fn setup() -> (tempfile::TempDir, PathBuf, Inventory, Value) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("工作区 ' $() #");
    let adb = root.join("sdk/platform-tools/adb");
    fs::create_dir_all(adb.parent().unwrap()).unwrap();
    fs::write(&adb, FAKE).unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o700)).unwrap();
    let meta = json!({
        "instances":{"2":{"engine":"next","createdAt":"2026-01-02T01:02:03"}},
        "adbServerPort":21350,"scriptAdbServerPort":21349,"portBase":21300
    });
    fs::write(root.join("mas-avd.json"), meta.to_string()).unwrap();
    let mut i = crate::demo::inventory().get(2).unwrap().clone();
    i.serial = "emulator-21320".into();
    i.adb_address = "127.0.0.1:21321".into();
    let list = Inventory {
        instances: vec![i],
        adb_server_port: 21350,
        script_adb_server_port: 21349,
        port_base: 21300,
        adb_exe: adb,
        ..Default::default()
    };
    (dir, root, list, meta)
}

fn exported(root: &Path, list: &Inventory, parent: &Path) -> PathBuf {
    let binding = Binding::read(root, list, list.get(2).unwrap()).unwrap();
    binding.write(parent, english).unwrap()
}

#[test]
fn known_device_and_distinct_non_default_servers_are_required() {
    let (_dir, root, list, _) = setup();
    let device = list.get(2).unwrap();
    assert!(Binding::read(&root, &list, device).is_some());
    for (private, script) in [
        (21350, 5037),
        (21350, 0),
        (21350, 21350),
        (5037, 21349),
        (21350, 21348),
    ] {
        let mut other = list.clone();
        other.adb_server_port = private;
        other.script_adb_server_port = script;
        assert!(Binding::read(&root, &other, device).is_none());
    }
    for serial in ["", "emulator-21300", "127.0.0.1:21321", "emulator-21320;id"] {
        let mut other = list.clone();
        other.instances[0].serial = serial.into();
        assert!(Binding::read(&root, &other, &other.instances[0]).is_none());
    }
    let mut other = list.clone();
    other.instances[0].status = "offline".into();
    other.instances[0].running = false;
    assert!(Binding::read(&root, &other, &other.instances[0]).is_none());
    let mut other = list.clone();
    other.adb_exe = PathBuf::from("/usr/bin/false");
    assert!(Binding::read(&root, &other, device).is_none());
}

#[test]
fn private_profiles_share_one_quoted_binding_and_never_overwrite() {
    let (dir, root, list, _) = setup();
    let binding = Binding::read(&root, &list, &list.instances[0]).unwrap();
    let folder = binding.write(dir.path(), english).unwrap();
    assert!(binding.write(dir.path(), english).is_err());
    assert!(binding.write(&root, english).is_err());
    for bad in [
        "/test/folder name",
        "/test/$variable",
        "relative",
        "/test/x;id",
        "/test/x'",
    ] {
        assert!(!safe_destination(Path::new(bad)));
    }
    assert!(safe_destination(Path::new("/home/用户/Documents/ModAVD-1")));
    for (file, mode) in [
        ("", 0o700),
        ("adb", 0o700),
        ("modavd-21349-2.json", 0o600),
        ("MaaFramework.json", 0o600),
        ("README.txt", 0o600),
    ] {
        assert_eq!(
            fs::metadata(folder.join(file)).unwrap().mode() & 0o777,
            mode
        );
    }
    let read = |name: &str| {
        serde_json::from_slice::<Value>(&fs::read(folder.join(name)).unwrap()).unwrap()
    };
    let cli = read("modavd-21349-2.json");
    let framework = read("MaaFramework.json");
    for fields in [&cli["connection"], &framework["adb"]] {
        assert_eq!(fields["adb_path"], json!(folder.join("adb")));
        assert_eq!(fields["address"], "emulator-21320");
    }
    assert_eq!(cli["instance_options"]["touch_mode"], "ADB");
    assert_eq!(framework["controller"]["name"], "ADB");
    assert!(framework.get("task").is_none());
}

#[test]
fn wrapper_filters_devices_and_refuses_other_transports_and_server_control() {
    let (dir, root, list, _) = setup();
    let adb = exported(&root, &list, dir.path()).join("adb");
    let run = |args: &[&str]| {
        Command::new(&adb)
            .env("ADB_SERVER_SOCKET", "tcp:localhost:5037")
            .env("ANDROID_SERIAL", "other")
            .env("ANDROID_ADB_SERVER_ADDRESS", "other")
            .env("ANDROID_ADB_SERVER_PORT", "5037")
            .args(args)
            .output()
            .unwrap()
    };
    let serial = "emulator-21320";
    for args in [&["devices"][..], &["devices", "-l"][..]] {
        assert_eq!(
            run(args).stdout,
            b"List of devices attached\nemulator-21320 device\n"
        );
    }
    assert!(run(&["connect", serial]).status.success());
    let literal = "one 'quoted' ; $HOME";
    assert_eq!(
        run(&["-s", serial, "exec-out", literal]).stdout,
        literal.as_bytes()
    );
    for args in [
        &["-s", "other", "get-state"][..],
        &["-s", serial, "kill-server"],
        &["-s", serial, "-P", "5037"],
        &["-H", "localhost", "devices"],
        &["-P", "5037", "devices"],
        &["kill-server"],
        &["start-server"],
        &["connect", "other"],
        &["connect", serial, "other"],
        &["devices", "-P", "5037"],
        &["shell", "id"],
        &[],
    ] {
        assert_eq!(run(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn edits_survive_but_slot_reuse_rebinding_and_binary_replacement_stop_the_wrapper() {
    let (dir, root, list, mut meta) = setup();
    let adb = exported(&root, &list, dir.path()).join("adb");
    let run = |value: &Value| {
        let path = root.join("edit");
        fs::write(&path, value.to_string()).unwrap();
        fs::rename(path, root.join("mas-avd.json")).unwrap();
        Command::new(&adb)
            .args(["-s", "emulator-21320", "get-state"])
            .output()
            .unwrap()
            .status
            .success()
    };
    meta["instances"]["2"]["title"] = "changed".into();
    assert!(run(&meta));
    for key in [
        "scriptAdbServerPort",
        "adbServerPort",
        "portBase",
        "sdkRoot",
    ] {
        let mut bad = meta.clone();
        bad[key] = 22222.into();
        assert!(!run(&bad));
    }
    let mut reused = meta.clone();
    reused["instances"]["2"]["createdAt"] = "new".into();
    assert!(!run(&reused));
    assert!(!run(&json!({})));
    let path = &list.adb_exe;
    fs::rename(path, path.with_extension("old")).unwrap();
    fs::write(path, FAKE).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!run(&meta));
}
