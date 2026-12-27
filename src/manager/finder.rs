//! Local builds only. A Finder launch can reuse a reference issued by the
//! trusted packager on this Mac. It never creates a binding or searches a
//! workspace. Manager and NextDisplay still authenticate each other.
use super::Cli;
use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};

fn system_value(tool: &str, option: &str) -> Option<String> {
    let out = Command::new(tool).env_clear().arg(option).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8(out.stdout).ok()?.trim_end().to_owned())
}

fn private_file(path: &Path, uid: u32) -> Option<(fs::File, fs::Metadata)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let st = file.metadata().ok()?;
    (st.is_file() && st.uid() == uid && st.mode() & 0o7777 == 0o600 && st.nlink() == 1)
        .then_some((file, st))
}

fn lookup(root: &Path, uid: u32, serial: &str) -> Option<OsString> {
    if !(19..=20).contains(&serial.len()) || !serial.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let dir = fs::symlink_metadata(root).ok()?;
    if !dir.is_dir() || dir.uid() != uid || dir.mode() & 0o7777 != 0o700 {
        return None;
    }
    let (index, st) = private_file(&root.join(format!("mv.ui.{serial}")), uid)?;
    let mut text = String::new();
    let n = index.take(128).read_to_string(&mut text).ok()?;
    if n >= 128 || n as u64 != st.len() {
        return None;
    }
    let mut fields = text.strip_suffix('\n')?.split(' ');
    let label = fields.next()?;
    if label.len() != 16 || !label.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f')) {
        return None;
    }
    let (_, peer) = private_file(&root.join(format!("mv.peer.{label}")), uid)?;
    if fields.next()? != peer.dev().to_string()
        || fields.next()? != peer.ino().to_string()
        || fields.next().is_some()
        || peer.len() != 82
    {
        return None;
    }
    Some(label.into())
}

pub(super) fn registered(cli: &Cli) -> Option<OsString> {
    let serial = option_env!("MODAVD_LOCAL_BUILD_NUMBER")?;
    if !cli.path.ends_with("Contents/Resources/Tools/modavd") {
        return None;
    }
    let uid = system_value("/usr/bin/id", "-u")?.parse().ok()?;
    let root = PathBuf::from(system_value("/usr/bin/getconf", "DARWIN_USER_TEMP_DIR")?)
        .canonicalize()
        .ok()?;
    if !root.starts_with("/private/var/folders") {
        return None;
    }
    lookup(&root, uid, serial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn only_exact_private_registration_and_original_peer_are_usable() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        let uid = root.metadata().unwrap().uid();
        let serial = "1234567890123456789";
        let label = "a1b2c3d4e5f67890";
        let index = root.join(format!("mv.ui.{serial}"));
        let peer = root.join(format!("mv.peer.{label}"));
        let get = || lookup(root, uid, serial);
        assert!(get().is_none());
        fs::write(&peer, [b'a'; 82]).unwrap();
        fs::set_permissions(&peer, fs::Permissions::from_mode(0o600)).unwrap();
        let st = peer.metadata().unwrap();
        let valid = format!("{label} {} {}\n", st.dev(), st.ino());
        fs::write(&index, &valid).unwrap();
        fs::set_permissions(&index, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(get(), Some(label.into()));
        assert!(lookup(root, uid + 1, serial).is_none());
        assert!(lookup(root, uid, "../1234567890123456789").is_none());
        assert!(lookup(root, uid, "1234567890123456790").is_none());
        for bad in [
            "short".into(),
            valid.trim().into(),
            valid.to_uppercase(),
            format!("{valid}extra\n"),
            "x".repeat(129),
        ] {
            fs::write(&index, bad).unwrap();
            assert!(get().is_none());
        }
        fs::write(&index, valid.as_bytes()).unwrap();
        fs::set_permissions(&index, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(get().is_none());
        fs::set_permissions(&index, fs::Permissions::from_mode(0o600)).unwrap();
        fs::hard_link(&index, root.join("copy")).unwrap();
        assert!(get().is_none());
        fs::remove_file(root.join("copy")).unwrap();
        fs::rename(&index, root.join("moved")).unwrap();
        symlink(root.join("moved"), &index).unwrap();
        assert!(get().is_none());
        fs::remove_file(&index).unwrap();
        fs::rename(root.join("moved"), &index).unwrap();
        assert!(get().is_some());
        fs::rename(&peer, root.join("old")).unwrap();
        fs::write(&peer, [b'a'; 82]).unwrap();
        fs::set_permissions(&peer, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(get().is_none());
    }
}
