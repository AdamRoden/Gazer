//! Harper off the UI thread, matching desktop `HarperClient`.
//!
//! A phrase change, or a dialect or dictionary change, waits 400 ms, then one
//! worker lints the whole phrase with every category on. The window hides
//! groups the settings turn off, so those switches do not lint again. Replies
//! for an older phrase or an older config are dropped. The unfinished word is
//! hidden here, so a caret move does not lint again. Spelling suggestions for
//! the open prefix use the same worker, the same dialect and dictionary, and
//! the same generation check.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use gazer_core::{HarperLintGroup, HarperOpenToken};
use gazer_harper::{HarperEngine, Lint, LintConfig};

/// Desktop `HarperClient` debounce.
const DEBOUNCE_SECS: f64 = 0.4;

/// How soon to look for a worker reply while one is running.
const POLL_WAIT: Duration = Duration::from_millis(30);

enum Job {
    Lint {
        gen: u64,
        phrase: String,
        config: LintConfig,
    },
    Spell {
        gen: u64,
        word: String,
        config: LintConfig,
    },
}

enum Reply {
    Lint {
        gen: u64,
        phrase: String,
        lints: Vec<Lint>,
    },
    Spell {
        gen: u64,
        word: String,
        hits: Vec<String>,
    },
}

#[derive(Debug, Default, PartialEq)]
struct LintClock {
    pending: String,
    config: LintConfig,
    gen: u64,
    due: Option<f64>,
}

impl LintClock {
    /// Restart the debounce when the phrase or the lint config changes.
    ///
    /// The same pair keeps its due time. An empty phrase cancels the wait.
    /// Returns whether the scheduled check changed.
    fn note(&mut self, phrase: &str, config: &LintConfig, now: f64) -> bool {
        if phrase == self.pending && config == &self.config {
            return false;
        }
        self.pending = phrase.to_owned();
        self.config = config.clone();
        self.gen = self.gen.wrapping_add(1);
        self.due = if phrase.is_empty() {
            None
        } else {
            Some(now + DEBOUNCE_SECS)
        };
        true
    }

    /// The phrase to lint once the quiet period has elapsed.
    fn ready(&mut self, now: f64) -> Option<(u64, String)> {
        if self.due.is_some_and(|due| now >= due) {
            self.due = None;
            return Some((self.gen, self.pending.clone()));
        }
        None
    }
}

/// Drop lints that overlap the word still being typed.
pub(crate) fn hide_open_token(phrase: &str, caret_utf16: i32, lints: &[Lint]) -> Vec<Lint> {
    let open = gazer_core::harper_open_token(phrase, caret_utf16);
    if !overlaps_any(open) {
        return lints.to_vec();
    }
    lints
        .iter()
        .filter(|lint| !overlaps(lint, open))
        .cloned()
        .collect()
}

fn overlaps_any(open: HarperOpenToken) -> bool {
    open.open && open.end > open.start && open.start >= 0
}

fn overlaps(lint: &Lint, open: HarperOpenToken) -> bool {
    let open_start = open.start as usize;
    let open_end = open.end as usize;
    lint.start_utf16 < open_end && open_start < lint.end_utf16
}

fn run_worker(rx: Receiver<Job>, tx: Sender<Reply>) {
    let mut engine = HarperEngine::new();
    while let Ok(first) = rx.recv() {
        let mut lint = None;
        let mut spell = None;
        stash(first, &mut lint, &mut spell);
        while let Ok(extra) = rx.try_recv() {
            stash(extra, &mut lint, &mut spell);
        }
        if let Some(Job::Lint {
            gen,
            phrase,
            config,
        }) = lint
        {
            let lints = engine.lint_all(&phrase, &config).lints;
            if tx.send(Reply::Lint { gen, phrase, lints }).is_err() {
                break;
            }
        }
        if let Some(Job::Spell { gen, word, config }) = spell {
            let hits = engine.spelling_replacements_in(&word, &config);
            if tx.send(Reply::Spell { gen, word, hits }).is_err() {
                break;
            }
        }
    }
}

fn stash(job: Job, lint: &mut Option<Job>, spell: &mut Option<Job>) {
    match job {
        job @ Job::Lint { .. } => *lint = Some(job),
        job @ Job::Spell { .. } => *spell = Some(job),
    }
}

/// Worker config: dialect, dictionary, and the five category switches.
pub(crate) fn lint_job_config(
    dialect: &str,
    dictionary: &[String],
    spelling: bool,
    grammar: bool,
    capitalization: bool,
    punctuation: bool,
    style: bool,
) -> LintConfig {
    LintConfig {
        dialect: dialect.to_owned(),
        spelling,
        grammar,
        capitalization,
        punctuation,
        style,
        ignored_words: dictionary.to_vec(),
    }
}

/// Category switches from Speak settings.
pub(crate) fn lint_job_config_from(settings: &gazer_core::SpeakSettings) -> LintConfig {
    lint_job_config(
        &settings.dialect,
        &settings.dictionary,
        settings.spelling,
        settings.grammar,
        settings.capitalization,
        settings.punctuation,
        settings.style,
    )
}

/// One Harper engine on a background thread.
pub(crate) struct HarperHost {
    tx: Option<Sender<Job>>,
    rx: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
    clock: LintClock,
    lint_inflight: bool,
    raw_phrase: String,
    raw_lints: Vec<Lint>,
    shown_gen: u64,
    spell_gen: u64,
    spell_word: String,
    spell_config: LintConfig,
    spell_hits: Vec<String>,
    spell_inflight: bool,
}

impl HarperHost {
    pub(crate) fn spawn() -> Self {
        let (job_tx, job_rx) = mpsc::channel();
        let (reply_tx, reply_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("harper".to_owned())
            .spawn(move || run_worker(job_rx, reply_tx))
            .expect("harper worker");
        Self {
            tx: Some(job_tx),
            rx: reply_rx,
            thread: Some(thread),
            clock: LintClock::default(),
            lint_inflight: false,
            raw_phrase: String::new(),
            raw_lints: Vec::new(),
            shown_gen: 0,
            spell_gen: 0,
            spell_word: String::new(),
            spell_config: LintConfig::default(),
            spell_hits: Vec::new(),
            spell_inflight: false,
        }
    }

    pub(crate) fn poll(&mut self) {
        while let Ok(reply) = self.rx.try_recv() {
            match reply {
                Reply::Lint { gen, phrase, lints }
                    if gen == self.clock.gen && phrase == self.clock.pending =>
                {
                    self.lint_inflight = false;
                    self.shown_gen = gen;
                    self.raw_phrase = phrase;
                    self.raw_lints = lints;
                }
                Reply::Lint { .. } => {}
                Reply::Spell { gen, word, hits }
                    if gen == self.spell_gen && word == self.spell_word =>
                {
                    self.spell_inflight = false;
                    self.spell_hits = hits;
                }
                Reply::Spell { .. } => {}
            }
        }
    }

    /// Schedule a lint when the phrase, dialect, or dictionary changes.
    ///
    /// Caret-only edits do not. An empty phrase cancels the check.
    pub(crate) fn note_phrase(&mut self, phrase: &str, config: &LintConfig, now: f64) {
        if !self.clock.note(phrase, config, now) {
            return;
        }
        self.lint_inflight = false;
        if phrase.is_empty() {
            self.raw_phrase.clear();
            self.raw_lints.clear();
            self.shown_gen = self.clock.gen;
        }
    }

    /// Send the debounced lint once the phrase has been quiet for 400 ms.
    pub(crate) fn pump(&mut self, now: f64) {
        let Some((gen, phrase)) = self.clock.ready(now) else {
            return;
        };
        if phrase.is_empty() {
            return;
        }
        let config = self.clock.config.clone();
        self.lint_inflight = self.send(Job::Lint {
            gen,
            phrase,
            config,
        });
    }

    /// Spelling hits for `prefix`. A new prefix or config clears the old hits.
    pub(crate) fn spelling(&mut self, prefix: &str, config: &LintConfig) -> &[String] {
        if prefix != self.spell_word || config != &self.spell_config {
            self.spell_word = prefix.to_owned();
            self.spell_config = config.clone();
            self.spell_hits.clear();
            self.spell_gen = self.spell_gen.wrapping_add(1);
            self.spell_inflight = !prefix.is_empty()
                && self.send(Job::Spell {
                    gen: self.spell_gen,
                    word: self.spell_word.clone(),
                    config: self.spell_config.clone(),
                });
        }
        &self.spell_hits
    }

    pub(crate) fn lints(&self, phrase: &str, caret_utf16: i32) -> Vec<Lint> {
        if phrase != self.raw_phrase {
            return Vec::new();
        }
        hide_open_token(phrase, caret_utf16, &self.raw_lints)
    }

    /// `None` while a check for `phrase` is still running.
    ///
    /// `Some(true)` when that check found a spelling or grammar problem.
    /// Capitalization, punctuation, and style do not block.
    pub(crate) fn blocks_phrase_memory(&self, phrase: &str) -> Option<bool> {
        if phrase != self.raw_phrase || self.checking(phrase) {
            return None;
        }
        Some(self.raw_lints.iter().any(|lint| {
            matches!(
                lint.group,
                HarperLintGroup::Spelling | HarperLintGroup::Grammar
            )
        }))
    }

    /// A phrase or config change is waiting, and this text is not the last reply.
    pub(crate) fn checking(&self, phrase: &str) -> bool {
        !phrase.is_empty()
            && (phrase != self.raw_phrase || self.clock.gen != self.shown_gen)
            && (self.clock.due.is_some() || self.lint_inflight)
    }

    /// Wake the UI for the debounce deadline or a reply that is still out.
    pub(crate) fn repaint_after(&self, now: f64) -> Option<Duration> {
        if let Some(due) = self.clock.due {
            return Some(Duration::from_secs_f64((due - now).max(0.0)));
        }
        if self.lint_inflight || self.spell_inflight {
            return Some(POLL_WAIT);
        }
        None
    }

    fn send(&self, job: Job) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.send(job).is_ok())
    }
}

impl Drop for HarperHost {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hide_open_token, LintClock};
    use gazer_core::HarperLintGroup;
    use gazer_harper::{Lint, LintConfig};

    fn note(clock: &mut LintClock, phrase: &str, now: f64) -> bool {
        clock.note(phrase, &LintConfig::default(), now)
    }

    fn lint_at(start: usize, end: usize) -> Lint {
        Lint {
            rule: "test".to_owned(),
            kind: "Spelling".to_owned(),
            group: HarperLintGroup::Spelling,
            message: String::new(),
            start_utf16: start,
            end_utf16: end,
            suggestions: Vec::new(),
        }
    }

    #[test]
    fn the_open_word_is_hidden_until_the_caret_leaves_it() {
        let teh = lint_at(0, 3);
        assert!(hide_open_token("teh", 3, std::slice::from_ref(&teh)).is_empty());
        assert_eq!(
            hide_open_token("teh ", 4, std::slice::from_ref(&teh)).len(),
            1
        );
        let shown = hide_open_token("teh cat", 7, std::slice::from_ref(&teh));
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].start_utf16, 0);
    }

    #[test]
    fn a_lint_after_the_open_word_stays() {
        let cat = lint_at(4, 7);
        let shown = hide_open_token("teh cat", 2, std::slice::from_ref(&cat));
        assert_eq!(shown.len(), 1);
    }

    #[test]
    fn the_same_phrase_keeps_its_deadline() {
        let mut clock = LintClock::default();
        assert!(note(&mut clock, "teh", 1.0));
        assert_eq!(clock.due, Some(1.0 + super::DEBOUNCE_SECS));
        let gen = clock.gen;
        assert!(!note(&mut clock, "teh", 1.2));
        assert_eq!(clock.gen, gen);
        assert_eq!(clock.due, Some(1.0 + super::DEBOUNCE_SECS));
    }

    #[test]
    fn a_new_dialect_restarts_the_wait() {
        let mut clock = LintClock::default();
        note(&mut clock, "teh", 1.0);
        let gen = clock.gen;
        let british = LintConfig {
            dialect: "British".to_owned(),
            ..LintConfig::default()
        };
        assert!(clock.note("teh", &british, 1.2));
        assert_ne!(clock.gen, gen);
        assert_eq!(clock.due, Some(1.2 + super::DEBOUNCE_SECS));
    }

    #[test]
    fn category_switches_reach_the_worker_config() {
        let config = super::lint_job_config(
            "British",
            &["Gazer".to_string()],
            false,
            true,
            false,
            true,
            false,
        );
        assert_eq!(config.dialect, "British");
        assert!(!config.spelling);
        assert!(config.grammar);
        assert!(!config.capitalization);
        assert!(config.punctuation);
        assert!(!config.style);
        assert_eq!(config.ignored_words, ["Gazer"]);
        let settings = gazer_core::SpeakSettings {
            style: true,
            spelling: false,
            ..gazer_core::SpeakSettings::default()
        };
        let from = super::lint_job_config_from(&settings);
        assert!(!from.spelling);
        assert!(from.style);
    }

    #[test]
    fn a_new_phrase_restarts_the_wait_and_a_clear_cancels_it() {
        let mut clock = LintClock::default();
        note(&mut clock, "teh", 1.0);
        note(&mut clock, "teh ", 1.1);
        let due = clock.due.expect("waiting");
        assert_eq!(due, 1.1 + super::DEBOUNCE_SECS);
        assert!(clock.ready(due - 0.001).is_none());
        let (gen, phrase) = clock.ready(due).expect("quiet");
        assert_eq!(phrase, "teh ");
        assert_eq!(gen, clock.gen);
        assert!(clock.ready(due + 1.0).is_none());

        note(&mut clock, "", 2.0);
        assert_eq!(clock.due, None);
        assert!(clock.ready(3.0).is_none());
    }
}
