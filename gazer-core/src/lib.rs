//! Compose text rules, page documents, mapping profiles, and Language Control (Harper) rules shared with the Gazer desktop app.
//!
//! Indexes are UTF-16 code units, matching `QString` and JavaScript strings.
//! See the character-class notes on [`is_qt_space`].

#![forbid(unsafe_code)]

pub mod assist;
mod button_action;
pub mod commands;
pub mod compose_board;
pub mod compose_sheets;
mod desktop_settings;
mod harper_rules;
pub mod head_pose;
mod head_pose_edit;
pub mod mapping;
pub mod material;
pub mod page;
pub mod pcm_fx;
pub mod phrase_caret;
pub mod phrase_layout;
pub mod settings_board;
pub mod settings_catalog;
pub mod settings_decorate;
pub mod settings_editors;
pub mod soundboard;
mod speak_settings;

pub use commands::{commands_in_xml, head_pose_command_catalog, is_builtin, recognizes};
pub use compose_board::{stamp_compose, ComposeLive};
pub use compose_sheets::{
    decode_name, encode_name, files_browser_page, files_page, history_page, item_edit_page,
    styles_page, tags_page, voices_page, FileChoice, HistoryChoice, ItemEditDraft, VoiceChoice,
    BUILTIN_STYLES, DEFAULT_STYLE_FAVORITES, DEFAULT_TAGS, LIVE_COMPOSE_IDS, LIVE_FILES,
    LIVE_HISTORY, LIVE_ITEM_EDIT, LIVE_STYLES, LIVE_TAGS, LIVE_VOICES,
};
pub use head_pose::{
    axis_label, clamp_head_pose_command_at, clamp_head_pose_points, curve_bounds, curve_caption,
    curve_plot_rect, curve_value_at, curve_view, decode_cmd, default_head_pose_points,
    dest_chip_icon, dest_chip_label, dest_summary, dest_unit, encode_cmd, eval_curve, eval_maps,
    format_axis_value, mapped_axes_ready, parse_curve_caption, point_index_for_input,
    relative_axis, source_unit, step_head_pose_command_at, unique_head_map_id, CurveView,
    HeadConfig, HeadOutput, HeadPoseMap, HeadState, Pose, MAX_HEAD_POSE_MAPS, MAX_HEAD_POSE_POINTS,
};
pub use phrase_caret::{caret_at_ratio, move_caret, utf16_len, CaretMove};
pub use phrase_layout::{
    caret_at_point, caret_shown, caret_xy, center_phrase_lines, layout_phrase,
    layout_phrase_in_frame, phrase_block_height, phrase_pad, phrase_text_frame, select_word_range,
    word_index_at, word_spans, word_tokens, PhraseBand, PhraseLine, PhraseSelect, PhraseTextFrame,
    PHRASE_CAPTION_PT, PHRASE_CARET_BLINK_MS, PHRASE_FONT_PT, PHRASE_PAD_X, PHRASE_PAD_Y,
};
pub use settings_board::{
    apply_array_command, apply_board_command, mouse_pick_flags, parse_hex_draft,
    persist_settings_json, progress_style_flags, reset_selected_settings, scrub_head_curve_point,
    set_color, set_head_curve_point, set_numeric, setting_label, setting_prop, slider_ratio,
    strip_settings_ui_keys, swatch_color, theme_cell_stamp, ApplyOutcome, BoardSideEffect,
    ThemeCellStamp, SETTINGS_UI_KEYS,
};
pub use settings_decorate::{stamp_settings, PlaybackDevice, SettingsLive};
pub use settings_editors::{
    array_page, harper_keys_page, hex_page, lookto_map_page, lookto_pie_page, numpad_page,
    speech_key_page, speech_link_page, LIVE_ARRAY, LIVE_COLOR, LIVE_HARPER_KEYS, LIVE_HEX,
    LIVE_LOOKTO_MAP, LIVE_LOOKTO_PIE, LIVE_NUMPAD, LIVE_SPEECH_KEY, LIVE_SPEECH_LINK,
};
pub use soundboard::{
    plan_button, starter_phrase, starter_topics, ButtonPlan, Soundboard, SoundboardButton,
    SoundboardTopic,
};

pub use button_action::{normalize_button_json, plan_button_json, BUTTON_COMMANDS};

pub use desktop_settings::{
    apply_desktop_settings, default_dwell_sequence, default_rapid_dwell_sequence,
    desktop_settings_from_json, patch_core_settings, patch_desktop_settings, read_settings_file,
    save_core_settings_file, write_settings_file, DesktopSettings, SETTINGS_SCHEMA_VERSION,
};

pub use speak_settings::{
    apply_speak_settings, patch_speak_settings, speak_settings_from_json, SpeakSettings,
};

pub use harper_rules::{
    canonical_harper_dialect, harper_dictionary_lines, harper_group_enabled, harper_is_closer,
    harper_is_word_char, harper_is_word_token, harper_lint_group, harper_open_token,
    match_harper_auto_replace, normalize_harper_dictionary, normalize_harper_replacements,
    HarperAutoReplace, HarperLintFilter, HarperLintGroup, HarperOpenToken, HarperReplacement,
    HARPER_DIALECTS, MAX_HARPER_DICTIONARY, MAX_HARPER_DICTIONARY_LINES, MAX_HARPER_REPLACEMENTS,
};

/// One non-whitespace token. `start` and `end` are UTF-16 code-unit offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub start: i32,
    pub end: i32,
}

/// Phrase after a word edit. `caret` is a UTF-16 code-unit offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    pub caret: i32,
}

/// One span to write instead of a plain insert or backspace.
///
/// `apply` false means the caller should do the normal edit.
/// `punct_undo` means the next backspace should put the typed space back.
/// Offsets are UTF-16 code units. Same fields as the C++ `AutoTypeEdit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoTypeEdit {
    pub apply: bool,
    pub start: i32,
    pub end: i32,
    pub text: String,
    pub caret: i32,
    pub punct_undo: bool,
}

impl AutoTypeEdit {
    fn miss(caret: i32) -> Self {
        Self {
            apply: false,
            start: 0,
            end: 0,
            text: String::new(),
            caret,
            punct_undo: false,
        }
    }
}

/// Token-window slots. Not shown on the Speak board. Matches `ComposeBuffer`.
const VISIBLE_CHIPS: i32 = 12;
/// Word slots when the window pages. The first and last slots are pagers.
const CHIP_WORD_SLOTS: i32 = 10;

/// Words split on ASCII whitespace, matching `QRegularExpression(R"(\S+)")`
/// with Qt's default pattern options (no `UseUnicodePropertiesOption`).
///
/// NBSP and other non-ASCII spaces stay inside the token. JS `\s` is Unicode
/// and then adds NBSP back, so JS still splits on the other Unicode spaces.
pub fn tokenize(text: &str) -> Vec<Token> {
    let units = encode(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < units.len() {
        if is_ascii_token_space(units[i]) {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < units.len() && !is_ascii_token_space(units[i]) {
            i += 1;
        }
        out.push(Token {
            text: units_to_string(&units[start..i]),
            start: i32::try_from(start).unwrap_or(i32::MAX),
            end: i32::try_from(i).unwrap_or(i32::MAX),
        });
    }
    out
}

/// Padded word/tag insert at `start`, matching `setCaret` + `insertPadded`.
///
/// Returns only the inserted piece (empty when `insert` is empty). `start` is
/// clamped like `setCaret` for the insert point. The returned slice is taken
/// from the original `start`, the same way the shared golden runner reads
/// `QString::mid` after the insert. `end` in the fixture is ignored: desktop
/// pads at the caret, with start and end equal.
pub fn pad_insert(text: &str, start: i32, insert: &str) -> String {
    if insert.is_empty() {
        return String::new();
    }
    let mut units = encode(text);
    let old_len = len_i32(&units);
    let caret = clamp_i32(start, 0, old_len);
    let padded = pad_against(&units, caret, caret, insert);
    let delta = len_i32(&padded);
    units.splice(caret as usize..caret as usize, padded);
    qmid(&units, start, delta)
}

/// Remove the word in window `index`, matching `load` + `removeVisibleWord`.
///
/// After `load` the chip window follows the tail. With 12 or fewer tokens the
/// slot is the token index. Past that, slot 0 and slot 11 are pagers and do
/// nothing. An out-of-range slot leaves the phrase unchanged, caret at the end.
pub fn remove_word(text: &str, index: i32) -> Edit {
    let units = encode(text);
    let n = len_i32_usize(tokenize(text).len());
    let Some(token_index) = visible_slot_token(n, index) else {
        return Edit {
            text: text.to_owned(),
            caret: len_i32(&units),
        };
    };
    remove_token(text, token_index).unwrap_or(Edit {
        text: text.to_owned(),
        caret: len_i32(&units),
    })
}

/// Remove the token at a plain index. `None` when `token_index` is out of range.
///
/// The space beside the token is trimmed the same way as [`remove_word`]: the
/// following space when there is one, otherwise the space before the token.
pub fn remove_token(text: &str, token_index: i32) -> Option<Edit> {
    let units = encode(text);
    let tokens = tokenize(text);
    if token_index < 0 || token_index >= len_i32_usize(tokens.len()) {
        return None;
    }
    let token = &tokens[token_index as usize];
    let mut start = token.start;
    let mut end = token.end;
    if (end as usize) < units.len() && is_qt_space(units[end as usize]) {
        end += 1;
    } else if start > 0 && is_qt_space(units[(start - 1) as usize]) {
        start -= 1;
    }
    let mut next = Vec::with_capacity(units.len());
    next.extend_from_slice(&units[..start as usize]);
    next.extend_from_slice(&units[end as usize..]);
    Some(Edit {
        text: units_to_string(&next),
        caret: start.min(len_i32(&next)),
    })
}

/// Delete the whole word before `caret`, matching `setCaret` + `deleteWord`
/// with no selection. The caret is clamped to the phrase first.
pub fn delete_word_before(text: &str, caret: i32) -> Edit {
    let units = encode(text);
    let caret = clamp_i32(caret, 0, len_i32(&units));
    if caret <= 0 {
        return Edit {
            text: text.to_owned(),
            caret,
        };
    }
    let mut i = caret;
    while i > 0 && is_qt_space(units[(i - 1) as usize]) {
        i -= 1;
    }
    while i > 0 && !is_qt_space(units[(i - 1) as usize]) {
        i -= 1;
    }
    let mut next = Vec::with_capacity(units.len());
    next.extend_from_slice(&units[..i as usize]);
    next.extend_from_slice(&units[caret as usize..]);
    Edit {
        text: units_to_string(&next),
        caret: i,
    }
}

/// Proper-name word list, one ASCII-lowercase word per line.
/// Generated by `tools/export-proper-names.py` from `resources/predict/word-ranks.txt`.
const PROPER_NAMES_TXT: &str = include_str!("../data/proper-names.txt");

fn proper_names() -> &'static [&'static str] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            PROPER_NAMES_TXT
                .lines()
                .filter(|line| !line.is_empty())
                .collect()
        })
        .as_slice()
}

/// The shared proper-name list, ASCII lowercase, one word per entry.
pub fn proper_name_list() -> &'static [&'static str] {
    proper_names()
}

/// True when `word` is a proper name, place, weekday, or month in the shared list.
///
/// Comparison is ASCII lowercase. An empty word or any non-ASCII byte is not a name.
pub fn is_proper_name(word: &str) -> bool {
    if word.is_empty() || !word.is_ascii() {
        return false;
    }
    let lower = word.to_ascii_lowercase();
    proper_names().binary_search(&lower.as_str()).is_ok()
}

/// Plan an auto-type insert. `ch` is the typed character. `is_proper` receives
/// the lowercase letter run and is consulted only for a word of 3 or more
/// UTF-16 units that is not `i` and not at a sentence start.
pub fn plan_phrase_insert(
    text: &str,
    caret: i32,
    ch: char,
    is_proper: &dyn Fn(&str) -> bool,
) -> AutoTypeEdit {
    let units = encode(text);
    let len = len_i32(&units);
    if caret < 0 || caret > len {
        return AutoTypeEdit::miss(caret);
    }
    let word_at = letter_start(&units, caret);
    let word = &units[word_at as usize..caret as usize];
    if stuck_punct(ch)
        && caret >= 2
        && is_qt_space(units[(caret - 1) as usize])
        && word_char(units[(caret - 2) as usize])
    {
        let name_at = letter_start(&units, caret - 1);
        let name = &units[name_at as usize..(caret - 1) as usize];
        let mark = append_unit(append_char(Vec::new(), ch), u16::from(b' '));
        if wants_capital(&units, name_at, name, is_proper) {
            return hit(name_at, caret, concat(capitalize(name), &mark), true);
        }
        return hit(caret - 1, caret, mark, true);
    }
    if ch == ' ' && is_im(word) {
        return hit(word_at, caret, encode("I'm "), false);
    }
    if (ch == ' ' || ch == '\'' || stuck_punct(ch))
        && wants_capital(&units, word_at, word, is_proper)
    {
        return hit(word_at, caret, append_char(capitalize(word), ch), false);
    }
    AutoTypeEdit::miss(caret)
}

/// Plan a backspace. A hit drops the closer and the capital that was added.
pub fn plan_phrase_backspace(
    text: &str,
    caret: i32,
    punct_undo: bool,
    is_proper: &dyn Fn(&str) -> bool,
) -> AutoTypeEdit {
    let units = encode(text);
    let len = len_i32(&units);
    if caret <= 0 || caret > len {
        return AutoTypeEdit::miss(caret);
    }
    if punct_undo
        && caret >= 2
        && is_qt_space(units[(caret - 1) as usize])
        && stuck_punct_unit(units[(caret - 2) as usize])
        && (caret < 3 || word_char(units[(caret - 3) as usize]))
    {
        return AutoTypeEdit {
            apply: true,
            start: caret - 2,
            end: caret,
            text: " ".to_owned(),
            caret: caret - 1,
            punct_undo: false,
        };
    }
    if !closer(units[(caret - 1) as usize]) {
        return AutoTypeEdit::miss(caret);
    }
    let token_end = caret - 1;
    let start = letter_start(&units, token_end);
    let word = &units[start as usize..token_end as usize];
    if !title_case(word) {
        return AutoTypeEdit::miss(caret);
    }
    let lower = full_lower(word);
    if !wants_capital(&units, start, &lower, is_proper) {
        return AutoTypeEdit::miss(caret);
    }
    let caret_after = start + len_i32(&lower);
    AutoTypeEdit {
        apply: true,
        start,
        end: caret,
        text: units_to_string(&lower),
        caret: caret_after,
        punct_undo: false,
    }
}

fn hit(start: i32, end: i32, with: Vec<u16>, punct_undo: bool) -> AutoTypeEdit {
    AutoTypeEdit {
        apply: true,
        start,
        end,
        text: units_to_string(&with),
        caret: start + len_i32(&with),
        punct_undo,
    }
}

fn wants_capital(
    text: &[u16],
    token_start: i32,
    word: &[u16],
    is_proper: &dyn Fn(&str) -> bool,
) -> bool {
    if !all_lower(word) {
        return false;
    }
    let word_str = units_to_string(word);
    if word_str == "i" || at_sentence_start(text, token_start) {
        return true;
    }
    word.len() >= 3 && is_proper(&word_str)
}

fn at_sentence_start(text: &[u16], caret: i32) -> bool {
    let mut i = caret;
    while i > 0 && is_qt_space(text[(i - 1) as usize]) {
        i -= 1;
    }
    if i <= 0 {
        return true;
    }
    sentence_end_unit(text[(i - 1) as usize])
}

fn letter_start(text: &[u16], end: i32) -> i32 {
    let mut i = end;
    while i > 0 && is_letter(text[(i - 1) as usize]) {
        i -= 1;
    }
    i
}

fn all_lower(word: &[u16]) -> bool {
    if word.is_empty() {
        return false;
    }
    word.iter().all(|&unit| is_letter(unit) && is_lower(unit))
}

fn title_case(word: &[u16]) -> bool {
    if word.is_empty() || !is_upper(word[0]) {
        return false;
    }
    word[1..].iter().all(|&unit| is_lower(unit))
}

fn capitalize(word: &[u16]) -> Vec<u16> {
    let mut out = word.to_vec();
    if let Some(first) = out.first_mut() {
        *first = simple_upper(*first);
    }
    out
}

/// `QString::toLower` on the letter run (full lowercase, which can grow).
fn full_lower(word: &[u16]) -> Vec<u16> {
    encode(&units_to_string(word).to_lowercase())
}

fn is_im(word: &[u16]) -> bool {
    // `QString::compare("im", Qt::CaseInsensitive)` uses Unicode casefold.
    // std has no casefold table. ASCII `I`/`i` + `M`/`m` covers the desktop
    // `im` / `Im` / `IM` path. Dotless ı (U+0131) and fullwidth letters also
    // fold to ASCII in Qt and are not folded here.
    word.len() == 2 && is_ascii_fold_i(word[0]) && is_ascii_fold_m(word[1])
}

fn is_ascii_fold_i(unit: u16) -> bool {
    unit == u16::from(b'i') || unit == u16::from(b'I')
}

fn is_ascii_fold_m(unit: u16) -> bool {
    unit == u16::from(b'm') || unit == u16::from(b'M')
}

fn visible_slot_token(n: i32, slot: i32) -> Option<i32> {
    if !(0..VISIBLE_CHIPS).contains(&slot) || n <= 0 {
        return None;
    }
    if n <= VISIBLE_CHIPS {
        return if slot < n { Some(slot) } else { None };
    }
    if slot == 0 || slot == VISIBLE_CHIPS - 1 {
        return None;
    }
    let window = (n - CHIP_WORD_SLOTS).max(0);
    let index = window + (slot - 1);
    if index >= 0 && index < n {
        Some(index)
    } else {
        None
    }
}

fn pad_against(text: &[u16], start: i32, end: i32, insert: &str) -> Vec<u16> {
    let mut piece = encode(insert);
    if piece.is_empty() {
        return piece;
    }
    let before = if start > 0 {
        text.get((start - 1) as usize).copied()
    } else {
        None
    };
    let after = if end >= 0 {
        text.get(end as usize).copied()
    } else {
        None
    };
    if before.is_some_and(|unit| !is_qt_space(unit)) && !is_qt_space(piece[0]) {
        piece.insert(0, u16::from(b' '));
    }
    let last = piece[piece.len() - 1];
    if after.is_some_and(|unit| !is_qt_space(unit)) && !is_qt_space(last) {
        piece.push(u16::from(b' '));
    }
    piece
}

/// `QString::mid`. A negative position shrinks the length; past-the-end is empty.
fn qmid(units: &[u16], position: i32, n: i32) -> String {
    if n < 0 {
        return String::new();
    }
    let (position, n) = if position < 0 {
        let n = n.saturating_add(position);
        if n <= 0 {
            return String::new();
        }
        (0, n)
    } else {
        (position, n)
    };
    let start = position as usize;
    if start >= units.len() {
        return String::new();
    }
    let end = start.saturating_add(n as usize).min(units.len());
    units_to_string(&units[start..end])
}

fn concat(mut head: Vec<u16>, tail: &[u16]) -> Vec<u16> {
    head.extend_from_slice(tail);
    head
}

fn append_char(mut units: Vec<u16>, ch: char) -> Vec<u16> {
    let mut buf = [0u16; 2];
    units.extend_from_slice(ch.encode_utf16(&mut buf));
    units
}

fn append_unit(units: Vec<u16>, unit: u16) -> Vec<u16> {
    concat(units, &[unit])
}

fn encode(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn units_to_string(units: &[u16]) -> String {
    String::from_utf16(units).unwrap_or_else(|_| String::from_utf16_lossy(units))
}

fn len_i32(units: &[u16]) -> i32 {
    i32::try_from(units.len()).unwrap_or(i32::MAX)
}

fn len_i32_usize(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

fn clamp_i32(value: i32, lo: i32, hi: i32) -> i32 {
    value.max(lo).min(hi)
}

/// ASCII `[ \t\n\r\f\v]`, the whitespace `QRegularExpression` `\s` matches
/// unless `UseUnicodePropertiesOption` is set. Qt does not set it.
fn is_ascii_token_space(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0x20)
}

/// `QChar::isSpace`: Unicode Separator (Zs, Zl, Zp) plus U+0009..=U+000D and
/// U+001C..=U+001F. Checked per UTF-16 code unit. A surrogate is not a space,
/// so a supplementary character is not whitespace — same as `QChar` on one half
/// of a pair.
///
/// Differences that std cannot hide:
/// - `char::is_whitespace` follows White_Space. That includes U+0085 (NEL) and
///   excludes U+001C..=U+001F. `QChar::isSpace` does the opposite. U+FEFF is
///   neither (JS `\s` does match U+FEFF).
/// - The separator list is the current Zs/Zl/Zp set. A space added in a later
///   Unicode version would need a new arm; Qt's tables would pick it up.
/// - `QChar::isLetter` / `isLower` / `isUpper` are categories L* / Ll / Lu.
///   `char::is_alphabetic` / `is_lowercase` / `is_uppercase` also include
///   Other_Alphabetic and Other_Lowercase / Other_Uppercase (modifier letter
///   U+02B0 is Lm and lowercase in Rust, a letter but not lower in Qt).
/// - `QChar::toUpper` is one code unit. A full expansion (`ß` → `SS`) keeps the
///   original unit. Backspace uses `QString::toLower`, which `str::to_lowercase`
///   matches aside from Unicode-version drift between Qt and Rust.
/// - Token splits use ASCII whitespace only (see [`tokenize`]). Word delete,
///   padding, and sentence detection use this function, so NBSP is inside a
///   token and is still a space for those edits.
pub(crate) fn is_qt_space(unit: u16) -> bool {
    matches!(
        unit,
        0x0009..=0x000D
            | 0x001C..=0x001F
            | 0x0020
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

fn unit_char(unit: u16) -> Option<char> {
    char::from_u32(u32::from(unit))
}

fn is_letter(unit: u16) -> bool {
    unit_char(unit).is_some_and(char::is_alphabetic)
}

fn is_lower(unit: u16) -> bool {
    unit_char(unit).is_some_and(char::is_lowercase)
}

fn is_upper(unit: u16) -> bool {
    unit_char(unit).is_some_and(char::is_uppercase)
}

fn is_letter_or_number(unit: u16) -> bool {
    unit_char(unit).is_some_and(|ch| ch.is_alphabetic() || ch.is_numeric())
}

/// Single-unit uppercase. Multi-unit expansions (`ß`) stay put, like `QChar::toUpper`.
fn simple_upper(unit: u16) -> u16 {
    let Some(ch) = unit_char(unit) else {
        return unit;
    };
    let mut upper = ch.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(mapped), None) => {
            let mut buf = [0u16; 2];
            let written = mapped.encode_utf16(&mut buf);
            if written.len() == 1 {
                written[0]
            } else {
                unit
            }
        }
        _ => unit,
    }
}

fn sentence_end_unit(unit: u16) -> bool {
    unit_char(unit).is_some_and(sentence_end)
}

fn stuck_punct_unit(unit: u16) -> bool {
    unit_char(unit).is_some_and(stuck_punct)
}

fn sentence_end(ch: char) -> bool {
    matches!(ch, '.' | '?' | '!')
}

fn stuck_punct(ch: char) -> bool {
    matches!(ch, '.' | ',' | ';' | ':' | '?' | '!')
}

fn word_char(unit: u16) -> bool {
    is_letter_or_number(unit) || unit == u16::from(b'\'') || unit == 0x2019
}

fn closer(unit: u16) -> bool {
    is_qt_space(unit) || unit == u16::from(b'\'') || unit == 0x2019 || stuck_punct_unit(unit)
}

#[cfg(test)]
mod tests {
    use super::{is_proper_name, plan_phrase_backspace, plan_phrase_insert, proper_names};

    fn apply_insert(text: &str, ch: char) -> String {
        let caret = i32::try_from(text.encode_utf16().count()).unwrap();
        let edit = plan_phrase_insert(text, caret, ch, &is_proper_name);
        assert!(edit.apply, "{text:?} + {ch:?}");
        let units: Vec<u16> = text.encode_utf16().collect();
        let start = edit.start as usize;
        let end = edit.end as usize;
        let mut next = Vec::new();
        next.extend_from_slice(&units[..start]);
        next.extend(edit.text.encode_utf16());
        next.extend_from_slice(&units[end..]);
        String::from_utf16(&next).unwrap()
    }

    #[test]
    fn proper_names_table_is_sorted_ascii() {
        let names = proper_names();
        assert!(!names.is_empty());
        for name in names {
            assert!(!name.is_empty(), "blank row");
            assert!(name.is_ascii(), "{name}");
            assert_eq!(name, &name.to_ascii_lowercase(), "{name}");
        }
        for pair in names.windows(2) {
            assert!(pair[0] < pair[1], "{} then {}", pair[0], pair[1]);
        }
    }

    #[test]
    fn proper_name_lookup() {
        for word in ["john", "John", "london", "monday", "january"] {
            assert!(is_proper_name(word), "{word}");
        }
        for word in ["the", "hello", "", "123"] {
            assert!(!is_proper_name(word), "{word:?}");
        }
    }

    #[test]
    fn proper_name_autocap_and_backspace() {
        assert_eq!(apply_insert("see john", ' '), "see John ");
        assert_eq!(apply_insert("visit london ", '.'), "visit London. ");

        let capped = "see John ";
        let caret = i32::try_from(capped.encode_utf16().count()).unwrap();
        let edit = plan_phrase_backspace(capped, caret, false, &is_proper_name);
        assert!(edit.apply);
        assert_eq!(edit.text, "john");
        assert!(!edit.punct_undo);
    }

    fn undo_backspace(text: &str) -> String {
        let caret = i32::try_from(text.encode_utf16().count()).unwrap();
        let edit = plan_phrase_backspace(text, caret, false, &is_proper_name);
        assert!(edit.apply, "{text:?}");
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut next = Vec::new();
        next.extend_from_slice(&units[..edit.start as usize]);
        next.extend(edit.text.encode_utf16());
        next.extend_from_slice(&units[edit.end as usize..]);
        String::from_utf16(&next).unwrap()
    }

    #[test]
    fn proper_name_punct_and_backspace() {
        assert_eq!(apply_insert("hello adam", '.'), "hello Adam.");
        assert_eq!(apply_insert("see monday", ','), "see Monday,");
        assert_eq!(apply_insert("hello i", '?'), "hello I?");
        assert_eq!(apply_insert("hello", '.'), "Hello.");
        let plain = plan_phrase_insert("see hello", 9, '.', &is_proper_name);
        assert!(!plain.apply);
        assert_eq!(undo_backspace("hello Adam."), "hello adam");
        assert_eq!(undo_backspace("see Monday,"), "see monday");
        assert_eq!(undo_backspace("hello I?"), "hello i");
    }
}
