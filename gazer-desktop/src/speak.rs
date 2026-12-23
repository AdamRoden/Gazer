//! Phrase box, chips, lints, and the Speak settings form.

use eframe::egui;
use gazer_core::{DesktopSettings, SpeakSettings};
use gazer_harper::LintConfig;

use crate::harper::HarperHost;
use crate::phrase::{
    apply_chip, apply_live_key, char_index_at_utf16, punct_mark_holds, replace_utf16,
    utf16_index_at_char, LiveKey,
};
use crate::settings::{self, SpeakFile, SpeakLoad};

pub struct SpeakPane {
    phrase: crate::actions::Phrase,
    pending_char_cursor: Option<usize>,
    harper: HarperHost,
    settings: SpeakSettings,
    desktop: DesktopSettings,
    /// Dialect and dictionary for the worker. Category switches are filtered here.
    lint_config: LintConfig,
    settings_status: String,
    speak_draft: settings::SpeakDraft,
    desktop_draft: settings::DesktopDraft,
    speak_notice: String,
    remembered: String,
    speech: crate::tts::SpeechConfig,
    head_action: settings::HeadFormAction,
}

impl SpeakPane {
    pub fn open() -> Self {
        settings::load_spoken_lines();
        let load = settings::load_speak_settings();
        gazer_predict::allow_words(&load.settings.dictionary);
        let lexicon = crate::lexicon::shared();
        if !lexicon.is_empty() {
            let words: Vec<String> = lexicon.words().iter().map(|row| row.word.clone()).collect();
            gazer_predict::allow_words(&words);
        }
        let speech = settings::load_speech_config();
        crate::tts::configure(speech.clone());
        let lint_config =
            crate::harper::lint_job_config(&load.settings.dialect, &load.settings.dictionary);
        let settings_status = settings_line(&load);
        Self {
            phrase: crate::actions::Phrase::new(),
            pending_char_cursor: None,
            harper: HarperHost::spawn(),
            speak_draft: settings::SpeakDraft::from_settings(&load.settings),
            desktop_draft: settings::DesktopDraft::from_settings(&load.desktop),
            settings: load.settings,
            desktop: load.desktop,
            lint_config,
            speak_notice: String::new(),
            remembered: String::new(),
            settings_status,
            speech,
            head_action: settings::HeadFormAction::None,
        }
    }

    pub fn desktop(&self) -> &DesktopSettings {
        &self.desktop
    }

    pub fn take_head_action(&mut self) -> settings::HeadFormAction {
        let action = self.head_action;
        self.head_action = settings::HeadFormAction::None;
        action
    }

    pub fn set_head(&mut self, head: gazer_core::HeadConfig) {
        self.desktop.head = head;
    }

    pub fn phrase_mut(&mut self) -> &mut crate::actions::Phrase {
        &mut self.phrase
    }

    pub fn lint_spans(&mut self, now: f64) -> Vec<(i32, i32)> {
        self.harper.poll();
        self.sync_harper(now);
        self.shown_lints()
            .into_iter()
            .map(|lint| (lint.start_utf16 as i32, lint.end_utf16 as i32))
            .collect()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Speak");
        ui.label("Scratch surface. The Qt app is still the one that ships.");
        ui.label(&self.settings_status);

        let id = ui.make_persistent_id(egui::IdSalt::new("speak-phrase"));
        self.take_live_keys(ui, id);
        if let Some(index) = self.pending_char_cursor.take() {
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let cursor = egui::text::CCursor::new(index);
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
            state.store(ui.ctx(), id);
        }

        let output = egui::TextEdit::multiline(&mut self.phrase.text)
            .id(id)
            .desired_rows(6)
            .desired_width(f32::INFINITY)
            .hint_text("Type a phrase")
            .show(ui);
        if let Some(range) = output.cursor_range {
            self.phrase.caret_utf16 = utf16_index_at_char(&self.phrase.text, range.primary.index.0);
        } else if output.response.changed() {
            self.phrase.caret_utf16 =
                utf16_index_at_char(&self.phrase.text, self.phrase.text.chars().count());
        }
        if self.phrase.punct_undo && !punct_mark_holds(&self.phrase.text, self.phrase.caret_utf16) {
            self.phrase.punct_undo = false;
        }

        let now = ui.input(|input| input.time);
        self.harper.poll();
        self.remember_clean_phrase();

        ui.add_space(8.0);
        let predictions = self.settings.compose_predictions;
        let chips = self.word_chips();
        ui.horizontal_wrapped(|ui| {
            if !predictions {
                ui.label("Predictions are off");
                return;
            }
            if chips.is_empty() {
                ui.label("No suggestions");
                return;
            }
            for chip in chips {
                if ui.button(&chip).clicked() {
                    let (next, caret) =
                        apply_chip(&self.phrase.text, self.phrase.caret_utf16, &chip);
                    self.write_phrase(next, caret);
                    ui.memory_mut(|mem| mem.request_focus(id));
                }
            }
        });

        self.sync_harper(now);

        ui.add_space(12.0);
        ui.label("Language");
        if !self.settings.harper_enabled {
            ui.label("Grammar checker is off");
        } else {
            let lints = self.shown_lints();
            if lints.is_empty() {
                if self.harper.checking(&self.phrase.text) {
                    ui.label("Checking…");
                } else {
                    ui.label("No lints");
                }
            } else {
                for lint in lints {
                    let Some(edit) = lint.suggestions.first() else {
                        ui.label(format!("{}: {}", lint.rule, lint.message));
                        continue;
                    };
                    let caption = if edit.replacement.is_empty() {
                        format!("{}: {}", lint.rule, lint.message)
                    } else {
                        format!("{}: {}  →  {}", lint.rule, lint.message, edit.replacement)
                    };
                    if ui.button(caption).clicked() {
                        let (next, caret) = replace_utf16(
                            &self.phrase.text,
                            i32::try_from(edit.start_utf16).unwrap_or(i32::MAX),
                            i32::try_from(edit.end_utf16).unwrap_or(i32::MAX),
                            &edit.replacement,
                        );
                        self.write_phrase(next, caret);
                        ui.memory_mut(|mem| mem.request_focus(id));
                    }
                }
            }
        }
        // A lint click can change the phrase after the list above was built.
        self.sync_harper(now);
        if let Some(wait) = self.harper.repaint_after(now) {
            ui.ctx().request_repaint_after(wait);
        }
    }

    pub fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(&self.settings_status);
        if settings::speak_form(ui, &mut self.settings, &mut self.speak_draft) {
            self.lint_config =
                crate::harper::lint_job_config(&self.settings.dialect, &self.settings.dictionary);
            gazer_predict::allow_words(&self.settings.dictionary);
        }
        if settings::speech_form(
            ui,
            &mut self.speech,
            &mut self.desktop,
            &mut self.desktop_draft,
        ) {
            crate::tts::configure(self.speech.clone());
        }
        settings::gaze_form(ui, &mut self.desktop, &mut self.desktop_draft);
        let head_action = settings::head_form(ui, &mut self.desktop.head);
        if head_action != settings::HeadFormAction::None {
            self.head_action = head_action;
        }
        self.desktop = self.desktop.clone().clamped();
        if ui.button("Save settings").clicked() {
            self.speak_notice = match settings::settings_file() {
                Some(path) => {
                    match settings::save_all_settings(
                        &path,
                        &self.settings,
                        &self.speech,
                        &self.desktop,
                    ) {
                        Ok(()) => "Saved settings.".to_string(),
                        Err(error) => error,
                    }
                }
                None => "AppData is not set.".to_string(),
            };
        }
        if !self.speak_notice.is_empty() {
            ui.label(&self.speak_notice);
        }
    }

    fn write_phrase(&mut self, text: String, caret: i32) {
        self.pending_char_cursor = Some(char_index_at_utf16(&text, caret));
        self.phrase.text = text;
        self.phrase.caret_utf16 = caret;
    }

    /// Hand a lone character or an unmodified Backspace to [`apply_live_key`].
    ///
    /// A hit is written here and the event is removed so the text field does not
    /// apply it again. A miss, a selection, or any other key stays with egui.
    fn take_live_keys(&mut self, ui: &mut egui::Ui, id: egui::Id) {
        if !ui.memory(|mem| mem.has_focus(id)) {
            return;
        }
        let state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        if state
            .cursor
            .char_range()
            .is_some_and(|range| !range.is_empty())
        {
            return;
        }
        let snapshot = ui.input(|input| input.events.clone());
        let mut drop_at = vec![false; snapshot.len()];
        let mut phrase = self.phrase.snapshot();
        for (index, event) in snapshot.iter().enumerate() {
            let key = match event {
                egui::Event::Text(chunk) => {
                    let mut chars = chunk.chars();
                    match (chars.next(), chars.next()) {
                        (Some(ch), None) => LiveKey::Char(ch),
                        _ => continue,
                    }
                }
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.is_none() => LiveKey::Backspace,
                _ => continue,
            };
            if let Some(next) = apply_live_key(&phrase, key, &self.settings.replacements) {
                phrase = next;
                drop_at[index] = true;
            }
        }
        if !drop_at.contains(&true) {
            return;
        }
        self.write_phrase(phrase.text, phrase.caret_utf16);
        self.phrase.punct_undo = phrase.punct_undo;
        ui.input_mut(|input| {
            let mut index = 0;
            input.events.retain(|_| {
                let keep = index >= drop_at.len() || !drop_at[index];
                index += 1;
                keep
            });
        });
    }

    fn remember_phrase(&mut self, text: &str) {
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() || line == self.remembered {
            return;
        }
        self.remembered = line.clone();
        gazer_predict::note_line(&line);
        settings::append_spoken_line(&line);
    }

    /// A paused phrase with no spelling or grammar problem is saved without Speak.
    fn remember_clean_phrase(&mut self) {
        if !self.settings.harper_enabled {
            return;
        }
        let Some(blocked) = self.harper.blocks_phrase_memory(&self.phrase.text) else {
            return;
        };
        if blocked {
            return;
        }
        let spoken = self.phrase.text.clone();
        self.remember_phrase(&spoken);
    }

    fn word_chips(&mut self) -> Vec<String> {
        const LIMIT: usize = 8;
        if !self.settings.compose_predictions {
            self.harper.spelling("", &self.lint_config);
            return Vec::new();
        }
        let words = gazer_predict::suggest(&self.phrase.text, self.phrase.caret_utf16, LIMIT);
        let prefix = gazer_predict::open_prefix(&self.phrase.text, self.phrase.caret_utf16);
        if prefix.is_empty() || words.len() >= gazer_predict::SPELL_BELOW {
            self.harper.spelling("", &self.lint_config);
            return words;
        }
        let hits = self.harper.spelling(&prefix, &self.lint_config).to_vec();
        let query = gazer_predict::query_at(&self.phrase.text, self.phrase.caret_utf16);
        let lexicon_hits = crate::lexicon::shared().complete(&prefix, query.sentence_start, LIMIT);
        gazer_predict::merge_fills(words, &lexicon_hits, &hits, LIMIT)
    }

    fn sync_harper(&mut self, now: f64) {
        let phrase = if self.settings.harper_enabled {
            self.phrase.text.as_str()
        } else {
            ""
        };
        self.harper.note_phrase(phrase, &self.lint_config, now);
        self.harper.pump(now);
    }

    fn shown_lints(&self) -> Vec<gazer_harper::Lint> {
        let filter = self.settings.lint_filter();
        self.harper
            .lints(&self.phrase.text, self.phrase.caret_utf16)
            .into_iter()
            .filter(|lint| gazer_core::harper_group_enabled(lint.group, &filter))
            .collect()
    }
}

fn settings_line(load: &SpeakLoad) -> String {
    match load.file {
        SpeakFile::Loaded => format!("Settings: {}", load.settings.dialect),
        SpeakFile::Missing => "Settings: defaults (no settings.json)".to_owned(),
        SpeakFile::Unreadable => "Settings: defaults (settings.json could not be read)".to_owned(),
    }
}
