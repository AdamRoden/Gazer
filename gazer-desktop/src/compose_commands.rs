//! Compose, speech, and history sheet commands.

use crate::commands::CommandOut;
use crate::session::Session;

pub(crate) fn apply(session: &mut Session, name: &str) -> CommandOut {
    match name {
        "compose.voices.prev" | "speech.voiceList.prev" => {
            session.compose_mut().voice_page = session.compose().voice_page.saturating_sub(1);
        }
        "compose.voices.next" | "speech.voiceList.next" => session.compose_mut().voice_page += 1,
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
        "compose.voiceGender.all" | "speech.gender.all" => {
            session.compose_mut().voice_gender.clear();
            session.compose_mut().voice_page = 0;
        }
        "compose.voiceGender.female" | "speech.gender.female" => {
            session.compose_mut().voice_gender = "female".to_string();
            session.compose_mut().voice_page = 0;
        }
        "compose.voiceGender.male" | "speech.gender.male" => {
            session.compose_mut().voice_gender = "male".to_string();
            session.compose_mut().voice_page = 0;
        }
        "speech.lang.all" => {
            session.compose_mut().voice_lang.clear();
            session.compose_mut().lang_browse = false;
            session.compose_mut().voice_page = 0;
        }
        "speech.lang.browse" | "compose.voiceLangBrowse" => {
            session.compose_mut().lang_browse = !session.compose().lang_browse;
            session.compose_mut().voice_search = true;
            session.compose_mut().voice_page = 0;
        }
        "speech.voiceSearch" => {
            session.compose_mut().voice_search = true;
            if session.compose().open_sheet.as_deref() != Some(gazer_core::LIVE_VOICES) {
                session.compose_mut().mark_sheet(gazer_core::LIVE_VOICES);
            }
            crate::voices_catalog::request_if_stale(session.settings_doc());
        }
        "speech.fav.toggle" => {
            let id = current_voice_id(session);
            toggle_voice_favorite(session, &id);
            return CommandOut::Note("Favorite".to_string());
        }
        "speech.speed.dec" => return nudge_speech(session, "speechSpeed", -0.1, 0.25, 4.0),
        "speech.speed.inc" => return nudge_speech(session, "speechSpeed", 0.1, 0.25, 4.0),
        "speech.pitch.dec" => return nudge_speech(session, "speechPitch", -0.1, 0.5, 2.0),
        "speech.pitch.inc" => return nudge_speech(session, "speechPitch", 0.1, 0.5, 2.0),
        "speech.volume.dec" => return nudge_speech(session, "speechVolume", -0.5, 1.0, 5.0),
        "speech.volume.inc" => return nudge_speech(session, "speechVolume", 0.5, 1.0, 5.0),
        "compose.autoType" | "compose.autoType.toggle" => {
            if session.compose().auto_type.enabled {
                session.compose_mut().auto_type.cancel();
                return CommandOut::Note("Auto-type off".to_string());
            }
            session.compose_mut().auto_type.enable();
            return CommandOut::Note("Auto-type on".to_string());
        }
        "compose.saveName" => match session.compose_mut().save_draft() {
            Ok(()) => return CommandOut::Note("Saved".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.cancelName" => {
            session.compose_mut().cancel_draft();
            return CommandOut::Note("Close".to_string());
        }
        "compose.deleteName" => match session.compose_mut().delete_draft() {
            Ok(()) => return CommandOut::Note("Deleted".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.beginStyleName" | "compose.addStyle" => {
            session.compose_mut().begin_style_name();
            return CommandOut::Note("Style name".to_string());
        }
        "compose.beginTagName" | "compose.addTag" => {
            session.compose_mut().begin_tag_name();
            return CommandOut::Note("Tag name".to_string());
        }
        "compose.exportPhrase" => match session.compose_mut().export_phrase_audio() {
            Ok(()) => return CommandOut::Note("Export phrase".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.exportTopic" => match session.compose_mut().export_topic() {
            Ok(()) => return CommandOut::Note("Export topic".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.browseAudio" => match session.compose_mut().browse_phrase_audio() {
            Ok(()) => return CommandOut::Note("Audio".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.clearAudio" => match session.compose_mut().clear_phrase_audio() {
            Ok(()) => return CommandOut::Note("Cleared audio".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.assignAudio" => match session.compose_mut().use_phrase_audio() {
            Ok(()) => return CommandOut::Note("Assign".to_string()),
            Err(error) => return CommandOut::Note(error),
        },
        "compose.iconSearch" => {
            session.compose_mut().focus_icon_search();
            return CommandOut::Note("Search".to_string());
        }
        "compose.iconSave" | "compose.iconDone" => {
            session.compose_mut().save_icon_pick();
            return CommandOut::Note("Icon".to_string());
        }
        "compose.iconCancel" => {
            session.compose_mut().cancel_icon_pick();
            return CommandOut::Note("Cancel".to_string());
        }
        "compose.openFormActions" => {
            session.compose_mut().open_form_actions();
            return CommandOut::Note("Action".to_string());
        }
        "compose.closeFormActions" => {
            session.compose_mut().close_form_actions();
            return CommandOut::Note("Close".to_string());
        }
        "compose.formPick.voice" => {
            session.compose_mut().begin_form_pick("voice");
            return CommandOut::Note("Voice".to_string());
        }
        "compose.formPick.style" => {
            session.compose_mut().begin_form_pick("style");
            return CommandOut::Note("Style".to_string());
        }
        "compose.formPick.tag" => {
            session.compose_mut().begin_form_pick("tag");
            return CommandOut::Note("Tag".to_string());
        }
        "compose.formPick.none" => {
            session.compose_mut().clear_form_pick("voice");
            return CommandOut::Note("None".to_string());
        }
        "compose.formClear.voice" => {
            session.compose_mut().clear_form_pick("voice");
            return CommandOut::Note("Cleared".to_string());
        }
        "compose.formClear.style" => {
            session.compose_mut().clear_form_pick("style");
            return CommandOut::Note("Cleared".to_string());
        }
        "compose.formClear.tag" => {
            session.compose_mut().clear_form_pick("tag");
            return CommandOut::Note("Cleared".to_string());
        }
        "compose.fileView.list" => {
            session.compose_mut().set_file_tiles(false);
            return CommandOut::Note("List".to_string());
        }
        "compose.fileView.tiles" => {
            session.compose_mut().set_file_tiles(true);
            return CommandOut::Note("Tiles".to_string());
        }
        other if other.starts_with("compose.copyToTopic.") => {
            let topic = other.trim_start_matches("compose.copyToTopic.");
            let button = if session.compose().edit_id.is_empty() {
                session
                    .compose()
                    .board
                    .topics
                    .iter()
                    .find(|topic| topic.id == session.compose().board.active_topic_id)
                    .and_then(|topic| topic.buttons.first())
                    .map(|button| button.id.clone())
                    .unwrap_or_default()
            } else {
                session.compose().edit_id.clone()
            };
            match session.compose_mut().copy_button_to_topic(&button, topic) {
                Ok(_) => return CommandOut::Note("Copied".to_string()),
                Err(error) => return CommandOut::Note(error),
            }
        }
        "compose.clearStyle" => {
            let _ = session.setting_write("speechStyle", serde_json::json!(""));
        }
        "compose.formField.name" => {
            session.compose_mut().naming = crate::compose::NameCapture::Phrase;
            session.compose_mut().name_phrase_field = false;
        }
        "compose.formField.phrase" => {
            session.compose_mut().naming = crate::compose::NameCapture::Phrase;
            session.compose_mut().name_phrase_field = true;
        }
        "compose.editShowIcons" => {
            session.compose_mut().draft.picking_icons = true;
            session.compose_mut().icon_draft = session.compose().draft.icon.clone();
        }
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
        other
            if other.starts_with("compose.selectVoice.") || other.starts_with("speech.voice.") =>
        {
            let id = other
                .trim_start_matches("compose.selectVoice.")
                .trim_start_matches("speech.voice.");
            let id = crate::compose::decode_choice(id);
            if session.compose_mut().apply_form_pick_voice(&id) {
                return CommandOut::Note(id);
            }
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
            return CommandOut::Note(id);
        }
        other
            if other.starts_with("compose.previewVoice.")
                || other.starts_with("speech.voicePreview.") =>
        {
            let id = other
                .trim_start_matches("compose.previewVoice.")
                .trim_start_matches("speech.voicePreview.");
            let id = crate::compose::decode_choice(id);
            crate::tts::speak_preview_voice("This is a preview.", &id);
            return CommandOut::Note("Preview".to_string());
        }
        other
            if other.starts_with("compose.favoriteVoice.")
                || other.starts_with("speech.fav.toggle.") =>
        {
            let id = other
                .trim_start_matches("compose.favoriteVoice.")
                .trim_start_matches("speech.fav.toggle.");
            toggle_voice_favorite(session, &crate::compose::decode_choice(id));
            return CommandOut::Note("Favorite".to_string());
        }
        other if other.starts_with("speech.lang.set.") => {
            session.compose_mut().voice_lang =
                other.trim_start_matches("speech.lang.set.").to_string();
            session.compose_mut().lang_browse = false;
            session.compose_mut().voice_page = 0;
        }
        other if other.starts_with("speech.voiceList.goto.") => {
            if let Ok(page) = other
                .trim_start_matches("speech.voiceList.goto.")
                .parse::<usize>()
            {
                session.compose_mut().voice_page = page;
            }
        }
        other if other.starts_with("compose.pickFormAction.") => {
            let kind = other.trim_start_matches("compose.pickFormAction.");
            session.compose_mut().pick_form_action(kind);
            return CommandOut::Note(kind.to_string());
        }
        other if other.starts_with("compose.iconPick.") => {
            let token = other.trim_start_matches("compose.iconPick.");
            if let Ok(slot) = token.parse::<usize>() {
                let icons: Vec<&str> = gazer_core::compose_sheets::PALETTE_ICONS
                    .iter()
                    .copied()
                    .filter(|icon| {
                        session.compose().icon_query.is_empty()
                            || icon
                                .to_ascii_lowercase()
                                .contains(&session.compose().icon_query.to_ascii_lowercase())
                    })
                    .collect();
                let start = session.compose().draft.icon_row * 4;
                if let Some(icon) = icons.get(start + slot) {
                    session.compose_mut().icon_draft = (*icon).to_string();
                }
            } else {
                session.compose_mut().icon_draft = token.to_string();
                session.compose_mut().draft.icon = token.to_string();
                session.compose_mut().draft.picking_icons = false;
            }
        }
        other if other.starts_with("compose.iconRow.") => {
            if let Ok(delta) = other
                .trim_start_matches("compose.iconRow.")
                .parse::<isize>()
            {
                let next = session.compose().draft.icon_row as isize + delta;
                session.compose_mut().draft.icon_row = next.max(0) as usize;
            }
        }
        other if other.starts_with("compose.applyStyle.") => {
            let style =
                crate::compose::decode_choice(other.trim_start_matches("compose.applyStyle."));
            if session.compose_mut().apply_form_pick_style(&style) {
                return CommandOut::Note(style);
            }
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
            if session.compose_mut().apply_form_pick_tag(&tag) {
                return CommandOut::Note(tag);
            }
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
            let icon = other.trim_start_matches("compose.pickIcon.").to_string();
            session.compose_mut().icon_draft = icon.clone();
            session.compose_mut().draft.icon = icon;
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

fn current_voice_id(session: &Session) -> String {
    let model = session
        .settings_doc()
        .get("speechModel")
        .and_then(|v| v.as_str())
        .unwrap_or("sapi");
    if model == "sapi" {
        session
            .settings_doc()
            .get("sapiVoiceToken")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        session
            .settings_doc()
            .get("elevenVoiceId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }
}

fn toggle_voice_favorite(session: &mut Session, id: &str) {
    if id.is_empty() {
        return;
    }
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
        favorites.truncate(12);
    }
    let _ = session.setting_write("elevenFavoriteVoiceIds", serde_json::json!(favorites));
    session.compose_mut().sheet_dirty = true;
}

fn nudge_speech(session: &mut Session, key: &str, delta: f64, min: f64, max: f64) -> CommandOut {
    let current = session
        .settings_doc()
        .get(key)
        .and_then(|value| value.as_f64())
        .unwrap_or(1.0);
    let next = (current + delta).clamp(min, max);
    let _ = session.setting_write(key, serde_json::json!(next));
    session.configure_speech_public();
    CommandOut::Note(format!("{next}"))
}

fn export_history_clip(session: &mut Session) -> CommandOut {
    let src = session.compose().history_clip_path.clone();
    if src.is_empty() || !std::path::Path::new(&src).is_file() {
        return CommandOut::Note("No recording to save".to_string());
    }
    let name = if session.compose().files_name.trim().is_empty() {
        session.compose().history_clip_name.clone()
    } else {
        session.compose().files_name.clone()
    };
    let name = match crate::compose::export_leaf_name(&name, ".mp3") {
        Ok(name) => name,
        Err(error) => return CommandOut::Note(error),
    };
    let path = session.compose().files_dir.join(name);
    match crate::mp3::write_mp3_file(std::path::Path::new(&src), &path) {
        Ok(()) => {
            session.compose_mut().close_sheet();
            CommandOut::Note(format!("Saved {}", path.display()))
        }
        Err(error) => CommandOut::Note(error),
    }
}

fn export_topic_file(session: &mut Session) -> CommandOut {
    let id = session.compose().edit_id.clone();
    let Some(topic) = session.compose().board.find_topic(&id).cloned() else {
        return export_boards(session);
    };
    let mut board = session.compose().board.clone();
    board.topics = vec![topic];
    board.active_topic_id = id;
    let name = if session.compose().files_name.trim().is_empty() {
        "topic.json".to_string()
    } else {
        session.compose().files_name.clone()
    };
    let path = session.compose().files_dir.join(name);
    match std::fs::write(&path, board.to_json()) {
        Ok(()) => {
            session.compose_mut().close_sheet();
            CommandOut::Note(format!("Saved {}", path.display()))
        }
        Err(error) => CommandOut::Note(error.to_string()),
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
            } else if session.compose().files_job == crate::compose::FileJob::HistoryClip {
                export_history_clip(session)
            } else if session.compose().draft.topic && !session.compose().edit_id.is_empty() {
                export_topic_file(session)
            } else {
                export_boards(session)
            }
        }
        crate::compose::FileConfirm::Import => {
            if session.compose().files_job == crate::compose::FileJob::Settings {
                import_settings_file(session)
            } else if session.compose().files_job == crate::compose::FileJob::Audio {
                match session.compose_mut().remember_phrase_audio() {
                    Ok(()) => CommandOut::Note("Assigned".to_string()),
                    Err(error) => CommandOut::Note(error),
                }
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
