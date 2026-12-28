//! Speak-page state: soundboard, edit mode, live sheets, and history.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gazer_core::page::PageDocument;
use gazer_core::{
    files_browser_page, history_page, item_edit_page, styles_page, tags_page, voices_page,
    HistoryChoice, ItemEditDraft, Soundboard, BUILTIN_STYLES, DEFAULT_STYLE_FAVORITES,
    DEFAULT_TAGS, LIVE_FILES, LIVE_HISTORY, LIVE_ITEM_EDIT, LIVE_STYLES, LIVE_TAGS, LIVE_VOICES,
};

#[cfg(test)]
use gazer_core::SoundboardButton;

use crate::paths;
use crate::speech_history::SpeechHistory;

#[path = "compose_sheets.rs"]
mod sheets;
pub use sheets::{clip_path, decode_choice};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryItem {
    pub id: String,
    pub phrase: String,
    pub when: String,
    pub at_iso: String,
    pub model_id: String,
    pub voice_id: String,
    pub backend: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameCapture {
    None,
    Phrase,
    Topic,
    Style,
    Tag,
}

/// File-browser job: Speak boards, Settings import/export, phrase audio, or a clip export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileJob {
    Speak,
    Settings,
    Audio,
    HistoryClip,
}

/// Assign-sheet pick that writes the draft, not the standing voice/style/tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormPick {
    None,
    Voice,
    Style,
    Tag,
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
    pub files_tiles: bool,
    pub sheet_dirty: bool,
    pub open_sheet: Option<String>,
    pub lang_browse: bool,
    pub voice_search: bool,
    pub icon_query: String,
    pub icon_draft: String,
    pub icon_keyboard: bool,
    pub form_action: String,
    pub form_audio_path: String,
    pub form_audio_name: String,
    pub form_audio_clear: bool,
    pub form_voice: String,
    pub form_style: String,
    pub form_tag: String,
    pub form_command: String,
    pub form_pick: FormPick,
    pub form_actions_open: bool,
    pub history_clip_path: String,
    pub history_clip_name: String,
    store: SpeechHistory,
    pub auto_type: crate::compose_autotype::AutoTypeState,
    pub borrow: crate::compose_borrow::BorrowState,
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
            files_tiles: false,
            sheet_dirty: false,
            open_sheet: None,
            lang_browse: false,
            voice_search: false,
            icon_query: String::new(),
            icon_draft: String::new(),
            icon_keyboard: false,
            form_action: "speak".to_string(),
            form_audio_path: String::new(),
            form_audio_name: String::new(),
            form_audio_clear: false,
            form_voice: String::new(),
            form_style: String::new(),
            form_tag: String::new(),
            form_command: "selectAll".to_string(),
            form_pick: FormPick::None,
            form_actions_open: false,
            history_clip_path: String::new(),
            history_clip_name: String::new(),
            store: SpeechHistory::memory(),
            auto_type: crate::compose_autotype::AutoTypeState::default(),
            borrow: crate::compose_borrow::BorrowState::default(),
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
        state.store = SpeechHistory::open(paths::speech_dir());
        if state.store.load().is_ok() {
            state.sync_history();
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

    #[cfg(test)]
    pub fn remember_history(&mut self, phrase: &str) {
        self.record_utterance(phrase, "sapi", "", "", &[]);
    }

    pub fn record_utterance(
        &mut self,
        phrase: &str,
        backend: &str,
        model_id: &str,
        voice_id: &str,
        pcm: &[u8],
    ) {
        let _ = self.store.record(phrase, backend, model_id, voice_id, pcm);
        self.sync_history();
    }

    #[cfg(test)]
    pub fn open_history_at(&mut self, root: PathBuf) {
        self.store = SpeechHistory::open(root);
        if self.store.load().is_ok() {
            self.sync_history();
        }
    }

    pub fn delete_history(&mut self, id: &str) {
        let _ = self.store.remove(id);
        self.sync_history();
    }

    pub fn clear_history(&mut self) {
        let _ = self.store.clear();
        self.sync_history();
    }

    pub fn history_clip(&self, id: &str) -> PathBuf {
        self.store.clip_path(id)
    }

    /// Open the files board in HistoryClip export so the user names an `.mp3`.
    pub fn begin_history_clip_export(&mut self, id: &str) -> Result<(), String> {
        let item = self
            .history
            .iter()
            .find(|item| item.id == id)
            .cloned()
            .ok_or_else(|| "Unknown history item".to_string())?;
        let path = self.history_clip(&item.id);
        if path.as_os_str().is_empty() || !path.is_file() {
            return Err("No recording to save".to_string());
        }
        self.history_clip_path = path.to_string_lossy().into_owned();
        self.history_clip_name = history_clip_leaf(&item.phrase);
        self.open_files(true, FileJob::HistoryClip);
        self.files_name = self.history_clip_name.clone();
        Ok(())
    }

    fn sync_history(&mut self) {
        self.history = self.store.items().iter().map(history_from_store).collect();
    }

    pub fn mark_sheet(&mut self, id: &str) {
        self.open_sheet = Some(id.to_string());
        self.sheet_dirty = true;
    }

    pub fn close_sheet(&mut self) {
        if self.files_job == FileJob::Settings {
            let _ = self.borrow.end_settings_files();
            self.files_job = FileJob::Speak;
        }
        self.open_sheet = None;
        self.sheet_dirty = true;
        self.naming = NameCapture::None;
        self.name_phrase_field = false;
        self.draft.picking_icons = false;
        self.icon_keyboard = false;
        self.form_actions_open = false;
        self.form_pick = FormPick::None;
    }

    /// True when keyboard keys should edit a sheet query, name, or file name.
    #[must_use]
    pub fn captures_keys(&self) -> bool {
        self.naming != NameCapture::None
            || self.icon_keyboard
            || self.borrow.keyboard_borrowed()
            || matches!(
                self.open_sheet.as_deref(),
                Some(LIVE_VOICES | LIVE_STYLES | LIVE_TAGS | LIVE_HISTORY | LIVE_FILES)
            )
    }

    /// True when the host should accept OS keyboard focus.
    #[must_use]
    pub fn wants_input_focus(&self) -> bool {
        self.captures_keys() || self.naming != NameCapture::None
    }

    /// Phrase-box text while naming a topic, phrase, style, tag, or file.
    #[must_use]
    pub fn capture_display(&self) -> Option<String> {
        if self.icon_keyboard {
            return Some(self.icon_query.clone());
        }
        match self.naming {
            NameCapture::Phrase | NameCapture::Topic => Some(if self.name_phrase_field {
                self.draft.phrase.clone()
            } else {
                self.draft.name.clone()
            }),
            NameCapture::Style | NameCapture::Tag => Some(self.name_backup.clone()),
            NameCapture::None if self.borrow.guest_keys => Some(self.borrow.guest_query.clone()),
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
        if self.icon_keyboard {
            self.icon_query.push_str(text);
            self.draft.icon_row = 0;
            self.sheet_dirty = true;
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
            NameCapture::None if self.borrow.guest_keys => self.borrow.insert_guest(text),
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
        if self.icon_keyboard {
            self.icon_query.pop();
            self.sheet_dirty = true;
            return;
        }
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
            NameCapture::None if self.borrow.guest_keys => {
                self.borrow.guest_command("backspace");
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
        if self.icon_keyboard {
            self.icon_query.clear();
            self.sheet_dirty = true;
            return;
        }
        match self.naming {
            NameCapture::Phrase | NameCapture::Topic => {
                if self.name_phrase_field {
                    self.draft.phrase.clear();
                } else {
                    self.draft.name.clear();
                }
            }
            NameCapture::Style | NameCapture::Tag => self.name_backup.clear(),
            NameCapture::None if self.borrow.guest_keys => self.borrow.guest_query.clear(),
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

    #[cfg(test)]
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
        if self.form_actions_open {
            return vec![sheets::form_actions_page(&self.form_action)];
        }
        let Some(id) = self.open_sheet.as_deref() else {
            return Vec::new();
        };
        match id {
            LIVE_VOICES => vec![sheets::decorate_voices(
                voices_page(
                    &sheets::voice_catalog(settings),
                    &self.voice_query,
                    &self.voice_gender,
                    &self.voice_lang,
                    self.voice_page,
                    current_voice(settings),
                    speech_model(settings),
                ),
                self,
            )],
            LIVE_STYLES => vec![sheets::decorate_name_sheet(
                styles_page(
                    &self.style_names,
                    &self.style_favorites,
                    &self.style_query,
                    self.style_page,
                    settings
                        .get("speechStyle")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                    self.naming == NameCapture::Style,
                ),
                "compose.beginStyleName",
                self.naming == NameCapture::Style,
            )],
            LIVE_TAGS => vec![sheets::decorate_name_sheet(
                tags_page(
                    &self.tag_names,
                    &self.tag_favorites,
                    &self.tag_query,
                    self.tag_page,
                    self.naming == NameCapture::Tag,
                ),
                "compose.beginTagName",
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
            LIVE_ITEM_EDIT => vec![sheets::decorate_item_edit(
                item_edit_page(&self.draft),
                self,
            )],
            LIVE_FILES => vec![sheets::decorate_files(
                files_browser_page(
                    self.files_export,
                    &self.files_dir.to_string_lossy(),
                    &sheets::list_files(&self.files_dir, self.files_job),
                    &self.files_name,
                    self.files_page,
                    &self.board_note,
                    &self.confirm_question(),
                    self.files_job == FileJob::Settings,
                ),
                self,
            )],
            _ => Vec::new(),
        }
    }
}

pub fn boards_path() -> PathBuf {
    paths::user_root().join("speech").join("boards.json")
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

fn history_from_store(item: &crate::speech_history::Item) -> HistoryItem {
    HistoryItem {
        id: item.id.clone(),
        phrase: item.phrase.clone(),
        when: crate::speech_history::format_when(&item.at_iso),
        at_iso: item.at_iso.clone(),
        model_id: item.model_id.clone(),
        voice_id: item.voice_id.clone(),
        backend: item.backend.clone(),
    }
}

fn speech_model(settings: &serde_json::Value) -> &str {
    settings
        .get("speechModel")
        .and_then(|v| v.as_str())
        .unwrap_or("sapi")
}

/// Phrase turned into an MP3 leaf. Empty or reserved stems use `gazer-clip-<time>`.
pub(crate) fn history_clip_leaf(phrase: &str) -> String {
    format!("{}.mp3", export_stem(phrase, "gazer-clip"))
}

/// Typed export name with `suffix` appended when it is missing.
/// Empty, trailing `.`, reserved stems, and illegal `\/:*?"<>|` fail with
/// "Type a file name", matching Qt `exportLeafName`.
pub(crate) fn export_leaf_name(typed: &str, suffix: &str) -> Result<String, String> {
    const MSG: &str = "Type a file name";
    let name = typed.trim();
    if name.is_empty() || name.ends_with('.') {
        return Err(MSG.to_string());
    }
    let ext = if suffix.starts_with('.') {
        suffix.to_string()
    } else {
        format!(".{suffix}")
    };
    let leaf = if name
        .to_ascii_lowercase()
        .ends_with(&ext.to_ascii_lowercase())
    {
        name.to_string()
    } else {
        format!("{name}{ext}")
    };
    let stem = Path::new(&leaf)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if reserved_windows_stem(stem) || leaf.chars().any(|c| !file_name_char_ok(c)) {
        return Err(MSG.to_string());
    }
    Ok(leaf)
}

fn file_name_char_ok(c: char) -> bool {
    (c as u32) >= 32 && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

fn export_stem(phrase: &str, fallback_prefix: &str) -> String {
    let mut stem = String::new();
    let mut gap = false;
    for ch in phrase.trim().chars() {
        if ch.is_alphanumeric() {
            if gap && !stem.is_empty() {
                stem.push('-');
            }
            gap = false;
            stem.push(ch);
            if stem.len() >= 48 {
                break;
            }
        } else if !stem.is_empty() {
            gap = true;
        }
    }
    while stem.ends_with('-') {
        stem.pop();
    }
    if stem.is_empty() || reserved_windows_stem(&stem) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{fallback_prefix}-{stamp}")
    } else {
        stem
    }
}

fn reserved_windows_stem(stem: &str) -> bool {
    let s = stem.to_ascii_uppercase();
    if matches!(s.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    if let Some(rest) = s.strip_prefix("COM").or_else(|| s.strip_prefix("LPT")) {
        !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit())
    } else {
        false
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::{LIVE_FILES, LIVE_HISTORY, LIVE_STYLES, LIVE_TAGS, LIVE_VOICES};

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
    fn history_root_round_trips_json() {
        let root = std::env::temp_dir().join(format!("gazer-compose-hist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let mut state = ComposeState::default();
        state.open_history_at(root.clone());
        state.record_utterance("Hello there", "eleven", "eleven_v4", "abc", &[]);
        assert_eq!(state.history[0].phrase, "Hello there");
        assert!(crate::speech_history::valid_id(&state.history[0].id));
        let mut again = ComposeState::default();
        again.open_history_at(root.clone());
        assert_eq!(again.history.len(), 1);
        assert_eq!(again.history[0].phrase, "Hello there");
        assert_eq!(again.history[0].backend, "eleven");
        let _ = fs::remove_dir_all(&root);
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
    fn history_clip_leaf_uses_letters_and_mp3() {
        assert_eq!(history_clip_leaf("Hello there"), "Hello-there.mp3");
        assert_eq!(history_clip_leaf("Clinic"), "Clinic.mp3");
        assert_eq!(export_leaf_name("clip", ".mp3").unwrap(), "clip.mp3");
        assert_eq!(export_leaf_name("clip.MP3", ".mp3").unwrap(), "clip.MP3");
        assert_eq!(
            export_leaf_name("", ".mp3").unwrap_err(),
            "Type a file name"
        );
        assert_eq!(
            export_leaf_name("clip.", ".mp3").unwrap_err(),
            "Type a file name"
        );
        assert_eq!(
            export_leaf_name("CON.mp3", ".mp3").unwrap_err(),
            "Type a file name"
        );
        assert_eq!(
            export_leaf_name("a/b.mp3", ".mp3").unwrap_err(),
            "Type a file name"
        );
        let reserved = history_clip_leaf("CON");
        assert!(reserved.starts_with("gazer-clip-"));
        assert!(reserved.ends_with(".mp3"));
    }

    #[test]
    fn history_save_opens_the_mp3_export_board() {
        let root = std::env::temp_dir().join(format!("gazer-hist-clip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let mut state = ComposeState::default();
        state.open_history_at(root.clone());
        state.record_utterance("Hello there", "sapi", "", "", &[1, 2, 3, 4]);
        let id = state.history[0].id.clone();
        let clip = state.history_clip(&id);
        if !clip.is_file() {
            let _ = fs::create_dir_all(clip.parent().unwrap());
            fs::write(&clip, b"RIFF").unwrap();
        }
        state.begin_history_clip_export(&id).unwrap();
        assert_eq!(state.files_job, FileJob::HistoryClip);
        assert_eq!(state.open_sheet.as_deref(), Some(LIVE_FILES));
        assert_eq!(state.files_name, "Hello-there.mp3");
        assert_eq!(state.history_clip_name, "Hello-there.mp3");
        assert!(state.begin_history_clip_export("missing").is_err());
        let _ = fs::remove_dir_all(&root);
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

    #[test]
    fn rename_export_audio_icon_and_form_sheets_use_qt_commands() {
        let mut state = ComposeState::default();
        state.begin_edit_item("e1").ok();
        if state.edit_id.is_empty() {
            let id = state.board.topics[0].buttons[0].id.clone();
            state.begin_edit_item(&id).unwrap();
        }
        let edit = state.live_pages(&serde_json::json!({}));
        assert_eq!(
            edit[0].find_cell("form_save").unwrap().leaf.actions[0].command,
            "compose.saveName"
        );
        assert_eq!(
            edit[0].find_cell("form_cancel").unwrap().leaf.actions[0].command,
            "compose.cancelName"
        );
        assert_eq!(
            edit[0].find_cell("form_delete").unwrap().leaf.actions[0].command,
            "compose.deleteName"
        );
        state.begin_style_name();
        let styles = state.live_pages(&serde_json::json!({}));
        assert_eq!(
            styles[0].find_cell("style_add").unwrap().leaf.actions[0].command,
            "compose.beginStyleName"
        );
        state.draft.picking_icons = true;
        state.naming = NameCapture::Phrase;
        state.mark_sheet(LIVE_ITEM_EDIT);
        state.focus_icon_search();
        state.icon_draft = "home".to_string();
        state.save_icon_pick();
        assert_eq!(state.draft.icon, "home");
        state.open_form_actions();
        let actions = state.live_pages(&serde_json::json!({}));
        assert_eq!(
            actions[0]
                .find_cell("action_playSound")
                .unwrap()
                .leaf
                .actions[0]
                .command,
            "compose.pickFormAction.playSound"
        );
        state.pick_form_action("playSound");
        assert_eq!(state.form_action, "playSound");
        state.set_file_tiles(true);
        assert!(state.files_tiles);
    }

    #[test]
    fn borrow_copy_persists_icon_and_clip_fields() {
        let mut state = ComposeState::default();
        let source = state.board.topics[0].buttons[0].id.clone();
        state.board.topics[0].buttons[0].icon = "home".to_string();
        state.board.topics[0].buttons[0].clip_id = "clip-1".to_string();
        let dest = state.board.topics[1].id.clone();
        let copied = state.copy_button_to_topic(&source, &dest).unwrap();
        let button = state.board.find_button(&copied).unwrap();
        assert_eq!(button.icon, "home");
        assert_eq!(button.clip_id, "clip-1");
    }
}
