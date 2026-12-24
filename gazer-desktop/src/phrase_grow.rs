//! Phrase word-grow timing matching Qt `PhraseCaretChoose`.
//!
//! Looking at a word waits `kPhraseWordScanMs`, then grows it from 1.0 to 1.5
//! over `kPhraseWordDwellMs`. Completing the dwell selects the word.

/// Look time before the word turns bold.
pub const PHRASE_WORD_SCAN_MS: f64 = 200.0;
/// Bold grow after the scan.
pub const PHRASE_WORD_DWELL_MS: f64 = 600.0;
/// Extra size at the end of the dwell.
pub const PHRASE_WORD_GROW: f64 = 0.5;

/// 1 at the start of a look, 1.5 when the dwell completes.
#[must_use]
pub fn phrase_word_grow_scale(elapsed_ms: f64, dwell_ms: f64) -> f64 {
    if dwell_ms <= 0.0 || elapsed_ms <= 0.0 {
        return 1.0;
    }
    let t = (elapsed_ms / dwell_ms).clamp(0.0, 1.0);
    1.0 + PHRASE_WORD_GROW * t
}

/// One-shot word look. Scan grace, then a single dwell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhraseWordLook {
    pub id: i32,
    pub elapsed_ms: f64,
    pub scanning: bool,
    pub latched: bool,
}

impl Default for PhraseWordLook {
    fn default() -> Self {
        Self {
            id: -1,
            elapsed_ms: 0.0,
            scanning: true,
            latched: false,
        }
    }
}

/// Result of advancing a word look by `dt_ms`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhraseWordStep {
    pub look: PhraseWordLook,
    pub fired: bool,
}

/// Advance the look. Leaving the word (`hit_id < 0`) clears it.
#[must_use]
pub fn step_phrase_word(
    mut look: PhraseWordLook,
    hit_id: i32,
    dt_ms: f64,
    scan_ms: f64,
    dwell_ms: f64,
) -> PhraseWordStep {
    if hit_id < 0 {
        return PhraseWordStep {
            look: PhraseWordLook::default(),
            fired: false,
        };
    }
    if hit_id != look.id {
        look = PhraseWordLook {
            id: hit_id,
            elapsed_ms: 0.0,
            scanning: true,
            latched: false,
        };
    }
    let mut out = PhraseWordStep { look, fired: false };
    if out.look.latched {
        return out;
    }
    out.look.elapsed_ms += dt_ms.max(0.0);
    if out.look.scanning {
        if out.look.elapsed_ms < scan_ms.max(0.0) {
            return out;
        }
        out.look.scanning = false;
        out.look.elapsed_ms = 0.0;
        if scan_ms > 0.0 {
            return out;
        }
    }
    let need = dwell_ms.max(1.0);
    if out.look.elapsed_ms >= need {
        out.fired = true;
        out.look.latched = true;
        out.look.elapsed_ms = need;
    }
    out
}

/// Scale to paint while the word is growing. 1.0 when idle or still scanning.
#[must_use]
pub fn grow_scale_for(look: PhraseWordLook) -> f64 {
    if look.id < 0 || look.scanning || look.latched || look.elapsed_ms <= 0.0 {
        1.0
    } else {
        phrase_word_grow_scale(look.elapsed_ms, PHRASE_WORD_DWELL_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        grow_scale_for, phrase_word_grow_scale, step_phrase_word, PhraseWordLook,
        PHRASE_WORD_DWELL_MS, PHRASE_WORD_SCAN_MS,
    };

    #[test]
    fn grow_scale_is_linear_over_the_dwell() {
        assert!((phrase_word_grow_scale(0.0, PHRASE_WORD_DWELL_MS) - 1.0).abs() < 1e-9);
        assert!((phrase_word_grow_scale(300.0, PHRASE_WORD_DWELL_MS) - 1.25).abs() < 1e-9);
        assert!((phrase_word_grow_scale(600.0, PHRASE_WORD_DWELL_MS) - 1.5).abs() < 1e-9);
        assert!((phrase_word_grow_scale(900.0, PHRASE_WORD_DWELL_MS) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn scan_then_dwell_fires_once() {
        let mut look = PhraseWordLook::default();
        let scan = step_phrase_word(look, 0, 100.0, PHRASE_WORD_SCAN_MS, PHRASE_WORD_DWELL_MS);
        assert!(!scan.fired);
        assert!(scan.look.scanning);
        look = scan.look;
        let after_scan =
            step_phrase_word(look, 0, 100.0, PHRASE_WORD_SCAN_MS, PHRASE_WORD_DWELL_MS);
        assert!(!after_scan.fired);
        assert!(!after_scan.look.scanning);
        look = after_scan.look;
        let mid = step_phrase_word(look, 0, 300.0, PHRASE_WORD_SCAN_MS, PHRASE_WORD_DWELL_MS);
        assert!(!mid.fired);
        assert!((grow_scale_for(mid.look) - 1.25).abs() < 1e-9);
        look = mid.look;
        let done = step_phrase_word(look, 0, 300.0, PHRASE_WORD_SCAN_MS, PHRASE_WORD_DWELL_MS);
        assert!(done.fired);
        assert!(done.look.latched);
        let again = step_phrase_word(
            done.look,
            0,
            50.0,
            PHRASE_WORD_SCAN_MS,
            PHRASE_WORD_DWELL_MS,
        );
        assert!(!again.fired);
        let left = step_phrase_word(
            again.look,
            -1,
            16.0,
            PHRASE_WORD_SCAN_MS,
            PHRASE_WORD_DWELL_MS,
        );
        assert_eq!(left.look.id, -1);
        assert!(!left.look.latched);
    }
}
