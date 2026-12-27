//! Only known PlayCover application metadata is read, after a user opens the importer.
//! No PlayCover path, URL, package argument or login data comes from an Info.plist.
use crate::model::{Id, StartMode, Translate, size, valid_id};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Arknights,
    Endfield,
    Reverse,
}

impl Game {
    pub const ALL: [Self; 3] = [Self::Arknights, Self::Endfield, Self::Reverse];

    pub fn name(self, t: Translate) -> &'static str {
        match self {
            Self::Arknights => t("明日方舟", "Arknights"),
            Self::Endfield => t("明日方舟：终末地", "Arknights: Endfield"),
            Self::Reverse => t("重返未来：1999", "Reverse: 1999"),
        }
    }

    fn bundle(self) -> &'static str {
        match self {
            Self::Arknights => "com.hypergryph.arknights",
            Self::Endfield => "com.hypergryph.endfield",
            Self::Reverse => "com.bluepoch.m.reverse1999",
        }
    }

    pub fn package(self) -> &'static str {
        match self {
            Self::Reverse => "com.shenlan.m.reverse1999",
            _ => self.bundle(),
        }
    }

    pub fn for_package(target: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.package() == target)
    }

    pub fn handoff_status(self, t: Translate) -> &'static str {
        match self {
            Self::Endfield => t(
                "新设备默认需要短信验证，无法保留 PlayCover 登录状态。",
                "New devices require SMS verification by default. PlayCover sign-in cannot be transferred.",
            ),
            _ => t(
                "暂未确认官方支持跨平台转移登录状态，无法免登录迁移。",
                "No verified cross-platform sign-in transfer is available for this game.",
            ),
        }
    }

    pub fn publisher(self) -> &'static str {
        match self {
            Self::Arknights => "ak.hypergryph.com",
            Self::Endfield => "launcher.hypergryph.com",
            Self::Reverse => "d.bluepoch.com",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::Arknights => "https://ak.hypergryph.com/downloads/android_lastest",
            Self::Endfield => "https://launcher.hypergryph.com/game/latest/6LL0KJuqHBVz33WK/1/1",
            Self::Reverse => "https://d.bluepoch.com/prepage/Reverse1999_Bluepoch_1006.apk",
        }
    }

    // Never ask curl to follow arbitrary Location headers. Only the publisher's
    // exact launcher endpoint and its per-game Android CDN path are permitted.
    pub fn redirect(self, url: &str) -> bool {
        let prefix = match self {
            Self::Arknights
                if url == "https://launcher.hypergryph.com/game/latest/GzD1CpaWgmSq1wew/1/1" =>
            {
                return true;
            }
            Self::Arknights => "https://ak.hycdn.cn/GzD1CpaWgmSq1wew/",
            Self::Endfield => "https://beyond.hycdn.cn/6LL0KJuqHBVz33WK/",
            Self::Reverse => return false,
        };
        let Some(path) = url.split('?').next().and_then(|p| p.strip_prefix(prefix)) else {
            return false;
        };
        url.len() <= 4096
            && url.bytes().all(|b| b.is_ascii_graphic())
            && !url.contains(['\\', '#', '"'])
            && path.contains("/Android/")
            && !path.contains(['%', ':'])
            && !path.split('/').any(|p| matches!(p, "." | ".."))
            && path.ends_with(".apk")
    }
}

fn matches_bundle(path: &Path, id: &str) -> bool {
    let Ok(st) = fs::symlink_metadata(path) else {
        return false;
    };
    if !st.is_file() || st.len() > 1024 * 1024 || st.nlink() != 1 {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    if !file
        .metadata()
        .is_ok_and(|f| (f.dev(), f.ino()) == (st.dev(), st.ino()))
    {
        return false;
    }
    Command::new("/usr/bin/plutil")
        .env_clear()
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-", "-"])
        .stdin(file)
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| {
            o.status.success() && o.stdout.strip_suffix(b"\n").unwrap_or(&o.stdout) == id.as_bytes()
        })
}

pub fn discover(home: &Path) -> Result<Vec<Game>, ()> {
    let root = home
        .canonicalize()
        .map_err(|_| ())?
        .join("Library/Containers/io.playcover.PlayCover/Applications");
    match root.canonicalize() {
        Ok(actual) if actual == root && root.is_dir() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        _ => return Err(()),
    }
    let mut games = Vec::new();
    for game in Game::ALL {
        let app = root.join(format!("{}.app", game.bundle()));
        match fs::symlink_metadata(&app) {
            Ok(m) if m.is_dir() && matches_bundle(&app.join("Info.plist"), game.bundle()) => {
                games.push(game)
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Err(()),
            _ => {}
        }
    }
    Ok(games)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Official,
    Local(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Starting,
    Checking,
    Downloading(u64),
    Installing,
    Launching,
}

impl Progress {
    pub fn label(self, t: Translate) -> String {
        match self {
            Self::Starting => t("正在启动 Android", "Starting Android"),
            Self::Checking => t("正在检查实例中的游戏", "Checking installed games"),
            Self::Downloading(bytes) => {
                return format!(
                    "{} · {}",
                    t("正在从官网下载", "Downloading from publisher"),
                    size(bytes)
                );
            }
            Self::Installing => t("正在核对包名并安装", "Checking package and installing"),
            Self::Launching => t("正在启动游戏", "Launching game"),
        }
        .to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Shortcut {
    pub index: Id,
    pub target: String,
    pub mode: StartMode,
}

impl Shortcut {
    pub fn package(&self) -> &str {
        self.target.split('/').next().unwrap_or_default()
    }

    pub fn valid(&self) -> bool {
        // Same grammar as Manager's ParseAppTarget. Treat preferences as untrusted.
        fn identifier(part: &str, class: bool) -> bool {
            let mut bytes = part.bytes();
            bytes
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || class && b == b'_')
                && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }
        let package = self.package();
        valid_id(self.index)
            && package.len() <= 255
            && package.contains('.')
            && package.split('.').all(|p| identifier(p, false))
            && self.target.split_once('/').is_none_or(|(_, activity)| {
                activity.len() <= 255
                    && activity
                        .strip_prefix('.')
                        .unwrap_or(activity)
                        .split('.')
                        .all(|p| identifier(p, true))
            })
    }

    pub fn label(&self, t: Translate) -> &str {
        Game::for_package(&self.target).map_or(&self.target, |game| game.name(t))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct SavedGame {
    pub workspace: (u64, u64),
    pub shortcut: Shortcut,
}

// A damaged or unsupported shortcut must not reset the workspace or other preferences.
pub fn load_shortcuts<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SavedGame>, D::Error> {
    let mut games = Vec::new();
    if let serde_json::Value::Array(values) = serde_json::Value::deserialize(d)? {
        for value in values {
            if let Ok(saved) = serde_json::from_value::<SavedGame>(value) {
                SavedGame::save(&mut games, saved.workspace, saved.shortcut);
            }
        }
    }
    Ok(games)
}

impl SavedGame {
    pub fn save(list: &mut Vec<Self>, workspace: (u64, u64), shortcut: Shortcut) {
        if !shortcut.valid() {
            return;
        }
        list.retain(|g| {
            g.workspace != workspace
                || g.shortcut.index != shortcut.index
                || g.shortcut.target != shortcut.target
        });
        list.push(Self {
            workspace,
            shortcut,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn shortcut(target: &str) -> Shortcut {
        Shortcut {
            index: 2,
            mode: StartMode::Headless,
            target: target.into(),
        }
    }

    #[test]
    fn shortcut_grammar_never_accepts_paths_or_arguments() {
        for target in ["com.example", "app.game/.Main", "a.b/a.b._Init42"] {
            assert!(shortcut(target).valid());
        }
        for target in [
            "",
            "noDot",
            "a..b",
            "a._b",
            "x.1a",
            "a.b/",
            "a.b/.1A",
            "app.game/A/B",
            "a.b/../app",
            "a.b/.A$B",
            "--root=x.y",
            "a.b --wait",
            "a.b\n",
            "a.b;id",
        ] {
            assert!(!shortcut(target).valid(), "{target}");
        }
        assert!(!shortcut(&format!("com.{}", "a".repeat(252))).valid());
        assert!(
            !Shortcut {
                index: 5,
                ..shortcut("app.game")
            }
            .valid()
        );
    }

    #[test]
    fn games_are_local_to_workspace_and_slot_and_do_not_persist_source() {
        let mut rows = Vec::new();
        let game = shortcut("com.example.game/.Main");
        for workspace in [(1, 1), (1, 2)] {
            SavedGame::save(&mut rows, workspace, game.clone());
        }
        SavedGame::save(
            &mut rows,
            (1, 1),
            Shortcut {
                index: 3,
                ..game.clone()
            },
        );
        SavedGame::save(
            &mut rows,
            (1, 1),
            Shortcut {
                mode: StartMode::Windowed,
                ..game
            },
        );
        SavedGame::save(&mut rows, (1, 1), shortcut("--help"));
        assert_eq!(rows.len(), 3);
        let json = serde_json::to_value(&rows[2]).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"workspace":[1,1],"shortcut":{
            "target":"com.example.game/.Main","index":2,"mode":"windowed"}})
        );
    }

    #[test]
    fn only_known_exact_bundle_metadata_is_accepted() {
        let home = tempfile::tempdir().unwrap();
        let root = home
            .path()
            .join("Library/Containers/io.playcover.PlayCover/Applications");
        assert!(discover(home.path()).unwrap().is_empty());
        let game = Game::Reverse;
        let app = root.join(format!("{}.app", game.bundle()));
        fs::create_dir_all(&app).unwrap();
        let info = app.join("Info.plist");
        let plist = format!(
            "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{}</string></dict></plist>",
            game.bundle()
        );
        fs::write(&info, plist.replace(game.bundle(), "com.example.fake")).unwrap();
        assert!(discover(home.path()).unwrap().is_empty());
        fs::write(&info, &plist).unwrap();
        assert_eq!(discover(home.path()).unwrap(), vec![game]);
        assert_ne!(game.package(), game.bundle());
        fs::remove_file(&info).unwrap();
        let outside = home.path().join("outside");
        fs::write(&outside, plist).unwrap();
        symlink(&outside, &info).unwrap();
        assert!(discover(home.path()).unwrap().is_empty());
        fs::remove_file(&info).unwrap();
        fs::write(&info, vec![0; 1024 * 1024 + 1]).unwrap();
        assert!(discover(home.path()).unwrap().is_empty());
        fs::rename(&app, home.path().join("moved")).unwrap();
        symlink(home.path().join("moved"), &app).unwrap();
        assert!(discover(home.path()).unwrap().is_empty());
    }

    #[test]
    fn publisher_redirects_are_scoped_to_one_game() {
        let cdn = "https://ak.hycdn.cn/GzD1CpaWgmSq1wew/80/package/1/1/Android/test.apk";
        assert!(Game::Arknights.redirect(cdn));
        assert!(!Game::Endfield.redirect(cdn));
        assert!(!Game::Reverse.redirect(cdn));
        for bad in [
            "http://",
            "https://ak.hycdn.cn.evil.invalid/",
            "https://ak.hycdn.cn@evil.invalid/",
        ] {
            assert!(!Game::Arknights.redirect(&cdn.replace("https://ak.hycdn.cn/", bad)));
        }
        for path in [
            "../test.apk",
            "%2E%2E/test.apk",
            "unsafe\\name.apk",
            "test.html",
            "a\nb.apk",
        ] {
            assert!(!Game::Arknights.redirect(&cdn.replace("test.apk", path)));
        }
        for game in Game::ALL {
            assert!(
                game.url()
                    .starts_with(&format!("https://{}/", game.publisher()))
            );
            assert!(shortcut(game.package()).valid());
            assert_eq!(Game::for_package(game.package()), Some(game));
        }
    }
}
