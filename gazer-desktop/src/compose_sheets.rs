//! Item edit, file browser, and live voice, style, tag, and file sheets.

use std::fs;
use std::path::{Path, PathBuf};

use gazer_core::compose_sheets::PALETTE_ICONS;
use gazer_core::page::{ActionType, PageAction, PageCell, PageDocument};
use gazer_core::{
    decode_name, FileChoice, ItemEditDraft, SoundboardButton, VoiceChoice, LIVE_FILES,
    LIVE_ITEM_EDIT, LIVE_STYLES, LIVE_TAGS, LIVE_VOICES,
};

use crate::paths;

use super::{ellipsis, now_stamp, ComposeState, FileConfirm, FileJob, FormPick, NameCapture};

impl ComposeState {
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
        self.form_action = if button.action_type.is_empty() {
            "speak".to_string()
        } else {
            button.action_type.clone()
        };
        self.form_voice = button.action_voice_id.clone();
        self.form_style = button.action_style.clone();
        self.form_tag = button.action_tag.clone();
        self.form_command = if button.action_command.is_empty() {
            "selectAll".to_string()
        } else {
            button.action_command.clone()
        };
        self.form_audio_clear = false;
        self.form_audio_path = clip_path(&button.clip_id);
        self.form_audio_name = clip_leaf(&self.form_audio_path);
        self.icon_draft = button.icon.clone();
        self.icon_query.clear();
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
            if let Some(button) = self.board.find_button_mut(&id) {
                button.action_type = self.form_action.clone();
                button.action_voice_id = self.form_voice.clone();
                button.action_style = self.form_style.clone();
                button.action_tag = self.form_tag.clone();
                button.action_command = self.form_command.clone();
                if self.form_audio_clear {
                    button.clip_id.clear();
                } else if !self.form_audio_path.is_empty() {
                    if let Ok(clip) = import_clip(&self.form_audio_path) {
                        button.clip_id = clip;
                    }
                }
            }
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

    pub fn cancel_draft(&mut self) {
        self.close_sheet();
        self.edit_id.clear();
        self.board_note.clear();
    }

    pub fn begin_style_name(&mut self) {
        self.naming = NameCapture::Style;
        self.name_backup.clear();
        self.mark_sheet(LIVE_STYLES);
    }

    pub fn begin_tag_name(&mut self) {
        self.naming = NameCapture::Tag;
        self.name_backup.clear();
        self.mark_sheet(LIVE_TAGS);
    }

    pub fn export_topic(&mut self) -> Result<(), String> {
        if !self.draft.topic || self.edit_id.is_empty() {
            return Err("Open a topic first".to_string());
        }
        self.open_files(true, FileJob::Speak);
        self.files_name = format!("{}.json", self.draft.name.trim().replace(' ', "-"));
        Ok(())
    }

    pub fn export_phrase_audio(&mut self) -> Result<(), String> {
        if self.edit_id.is_empty() || self.draft.topic {
            return Err("Open a phrase first".to_string());
        }
        let src = if !self.form_audio_path.is_empty() {
            self.form_audio_path.clone()
        } else {
            self.board
                .find_button(&self.edit_id)
                .map(|button| clip_path(&button.clip_id))
                .unwrap_or_default()
        };
        if src.is_empty() || !Path::new(&src).is_file() {
            return Err("No audio to save".to_string());
        }
        self.history_clip_path = src;
        self.history_clip_name = if self.draft.phrase.trim().is_empty() {
            "phrase.mp3".to_string()
        } else {
            format!("{}.mp3", self.draft.phrase.trim().replace(' ', "-"))
        };
        self.open_files(true, FileJob::HistoryClip);
        self.files_name = self.history_clip_name.clone();
        Ok(())
    }

    pub fn browse_phrase_audio(&mut self) -> Result<(), String> {
        if self.edit_id.is_empty() || self.draft.topic {
            return Err("Open a phrase first".to_string());
        }
        if let Some(parent) = Path::new(&self.form_audio_path).parent() {
            if parent.is_dir() {
                self.files_dir = parent.to_path_buf();
            }
        }
        self.open_files(false, FileJob::Audio);
        if !self.form_audio_name.is_empty() {
            self.files_name = self.form_audio_name.clone();
        }
        Ok(())
    }

    pub fn clear_phrase_audio(&mut self) -> Result<(), String> {
        if self.edit_id.is_empty() || self.draft.topic {
            return Err("Open a phrase first".to_string());
        }
        self.form_audio_path.clear();
        self.form_audio_name.clear();
        self.form_audio_clear = true;
        if self.open_sheet.as_deref() == Some(LIVE_FILES) && self.files_job == FileJob::Audio {
            self.mark_sheet(LIVE_ITEM_EDIT);
        }
        self.sheet_dirty = true;
        Ok(())
    }

    pub fn use_phrase_audio(&mut self) -> Result<(), String> {
        if self.open_sheet.as_deref() != Some(LIVE_FILES) || self.files_job != FileJob::Audio {
            return Err("Open a phrase first".to_string());
        }
        self.arm_confirm(FileConfirm::Import)
    }

    pub fn remember_phrase_audio(&mut self) -> Result<(), String> {
        let path = self
            .selected_audio()
            .ok_or_else(|| "Dwell an audio file first".to_string())?;
        self.form_audio_path = path.to_string_lossy().into_owned();
        self.form_audio_name = clip_leaf(&self.form_audio_path);
        self.form_audio_clear = false;
        self.mark_sheet(LIVE_ITEM_EDIT);
        Ok(())
    }

    pub fn selected_audio(&self) -> Option<PathBuf> {
        if !self.pending_import.is_empty() {
            let path = PathBuf::from(&self.pending_import);
            if path.is_file() && is_audio_path(&path) {
                return Some(path);
            }
        }
        let typed = self.files_name.trim();
        if typed.is_empty() {
            return None;
        }
        let path = self.files_dir.join(typed);
        if path.is_file() && is_audio_path(&path) {
            Some(path)
        } else {
            None
        }
    }

    pub fn focus_icon_search(&mut self) {
        self.draft.picking_icons = true;
        self.icon_keyboard = true;
        self.icon_draft = self.draft.icon.clone();
        self.sheet_dirty = true;
    }

    pub fn save_icon_pick(&mut self) {
        if !self.icon_draft.is_empty() {
            self.draft.icon = self.icon_draft.clone();
        }
        self.draft.picking_icons = false;
        self.icon_keyboard = false;
        self.sheet_dirty = true;
    }

    pub fn cancel_icon_pick(&mut self) {
        self.icon_draft = self.draft.icon.clone();
        self.draft.picking_icons = false;
        self.icon_keyboard = false;
        self.sheet_dirty = true;
    }

    pub fn open_form_actions(&mut self) {
        if self.edit_id.is_empty() || self.draft.topic {
            return;
        }
        self.form_actions_open = true;
        self.sheet_dirty = true;
    }

    pub fn close_form_actions(&mut self) {
        self.form_actions_open = false;
        self.mark_sheet(LIVE_ITEM_EDIT);
    }

    pub fn pick_form_action(&mut self, kind: &str) {
        self.form_action = match kind {
            "playSound" | "assign" | "command" | "speak" => kind.to_string(),
            _ => "speak".to_string(),
        };
        self.close_form_actions();
    }

    pub fn begin_form_pick(&mut self, which: &str) {
        match which {
            "voice" => {
                self.form_pick = FormPick::Voice;
                self.mark_sheet(LIVE_VOICES);
            }
            "style" => {
                self.form_pick = FormPick::Style;
                self.mark_sheet(LIVE_STYLES);
            }
            "tag" => {
                self.form_pick = FormPick::Tag;
                self.mark_sheet(LIVE_TAGS);
            }
            _ => {}
        }
    }

    pub fn clear_form_pick(&mut self, which: &str) {
        match which {
            "voice" => self.form_voice.clear(),
            "style" => self.form_style.clear(),
            "tag" => self.form_tag.clear(),
            _ => {}
        }
        if self.form_pick != FormPick::None {
            self.form_pick = FormPick::None;
            self.mark_sheet(LIVE_ITEM_EDIT);
        } else {
            self.sheet_dirty = true;
        }
    }

    pub fn apply_form_pick_voice(&mut self, id: &str) -> bool {
        if self.form_pick != FormPick::Voice {
            return false;
        }
        self.form_voice = id.to_string();
        self.form_pick = FormPick::None;
        self.mark_sheet(LIVE_ITEM_EDIT);
        true
    }

    pub fn apply_form_pick_style(&mut self, name: &str) -> bool {
        if self.form_pick != FormPick::Style {
            return false;
        }
        self.form_style = name.to_string();
        self.form_pick = FormPick::None;
        self.mark_sheet(LIVE_ITEM_EDIT);
        true
    }

    pub fn apply_form_pick_tag(&mut self, name: &str) -> bool {
        if self.form_pick != FormPick::Tag {
            return false;
        }
        self.form_tag = name.to_string();
        self.form_pick = FormPick::None;
        self.mark_sheet(LIVE_ITEM_EDIT);
        true
    }

    pub fn set_file_tiles(&mut self, tiles: bool) {
        self.files_tiles = tiles;
        self.sheet_dirty = true;
    }

    pub fn copy_button_to_topic(
        &mut self,
        button_id: &str,
        topic_id: &str,
    ) -> Result<String, String> {
        let id = crate::compose_borrow::copy_button_to_topic(&mut self.board, button_id, topic_id)?;
        self.save()?;
        Ok(id)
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
                if self.files_job == FileJob::Audio {
                    if self.selected_audio().is_none() {
                        return Err("Dwell an audio file first".to_string());
                    }
                } else if self.selected_json().is_none() {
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

    pub(super) fn confirm_question(&self) -> String {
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

fn speak_text(button: &SoundboardButton) -> String {
    if !button.utterance_text.is_empty() {
        button.utterance_text.clone()
    } else if !button.source_text.is_empty() {
        button.source_text.clone()
    } else {
        button.label.clone()
    }
}

pub(super) fn voice_catalog(settings: &serde_json::Value) -> Vec<VoiceChoice> {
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

pub(super) fn list_files(dir: &Path, job: FileJob) -> Vec<FileChoice> {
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
        if !dir {
            let keep = match job {
                FileJob::Audio | FileJob::HistoryClip => is_audio_path(&path),
                FileJob::Speak | FileJob::Settings => {
                    path.extension().and_then(|ext| ext.to_str()) == Some("json")
                }
            };
            if !keep {
                continue;
            }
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

pub fn clips_dir() -> PathBuf {
    paths::user_root().join("speech").join("clips")
}

pub fn clip_path(clip_id: &str) -> String {
    if clip_id.trim().is_empty() {
        return String::new();
    }
    let dir = clips_dir();
    for suffix in ["wav", "mp3", "m4a", "aac", "wma", "ogg", "flac"] {
        let path = dir.join(format!("{clip_id}.{suffix}"));
        if path.is_file() {
            return path.to_string_lossy().into_owned();
        }
    }
    dir.join(format!("{clip_id}.mp3"))
        .to_string_lossy()
        .into_owned()
}

fn clip_leaf(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_audio_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("wav" | "mp3" | "m4a" | "aac" | "wma" | "ogg" | "flac")
    )
}

fn import_clip(src: &str) -> Result<String, String> {
    let src_path = Path::new(src);
    if !src_path.is_file() {
        return Err("No clip to pin".to_string());
    }
    let suffix = src_path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("wav")
        .to_ascii_lowercase();
    let dir = clips_dir();
    let _ = fs::create_dir_all(&dir);
    let id = format!("c{}", now_stamp());
    let dest = dir.join(format!("{id}.{suffix}"));
    fs::copy(src_path, &dest).map_err(|err| err.to_string())?;
    Ok(id)
}

fn find_cell_mut<'a>(doc: &'a mut PageDocument, id: &str) -> Option<&'a mut PageCell> {
    fn walk<'a>(grids: &'a mut [gazer_core::page::PageGrid], id: &str) -> Option<&'a mut PageCell> {
        for grid in grids {
            if let Some(cell) = grid.cells.iter_mut().find(|cell| cell.leaf.id == id) {
                return Some(cell);
            }
            if let Some(cell) = walk(&mut grid.sub_grids, id) {
                return Some(cell);
            }
        }
        None
    }
    walk(&mut doc.grids, id)
}

fn set_command(cell: &mut PageCell, command: &str) {
    if let Some(action) = cell.leaf.actions.first_mut() {
        action.command = command.to_string();
    } else if !command.is_empty() {
        cell.leaf.actions.push(PageAction {
            ty: ActionType::Command,
            command: command.to_string(),
            ..PageAction::default()
        });
    }
}

fn rewrite_commands(doc: &mut PageDocument, pairs: &[(&str, &str)]) {
    fn walk_grid(grid: &mut gazer_core::page::PageGrid, pairs: &[(&str, &str)]) {
        for cell in &mut grid.cells {
            if let Some(action) = cell.leaf.actions.first_mut() {
                for (from, to) in pairs {
                    if action.command == *from {
                        action.command = (*to).to_string();
                    } else if let Some(rest) = action.command.strip_prefix(from) {
                        if from.ends_with('.') {
                            action.command = format!("{to}{rest}");
                        }
                    }
                }
            }
        }
        for sub in &mut grid.sub_grids {
            walk_grid(sub, pairs);
        }
    }
    for grid in &mut doc.grids {
        walk_grid(grid, pairs);
    }
}

pub(super) fn decorate_voices(mut doc: PageDocument, state: &ComposeState) -> PageDocument {
    rewrite_commands(
        &mut doc,
        &[
            ("compose.voices.prev", "speech.voiceList.prev"),
            ("compose.voices.next", "speech.voiceList.next"),
            ("compose.voiceGender.all", "speech.gender.all"),
            ("compose.voiceGender.female", "speech.gender.female"),
            ("compose.voiceGender.male", "speech.gender.male"),
            ("compose.voiceLangBrowse", "speech.lang.browse"),
            ("compose.selectVoice.", "speech.voice."),
            ("compose.favoriteVoice.", "speech.fav.toggle."),
            ("compose.previewVoice.", "speech.voicePreview."),
        ],
    );
    if let Some(cell) = find_cell_mut(&mut doc, "search_query") {
        set_command(cell, "speech.voiceSearch");
        if state.voice_search && cell.leaf.caption.is_empty() {
            cell.leaf.caption = "Search".to_string();
        }
    }
    if let Some(cell) = find_cell_mut(&mut doc, "lang") {
        set_command(
            cell,
            if state.voice_lang.is_empty() {
                "speech.lang.all"
            } else {
                "speech.lang.browse"
            },
        );
        cell.leaf.active_state = if state.lang_browse {
            "speech.lang.browse".to_string()
        } else if state.voice_lang.is_empty() {
            "speech.lang.all".to_string()
        } else {
            format!("speech.lang.set.{}", state.voice_lang)
        };
    }
    if let Some(cell) = find_cell_mut(&mut doc, "g_all") {
        cell.leaf.active_state = "speech.gender.all".to_string();
    }
    if let Some(cell) = find_cell_mut(&mut doc, "g_f") {
        cell.leaf.active_state = "speech.gender.female".to_string();
    }
    if let Some(cell) = find_cell_mut(&mut doc, "g_m") {
        cell.leaf.active_state = "speech.gender.male".to_string();
    }
    doc
}

pub(super) fn decorate_name_sheet(mut doc: PageDocument, add: &str, naming: bool) -> PageDocument {
    if let Some(cell) = find_cell_mut(&mut doc, "style_add") {
        set_command(cell, add);
    }
    if let Some(cell) = find_cell_mut(&mut doc, "tag_add") {
        set_command(cell, add);
    }
    if naming {
        if let Some(cell) = find_cell_mut(&mut doc, "style_save") {
            set_command(cell, "compose.saveName");
        }
        if let Some(cell) = find_cell_mut(&mut doc, "tag_save") {
            set_command(cell, "compose.saveName");
        }
    }
    doc
}

pub(super) fn decorate_item_edit(mut doc: PageDocument, state: &ComposeState) -> PageDocument {
    if state.draft.picking_icons {
        if let Some(cell) = find_cell_mut(&mut doc, "icon_done") {
            set_command(cell, "compose.iconSave");
            cell.leaf.label = "Save".to_string();
        }
        let icons = filtered_icons(&state.icon_query);
        let start = state.draft.icon_row * 4;
        for slot in 0..16 {
            if let Some(cell) = find_cell_mut(&mut doc, &format!("icon_{slot}")) {
                if let Some(icon) = icons.get(start + slot) {
                    cell.leaf.icon = (*icon).to_string();
                    set_command(cell, &format!("compose.iconPick.{slot}"));
                    if state.icon_draft == *icon
                        || (state.icon_draft.is_empty() && state.draft.icon == *icon)
                    {
                        cell.leaf.style.background = "accent".to_string();
                    }
                }
            }
        }
        return doc;
    }
    if let Some(cell) = find_cell_mut(&mut doc, "form_save") {
        set_command(cell, "compose.saveName");
    }
    if let Some(cell) = find_cell_mut(&mut doc, "form_delete") {
        set_command(cell, "compose.deleteName");
    }
    if let Some(cell) = find_cell_mut(&mut doc, "form_cancel") {
        set_command(cell, "compose.cancelName");
    }
    if let Some(cell) = find_cell_mut(&mut doc, "form_icon") {
        set_command(cell, "compose.editShowIcons");
    }
    let _ = state;
    doc
}

pub(super) fn decorate_files(mut doc: PageDocument, state: &ComposeState) -> PageDocument {
    if let Some(cell) = find_cell_mut(&mut doc, "file_name") {
        cell.leaf.caption = if state.files_tiles { "Tiles" } else { "List" }.to_string();
    }
    if state.files_job == FileJob::Audio {
        if let Some(cell) = find_cell_mut(&mut doc, "file_merge") {
            set_command(cell, "compose.assignAudio");
            cell.leaf.label = "Assign".to_string();
        }
        if let Some(cell) = find_cell_mut(&mut doc, "file_replace") {
            set_command(cell, "compose.clearAudio");
            cell.leaf.label = "Clear".to_string();
        }
    }
    if state.files_job == FileJob::HistoryClip {
        if let Some(cell) = find_cell_mut(&mut doc, "file_go") {
            set_command(cell, "compose.browserSave");
        }
    }
    let view = if state.files_tiles {
        "compose.fileView.tiles"
    } else {
        "compose.fileView.list"
    };
    if let Some(cell) = find_cell_mut(&mut doc, "file_up") {
        cell.leaf.active_state = view.to_string();
    }
    doc
}

pub(super) fn form_actions_page(current: &str) -> PageDocument {
    let mut doc = PageDocument {
        id: "compose_form_actions_live".to_string(),
        name: "Action".to_string(),
        show_layers: vec![1],
        ..PageDocument::default()
    };
    let mut grid = gazer_core::page::PageGrid {
        id: "board".to_string(),
        desktop_mode: true,
        rows: 6,
        columns: 1,
        ..gazer_core::page::PageGrid::default()
    };
    for (row, (id, label)) in [
        ("speak", "Speak"),
        ("playSound", "Play sound"),
        ("assign", "Assign"),
        ("command", "Command"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut cell = PageCell::default();
        cell.leaf.id = format!("action_{id}");
        cell.leaf.label = label.to_string();
        cell.leaf.actions.push(PageAction {
            ty: ActionType::Command,
            command: format!("compose.pickFormAction.{id}"),
            ..PageAction::default()
        });
        if current == id {
            cell.leaf.style.background = "accent".to_string();
            cell.leaf.active_state = "compose.editMode".to_string();
        }
        cell.row = row as i32 + 1;
        grid.cells.push(cell);
    }
    let mut cancel = PageCell::default();
    cancel.leaf.id = "action_cancel".to_string();
    cancel.leaf.label = "Cancel".to_string();
    cancel.leaf.actions.push(PageAction {
        ty: ActionType::Command,
        command: "compose.closeFormActions".to_string(),
        ..PageAction::default()
    });
    cancel.row = 5;
    grid.cells.push(cancel);
    doc.grids.push(grid);
    doc
}

fn filtered_icons(query: &str) -> Vec<&'static str> {
    PALETTE_ICONS
        .iter()
        .copied()
        .filter(|icon| {
            query.is_empty()
                || icon
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase())
        })
        .collect()
}
