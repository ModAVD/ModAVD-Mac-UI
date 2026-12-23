use crate::model::*;
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub struct Launch {
    pub prefs: Preferences,
    pub file: Option<PathBuf>,
}

impl Launch {
    pub fn read() -> Self {
        let mut args = env::args_os().skip(1);
        let mut root = env::var_os("MODAVD_ROOT")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        let mut demo = false;
        while let Some(key) = args.next() {
            if key == "--demo" {
                demo = true;
            } else if key == "--root" {
                root = Some(PathBuf::from(args.next().unwrap_or_default()));
            } else if let Some(path) = key.to_str().and_then(|k| k.strip_prefix("--root=")) {
                root = Some(path.into());
            }
        }
        let file = env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Library/Application Support/ModAVD/mac-ui.json"));
        let mut prefs: Preferences = file
            .as_ref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();

        // Explicit launch arguments must not replace the Finder default.
        if demo || root.is_some() {
            prefs.workspace = if demo { None } else { root };
            prefs.selected = None;
            return Self { prefs, file: None };
        }
        // Only an explicit selection can authorize a workspace. Never trust
        // a random sibling sdk/ just because the app was moved next to it.
        Self { prefs, file }
    }
}

pub fn save(file: &Path, prefs: &Preferences) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap())?;
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        out.write_all(&serde_json::to_vec(prefs)?)?;
        out.sync_all()?;
        fs::rename(&tmp, file)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
