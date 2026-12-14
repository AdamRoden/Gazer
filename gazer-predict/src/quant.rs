//! Log-probability quantization.
//!
//! Scores are natural logs. Stupid-backoff penalties are added in that space
//! (`ln α` per missed order). The stored score is a 12-bit integer so it packs
//! beside a 20-bit word id. The map is the same affine map as a 16-bit score,
//! with 4095 in place of 65535:
//!
//! `q = round((ln p − MIN) / (0 − MIN) × 4095)`, `MIN = −20`.

/// Lowest stored log-probability. Anything smaller saturates at 0.
pub const LOG_MIN: f64 = -20.0;

/// Stupid-backoff constant. Applied as `ln(ALPHA)` added once per missed order.
pub const BACKOFF_ALPHA: f64 = 0.4;

/// Bits of the packed score. Word ids occupy the other 20 bits of a `u32`.
pub const SCORE_BITS: u32 = 12;

/// Highest stored score. It stands for log-probability 0 (probability 1).
pub const SCORE_MAX: u16 = (1 << SCORE_BITS) - 1;

/// Map a natural log to the packed score range.
pub fn quantize_log(ln_p: f64) -> u16 {
    if !ln_p.is_finite() {
        return 0;
    }
    let t = (ln_p - LOG_MIN) / (0.0 - LOG_MIN);
    let q = (t * f64::from(SCORE_MAX)).round();
    if q <= 0.0 {
        0
    } else if q >= f64::from(SCORE_MAX) {
        SCORE_MAX
    } else {
        q as u16
    }
}

/// Invert [`quantize_log`]. `q` may be negative after a backoff penalty.
pub fn log_from_score(q: i32) -> f64 {
    LOG_MIN + f64::from(q) * (0.0 - LOG_MIN) / f64::from(SCORE_MAX)
}

/// One backoff level, in score units. Negative.
pub fn backoff_step() -> i32 {
    (BACKOFF_ALPHA.ln() / (0.0 - LOG_MIN) * f64::from(SCORE_MAX)).round() as i32
}

/// `levels` missed orders. Adding this to a score is the log-space penalty.
pub fn backoff_penalty(levels: u32) -> i32 {
    backoff_step().saturating_mul(i32::try_from(levels).unwrap_or(i32::MAX))
}

/// `id` is 20 bits, `score` is 12 bits, score in the low bits.
pub fn pack_candidate(id: u32, score: u16) -> u32 {
    debug_assert!(id < (1 << 20));
    debug_assert!(score <= SCORE_MAX);
    (id << SCORE_BITS) | u32::from(score & SCORE_MAX)
}

pub fn unpack_candidate(packed: u32) -> (u32, u16) {
    (packed >> SCORE_BITS, (packed & u32::from(SCORE_MAX)) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn penalty_is_additive_in_log_space() {
        let base = quantize_log(0.5_f64.ln());
        let backed = quantize_log(0.5_f64.ln() + BACKOFF_ALPHA.ln());
        let delta = i32::from(backed) - (i32::from(base) + backoff_penalty(1));
        assert!(delta.abs() <= 1, "quantized backoff drifted by {delta}");
    }

    #[test]
    fn higher_probability_quantizes_higher() {
        let rare = quantize_log(0.01_f64.ln());
        let common = quantize_log(0.5_f64.ln());
        assert!(common > rare);
    }

    #[test]
    fn pack_roundtrip_keeps_id_and_score() {
        let packed = pack_candidate(0xABCDE, 4095);
        assert_eq!(unpack_candidate(packed), (0xABCDE, 4095));
    }
}
