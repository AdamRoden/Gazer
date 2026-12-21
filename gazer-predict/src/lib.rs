//! Next-word prediction and prefix completion shared by the desktop and web apps.
//!
//! Desktop `ComposeUi` and `gazer-web` both call [`suggest`] for the chips.
//! Likely-key dwell still uses the C++ character prior. This crate does not
//! link Qt or `wasm-bindgen`.
//!
//! Live chips come from a [`PhraseBank`] of lines this person wants to say.
//! The next word of a matching line comes first. An open prefix can then take
//! other bank words, and the host may add lexicon completions and spelling.
//! The 4-gram model is not on this path. Likely keys stay on the C++ character prior.

#![forbid(unsafe_code)]

mod context;
mod format;
mod model;
mod personal;
mod phrase;
mod quant;
mod spoken;
mod tokenize;

pub use context::MAX_HISTORY;
pub use format::{
    validate_header, write_header, FormatError, Header, Section, ENDIAN_MARK, MAGIC, VERSION,
};
pub use model::{build_from_sentences, predict, BuildError, BuildOptions, Model, Suggestion};
pub use personal::Personal;
pub use phrase::PhraseBank;
pub use quant::{
    backoff_penalty, backoff_step, log_from_score, pack_candidate, quantize_log, unpack_candidate,
    BACKOFF_ALPHA, LOG_MIN, SCORE_BITS, SCORE_MAX,
};
pub use spoken::{
    allow_words, is_allowed_word, is_shipped_word, load_user_lines, merge_extra, merge_fills,
    merge_spelling, note_line, open_prefix, suggest, SPELL_BELOW,
};
pub use tokenize::{normalize_word, query_at, sentences, Query, Token};
