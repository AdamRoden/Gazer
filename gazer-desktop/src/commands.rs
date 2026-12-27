//! Builtin command dispatch for the egui board.
//!
//! Recognition lives in `gazer_core::commands`. This module runs the live
//! side effects: settings, theme, compose, dwell, volume, and the editor.

use gazer_core::{is_builtin, recognizes, LIVE_COLOR};

use crate::phrase::apply_chip;
use crate::session::Session;

#[path = "color_page.rs"]
mod color_page;
pub use color_page::color_page;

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
        "compose.speak" => CommandOut::SpeakOrStop,
        "speech.preview" => {
            crate::tts::speak_without_history("This is a preview.");
            CommandOut::Note("Preview".to_string())
        }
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
        "compose.pin" | "compose.saveName" => {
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
        "compose.cancelAssign" | "compose.closeSheet" | "compose.cancelName" => {
            session.compose_mut().cancel_draft();
            CommandOut::Note("Close".to_string())
        }
        "compose.deleteItem" | "compose.deleteName" => match session.compose_mut().delete_draft() {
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
            crate::voices_catalog::request_if_stale(session.settings_doc());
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
                session.compose_mut().clear_history();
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
                || other.starts_with("speech.")
                || other.starts_with("history.") =>
        {
            crate::compose_commands::apply(session, other)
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
        "playSound" => {
            let path = crate::compose::clip_path(&button.clip_id);
            if path.is_empty() || !std::path::Path::new(&path).is_file() {
                CommandOut::Note("Clip play failed".to_string())
            } else {
                let _ = crate::tts::play_clip(&path);
                CommandOut::Note("Clip play".to_string())
            }
        }
        "assign" => assign_button(session, &plan),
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

fn assign_button(session: &mut Session, plan: &gazer_core::ButtonPlan) -> CommandOut {
    let model = session
        .settings_doc()
        .get("speechModel")
        .and_then(|value| value.as_str())
        .unwrap_or("sapi");
    if !plan.voice_id.is_empty() {
        let key = if crate::tts::is_eleven_model(model) {
            "elevenVoiceId"
        } else {
            "sapiVoiceToken"
        };
        let _ = session.setting_write(key, serde_json::json!(plan.voice_id));
    }
    if !plan.style.is_empty() {
        let name = crate::tts::normalize_style_name(&plan.style);
        if !name.is_empty() {
            let _ = session.setting_write("speechStyle", serde_json::json!(name));
        }
    }
    if !plan.tag.is_empty() {
        let tag = crate::tts::normalize_standing_tag(&plan.tag);
        if !tag.is_empty() {
            return CommandOut::Insert(format!("[{tag}]"));
        }
    }
    CommandOut::Note("Assigned".to_string())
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
        let clip = session.compose().history_clip(&item.id);
        if !crate::tts::play_clip(&clip.to_string_lossy()) {
            crate::tts::speak_without_history(&item.phrase);
        }
        CommandOut::Note(item.phrase.clone())
    } else if let Some(text) = command
        .rsplit('.')
        .next()
        .and_then(|id| id.parse::<usize>().ok())
        .and_then(|index| session.spoken_line(index))
    {
        crate::tts::speak_without_history(&text);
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
    session.compose_mut().delete_history(&id);
    session.compose_mut().sheet_dirty = true;
    CommandOut::Note("Deleted".to_string())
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
    fn compose_and_speech_parity_commands_update_live_state() {
        let mut session = Session::blank();
        let id = session.compose().board.topics[0].buttons[0].id.clone();
        session.compose_mut().begin_edit_item(&id).unwrap();
        assert_eq!(
            classify(&mut session, "", 0, "compose.saveName"),
            CommandOut::Note("Saved".to_string())
        );

        session.compose_mut().begin_edit_item(&id).unwrap();
        assert_eq!(
            classify(&mut session, "", 0, "compose.cancelName"),
            CommandOut::Note("Close".to_string())
        );
        assert!(session.compose().edit_id.is_empty() || session.compose().open_sheet.is_none());

        let _ = classify(&mut session, "", 0, "compose.openStyles");
        assert_eq!(
            classify(&mut session, "", 0, "compose.beginStyleName"),
            CommandOut::Note("Style name".to_string())
        );
        session.compose_mut().name_backup = "bright".to_string();
        assert_eq!(
            classify(&mut session, "", 0, "compose.saveName"),
            CommandOut::Note("Saved".to_string())
        );
        assert!(session
            .compose()
            .style_names
            .iter()
            .any(|name| name == "bright"));

        let _ = classify(&mut session, "", 0, "compose.openTags");
        let _ = classify(&mut session, "", 0, "compose.beginTagName");
        session.compose_mut().name_backup = "cheer".to_string();
        let _ = classify(&mut session, "", 0, "compose.saveName");
        assert!(session
            .compose()
            .tag_names
            .iter()
            .any(|name| name == "cheer"));

        session.compose_mut().begin_edit_item(&id).unwrap();
        assert_eq!(
            classify(&mut session, "", 0, "compose.exportPhrase"),
            CommandOut::Note("No audio to save".to_string())
        );
        let topic = session.compose().board.topics[0].id.clone();
        session.compose_mut().begin_edit_topic(&topic).unwrap();
        assert_eq!(
            classify(&mut session, "", 0, "compose.exportTopic"),
            CommandOut::Note("Export topic".to_string())
        );

        session.compose_mut().begin_edit_item(&id).unwrap();
        let _ = classify(&mut session, "", 0, "compose.pickFormAction.playSound");
        session.compose_mut().begin_edit_item(&id).unwrap();
        assert_eq!(
            classify(&mut session, "", 0, "compose.browseAudio"),
            CommandOut::Note("Audio".to_string())
        );
        assert_eq!(session.compose().files_job, crate::compose::FileJob::Audio);
        let _ = classify(&mut session, "", 0, "compose.fileView.tiles");
        assert!(session.compose().files_tiles);
        assert!(session.prop("compose.fileView.tiles"));
        let _ = classify(&mut session, "", 0, "compose.fileView.list");
        assert!(!session.compose().files_tiles);

        session.compose_mut().begin_edit_item(&id).unwrap();
        let _ = classify(&mut session, "", 0, "compose.editShowIcons");
        let _ = classify(&mut session, "", 0, "compose.iconSearch");
        session.compose_mut().type_capture("ho");
        assert_eq!(session.compose().icon_query, "ho");
        session.compose_mut().icon_draft = "home".to_string();
        let _ = classify(&mut session, "", 0, "compose.iconSave");
        assert_eq!(session.compose().draft.icon, "home");
        let _ = classify(&mut session, "", 0, "compose.iconCancel");

        session.compose_mut().begin_edit_item(&id).unwrap();
        let _ = classify(&mut session, "", 0, "compose.openFormActions");
        assert!(session.compose().form_actions_open);
        let _ = classify(&mut session, "", 0, "compose.pickFormAction.assign");
        assert_eq!(session.compose().form_action, "assign");
        let _ = classify(&mut session, "", 0, "compose.formPick.voice");
        assert_eq!(session.compose().form_pick, crate::compose::FormPick::Voice);
        let _ = classify(&mut session, "", 0, "speech.voice.sapi-female");
        assert_eq!(session.compose().form_voice, "sapi-female");
        let _ = classify(&mut session, "", 0, "compose.formClear.voice");
        assert!(session.compose().form_voice.is_empty());
        let _ = classify(&mut session, "", 0, "compose.closeFormActions");

        let _ = classify(&mut session, "", 0, "compose.openVoices");
        let _ = classify(&mut session, "", 0, "speech.gender.female");
        assert_eq!(session.compose().voice_gender, "female");
        assert!(session.prop("speech.gender.female"));
        let _ = classify(&mut session, "", 0, "speech.lang.set.en");
        assert_eq!(session.compose().voice_lang, "en");
        let _ = classify(&mut session, "", 0, "speech.lang.browse");
        assert!(session.compose().lang_browse);
        let _ = classify(&mut session, "", 0, "speech.voiceSearch");
        assert!(session.compose().voice_search);
        let _ = classify(&mut session, "", 0, "speech.voiceList.next");
        assert_eq!(session.compose().voice_page, 1);
        let _ = classify(&mut session, "", 0, "speech.voiceList.prev");
        assert_eq!(session.compose().voice_page, 0);
        let _ = session.setting_write("speechModel", serde_json::json!("eleven_v4"));
        let _ = session.setting_write("elevenVoiceId", serde_json::json!("voice-9"));
        let _ = session.setting_write("elevenFavoriteVoiceIds", serde_json::json!([]));
        let _ = classify(&mut session, "", 0, "speech.fav.toggle");
        assert!(session.prop("speech.fav.voice-9"));

        let _ = session.setting_write("speechSpeed", serde_json::json!(1.0));
        let _ = classify(&mut session, "", 0, "speech.speed.inc");
        let speed = session
            .settings_doc()
            .get("speechSpeed")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!((speed - 1.1).abs() < 1e-9);
        let _ = session.setting_write("speechPitch", serde_json::json!(1.0));
        let _ = classify(&mut session, "", 0, "speech.pitch.dec");
        let pitch = session
            .settings_doc()
            .get("speechPitch")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!((pitch - 0.9).abs() < 1e-9);
        let _ = session.setting_write("speechVolume", serde_json::json!(1.0));
        let _ = classify(&mut session, "", 0, "speech.volume.inc");
        let volume = session
            .settings_doc()
            .get("speechVolume")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!((volume - 1.5).abs() < 1e-9);

        let _ = classify(&mut session, "", 0, "compose.autoType");
        assert!(session.compose().auto_type.enabled);
        let _ = classify(&mut session, "", 0, "compose.autoType");
        assert!(!session.compose().auto_type.enabled);

        session.compose_mut().begin_edit_item(&id).unwrap();
        let dest = session.compose().board.topics[1].id.clone();
        let before = session
            .compose()
            .board
            .find_topic(&dest)
            .unwrap()
            .buttons
            .len();
        assert_eq!(
            classify(&mut session, "", 0, &format!("compose.copyToTopic.{dest}")),
            CommandOut::Note("Copied".to_string())
        );
        assert_eq!(
            session
                .compose()
                .board
                .find_topic(&dest)
                .unwrap()
                .buttons
                .len(),
            before + 1
        );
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
    fn assign_button_applies_voice_style_and_tag() {
        let mut session = Session::blank();
        let _ = session.setting_write("speechModel", serde_json::json!("eleven_v4"));
        let id = session.compose().board.topics[0].buttons[0].id.clone();
        {
            let button = session.compose_mut().board.find_button_mut(&id).unwrap();
            button.action_type = "assign".to_string();
            button.action_voice_id = "voice-assign".to_string();
            button.action_style = "[Happy]".to_string();
            button.action_tag = "loud".to_string();
        }
        assert_eq!(
            classify(&mut session, "", 0, &format!("soundboard.play.{id}")),
            CommandOut::Insert("[loud]".to_string())
        );
        assert_eq!(
            session
                .settings_doc()
                .get("elevenVoiceId")
                .and_then(|value| value.as_str()),
            Some("voice-assign")
        );
        assert_eq!(
            session
                .settings_doc()
                .get("speechStyle")
                .and_then(|value| value.as_str()),
            Some("Happy")
        );

        let _ = session.setting_write("speechModel", serde_json::json!("sapi"));
        {
            let button = session.compose_mut().board.find_button_mut(&id).unwrap();
            button.action_voice_id = "sapi-token".to_string();
            button.action_style.clear();
            button.action_tag.clear();
        }
        assert_eq!(
            classify(&mut session, "", 0, &format!("soundboard.play.{id}")),
            CommandOut::Note("Assigned".to_string())
        );
        assert_eq!(
            session
                .settings_doc()
                .get("sapiVoiceToken")
                .and_then(|value| value.as_str()),
            Some("sapi-token")
        );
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
