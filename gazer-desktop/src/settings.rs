//! Read the Speak keys from the Qt settings file.
//!
//! The path matches `AppSettings::defaultFilePath`: `%AppData%\Gazer\settings.json`.
//! This window only reads. The Qt app still writes the document.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gazer_core::{speak_settings_from_json, SpeakSettings};

/// Where the Speak keys came from. The settings are always usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpeakFile {
    Loaded,
    Missing,
    Unreadable,
}

pub(crate) struct SpeakLoad {
    pub settings: SpeakSettings,
    pub file: SpeakFile,
}

/// `%AppData%\Gazer\settings.json` when `appdata` is the roaming AppData folder.
pub(crate) fn settings_path_in(appdata: &Path) -> PathBuf {
    appdata.join("Gazer").join("settings.json")
}

/// Speak keys from the roaming settings file, or the Qt defaults.
pub(crate) fn load_speak_settings() -> SpeakLoad {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return fallback(SpeakFile::Missing);
    };
    load_from_path(&settings_path_in(Path::new(&appdata)))
}

pub(crate) fn load_from_path(path: &Path) -> SpeakLoad {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return fallback(SpeakFile::Missing),
        Err(_) => return fallback(SpeakFile::Unreadable),
    };
    match speak_settings_from_json(&text) {
        Ok(settings) => SpeakLoad {
            settings,
            file: SpeakFile::Loaded,
        },
        Err(_) => fallback(SpeakFile::Unreadable),
    }
}

fn fallback(file: SpeakFile) -> SpeakLoad {
    SpeakLoad {
        settings: SpeakSettings::default(),
        file,
    }
}

#[cfg(test)]
mod tests {
    use super::{load_from_path, settings_path_in, SpeakFile};
    use std::fs;
    use std::path::Path;

    #[test]
    fn the_settings_file_sits_under_gazer_in_appdata() {
        let appdata = Path::new("appdata");
        assert_eq!(
            settings_path_in(appdata),
            appdata.join("Gazer").join("settings.json")
        );
    }

    #[test]
    fn a_missing_file_uses_defaults_and_a_file_supplies_the_dialect() {
        let dir = std::env::temp_dir().join(format!(
            "gazer-desktop-settings-{}-missing",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp");
        let missing = load_from_path(&settings_path_in(&dir));
        assert_eq!(missing.file, SpeakFile::Missing);
        assert_eq!(missing.settings.dialect, "American");

        let file = dir.join("settings.json");
        fs::write(
            &file,
            r#"{"harperDialect":"British","dwellSequence":[1200]}"#,
        )
        .expect("write");
        let loaded = load_from_path(&file);
        assert_eq!(loaded.file, SpeakFile::Loaded);
        assert_eq!(loaded.settings.dialect, "British");
        assert!(loaded.settings.compose_predictions);

        fs::write(&file, "not json").expect("write");
        let bad = load_from_path(&file);
        assert_eq!(bad.file, SpeakFile::Unreadable);
        assert_eq!(bad.settings.dialect, "American");
        let _ = fs::remove_dir_all(&dir);
    }
}
