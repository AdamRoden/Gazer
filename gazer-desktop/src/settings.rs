//! Speak keys in the Qt settings file.
//!
//! The path matches `AppSettings::defaultFilePath`: `%AppData%\Gazer\settings.json`.
//! Save patches those keys in an existing file. It does not create the file, and
//! the Qt app still writes every other key. Head-pose maps stay in Qt.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use eframe::egui;
use gazer_core::{
    canonical_harper_dialect, normalize_harper_dictionary, normalize_harper_replacements,
    patch_speak_settings, speak_settings_from_json, HarperReplacement, SpeakSettings,
    HARPER_DIALECTS,
};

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

/// Roaming `settings.json`, when AppData is set.
pub(crate) fn settings_file() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(settings_path_in(Path::new(&appdata)))
}

/// Text buffers for the dictionary and the abbreviation list.
pub(crate) struct SpeakDraft {
    pub dictionary: String,
    pub replacements: String,
}

impl SpeakDraft {
    pub(crate) fn from_settings(settings: &SpeakSettings) -> Self {
        Self {
            dictionary: settings.dictionary.join("\n"),
            replacements: settings
                .replacements
                .iter()
                .map(|rule| format!("{} -> {}", rule.from, rule.to))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

/// Draw the Speak keys. Returns true when the dialect or dictionary changed.
pub(crate) fn speak_form(
    ui: &mut egui::Ui,
    settings: &mut SpeakSettings,
    draft: &mut SpeakDraft,
) -> bool {
    let mut worker = false;
    ui.heading("Speak settings");
    ui.label("Head pose and the other boards stay in the Qt app. Save patches an existing settings.json.");
    ui.checkbox(&mut settings.compose_predictions, "Word predictions");
    ui.checkbox(&mut settings.harper_enabled, "Grammar checker");
    let mut dialect = settings.dialect.clone();
    let picked = egui::ComboBox::from_id_salt("speak-dialect")
        .selected_text(&dialect)
        .show_ui(ui, |ui| {
            let mut changed = false;
            for name in HARPER_DIALECTS {
                if ui
                    .selectable_value(&mut dialect, (*name).to_string(), name)
                    .changed()
                {
                    changed = true;
                }
            }
            changed
        })
        .inner
        .unwrap_or(false);
    if picked {
        settings.dialect = canonical_harper_dialect(&dialect).to_string();
        worker = true;
    }
    ui.checkbox(&mut settings.spelling, "Spelling");
    ui.checkbox(&mut settings.grammar, "Grammar");
    ui.checkbox(&mut settings.capitalization, "Capitalization");
    ui.checkbox(&mut settings.punctuation, "Punctuation");
    ui.checkbox(&mut settings.style, "Style");
    ui.label("Dictionary, one word per line");
    if ui
        .add(
            egui::TextEdit::multiline(&mut draft.dictionary)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        let words = draft
            .dictionary
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>();
        settings.dictionary = normalize_harper_dictionary(&words);
        worker = true;
    }
    ui.label("Abbreviations, one per line: brb -> be right back");
    if ui
        .add(
            egui::TextEdit::multiline(&mut draft.replacements)
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        settings.replacements =
            normalize_harper_replacements(&parse_replacements(&draft.replacements));
    }
    worker
}

fn parse_replacements(text: &str) -> Vec<HarperReplacement> {
    text.lines()
        .filter_map(|line| {
            let (from, to) = line.split_once("->")?;
            let from = from.trim();
            if from.is_empty() {
                return None;
            }
            Some(HarperReplacement {
                from: from.to_string(),
                to: to.trim().to_string(),
            })
        })
        .collect()
}

/// Patch Speak keys into an existing document. A missing file is left missing.
pub(crate) fn save_speak_settings(path: &Path, settings: &SpeakSettings) -> Result<(), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err("No settings.json yet. The Qt app creates that file.".to_string());
        }
        Err(err) => return Err(err.to_string()),
    };
    let patched = patch_speak_settings(&text, settings)?;
    fs::write(path, patched).map_err(|err| err.to_string())
}

/// `%AppData%\Gazer\spoken-lines.txt`. One utterance per line.
pub(crate) fn spoken_lines_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(Path::new(&appdata).join("Gazer").join("spoken-lines.txt"))
}

/// Load the saved lines into the shared phrase bank. Once per process.
pub(crate) fn load_spoken_lines() {
    use std::sync::OnceLock;
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let Some(path) = spoken_lines_path() else {
            return;
        };
        let Ok(text) = fs::read_to_string(path) else {
            return;
        };
        gazer_predict::load_user_lines(&text);
    });
}

/// Append one utterance. The bank teaches itself only the newest lines on load.
pub(crate) fn append_spoken_line(text: &str) {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return;
    }
    let Some(path) = spoken_lines_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    use std::io::Write;
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = writeln!(file, "{line}");
}

fn fallback(file: SpeakFile) -> SpeakLoad {
    SpeakLoad {
        settings: SpeakSettings::default(),
        file,
    }
}

#[cfg(test)]
mod tests {
    use super::{load_from_path, save_speak_settings, settings_path_in, SpeakFile};
    use gazer_core::SpeakSettings;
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

    #[test]
    fn a_save_patches_speak_keys_and_leaves_the_rest() {
        let dir = std::env::temp_dir().join(format!(
            "gazer-desktop-settings-{}-save",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp");
        let file = dir.join("settings.json");
        let missing = file.join("nope");
        assert!(save_speak_settings(&missing, &SpeakSettings::default()).is_err());
        fs::write(
            &file,
            r#"{"dwellSequence":[1200],"harperDialect":"British"}"#,
        )
        .expect("write");
        let settings = SpeakSettings {
            dialect: "Canadian".to_string(),
            compose_predictions: false,
            ..SpeakSettings::default()
        };
        save_speak_settings(&file, &settings).expect("save");
        let text = fs::read_to_string(&file).expect("read");
        let loaded = load_from_path(&file);
        assert_eq!(loaded.settings.dialect, "Canadian");
        assert!(!loaded.settings.compose_predictions);
        assert!(text.contains("1200"));
        let _ = fs::remove_dir_all(&dir);
    }
}
