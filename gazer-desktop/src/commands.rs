//! Builtin command dispatch for the egui board.
//!
//! Recognition lives in `gazer_core::commands`. This module runs the live
//! side effects: settings, theme, compose, dwell, volume, and the editor.

use gazer_core::page::{
    ActionType, PageAction, PageAnchor, PageCell, PageChrome, PageDim, PageDimPair, PageDocument,
    PageGrid,
};
use gazer_core::{is_builtin, recognizes, LIVE_COLOR};

use crate::phrase::apply_chip;
use crate::session::Session;

/// True when the shipped catalog or a live prefix knows `name`.
pub fn known(name: &str) -> bool {
    recognizes(name) || name.starts_with("overlay.monitor")
}

/// True when mapping inject should not swallow `name`.
pub fn builtin(name: &str) -> bool {
    is_builtin(name)
}

/// Outcome the board applies after a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOut {
    Note(String),
    Quit,
    OpenEditor,
    OpenSettings,
    OpenPage(String),
    SpeakOrStop,
    StopSpeech,
    ClearPhrase,
    SelectAll,
    Deselect,
    Cut,
    Copy,
    Paste,
    Backspace,
    DeleteWord,
    Insert(String),
    ReplacePhrase { text: String, caret: i32 },
    Rescue,
    RecenterHead,
    Scroll(i32),
    AssistTool(String),
    OpenPreview,
    OpenLogFolder,
    CycleMod(&'static str),
    Inject,
}

/// Classify a command that is not already a `BoardEffect`.
pub fn classify(session: &mut Session, phrase_text: &str, caret: i32, name: &str) -> CommandOut {
    let name = name.trim();
    if name.starts_with("overlay.monitor") {
        return CommandOut::Note(apply_monitor_command(name));
    }
    if name.starts_with("volume.") || name.starts_with("compose.volume.") {
        if let Some(note) = session.apply_volume_command(name) {
            return CommandOut::Note(note);
        }
    }
    if !recognizes(name) {
        return CommandOut::Inject;
    }
    match name {
        "quitApp" => CommandOut::Quit,
        "lookToScroll" | "toggleLookToScroll" => CommandOut::Note(session.toggle("lookToScroll")),
        "lookToMouse" => CommandOut::Note(session.toggle("lookToMouse")),
        "lookToLeftStick" => CommandOut::Note(session.toggle("lookToLeftStick")),
        "lookToRightStick" => CommandOut::Note(session.toggle("lookToRightStick")),
        "toggleComboMouse" => CommandOut::Note(session.toggle("comboMouse")),
        "toggleMagnifier" => CommandOut::Note(session.toggle("magnifier")),
        "toggleGazeReticle" => CommandOut::Note(session.toggle("gazeReticle")),
        "toggleGazeMouseFollow" => CommandOut::Note(session.toggle("gazeMouseFollow")),
        "toggleMouseMoveMagPick" => CommandOut::Note(session.toggle("mouseMoveMagPick")),
        "toggleMouseMoveMagPickCenter" => {
            CommandOut::Note(session.toggle_setting("mouseMoveMagPickCenterOnDwell", true))
        }
        "toggleMouseMoveMagPickFullScreen" => {
            CommandOut::Note(session.toggle_setting("mouseMoveMagPickFullScreen", false))
        }
        "mouseLeftClick"
        | "mouseRightClick"
        | "mouseMiddleClick"
        | "mouseLeftDownUp"
        | "mouseRightDownUp"
        | "mouseMiddleDownUp"
        | "mouseMoveUp"
        | "mouseMoveDown"
        | "mouseMoveLeft"
        | "mouseMoveRight"
        | "mouseMoveToTop"
        | "mouseMoveToBottom"
        | "mouseMoveToLeft"
        | "mouseMoveToRight"
        | "mouseLeftDrag"
        | "leftDragFrom"
        | "leftDragTo"
        | "mouseMoveToGaze"
        | "mouseMoveToGazeClickLoop"
        | "mouseLeftClickAtGaze"
        | "mouseMiddleClickAtGaze"
        | "mouseRightClickAtGaze"
        | "stopAllActionLoops" => CommandOut::AssistTool(name.to_string()),
        "openPreview" => CommandOut::OpenPreview,
        "openLogFolder" => CommandOut::OpenLogFolder,
        "leftShift" => CommandOut::CycleMod("Shift"),
        "rightShift" => CommandOut::CycleMod("RShift"),
        "leftCtrl" => CommandOut::CycleMod("Control"),
        "rightCtrl" => CommandOut::CycleMod("RControl"),
        "leftAlt" => CommandOut::CycleMod("Alt"),
        "rightAlt" => CommandOut::CycleMod("RAlt"),
        "leftWin" => CommandOut::CycleMod("LWin"),
        "rightWin" => CommandOut::CycleMod("RWin"),
        "releaseModifiers" => CommandOut::CycleMod(""),
        other
            if other.starts_with("lts.")
                || other.starts_with("lookTo.scroll.")
                || other.starts_with("lookTo.mouse.")
                || other.starts_with("lookTo.leftStick.")
                || other.starts_with("lookTo.rightStick.") =>
        {
            CommandOut::AssistTool(other.to_string())
        }
        "openPageEditor" => CommandOut::OpenEditor,
        "openSettings" => CommandOut::OpenSettings,
        "rescue.reset" => CommandOut::Rescue,
        "compose.speak" | "speech.preview" => CommandOut::SpeakOrStop,
        "compose.stop" => CommandOut::StopSpeech,
        "compose.clear" => CommandOut::ClearPhrase,
        "compose.backspace" => CommandOut::Backspace,
        "compose.deleteWord" => CommandOut::DeleteWord,
        "compose.undo" | "compose.redo" => CommandOut::Note(session.compose_history(name)),
        "suspendDwell" => {
            session.set_dwell_suspend(true);
            CommandOut::Note("Dwell suspended".to_string())
        }
        "resumeDwell" => {
            session.set_dwell_suspend(false);
            CommandOut::Note("Dwell resumed".to_string())
        }
        "toggleDwell" | "toggleDwellSuspend" => {
            let on = !session.dwell_suspended();
            session.set_dwell_suspend(on);
            CommandOut::Note(if on {
                "Dwell suspended".to_string()
            } else {
                "Dwell resumed".to_string()
            })
        }
        "volume.dec" | "compose.volume.dec" | "volume.down" => {
            CommandOut::Note(crate::actions::volume_command(session, name))
        }
        "volume.inc" | "compose.volume.inc" | "volume.up" => {
            CommandOut::Note(crate::actions::volume_command(session, name))
        }
        "volume.mute" | "volume.set" => {
            CommandOut::Note(crate::actions::volume_command(session, name))
        }
        other if other.starts_with("volume.set.") => {
            CommandOut::Note(crate::actions::volume_command(session, other))
        }
        "headPose.recenter" => CommandOut::RecenterHead,
        "settings.scroll.up" => CommandOut::Scroll(-96),
        "settings.scroll.down" => CommandOut::Scroll(96),
        other if other.starts_with("compose.acceptPrediction.") => {
            let index = other
                .trim_start_matches("compose.acceptPrediction.")
                .parse::<usize>()
                .unwrap_or(0);
            if let Some(word) = session.prediction(index) {
                let (text, next) = apply_chip(phrase_text, caret, &word);
                session.remember_phrase(phrase_text);
                CommandOut::ReplacePhrase { text, caret: next }
            } else {
                CommandOut::Note("No prediction".to_string())
            }
        }
        other
            if other.starts_with("soundboard.play.") || other.starts_with("soundboard.insert.") =>
        {
            soundboard_press(session, other)
        }
        other if other.starts_with("soundboard.topic.") => {
            let id = other.trim_start_matches("soundboard.topic.");
            session.set_compose_topic(id);
            CommandOut::Note(id.to_string())
        }
        other if other.starts_with("soundboard.editTopic.") => {
            let id = other.trim_start_matches("soundboard.editTopic.");
            match session.compose_mut().begin_edit_topic(id) {
                Ok(()) => CommandOut::Note("Edit topic".to_string()),
                Err(error) => CommandOut::Note(error),
            }
        }
        other if other.starts_with("soundboard.edit.") => {
            let id = other.trim_start_matches("soundboard.edit.");
            match session.compose_mut().begin_edit_item(id) {
                Ok(()) => CommandOut::Note("Edit phrase".to_string()),
                Err(error) => CommandOut::Note(error),
            }
        }
        other if other.starts_with("soundboard.assign.") => {
            let id = other.trim_start_matches("soundboard.assign.");
            match session.compose_mut().assign_cell(id, phrase_text) {
                Ok(()) => CommandOut::Note("Add phrase".to_string()),
                Err(error) => CommandOut::Note(error),
            }
        }
        "soundboard.newTopic" => match session.compose_mut().board.new_topic() {
            Ok(id) => {
                let _ = session.compose().save();
                let _ = session.compose_mut().begin_edit_topic(&id);
                CommandOut::Note("New topic".to_string())
            }
            Err(error) => CommandOut::Note(error),
        },
        "soundboard.loadStarters" => {
            session.compose_mut().board = gazer_core::Soundboard::starters();
            let _ = session.compose().save();
            CommandOut::Note("Everyday".to_string())
        }
        "compose.toggleBoardActions" => {
            session.toggle_board_actions();
            CommandOut::Note("Actions".to_string())
        }
        "compose.editPins" => {
            let editing = !session.compose().edit_mode;
            session.compose_mut().edit_mode = editing;
            if editing {
                session.compose_mut().board_note =
                    "Dwell a phrase to edit, or an empty cell to add".to_string();
            } else {
                session.compose_mut().close_sheet();
                session.compose_mut().board_note.clear();
            }
            CommandOut::Note(if editing { "Edit" } else { "Done" }.to_string())
        }
        "compose.pin" => {
            if session.compose().naming != crate::compose::NameCapture::None
                || !session.compose().edit_id.is_empty()
                    && session.compose().open_sheet.as_deref() == Some(gazer_core::LIVE_ITEM_EDIT)
            {
                match session.compose_mut().save_draft() {
                    Ok(()) => CommandOut::Note("Saved".to_string()),
                    Err(error) => CommandOut::Note(error),
                }
            } else {
                classify(session, phrase_text, caret, "compose.editPins")
            }
        }
        "compose.cancelAssign" | "compose.closeSheet" => {
            session.compose_mut().close_sheet();
            CommandOut::Note("Close".to_string())
        }
        "compose.deleteItem" => match session.compose_mut().delete_draft() {
            Ok(()) => CommandOut::Note("Deleted".to_string()),
            Err(error) => CommandOut::Note(error),
        },
        "compose.openHistory" => {
            session.set_history_open(false);
            session.compose_mut().history_page = 0;
            session.compose_mut().history_query.clear();
            session.compose_mut().history_clear_arm = false;
            session.compose_mut().mark_sheet(gazer_core::LIVE_HISTORY);
            CommandOut::Note("History".to_string())
        }
        "compose.openVoices" => {
            session.compose_mut().voice_page = 0;
            session.compose_mut().mark_sheet(gazer_core::LIVE_VOICES);
            CommandOut::Note("Voices".to_string())
        }
        "compose.openStyles" => {
            session.compose_mut().style_page = 0;
            session.compose_mut().mark_sheet(gazer_core::LIVE_STYLES);
            CommandOut::Note("Styles".to_string())
        }
        "compose.openTags" => {
            session.compose_mut().tag_page = 0;
            session.compose_mut().mark_sheet(gazer_core::LIVE_TAGS);
            CommandOut::Note("Tags".to_string())
        }
        "compose.selectAll" => CommandOut::SelectAll,
        "compose.deselect" => CommandOut::Deselect,
        "compose.cut" => CommandOut::Cut,
        "compose.copy" => CommandOut::Copy,
        "compose.paste" => CommandOut::Paste,
        "compose.importFile" | "compose.openFiles" | "compose.importChoose" => {
            session
                .compose_mut()
                .open_files(false, crate::compose::FileJob::Speak);
            CommandOut::Note("Import".to_string())
        }
        "compose.exportFile" | "compose.exportBoard" => {
            session
                .compose_mut()
                .open_files(true, crate::compose::FileJob::Speak);
            CommandOut::Note("Export".to_string())
        }
        other if other.starts_with("history.speak.") || other.starts_with("history.play.") => {
            history_play(session, other)
        }
        other if other.starts_with("history.restore.") => history_restore(session, other),
        other if other.starts_with("history.delete.") => history_delete(session, other),
        other if other.starts_with("history.save.") => {
            let phrase = history_item(session, other)
                .map(|item| item.phrase.clone())
                .unwrap_or_default();
            match session.compose_mut().save_history_to_board(&phrase) {
                Ok(()) => {
                    session.compose_mut().close_sheet();
                    CommandOut::Note("Saved to board".to_string())
                }
                Err(error) => CommandOut::Note(error),
            }
        }
        "history.clear" => {
            if session.compose().history_clear_arm {
                session.compose_mut().history.clear();
                session.compose_mut().history_clear_arm = false;
                session.compose_mut().sheet_dirty = true;
                CommandOut::Note("History cleared".to_string())
            } else {
                session.compose_mut().history_clear_arm = true;
                session.compose_mut().sheet_dirty = true;
                CommandOut::Note("Delete everything?".to_string())
            }
        }
        "history.list.prev" => {
            session.compose_mut().history_page = session.compose().history_page.saturating_sub(1);
            session.compose_mut().sheet_dirty = true;
            CommandOut::Note("History".to_string())
        }
        "history.list.next" => {
            session.compose_mut().history_page += 1;
            session.compose_mut().sheet_dirty = true;
            CommandOut::Note("History".to_string())
        }
        "compose.open" => CommandOut::OpenPage("compose".to_string()),
        other
            if other.starts_with("compose.")
                || other.starts_with("speech.model.")
                || other.starts_with("history.") =>
        {
            compose_sheet_command(session, other)
        }
        other => match session.setting(other) {
            Ok(note) => {
                if session.take_recenter() {
                    CommandOut::RecenterHead
                } else if session.take_open_editor() {
                    CommandOut::OpenEditor
                } else if let Some(delta) = session.take_scroll() {
                    CommandOut::Scroll(delta)
                } else {
                    CommandOut::Note(note)
                }
            }
            Err(error) => CommandOut::Note(error),
        },
    }
}

fn soundboard_press(session: &mut Session, command: &str) -> CommandOut {
    let id = command.rsplit('.').next().unwrap_or("");
    let Some(button) = session.compose().board.find_button(id).cloned() else {
        if let Some(text) = gazer_core::starter_phrase(session.compose_topic(), id) {
            if command.starts_with("soundboard.insert.") {
                return CommandOut::Insert(text);
            }
            crate::tts::speak(&text);
            return CommandOut::Note(text);
        }
        return CommandOut::Note(command.to_string());
    };
    let plan = gazer_core::plan_button(&button);
    if command.starts_with("soundboard.insert.") {
        if plan.insert && !plan.insert_text.trim().is_empty() {
            return CommandOut::Insert(plan.insert_text);
        }
        return CommandOut::Note("Nothing to insert".to_string());
    }
    if !plan.ok {
        return CommandOut::Note(if plan.kind.is_empty() {
            "Unknown command".to_string()
        } else {
            plan.kind
        });
    }
    match plan.kind.as_str() {
        "playSound" => CommandOut::Note("Clip play".to_string()),
        "assign" => {
            if !plan.tag.is_empty() {
                return CommandOut::Insert(format!("[{}]", plan.tag));
            }
            CommandOut::Note("Assigned".to_string())
        }
        "command" => classify_button_command(session, &plan.command),
        _ => {
            if plan.text.trim().is_empty() {
                CommandOut::Note("Nothing to speak".to_string())
            } else {
                crate::tts::speak(&plan.text);
                CommandOut::Note(plan.text)
            }
        }
    }
}

fn classify_button_command(session: &mut Session, command: &str) -> CommandOut {
    match command {
        "selectAll" => CommandOut::SelectAll,
        "deselect" => CommandOut::Deselect,
        "cut" => CommandOut::Cut,
        "copy" => CommandOut::Copy,
        "paste" => CommandOut::Paste,
        "undo" => CommandOut::Note(session.compose_history("compose.undo")),
        "redo" => CommandOut::Note(session.compose_history("compose.redo")),
        "openVoices" => classify(session, "", 0, "compose.openVoices"),
        "openStyles" => classify(session, "", 0, "compose.openStyles"),
        "openTags" => classify(session, "", 0, "compose.openTags"),
        "openHistory" => classify(session, "", 0, "compose.openHistory"),
        "import" => classify(session, "", 0, "compose.importFile"),
        "export" => classify(session, "", 0, "compose.exportFile"),
        _ => CommandOut::Note("Unknown command".to_string()),
    }
}

fn history_item<'a>(
    session: &'a Session,
    command: &str,
) -> Option<&'a crate::compose::HistoryItem> {
    let id = command.rsplit('.').next().unwrap_or("");
    session
        .compose()
        .history
        .iter()
        .find(|item| item.id == id)
        .or_else(|| {
            id.parse::<usize>()
                .ok()
                .and_then(|index| session.compose().history.get(index))
        })
}

fn history_play(session: &Session, command: &str) -> CommandOut {
    if let Some(item) = history_item(session, command) {
        crate::tts::speak(&item.phrase);
        CommandOut::Note(item.phrase.clone())
    } else if let Some(text) = command
        .rsplit('.')
        .next()
        .and_then(|id| id.parse::<usize>().ok())
        .and_then(|index| session.spoken_line(index))
    {
        crate::tts::speak(&text);
        CommandOut::Note(text)
    } else {
        CommandOut::Note("No history".to_string())
    }
}

fn history_restore(session: &mut Session, command: &str) -> CommandOut {
    let Some(item) = history_item(session, command).cloned() else {
        return CommandOut::Note("Unknown history item".to_string());
    };
    session.compose_mut().close_sheet();
    let caret = i32::try_from(item.phrase.encode_utf16().count()).unwrap_or(i32::MAX);
    CommandOut::ReplacePhrase {
        text: item.phrase,
        caret,
    }
}

fn history_delete(session: &mut Session, command: &str) -> CommandOut {
    let id = command.rsplit('.').next().unwrap_or("").to_string();
    session.compose_mut().history.retain(|item| item.id != id);
    session.compose_mut().sheet_dirty = true;
    CommandOut::Note("Deleted".to_string())
}

fn compose_sheet_command(session: &mut Session, name: &str) -> CommandOut {
    match name {
        "compose.voices.prev" => {
            session.compose_mut().voice_page = session.compose().voice_page.saturating_sub(1);
        }
        "compose.voices.next" => session.compose_mut().voice_page += 1,
        "compose.styles.prev" => {
            session.compose_mut().style_page = session.compose().style_page.saturating_sub(1);
        }
        "compose.styles.next" => session.compose_mut().style_page += 1,
        "compose.tags.prev" => {
            session.compose_mut().tag_page = session.compose().tag_page.saturating_sub(1);
        }
        "compose.tags.next" => session.compose_mut().tag_page += 1,
        "compose.files.prev" | "compose.browserPrev" => {
            if name == "compose.browserPrev" {
                session.compose_mut().browser_prev();
            } else {
                session.compose_mut().files_page = session.compose().files_page.saturating_sub(1);
            }
        }
        "compose.files.next" => session.compose_mut().files_page += 1,
        "compose.browserForward" => session.compose_mut().browser_forward(),
        "compose.clearSearch" => {
            session.compose_mut().voice_query.clear();
            session.compose_mut().style_query.clear();
            session.compose_mut().tag_query.clear();
            session.compose_mut().history_query.clear();
        }
        "compose.voiceGender.all" => session.compose_mut().voice_gender.clear(),
        "compose.voiceGender.female" => {
            session.compose_mut().voice_gender = "female".to_string();
        }
        "compose.voiceGender.male" => session.compose_mut().voice_gender = "male".to_string(),
        "compose.clearStyle" => {
            let _ = session.setting_write("speechStyle", serde_json::json!(""));
        }
        "compose.addStyle" => {
            session.compose_mut().naming = crate::compose::NameCapture::Style;
            session.compose_mut().name_backup.clear();
        }
        "compose.addTag" => {
            session.compose_mut().naming = crate::compose::NameCapture::Tag;
            session.compose_mut().name_backup.clear();
        }
        "compose.formField.name" => {
            session.compose_mut().naming = crate::compose::NameCapture::Phrase;
            session.compose_mut().name_phrase_field = false;
        }
        "compose.formField.phrase" => {
            session.compose_mut().naming = crate::compose::NameCapture::Phrase;
            session.compose_mut().name_phrase_field = true;
        }
        "compose.editShowIcons" => session.compose_mut().draft.picking_icons = true,
        "compose.iconDone" => session.compose_mut().draft.picking_icons = false,
        "compose.editShowColors" | "compose.editShowBorder" => {
            session.compose_mut().draft.color = "#8AB4F8".to_string();
        }
        "compose.fileUp" | "compose.browserUp" => session.compose_mut().browser_up(),
        "compose.browserBack" => {
            session.compose_mut().close_sheet();
            session.compose_mut().files_confirm = crate::compose::FileConfirm::None;
            session.compose_mut().files_job = crate::compose::FileJob::Speak;
            return CommandOut::Note("Close".to_string());
        }
        "compose.importConfirm" => return import_boards(session, false),
        "compose.exportConfirm" => return export_boards(session),
        "compose.importMerge" => {
            return arm_or_note(session, crate::compose::FileConfirm::Merge);
        }
        "compose.importReplace" => {
            return arm_or_note(session, crate::compose::FileConfirm::Import);
        }
        "compose.browserSave" => {
            return arm_or_note(session, crate::compose::FileConfirm::Export);
        }
        "compose.fileYes" => return confirm_file_yes(session),
        "compose.fileNo" => {
            session.compose_mut().files_confirm = crate::compose::FileConfirm::None;
            session.compose_mut().sheet_dirty = true;
            return CommandOut::Note("No".to_string());
        }
        other if other.starts_with("compose.selectVoice.") => {
            let id = other.trim_start_matches("compose.selectVoice.");
            let key = if session
                .settings_doc()
                .get("speechModel")
                .and_then(|v| v.as_str())
                == Some("sapi")
                || session.settings_doc().get("speechModel").is_none()
            {
                "sapiVoiceToken"
            } else {
                "elevenVoiceId"
            };
            let _ = session.setting_write(key, serde_json::json!(id));
            session.compose_mut().close_sheet();
            return CommandOut::Note(id.to_string());
        }
        other if other.starts_with("compose.previewVoice.") => {
            crate::tts::speak("Hello");
            return CommandOut::Note("Preview".to_string());
        }
        other if other.starts_with("compose.favoriteVoice.") => {
            let id = other.trim_start_matches("compose.favoriteVoice.");
            let mut favorites = session
                .settings_doc()
                .get("elevenFavoriteVoiceIds")
                .and_then(|value| value.as_array())
                .cloned()
                .unwrap_or_default();
            if let Some(index) = favorites
                .iter()
                .position(|value| value.as_str() == Some(id))
            {
                favorites.remove(index);
            } else {
                favorites.insert(0, serde_json::json!(id));
            }
            let _ = session.setting_write("elevenFavoriteVoiceIds", serde_json::json!(favorites));
            session.compose_mut().sheet_dirty = true;
            return CommandOut::Note("Favorite".to_string());
        }
        other if other.starts_with("compose.applyStyle.") => {
            let style =
                crate::compose::decode_choice(other.trim_start_matches("compose.applyStyle."));
            let _ = session.setting_write("speechStyle", serde_json::json!(style));
            session.compose_mut().close_sheet();
            return CommandOut::Note(style);
        }
        other if other.starts_with("compose.favoriteStyle.") => {
            let style =
                crate::compose::decode_choice(other.trim_start_matches("compose.favoriteStyle."));
            toggle_name(&mut session.compose_mut().style_favorites, &style);
        }
        other if other.starts_with("compose.deleteStyle.") => {
            let style =
                crate::compose::decode_choice(other.trim_start_matches("compose.deleteStyle."));
            session
                .compose_mut()
                .style_names
                .retain(|name| !name.eq_ignore_ascii_case(&style));
        }
        other if other.starts_with("compose.insertTag.") => {
            let tag = crate::compose::decode_choice(other.trim_start_matches("compose.insertTag."));
            session.compose_mut().close_sheet();
            return CommandOut::Insert(format!("[{tag}]"));
        }
        other if other.starts_with("compose.favoriteTag.") => {
            let tag =
                crate::compose::decode_choice(other.trim_start_matches("compose.favoriteTag."));
            toggle_name(&mut session.compose_mut().tag_favorites, &tag);
        }
        other if other.starts_with("compose.deleteTag.") => {
            let tag = crate::compose::decode_choice(other.trim_start_matches("compose.deleteTag."));
            session
                .compose_mut()
                .tag_names
                .retain(|name| !name.eq_ignore_ascii_case(&tag));
        }
        other if other.starts_with("compose.pickIcon.") => {
            session.compose_mut().draft.icon =
                other.trim_start_matches("compose.pickIcon.").to_string();
            session.compose_mut().draft.picking_icons = false;
        }
        other if other.starts_with("compose.fileOpen.") => {
            let path = other.trim_start_matches("compose.fileOpen.");
            session
                .compose_mut()
                .navigate_files(std::path::PathBuf::from(path));
        }
        other if other.starts_with("compose.filePick.") => {
            let path = other.trim_start_matches("compose.filePick.");
            session.compose_mut().pending_import = path.to_string();
            session.compose_mut().files_name = std::path::Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        other if other.starts_with("speech.model.") => {
            let model = other.trim_start_matches("speech.model.");
            let _ = session.setting_write("speechModel", serde_json::json!(model));
        }
        _ => return CommandOut::Note(name.to_string()),
    }
    session.compose_mut().sheet_dirty = true;
    CommandOut::Note(name.to_string())
}

fn toggle_name(list: &mut Vec<String>, name: &str) {
    if let Some(index) = list.iter().position(|item| item.eq_ignore_ascii_case(name)) {
        list.remove(index);
    } else {
        list.insert(0, name.to_string());
    }
}

fn arm_or_note(session: &mut Session, kind: crate::compose::FileConfirm) -> CommandOut {
    match session.compose_mut().arm_confirm(kind) {
        Ok(()) => CommandOut::Note(session.compose().files_name.clone()),
        Err(error) => CommandOut::Note(error),
    }
}

fn confirm_file_yes(session: &mut Session) -> CommandOut {
    let kind = session.compose().files_confirm;
    session.compose_mut().files_confirm = crate::compose::FileConfirm::None;
    match kind {
        crate::compose::FileConfirm::None => CommandOut::Note("Yes".to_string()),
        crate::compose::FileConfirm::Export => {
            if session.compose().files_job == crate::compose::FileJob::Settings {
                export_settings_file(session)
            } else {
                export_boards(session)
            }
        }
        crate::compose::FileConfirm::Import => {
            if session.compose().files_job == crate::compose::FileJob::Settings {
                import_settings_file(session)
            } else {
                import_boards(session, true)
            }
        }
        crate::compose::FileConfirm::Merge => import_boards(session, false),
    }
}

fn import_settings_file(session: &mut Session) -> CommandOut {
    let Some(path) = session.compose().selected_json() else {
        return CommandOut::Note("Dwell a JSON file first".to_string());
    };
    match session.import_settings_from(&path) {
        Ok(note) => {
            session.compose_mut().close_sheet();
            CommandOut::Note(note)
        }
        Err(error) => CommandOut::Note(error),
    }
}

fn export_settings_file(session: &mut Session) -> CommandOut {
    let name = if session.compose().files_name.trim().is_empty() {
        "gazer-settings.json".to_string()
    } else {
        session.compose().files_name.clone()
    };
    let path = session.compose().files_dir.join(name);
    match session.export_settings_to(&path) {
        Ok(note) => {
            session.compose_mut().close_sheet();
            CommandOut::Note(note)
        }
        Err(error) => CommandOut::Note(error),
    }
}

fn import_boards(session: &mut Session, replace: bool) -> CommandOut {
    let path = session
        .compose()
        .selected_json()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| session.compose().pending_import.clone());
    if path.is_empty() {
        return CommandOut::Note("Dwell a JSON file first".to_string());
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return CommandOut::Note("Could not read file".to_string());
    };
    if replace {
        session.compose_mut().board = gazer_core::Soundboard::from_json(&raw);
    } else {
        let incoming = gazer_core::Soundboard::from_json(&raw);
        for topic in incoming.topics {
            if session.compose().board.topics.len() >= 8 {
                break;
            }
            if !session
                .compose()
                .board
                .topics
                .iter()
                .any(|existing| existing.id == topic.id)
            {
                session.compose_mut().board.topics.push(topic);
            }
        }
    }
    let _ = session.compose().save();
    session.compose_mut().close_sheet();
    session.compose_mut().board_note = if replace {
        "Boards replaced".to_string()
    } else {
        "Boards merged".to_string()
    };
    CommandOut::Note(session.compose().board_note.clone())
}

fn export_boards(session: &mut Session) -> CommandOut {
    let name = if session.compose().files_name.is_empty() {
        "boards.json".to_string()
    } else {
        session.compose().files_name.clone()
    };
    let path = session.compose().files_dir.join(name);
    match std::fs::write(&path, session.compose().board.to_json()) {
        Ok(()) => {
            session.compose_mut().close_sheet();
            session.compose_mut().board_note = format!("Saved {}", path.display());
            CommandOut::Note(session.compose().board_note.clone())
        }
        Err(error) => CommandOut::Note(error.to_string()),
    }
}

/// Build a live color page for `settings.edit.color.<key>`.
pub fn color_page(key: &str, hex: &str) -> PageDocument {
    let draft = crate::theme::parse_css_color(hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
    let alpha = draft.a;
    let hex_shown = format!("#{:02X}{:02X}{:02X}", draft.r, draft.g, draft.b);
    let opacity = ((f32::from(alpha) * 100.0) / 255.0).round() as i32;
    let mut doc = PageDocument {
        id: LIVE_COLOR.to_string(),
        name: format!("Color {key}"),
        show_layers: vec![1],
        ..PageDocument::default()
    };
    let mut grid = PageGrid {
        id: "board".to_string(),
        rows: 2,
        columns: 2,
        desktop_mode: true,
        anchor: PageAnchor::Center,
        size: PageDimPair {
            x: PageDim::pixels(1080.0),
            y: PageDim::pixels(1080.0),
        },
        column_tracks: vec![star(1.0), star(2.0)],
        gap_px: 12,
        margin_px: 12,
        style: PageChrome {
            background: "bgMain".to_string(),
            ..PageChrome::default()
        },
        ..PageGrid::default()
    };

    let mut left = nested("picker", 0, 0, 5, 10, 6);
    left.row_tracks = vec![star(6.5), star(1.0), star(0.9), star(0.9), star(0.8)];

    let mut hsv = nested("hsv", 0, 0, 3, 3, 6);
    hsv.col_span = 10;
    hsv.row_tracks = vec![star(0.9), star(6.0), star(0.9)];
    hsv.column_tracks = vec![star(0.9), star(8.0), star(0.9)];
    hsv.cells.push(command_cell(
        "field_up",
        "↑",
        "settings.color.field.up",
        0,
        1,
    ));
    hsv.cells.push(command_cell(
        "field_left",
        "←",
        "settings.color.field.left",
        1,
        0,
    ));
    let mut field = command_cell("colorfield", "", "", 1, 1);
    field.leaf.role = "colorfield".to_string();
    field.leaf.caption = crate::theme::hex_of(draft);
    hsv.cells.push(field);
    hsv.cells.push(command_cell(
        "field_right",
        "→",
        "settings.color.field.right",
        1,
        2,
    ));
    hsv.cells.push(command_cell(
        "field_down",
        "↓",
        "settings.color.field.down",
        2,
        1,
    ));
    left.sub_grids.push(hsv);

    let mut eyedrop = command_cell("eyedrop", "", "settings.color.eyedropper", 1, 0);
    eyedrop.leaf.icon = "colorize".to_string();
    eyedrop.col_span = 5;
    left.cells.push(eyedrop);
    let mut click_at = command_cell("click_gaze", "", "settings.color.pickAtGaze", 1, 5);
    click_at.leaf.icon = "adsClick".to_string();
    click_at.col_span = 5;
    left.cells.push(click_at);

    left.cells.push(command_cell(
        "dec_h",
        "",
        "settings.color.nudge.h.dec",
        2,
        0,
    ));
    let mut hue = command_cell("track_h", "Hue", "", 2, 1);
    hue.leaf.role = "slider".to_string();
    hue.leaf.caption = "h".to_string();
    hue.col_span = 8;
    left.cells.push(hue);
    left.cells.push(command_cell(
        "inc_h",
        "",
        "settings.color.nudge.h.inc",
        2,
        9,
    ));

    left.cells.push(command_cell(
        "dec_a",
        "",
        "settings.color.nudge.a.dec",
        3,
        0,
    ));
    let mut alpha_track = command_cell("track_a", "Opacity", "", 3, 1);
    alpha_track.leaf.role = "slider".to_string();
    alpha_track.leaf.caption = "a".to_string();
    alpha_track.col_span = 8;
    left.cells.push(alpha_track);
    left.cells.push(command_cell(
        "inc_a",
        "",
        "settings.color.nudge.a.inc",
        3,
        9,
    ));

    let mut hex_cell = command_cell("hex", &hex_shown, "settings.color.editHex", 4, 0);
    hex_cell.col_span = 6;
    hex_cell.leaf.style.background = crate::theme::hex_of(draft);
    hex_cell.leaf.caption = crate::theme::hex_of(draft);
    left.cells.push(hex_cell);
    let mut preview = command_cell("preview", "", "", 1, 0);
    preview.leaf.role = "preview".to_string();
    preview.col_span = 10;
    preview.leaf.caption = crate::theme::hex_of(draft);
    left.cells.push(preview);
    let mut opacity_label = command_cell(
        "opacity_label",
        &format!("{opacity}%"),
        "settings.color.edit.a",
        4,
        6,
    );
    opacity_label.col_span = 4;
    opacity_label.leaf.role = "value".to_string();
    left.cells.push(opacity_label);
    grid.sub_grids.push(left);

    let mut right = nested("swatches", 0, 1, 2, 1, 6);
    right.row_tracks = vec![star(11.0), star(1.1)];
    let mut palette = nested(
        "palette",
        0,
        0,
        crate::theme::picker_palette_count() as i32 / 18,
        18,
        4,
    );
    palette.rows = 11;
    palette.columns = 18;
    for index in 0..crate::theme::picker_palette_count() {
        let Some((col, row)) = crate::theme::picker_palette_row_col(index) else {
            continue;
        };
        let color = crate::theme::picker_palette_color(index, alpha)
            .unwrap_or(crate::theme::Rgba::rgb(0, 0, 0));
        let mut cell = command_cell(
            &format!("palette_{index}"),
            "",
            &format!("settings.color.palette.{index}"),
            row as i32,
            col as i32,
        );
        cell.leaf.role = "swatchrect".to_string();
        cell.leaf.style.background = crate::theme::hex_of(color);
        palette.cells.push(cell);
    }
    right.sub_grids.push(palette);

    let mut actions = nested("actions", 1, 0, 1, 3, 6);
    actions.cells.push(command_cell(
        "color_none",
        "None",
        "settings.color.none",
        0,
        0,
    ));
    actions
        .cells
        .push(command_cell("save", "Save", "settings.color.save", 0, 1));
    actions.cells.push(command_cell(
        "cancel",
        "Cancel",
        "settings.color.cancel",
        0,
        2,
    ));
    right.sub_grids.push(actions);
    grid.sub_grids.push(right);
    doc.grids.push(grid);
    doc
}

fn nested(id: &str, row: i32, col: i32, rows: i32, columns: i32, gap: i32) -> PageGrid {
    PageGrid {
        id: id.to_string(),
        nested: true,
        row,
        col,
        rows,
        columns,
        gap_px: gap,
        ..PageGrid::default()
    }
}

fn star(weight: f64) -> gazer_core::page::PageTrackSize {
    gazer_core::page::PageTrackSize {
        kind: gazer_core::page::TrackKind::Star,
        star: weight,
        dim: gazer_core::page::PageDim::default(),
    }
}

fn command_cell(id: &str, label: &str, command: &str, row: i32, col: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    if !command.is_empty() {
        cell.leaf.actions.push(PageAction {
            ty: ActionType::Command,
            command: command.to_string(),
            ..PageAction::default()
        });
    }
    cell.row = row;
    cell.col = col;
    cell
}

fn apply_monitor_command(name: &str) -> String {
    match name {
        "overlay.monitor.next" => {
            let index = crate::overlay::cycle_monitor(1);
            format!("Monitor {}", index + 1)
        }
        "overlay.monitor.prev" => {
            let index = crate::overlay::cycle_monitor(-1);
            format!("Monitor {}", index + 1)
        }
        "overlay.monitor.primary" => {
            let monitors = crate::overlay::list_monitors();
            if let Some(primary) = monitors.iter().find(|monitor| monitor.primary) {
                let _ = crate::overlay::select_monitor(primary.index);
            }
            "Primary monitor".to_string()
        }
        other if other.starts_with("overlay.monitor.") => {
            let tail = other.trim_start_matches("overlay.monitor.");
            if let Ok(index) = tail.parse::<usize>() {
                if crate::overlay::select_monitor(index) {
                    return format!("Monitor {}", index + 1);
                }
            }
            "Unknown monitor".to_string()
        }
        _ => "Monitor".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::commands_in_xml;
    use std::fs;

    #[test]
    fn every_layout_command_is_recognized() {
        let dir = crate::paths::layouts_dir();
        let mut missing = Vec::new();
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
                continue;
            }
            let xml = fs::read_to_string(&path).unwrap();
            for name in commands_in_xml(&xml) {
                if !known(&name) {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "unknown: {missing:?}");
    }

    #[test]
    fn classify_covers_dwell_theme_and_compose() {
        let mut session = Session::blank();
        assert_eq!(
            classify(&mut session, "", 0, "suspendDwell"),
            CommandOut::Note("Dwell suspended".to_string())
        );
        assert!(session.dwell_suspended());
        let theme = classify(&mut session, "", 0, "theme.light");
        assert!(matches!(theme, CommandOut::Note(_)));
        assert_eq!(
            gazer_core::setting_prop(session.settings_doc(), "theme.light"),
            Some(true)
        );
        session.set_predictions(vec!["hello".to_string()]);
        match classify(&mut session, "he", 2, "compose.acceptPrediction.0") {
            CommandOut::ReplacePhrase { text, .. } => assert!(text.contains("hello")),
            other => panic!("{other:?}"),
        }
        session.remember_spoken("Hello there");
        assert_eq!(
            classify(&mut session, "", 0, "compose.openHistory"),
            CommandOut::Note("History".to_string())
        );
        assert_eq!(
            session.compose().open_sheet.as_deref(),
            Some(gazer_core::LIVE_HISTORY)
        );
        assert_eq!(session.spoken_line(0).as_deref(), Some("Hello there"));
        assert_eq!(
            classify(&mut session, "", 0, "compose.openVoices"),
            CommandOut::Note("Voices".to_string())
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.speak"),
            CommandOut::SpeakOrStop
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.stop"),
            CommandOut::StopSpeech
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.cut"),
            CommandOut::Cut
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.openStyles"),
            CommandOut::Note("Styles".to_string())
        );
        assert_eq!(
            session.compose().open_sheet.as_deref(),
            Some(gazer_core::LIVE_STYLES)
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.selectAll"),
            CommandOut::SelectAll
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.editPins"),
            CommandOut::Note("Edit".to_string())
        );
        assert!(session.compose().edit_mode);
        assert_eq!(
            classify(&mut session, "", 0, "compose.open"),
            CommandOut::OpenPage("compose".to_string())
        );
    }

    #[test]
    fn compose_file_browser_commands_open_navigate_and_confirm() {
        let mut session = Session::blank();
        let root = std::env::temp_dir().join(format!("gazer-cmd-files-{}", std::process::id()));
        let child = root.join("nested");
        std::fs::create_dir_all(&child).unwrap();
        let json = root.join("boards.json");
        std::fs::write(&json, session.compose().board.to_json()).unwrap();
        session.compose_mut().files_dir = root.clone();
        assert_eq!(
            classify(&mut session, "", 0, "compose.openFiles"),
            CommandOut::Note("Import".to_string())
        );
        assert_eq!(
            session.compose().open_sheet.as_deref(),
            Some(gazer_core::LIVE_FILES)
        );
        session.compose_mut().navigate_files(child.clone());
        assert_eq!(
            classify(&mut session, "", 0, "compose.browserPrev"),
            CommandOut::Note("compose.browserPrev".to_string())
        );
        assert_eq!(session.compose().files_dir, root);
        session.compose_mut().navigate_files(child.clone());
        let _ = classify(&mut session, "", 0, "compose.browserUp");
        assert_eq!(session.compose().files_dir, root);
        session.compose_mut().pending_import = json.to_string_lossy().into_owned();
        session.compose_mut().files_name = "boards.json".to_string();
        assert!(matches!(
            classify(&mut session, "", 0, "compose.importMerge"),
            CommandOut::Note(_)
        ));
        assert_eq!(
            session.compose().files_confirm,
            crate::compose::FileConfirm::Merge
        );
        assert_eq!(
            classify(&mut session, "", 0, "compose.fileNo"),
            CommandOut::Note("No".to_string())
        );
        assert_eq!(
            session.compose().files_confirm,
            crate::compose::FileConfirm::None
        );
        let _ = classify(&mut session, "", 0, "compose.importReplace");
        assert_eq!(
            session.compose().files_confirm,
            crate::compose::FileConfirm::Import
        );
        let yes = classify(&mut session, "", 0, "compose.fileYes");
        assert!(matches!(yes, CommandOut::Note(_)));
        session.compose_mut().files_dir = root.clone();
        let _ = classify(&mut session, "", 0, "compose.exportFile");
        session.compose_mut().files_name = "out.json".to_string();
        let _ = classify(&mut session, "", 0, "compose.browserSave");
        assert_eq!(
            session.compose().files_confirm,
            crate::compose::FileConfirm::Export
        );
        let saved = classify(&mut session, "", 0, "compose.fileYes");
        assert!(matches!(saved, CommandOut::Note(_)));
        assert!(root.join("out.json").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn compose_stop_does_not_start_speech() {
        let mut session = Session::blank();
        crate::tts::cancel();
        assert_eq!(
            classify(&mut session, "Hello", 5, "compose.stop"),
            CommandOut::StopSpeech
        );
        assert!(!crate::tts::busy());
    }

    #[test]
    fn classify_registers_mouse_preview_and_shift_commands() {
        let mut session = Session::blank();
        for name in [
            "mouseLeftClick",
            "mouseRightClick",
            "mouseMiddleClick",
            "mouseLeftDownUp",
            "mouseRightDownUp",
            "mouseMiddleDownUp",
            "mouseMoveUp",
            "mouseMoveDown",
            "mouseMoveLeft",
            "mouseMoveRight",
            "mouseMoveToTop",
            "mouseMoveToBottom",
            "mouseMoveToLeft",
            "mouseMoveToRight",
            "leftDragFrom",
            "leftDragTo",
            "stopAllActionLoops",
        ] {
            assert_eq!(
                classify(&mut session, "", 0, name),
                CommandOut::AssistTool(name.to_string()),
                "{name}"
            );
        }
        assert_eq!(
            classify(&mut session, "", 0, "openPreview"),
            CommandOut::OpenPreview
        );
        assert_eq!(
            classify(&mut session, "", 0, "openLogFolder"),
            CommandOut::OpenLogFolder
        );
        assert_eq!(
            classify(&mut session, "", 0, "leftShift"),
            CommandOut::CycleMod("Shift")
        );
        assert_eq!(
            classify(&mut session, "", 0, "rightShift"),
            CommandOut::CycleMod("RShift")
        );
        assert_eq!(
            classify(&mut session, "", 0, "rescue.reset"),
            CommandOut::Rescue
        );
    }

    #[test]
    fn volume_commands_nudge_the_speak_endpoint() {
        let mut session = Session::blank();
        assert!(session.volume_mut().set_percent(40));
        assert_eq!(
            classify(&mut session, "", 0, "volume.inc"),
            CommandOut::Note("Volume up".to_string())
        );
        assert_eq!(session.volume_percent(), 50);
        assert_eq!(
            classify(&mut session, "", 0, "volume.dec"),
            CommandOut::Note("Volume down".to_string())
        );
        assert_eq!(session.volume_percent(), 40);
        assert_eq!(
            classify(&mut session, "", 0, "volume.set.25"),
            CommandOut::Note("25%".to_string())
        );
        assert_eq!(session.volume_percent(), 25);
        assert_eq!(
            classify(&mut session, "", 0, "volume.mute"),
            CommandOut::Note("Volume mute".to_string())
        );
        assert!(session.volume_muted());
        assert_eq!(session.volume_percent(), 0);
        assert!(session.prop("volume.mute"));
        assert_eq!(session.label("volume"), "0%");
    }

    #[test]
    fn color_page_builds_the_full_tailwind_palette() {
        let page = color_page("customPrimaryColor", "#1E97F3");
        let palette = page.grids[0]
            .sub_grids
            .iter()
            .find(|grid| grid.id == "swatches")
            .unwrap()
            .sub_grids
            .iter()
            .find(|grid| grid.id == "palette")
            .unwrap();
        assert_eq!(palette.cells.len(), 198);
        assert_eq!(palette.rows, 11);
        assert_eq!(palette.columns, 18);
        assert!(page.grids[0]
            .sub_grids
            .iter()
            .any(|grid| grid.id == "picker"
                && grid
                    .sub_grids
                    .iter()
                    .any(|hsv| hsv.cells.iter().any(|cell| cell.leaf.role == "colorfield"))));
        assert_eq!(page.id, LIVE_COLOR);
        assert_eq!(page.grids[0].anchor, gazer_core::page::PageAnchor::Center);
        assert_eq!(page.grids[0].size.x.value, 1080.0);
        assert_eq!(page.grids[0].style.background, "bgMain");
        assert!(page.grids[0].sub_grids.iter().any(|grid| {
            grid.id == "picker"
                && grid.cells.iter().any(|cell| {
                    cell.leaf
                        .actions
                        .iter()
                        .any(|action| action.command == "settings.color.eyedropper")
                })
        }));
    }
}
