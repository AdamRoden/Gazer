//! Bundled resources next to the executable, then the repo for a dev run.
//!
//! User files live in `%APPDATA%\Gazer` on Windows. Elsewhere they use
//! `$XDG_CONFIG_HOME/Gazer`, then `$HOME/.config/Gazer`.

use std::path::{Path, PathBuf};

/// First directory that holds shipped `layouts/`, `icons/`, or `predict/`.
pub fn resource_root() -> PathBuf {
    resource_root_from(&resource_candidates())
}

/// `resources/layouts`, or a sibling `layouts` folder next to the executable.
pub fn layouts_dir() -> PathBuf {
    first_existing_dir(&[
        resource_root().join("layouts"),
        exe_dir().map(|dir| dir.join("layouts")).unwrap_or_default(),
    ])
    .unwrap_or_else(|| resource_root().join("layouts"))
}

/// One shipped page XML. User layouts win when that file exists.
pub fn layout_file(id: &str) -> PathBuf {
    let name = format!("{id}.xml");
    let user = user_layouts_dir().join(&name);
    if user.is_file() {
        return user;
    }
    layouts_dir().join(name)
}

pub fn icons_svg_dir() -> PathBuf {
    first_existing_dir(&[
        resource_root().join("icons").join("svg"),
        resource_root().join("icons"),
        exe_dir()
            .map(|dir| dir.join("icons").join("svg"))
            .unwrap_or_default(),
    ])
    .unwrap_or_else(|| resource_root().join("icons").join("svg"))
}

pub fn predict_ranks() -> PathBuf {
    first_existing_file(&[
        resource_root().join("predict").join("word-ranks.txt"),
        exe_dir()
            .map(|dir| dir.join("predict").join("word-ranks.txt"))
            .unwrap_or_default(),
    ])
    .unwrap_or_else(|| resource_root().join("predict").join("word-ranks.txt"))
}

pub fn mapping_default() -> PathBuf {
    first_existing_file(&[
        resource_root().join("mappings").join("default.json"),
        exe_dir()
            .map(|dir| dir.join("mappings").join("default.json"))
            .unwrap_or_default(),
    ])
    .unwrap_or_else(|| resource_root().join("mappings").join("default.json"))
}

/// Shipped `resources/models/head.obj` for the Head settings preview.
pub fn head_model() -> PathBuf {
    first_existing_file(&[
        resource_root().join("models").join("head.obj"),
        exe_dir()
            .map(|dir| dir.join("resources").join("models").join("head.obj"))
            .unwrap_or_default(),
        exe_dir()
            .map(|dir| dir.join("models").join("head.obj"))
            .unwrap_or_default(),
    ])
    .unwrap_or_else(|| resource_root().join("models").join("head.obj"))
}

/// `%APPDATA%\Gazer`, or the XDG/HOME fallback. Creates the folder when missing.
pub fn user_root() -> PathBuf {
    let dir = user_root_from(
        std::env::var_os("APPDATA").as_deref(),
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
        cfg!(windows),
    );
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn settings_file() -> PathBuf {
    user_root().join("settings.json")
}

pub fn spoken_lines() -> PathBuf {
    user_root().join("spoken-lines.txt")
}

pub fn user_layouts_dir() -> PathBuf {
    let dir = user_root().join("layouts");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn eleven_secret() -> PathBuf {
    user_root().join("secrets").join("eleven.dpapi")
}

/// `%APPDATA%\Gazer\speech`, matching Qt `ElevenClient::speechDir`.
pub fn speech_dir() -> PathBuf {
    let dir = user_root().join("speech");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// `%LOCALAPPDATA%\Gazer\crashes`, matching Qt `AppDirs::crashDir`.
pub fn crash_dir() -> PathBuf {
    crate::crash_dump::crash_dir()
}

/// `%LOCALAPPDATA%\Gazer\logs`, matching the Qt session log folder.
pub fn log_dir() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(user_root);
    let dir = root.join("Gazer").join("logs");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn guard_beat() -> PathBuf {
    user_root().join("gazer-desktop-beat")
}

pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

fn resource_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = exe_dir() {
        out.push(dir.join("resources"));
        out.push(dir.clone());
        out.push(dir.join("..").join("resources"));
        out.push(dir.join("..").join("..").join("resources"));
        out.push(dir.join("..").join("..").join("..").join("resources"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("resources"));
        out.push(cwd.join("..").join("resources"));
        out.push(cwd);
    }
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources"));
    out
}

fn resource_root_from(candidates: &[PathBuf]) -> PathBuf {
    for candidate in candidates {
        if looks_like_resources(candidate) {
            return lexical(candidate);
        }
    }
    candidates
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("resources"))
}

fn looks_like_resources(dir: &Path) -> bool {
    dir.join("layouts").is_dir()
        || dir.join("icons").is_dir()
        || dir.join("predict").is_dir()
        || dir.join("mappings").is_dir()
}

fn first_existing_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|path| !path.as_os_str().is_empty() && path.is_dir())
        .map(|path| lexical(path))
}

fn first_existing_file(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|path| !path.as_os_str().is_empty() && path.is_file())
        .map(|path| lexical(path))
}

fn user_root_from(
    appdata: Option<&std::ffi::OsStr>,
    xdg: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
    windows: bool,
) -> PathBuf {
    if windows {
        if let Some(appdata) = appdata {
            return PathBuf::from(appdata).join("Gazer");
        }
    }
    if let Some(xdg) = xdg {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("Gazer");
        }
    }
    if let Some(home) = home {
        return PathBuf::from(home).join(".config").join("Gazer");
    }
    if let Some(appdata) = appdata {
        return PathBuf::from(appdata).join("Gazer");
    }
    std::env::temp_dir().join("Gazer")
}

fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{crash_dir, looks_like_resources, resource_root_from, user_root_from};
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn windows_user_root_uses_appdata() {
        let root = user_root_from(
            Some("C:\\Users\\a\\AppData\\Roaming".as_ref()),
            None,
            None,
            true,
        );
        assert_eq!(
            root,
            PathBuf::from("C:\\Users\\a\\AppData\\Roaming").join("Gazer")
        );
    }

    #[test]
    fn unix_user_root_prefers_xdg_then_home() {
        let xdg = user_root_from(
            None,
            Some("/tmp/xdg".as_ref()),
            Some("/home/a".as_ref()),
            false,
        );
        assert_eq!(xdg, PathBuf::from("/tmp/xdg").join("Gazer"));
        let home = user_root_from(None, None, Some("/home/a".as_ref()), false);
        assert_eq!(home, PathBuf::from("/home/a").join(".config").join("Gazer"));
        let _ = crash_dir();
    }

    #[test]
    fn resource_root_picks_the_first_folder_with_layouts() {
        let dir = std::env::temp_dir().join(format!("gazer-paths-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let layouts = dir.join("bundle").join("layouts");
        fs::create_dir_all(&layouts).expect("temp layouts");
        let miss = dir.join("empty");
        fs::create_dir_all(&miss).expect("temp empty");
        let picked = resource_root_from(&[miss, dir.join("bundle")]);
        assert!(looks_like_resources(&picked));
        assert!(picked.ends_with("bundle"));
        let _ = fs::remove_dir_all(&dir);
    }
}
