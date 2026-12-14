//! Next-word prediction and prefix completion shared by the desktop and web apps.
//!
//! Desktop `ComposeUi` and `gazer-web` both call [`suggest`] for the chips.
//! Likely-key dwell still uses the C++ character prior. This crate does not
//! link Qt or `wasm-bindgen`.
//!
//! Suggestions are a 4-gram stupid backoff (`α = 0.4`, added in log space).
//! A `PhraseBank` of lines this person wants to say, including quotations they
//! already know, outranks that model when the words so far start one of those
//! lines. A word the user commits is also counted beside the shipped model and
//! mixed in as `n / (n + 40)` on contexts this user has actually used.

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
pub use spoken::{merge_spelling, note_line, open_prefix, suggest, SPELL_BELOW};
pub use tokenize::{normalize_word, query_at, sentences, Query, Token};
