//! Speak-page state: soundboard, edit mode, live sheets, and history.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gazer_core::page::PageDocument;
use gazer_core::{
    decode_name, files_browser_page, history_page, item_edit_page, styles_page, tags_page,
    voices_page, FileChoice, HistoryChoice, ItemEditDraft, Soundboard, SoundboardButton,
    VoiceChoice, BUILTIN_STYLES, DEFAULT_STYLE_FAVORITES, DEFAULT_TAGS, LIVE_FILES, LIVE_HISTORY,
    LIVE_ITEM_EDIT, LIVE_STYLES, LIVE_TAGS, LIVE_VOICES,
};

use crate::paths;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryItem {
    pub id: String,
    pub phrase: String,
    pub when: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCapture {
    None,
    Phrase,
    Topic,
    Style,
    Tag,
}

/// File-browser job: Speak boards or Settings import/export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileJob {
    Speak,
    Settings,
}

/// Yes/No confirm on the file browser. Yes is the only step that reads or writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileConfirm {
    None,
    Merge,
    Import,
    Export,
}

#[derive(Debug, Clone)]
pub struct ComposeState {
    pub board: Soundboard,
    pub edit_mode: bool,
    pub edit_id: String,
    pub board_note: String,
    pub voice_query: String,
    pub voice_gender: String,
    pub voice_lang: String,
    pub voice_page: usize,
    pub style_query: String,
    pub style_page: usize,
    pub style_names: Vec<String>,
    pub style_favorites: Vec<String>,
    pub tag_query: String,
    pub tag_page: usize,
    pub tag_names: Vec<String>,
    pub tag_favorites: Vec<String>,
    pub history_query: String,
    pub history_page: usize,
    pub history_clear_arm: bool,
    pub history: Vec<HistoryItem>,
    pub naming: NameCapture,
    pub name_backup: String,
    pub name_phrase_field: bool,
    pub draft: ItemEditDraft,
    pub files_export: bool,
    pub files_dir: PathBuf,
    pub files_page: usize,
    pub files_name: String,
    pub pending_import: String,
    pub files_back: Vec<PathBuf>,
    pub files_forward: Vec<PathBuf>,
    pub files_job: FileJob,
    pub files_confirm: FileConfirm,
    pub sheet_dirty: bool,
    pub open_sheet: Option<String>,
}

impl Default for ComposeState {
    fn default() -> Self {
        Self {
            board: Soundboard::starters(),
            edit_mode: false,
            edit_id: String::new(),
            board_note: String::new(),
            voice_query: String::new(),
            voice_gender: String::new(),
            voice_lang: String::new(),
            voice_page: 0,
            style_query: String::new(),
            style_page: 0,
            style_names: BUILTIN_STYLES.iter().map(|s| (*s).to_string()).collect(),
            style_favorites: DEFAULT_STYLE_FAVORITES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            tag_query: String::new(),
            tag_page: 0,
            tag_names: DEFAULT_TAGS.iter().map(|s| (*s).to_string()).collect(),
            tag_favorites: DEFAULT_TAGS.iter().map(|s| (*s).to_string()).collect(),
            history_query: String::new(),
            history_page: 0,
            history_clear_arm: false,
            history: Vec::new(),
            naming: NameCapture::None,
            name_backup: String::new(),
            name_phrase_field: false,
            draft: ItemEditDraft {
                topic: false,
                name: String::new(),
                phrase: String::new(),
                icon: String::new(),
                color: String::new(),
                border: String::new(),
                picking_icons: false,
                icon_row: 0,
            },
            files_export: false,
            files_dir: paths::user_root(),
            files_page: 0,
            files_name: String::new(),
            pending_import: String::new(),
            files_back: Vec::new(),
            files_forward: Vec::new(),
            files_job: FileJob::Speak,
            files_confirm: FileConfirm::None,
            sheet_dirty: false,
            open_sheet: None,
        }
    }
}

impl ComposeState {
    pub fn load() -> Self {
        let mut state = Self::default();
        let path = boards_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            state.board = Soundboard::from_json(&raw);
        } else {
            let _ = state.save();
        }
        state
    }

    pub fn save(&self) -> Result<(), String> {
        let path = boards_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, self.board.to_json()).map_err(|err| err.to_string())
    }

    pub fn topic_id(&self) -> &str {
        &self.board.active_topic_id
    }

    pub fn remember_history(&mut self, phrase: &str) {
        let phrase = phrase.trim();
        if phrase.is_empty() {
            return;
        }
        self.history.retain(|item| item.phrase != phrase);
        self.history.insert(
            0,
            HistoryItem {
                id: self.history.len().to_string() + &now_stamp(),
                phrase: phrase.to_string(),
                when: "Just now".to_string(),
            },
        );
        self.history.truncate(40);
    }

    pub fn mark_sheet(&mut self, id: &str) {
        self.open_sheet = Some(id.to_string());
        self.sheet_dirty = true;
    }

    pub fn close_sheet(&mut self) {
        self.open_sheet = None;
        self.sheet_dirty = true;
        self.naming = NameCapture::None;
        self.name_phrase_field = false;
        self.draft.picking_icons = false;
    }

    /// True when keyboard keys should edit a sheet query, name, or file name.
    #[must_use]
    pub fn captures_keys(&self) -> bool {
        self.naming != NameCapture::None
            || matches!(
                self.open_sheet.as_deref(),
                Some(LIVE_VOICES | LIVE_STYLES | LIVE_TAGS | LIVE_HISTORY | LIVE_FILES)
            )
    }

    /// Phrase-box text while naming a topic, phrase, style, tag, or file.
    #[must_use]
    pub fn capture_display(&self) -> Option<String> {
        match self.naming {
            NameCapture::Phrase | NameCapture::Topic => Some(if self.name_phrase_field {
                self.draft.phrase.clone()
            } else {
                self.draft.name.clone()
            }),
            NameCapture::Style | NameCapture::Tag => Some(self.name_backup.clone()),
            NameCapture::None if self.open_sheet.as_deref() == Some(LIVE_FILES) => {
                Some(self.files_name.clone())
            }
            NameCapture::None => None,
        }
    }

    pub fn type_capture(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.naming {
            NameCapture::Phrase | NameCapture::Topic => {
                if self.name_phrase_field {
                    self.draft.phrase.push_str(text);
                } else {
                    self.draft.name.push_str(text);
                }
            }
            NameCapture::Style | NameCapture::Tag => self.name_backup.push_str(text),
            NameCapture::None => match self.open_sheet.as_deref() {
                Some(LIVE_VOICES) => {
                    self.voice_query.push_str(text);
                    self.voice_page = 0;
                }
                Some(LIVE_STYLES) => {
                    self.style_query.push_str(text);
                    self.style_page = 0;
                }
                Some(LIVE_TAGS) => {
                    self.tag_query.push_str(text);
                    self.tag_page = 0;
                }
                Some(LIVE_HISTORY) => {
                    self.history_query.push_str(text);
                    self.history_page = 0;
                    self.history_clear_arm = false;
                }
                Some(LIVE_FILES) => self.files_name.push_str(text),
                _ => {}
            },
        }
        self.sheet_dirty = true;
    }

    pub fn backspace_capture(&mut self) {
        match self.naming {
            NameCapture::Phrase | NameCapture::Topic => {
                if self.name_phrase_field {
                    self.draft.phrase.pop();
                } else {
                    self.draft.name.pop();
                }
            }
            NameCapture::Style | NameCapture::Tag => {
                self.name_backup.pop();
            }
            NameCapture::None => match self.open_sheet.as_deref() {
                Some(LIVE_VOICES) => {
                    self.voice_query.pop();
                    self.voice_page = 0;
                }
                Some(LIVE_STYLES) => {
                    self.style_query.pop();
                    self.style_page = 0;
                }
                Some(LIVE_TAGS) => {
                    self.tag_query.pop();
                    self.tag_page = 0;
                }
                Some(LIVE_HISTORY) => {
                    self.history_query.pop();
                    self.history_page = 0;
                }
                Some(LIVE_FILES) => {
                    self.files_name.pop();
                }
                _ => {}
            },
        }
        self.sheet_dirty = true;
    }

    pub fn clear_capture(&mut self) {
        match self.naming {
            NameCapture::Phrase | NameCapture::Topic => {
                if self.name_phrase_field {
                    self.draft.phrase.clear();
                } else {
                    self.draft.name.clear();
                }
            }
            NameCapture::Style | NameCapture::Tag => self.name_backup.clear(),
            NameCapture::None => match self.open_sheet.as_deref() {
                Some(LIVE_VOICES) => self.voice_query.clear(),
                Some(LIVE_STYLES) => self.style_query.clear(),
                Some(LIVE_TAGS) => self.tag_query.clear(),
                Some(LIVE_HISTORY) => self.history_query.clear(),
                Some(LIVE_FILES) => self.files_name.clear(),
                _ => {}
            },
        }
        self.sheet_dirty = true;
    }

    pub fn save_history_to_board(&mut self, phrase: &str) -> Result<(), String> {
        let text = phrase.trim();
        if text.is_empty() {
            return Err("Nothing to save".to_string());
        }
        let Some((row, col)) = self.board.first_empty_cell() else {
            return Err("Board is full".to_string());
        };
        let seed = SoundboardButton {
            label: ellipsis(text, 24),
            source_text: text.to_string(),
            utterance_text: text.to_string(),
            color: self
                .board
                .active_topic()
                .map(|topic| topic.color.clone())
                .unwrap_or_default(),
            action_type: "speak".to_string(),
            ..SoundboardButton::default()
        };
        self.board.assign_cell(row, col, seed)?;
        self.save()?;
        self.board_note = "Saved to board".to_string();
        Ok(())
    }

    pub fn live_pages(&self, settings: &serde_json::Value) -> Vec<PageDocument> {
        let Some(id) = self.open_sheet.as_deref() else {
            return Vec::new();
        };
        match id {
            LIVE_VOICES => vec![voices_page(
                &voice_catalog(settings),
                &self.voice_query,
                &self.voice_gender,
                &self.voice_lang,
                self.voice_page,
                current_voice(settings),
                speech_model(settings),
            )],
            LIVE_STYLES => vec![styles_page(
                &self.style_names,
                &self.style_favorites,
                &self.style_query,
                self.style_page,
                settings
                    .get("speechStyle")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
                self.naming == NameCapture::Style,
            )],
            LIVE_TAGS => vec![tags_page(
                &self.tag_names,
                &self.tag_favorites,
                &self.tag_query,
                self.tag_page,
                self.naming == NameCapture::Tag,
            )],
            LIVE_HISTORY => vec![history_page(
                &self
                    .history
                    .iter()
                    .map(|item| HistoryChoice {
                        id: item.id.clone(),
                        phrase: item.phrase.clone(),
                        when: item.when.clone(),
                    })
                    .collect::<Vec<_>>(),
                &self.history_query,
                self.history_page,
                self.history_clear_arm,
            )],
            LIVE_ITEM_EDIT => vec![item_edit_page(&self.draft)],
            LIVE_FILES => vec![files_browser_page(
                self.files_export,
                &self.files_dir.to_string_lossy(),
                &list_files(&self.files_dir, self.files_export),
                &self.files_name,
                self.files_page,
                &self.board_note,
                &self.confirm_question(),
                self.files_job == FileJob::Settings,
            )],
            _ => Vec::new(),
        }
    }

    pub fn begin_edit_item(&mut self, button_id: &str) -> Result<(), String> {
        let button = self
            .board
            .find_button(button_id)
            .ok_or_else(|| "Unknown button".to_string())?
            .clone();
        self.edit_id = button.id.clone();
        self.draft = ItemEditDraft {
            topic: false,
            name: button.label.clone(),
            phrase: speak_text(&button),
            icon: button.icon.clone(),
            color: button.color.clone(),
            border: button.border_color.clone(),
            picking_icons: false,
            icon_row: 0,
        };
        self.naming = NameCapture::Phrase;
        self.name_phrase_field = false;
        self.mark_sheet(LIVE_ITEM_EDIT);
        Ok(())
    }

    pub fn begin_edit_topic(&mut self, topic_id: &str) -> Result<(), String> {
        let topic = self
            .board
            .find_topic(topic_id)
            .ok_or_else(|| "Unknown topic".to_string())?
            .clone();
        self.edit_id = topic.id.clone();
        self.board.set_active_topic(topic_id);
        self.draft = ItemEditDraft {
            topic: true,
            name: topic.name.clone(),
            phrase: String::new(),
            icon: topic.icon.clone(),
            color: topic.color.clone(),
            border: topic.border_color.clone(),
            picking_icons: false,
            icon_row: 0,
        };
        self.naming = NameCapture::Topic;
        self.name_phrase_field = false;
        self.mark_sheet(LIVE_ITEM_EDIT);
        Ok(())
    }

    pub fn assign_cell(&mut self, cell_id: &str, phrase: &str) -> Result<(), String> {
        let rest = cell_id
            .strip_prefix("sb_")
            .ok_or_else(|| "Unknown cell".to_string())?;
        let mut parts = rest.split('_');
        let row: i32 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| "Unknown cell".to_string())?;
        let col: i32 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| "Unknown cell".to_string())?;
        let text = phrase.trim();
        if text.is_empty() {
            return Err("Type a phrase first".to_string());
        }
        let seed = SoundboardButton {
            label: ellipsis(text, 24),
            source_text: text.to_string(),
            utterance_text: text.to_string(),
            color: self
                .board
                .active_topic()
                .map(|topic| topic.color.clone())
                .unwrap_or_default(),
            action_type: "speak".to_string(),
            ..SoundboardButton::default()
        };
        let id = self.board.assign_cell(row, col, seed)?;
        self.save()?;
        self.begin_edit_item(&id)
    }

    pub fn save_draft(&mut self) -> Result<(), String> {
        if matches!(self.naming, NameCapture::Style | NameCapture::Tag) {
            // Style and tag names are stored below.
        } else if self.draft.topic {
            let id = self.edit_id.clone();
            self.board.rename_topic(&id, &self.draft.name)?;
            self.board.set_topic_icon(&id, &self.draft.icon)?;
            self.board.set_topic_color(&id, &self.draft.color)?;
            self.board.set_topic_border(&id, &self.draft.border)?;
        } else if !self.edit_id.is_empty() {
            let id = self.edit_id.clone();
            self.board.set_button_label(&id, &self.draft.name)?;
            self.board.set_button_utterance(&id, &self.draft.phrase)?;
            self.board.set_button_icon(&id, &self.draft.icon)?;
            self.board.set_button_color(&id, &self.draft.color)?;
            self.board.set_button_border(&id, &self.draft.border)?;
        }
        if self.naming == NameCapture::Style {
            let name = self.name_backup.trim().to_string();
            if !name.is_empty()
                && !self
                    .style_names
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(&name))
            {
                self.style_names.insert(0, name);
            }
        } else if self.naming == NameCapture::Tag {
            let name = self.name_backup.trim().to_string();
            if !name.is_empty()
                && !self
                    .tag_names
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(&name))
            {
                self.tag_names.insert(0, name);
            }
        }
        self.save()?;
        self.close_sheet();
        self.board_note = "Saved".to_string();
        Ok(())
    }

    pub fn delete_draft(&mut self) -> Result<(), String> {
        if self.draft.topic {
            self.board.remove_topic(&self.edit_id.clone())?;
        } else if !self.edit_id.is_empty() {
            self.board.remove_button(&self.edit_id.clone())?;
        }
        self.save()?;
        self.close_sheet();
        self.edit_id.clear();
        Ok(())
    }

    pub fn open_files(&mut self, export: bool, job: FileJob) {
        self.files_export = export;
        self.files_job = job;
        self.files_page = 0;
        self.files_confirm = FileConfirm::None;
        self.pending_import.clear();
        if self.files_dir.as_os_str().is_empty() {
            self.files_dir = paths::user_root();
        }
        if export {
            self.files_name = if job == FileJob::Settings {
                "gazer-settings.json".to_string()
            } else {
                "aac-workspace.json".to_string()
            };
        }
        self.mark_sheet(LIVE_FILES);
    }

    pub fn navigate_files(&mut self, dir: PathBuf) {
        if dir == self.files_dir {
            return;
        }
        self.files_back.push(self.files_dir.clone());
        if self.files_back.len() > 40 {
            self.files_back.remove(0);
        }
        self.files_forward.clear();
        self.files_dir = dir;
        self.files_page = 0;
        self.files_confirm = FileConfirm::None;
        self.sheet_dirty = true;
    }

    pub fn browser_prev(&mut self) {
        let Some(prev) = self.files_back.pop() else {
            return;
        };
        self.files_forward.push(self.files_dir.clone());
        self.files_dir = prev;
        self.files_page = 0;
        self.files_confirm = FileConfirm::None;
        self.sheet_dirty = true;
    }

    pub fn browser_forward(&mut self) {
        let Some(next) = self.files_forward.pop() else {
            return;
        };
        self.files_back.push(self.files_dir.clone());
        self.files_dir = next;
        self.files_page = 0;
        self.files_confirm = FileConfirm::None;
        self.sheet_dirty = true;
    }

    pub fn browser_up(&mut self) {
        if let Some(parent) = self.files_dir.parent() {
            self.navigate_files(parent.to_path_buf());
        }
    }

    pub fn arm_confirm(&mut self, kind: FileConfirm) -> Result<(), String> {
        match kind {
            FileConfirm::Export => {
                if self.files_name.trim().is_empty() {
                    return Err("Type a file name".to_string());
                }
            }
            FileConfirm::Merge | FileConfirm::Import => {
                if self.selected_json().is_none() {
                    return Err("Dwell a JSON file first".to_string());
                }
            }
            FileConfirm::None => {}
        }
        self.files_confirm = kind;
        self.sheet_dirty = true;
        Ok(())
    }

    pub fn selected_json(&self) -> Option<PathBuf> {
        if !self.pending_import.is_empty() {
            let path = PathBuf::from(&self.pending_import);
            if path.is_file() {
                return Some(path);
            }
        }
        let typed = self.files_name.trim();
        if typed.is_empty() {
            return None;
        }
        let path = self.files_dir.join(typed);
        if path.is_file() {
            Some(path)
        } else {
            None
        }
    }

    fn confirm_question(&self) -> String {
        match self.files_confirm {
            FileConfirm::None => String::new(),
            FileConfirm::Export => {
                let name = if self.files_name.trim().is_empty() {
                    "this file"
                } else {
                    self.files_name.trim()
                };
                format!("Save {name}?")
            }
            FileConfirm::Merge => {
                let name = self
                    .selected_json()
                    .and_then(|path| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| "this file".to_string());
                format!("Merge {name}?")
            }
            FileConfirm::Import => {
                let name = self
                    .selected_json()
                    .and_then(|path| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| "this file".to_string());
                format!("Import {name}?")
            }
        }
    }
}

pub fn boards_path() -> PathBuf {
    paths::user_root().join("speech").join("boards.json")
}

fn speak_text(button: &SoundboardButton) -> String {
    if !button.utterance_text.is_empty() {
        button.utterance_text.clone()
    } else if !button.source_text.is_empty() {
        button.source_text.clone()
    } else {
        button.label.clone()
    }
}

fn ellipsis(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        text.to_string()
    } else {
        chars[..max.saturating_sub(1)].iter().collect::<String>() + "…"
    }
}

fn now_stamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn speech_model(settings: &serde_json::Value) -> &str {
    settings
        .get("speechModel")
        .and_then(|v| v.as_str())
        .unwrap_or("sapi")
}

fn current_voice(settings: &serde_json::Value) -> &str {
    if speech_model(settings) == "sapi" {
        settings
            .get("sapiVoiceToken")
            .and_then(|v| v.as_str())
            .unwrap_or("")
    } else {
        settings
            .get("elevenVoiceId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
    }
}

fn voice_catalog(settings: &serde_json::Value) -> Vec<VoiceChoice> {
    let favorites = settings
        .get("elevenFavoriteVoiceIds")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let fav = |id: &str| favorites.iter().any(|value| value.as_str() == Some(id));
    let mut out = vec![
        VoiceChoice {
            id: "sapi-default".into(),
            name: "Windows default".into(),
            gender: String::new(),
            language: "en".into(),
            favorite: false,
        },
        VoiceChoice {
            id: "sapi-female".into(),
            name: "Windows female".into(),
            gender: "female".into(),
            language: "en".into(),
            favorite: false,
        },
        VoiceChoice {
            id: "sapi-male".into(),
            name: "Windows male".into(),
            gender: "male".into(),
            language: "en".into(),
            favorite: false,
        },
    ];
    let cache = paths::user_root().join("speech").join("voices-cache.json");
    if let Ok(raw) = fs::read_to_string(cache) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(rows) = value.get("voices").and_then(|v| v.as_array()) {
                for row in rows {
                    let id = row
                        .get("voice_id")
                        .or_else(|| row.get("id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if id.is_empty() {
                        continue;
                    }
                    out.push(VoiceChoice {
                        name: row
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&id)
                            .to_string(),
                        gender: row
                            .get("labels")
                            .and_then(|v| v.get("gender"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        language: row
                            .get("labels")
                            .and_then(|v| v.get("language"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        favorite: fav(&id),
                        id,
                    });
                }
            }
        }
    }
    out
}

fn list_files(dir: &Path, _export: bool) -> Vec<FileChoice> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    let mut rows: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
    rows.sort_by_key(|entry| entry.file_name());
    for entry in rows {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let dir = path.is_dir();
        if !dir && path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        out.push(FileChoice {
            name,
            path: path.to_string_lossy().into_owned(),
            dir,
        });
        if out.len() >= 200 {
            break;
        }
    }
    out
}

/// Decode a style/tag command suffix.
pub fn decode_choice(encoded: &str) -> String {
    decode_name(encoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::{LIVE_HISTORY, LIVE_STYLES, LIVE_TAGS, LIVE_VOICES};

    #[test]
    fn live_voice_sheet_lists_windows_voices() {
        let mut state = ComposeState::default();
        state.mark_sheet(LIVE_VOICES);
        let pages = state.live_pages(&serde_json::json!({}));
        assert_eq!(pages[0].id, LIVE_VOICES);
        assert!(pages[0].find_cell("v_0").is_some());
    }

    #[test]
    fn live_styles_tags_and_history_sheets_open() {
        let mut state = ComposeState::default();
        state.remember_history("Hello there");
        state.mark_sheet(LIVE_STYLES);
        let styles = state.live_pages(&serde_json::json!({}));
        assert_eq!(styles[0].id, LIVE_STYLES);
        assert!(styles[0].find_cell("search_query").is_some());
        state.mark_sheet(LIVE_TAGS);
        let tags = state.live_pages(&serde_json::json!({}));
        assert_eq!(tags[0].id, LIVE_TAGS);
        state.mark_sheet(LIVE_HISTORY);
        let history = state.live_pages(&serde_json::json!({}));
        assert_eq!(history[0].id, LIVE_HISTORY);
        assert!(history[0].find_cell("p_0").is_some());
        assert!(history[0].find_cell("history_clear").is_some());
    }

    #[test]
    fn search_and_name_capture_take_typed_keys() {
        let mut state = ComposeState::default();
        state.mark_sheet(LIVE_VOICES);
        assert!(state.captures_keys());
        state.type_capture("Ada");
        assert_eq!(state.voice_query, "Ada");
        state.backspace_capture();
        assert_eq!(state.voice_query, "Ad");
        state.begin_edit_item("e1").unwrap();
        state.type_capture("!");
        assert!(state.draft.name.ends_with('!'));
        assert_eq!(
            state.capture_display().as_deref(),
            Some(state.draft.name.as_str())
        );
    }

    #[test]
    fn history_save_puts_the_phrase_on_the_board() {
        let mut state = ComposeState::default();
        let before = state.board.active_topic().unwrap().buttons.len();
        state.save_history_to_board("Clinic").unwrap();
        assert_eq!(
            state.board.active_topic().unwrap().buttons.len(),
            before + 1
        );
        assert!(state
            .board
            .active_topic()
            .unwrap()
            .buttons
            .iter()
            .any(|button| button.utterance_text == "Clinic"));
    }

    #[test]
    fn file_browser_history_walks_back_and_up() {
        let mut state = ComposeState::default();
        let root = std::env::temp_dir().join(format!("gazer-files-{}", std::process::id()));
        let child = root.join("child");
        fs::create_dir_all(&child).unwrap();
        state.files_dir = root.clone();
        state.open_files(false, FileJob::Speak);
        state.navigate_files(child.clone());
        assert_eq!(state.files_dir, child);
        state.browser_prev();
        assert_eq!(state.files_dir, root);
        state.navigate_files(child.clone());
        state.browser_up();
        assert_eq!(state.files_dir, root);
        let _ = fs::remove_dir_all(&root);
    }
}
