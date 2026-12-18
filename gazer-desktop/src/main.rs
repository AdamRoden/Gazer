//! Scratch Speak surface for the Qt-to-egui move.
//!
//! The shipped Windows app is still Qt. This binary calls the shared crates
//! directly, with no cxx bridge.

mod board;
mod harper;
mod phrase;
mod settings;

use eframe::egui;
use gazer_core::SpeakSettings;
use gazer_harper::LintConfig;
use harper::HarperHost;
use phrase::{
    apply_chip, apply_live_key, char_index_at_utf16, punct_mark_holds, replace_utf16,
    utf16_index_at_char, LiveKey, PhraseState,
};
use settings::{SpeakFile, SpeakLoad};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 720.0])
            .with_title("Gazer"),
        ..Default::default()
    };
    eframe::run_native(
        "Gazer",
        options,
        Box::new(|_cc| Ok(Box::new(SpeakApp::new()))),
    )
}

struct SpeakApp {
    phrase: String,
    caret_utf16: i32,
    pending_char_cursor: Option<usize>,
    harper: HarperHost,
    settings: SpeakSettings,
    /// Dialect and dictionary for the worker. Category switches are filtered here.
    lint_config: LintConfig,
    settings_status: String,
    board: board::BoardView,
    /// Next Backspace restores the space a pulled punctuation mark replaced.
    punct_undo: bool,
}

impl SpeakApp {
    fn new() -> Self {
        let load = settings::load_speak_settings();
        let lint_config =
            harper::lint_job_config(&load.settings.dialect, &load.settings.dictionary);
        let settings_status = settings_line(&load);
        Self {
            phrase: String::new(),
            caret_utf16: 0,
            pending_char_cursor: None,
            harper: HarperHost::spawn(),
            settings: load.settings,
            lint_config,
            settings_status,
            board: board::BoardView::load_dock(),
            punct_undo: false,
        }
    }

    fn write_phrase(&mut self, text: String, caret: i32) {
        self.pending_char_cursor = Some(char_index_at_utf16(&text, caret));
        self.phrase = text;
        self.caret_utf16 = caret;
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
        let mut phrase = PhraseState {
            text: self.phrase.clone(),
            caret_utf16: self.caret_utf16,
            punct_undo: self.punct_undo,
        };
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
        self.punct_undo = phrase.punct_undo;
        ui.input_mut(|input| {
            let mut index = 0;
            input.events.retain(|_| {
                let keep = index >= drop_at.len() || !drop_at[index];
                index += 1;
                keep
            });
        });
    }

    fn word_chips(&mut self) -> Vec<String> {
        const LIMIT: usize = 8;
        if !self.settings.compose_predictions {
            self.harper.spelling("", &self.lint_config);
            return Vec::new();
        }
        let words = gazer_predict::suggest(&self.phrase, self.caret_utf16, LIMIT);
        let prefix = gazer_predict::open_prefix(&self.phrase, self.caret_utf16);
        if prefix.is_empty() || words.len() >= gazer_predict::SPELL_BELOW {
            self.harper.spelling("", &self.lint_config);
            return words;
        }
        let hits = self.harper.spelling(&prefix, &self.lint_config).to_vec();
        gazer_predict::merge_spelling(words, &hits, LIMIT)
    }

    fn sync_harper(&mut self, now: f64) {
        let phrase = if self.settings.harper_enabled {
            self.phrase.as_str()
        } else {
            ""
        };
        self.harper.note_phrase(phrase, &self.lint_config, now);
        self.harper.pump(now);
    }

    fn shown_lints(&self) -> Vec<gazer_harper::Lint> {
        let filter = self.settings.lint_filter();
        self.harper
            .lints(&self.phrase, self.caret_utf16)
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

impl eframe::App for SpeakApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Speak");
            ui.label("Scratch surface. The Qt app is still the one that ships.");
            ui.label(&self.settings_status);

            let id = ui.make_persistent_id(egui::IdSalt::new("speak-phrase"));
            self.take_live_keys(ui, id);
            if let Some(index) = self.pending_char_cursor.take() {
                let mut state =
                    egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                let cursor = egui::text::CCursor::new(index);
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
                state.store(ui.ctx(), id);
            }

            let output = egui::TextEdit::multiline(&mut self.phrase)
                .id(id)
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .hint_text("Type a phrase")
                .show(ui);
            if let Some(range) = output.cursor_range {
                self.caret_utf16 = utf16_index_at_char(&self.phrase, range.primary.index.0);
            } else if output.response.changed() {
                self.caret_utf16 = utf16_index_at_char(&self.phrase, self.phrase.chars().count());
            }
            if self.punct_undo && !punct_mark_holds(&self.phrase, self.caret_utf16) {
                self.punct_undo = false;
            }

            let now = ui.input(|input| input.time);
            self.harper.poll();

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
                        let (next, caret) = apply_chip(&self.phrase, self.caret_utf16, &chip);
                        self.write_phrase(next, caret);
                        gazer_predict::note_line(&self.phrase);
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
                    if self.harper.checking(&self.phrase) {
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
                                &self.phrase,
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
            self.board.ui(ui);
            if let Some(wait) = self.harper.repaint_after(now) {
                ui.ctx().request_repaint_after(wait);
            }
        });
    }
}
