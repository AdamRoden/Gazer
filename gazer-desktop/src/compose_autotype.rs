//! Compose auto-type: keep the foreground app in sync with the Speak phrase.
//!
//! Qt `ComposeAutoType` plans spacing, capitals, and punctuation undo inside the
//! phrase. This host also types the composed text into the active window with
//! Unicode `SendInput`, tracking the last injected string so only the delta is
//! sent. Closing Compose or turning auto-type off cancels without more keys.

use crate::inject;

/// Last text typed into the foreground app, plus the on/off latch.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutoTypeState {
    pub enabled: bool,
    pub typed: String,
    pub cancelled: bool,
}

/// Keys needed to turn `from` into `to`: backspaces, then Unicode text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoTypeDelta {
    pub backspaces: usize,
    pub insert: String,
}

impl AutoTypeState {
    /// Arm auto-type. The next sync types the current phrase from scratch.
    pub fn enable(&mut self) {
        self.enabled = true;
        self.cancelled = false;
        self.typed.clear();
    }

    /// Drop the latch. Already typed characters stay in the other app.
    pub fn cancel(&mut self) {
        self.enabled = false;
        self.cancelled = true;
        self.typed.clear();
    }
}

/// Common-prefix delta. Spacing is part of the string, so a pulled period
/// backspaces the space and types `.`.
#[must_use]
pub fn delta(from: &str, to: &str) -> AutoTypeDelta {
    let from_chars: Vec<char> = from.chars().collect();
    let to_chars: Vec<char> = to.chars().collect();
    let mut shared = 0usize;
    while shared < from_chars.len()
        && shared < to_chars.len()
        && from_chars[shared] == to_chars[shared]
    {
        shared += 1;
    }
    AutoTypeDelta {
        backspaces: from_chars.len() - shared,
        insert: to_chars[shared..].iter().collect(),
    }
}

/// Apply `next` when auto-type is on and Compose is open. Returns the delta
/// that was (or would be) sent. `None` when idle or cancelled.
pub fn sync(state: &mut AutoTypeState, compose_open: bool, next: &str) -> Option<AutoTypeDelta> {
    if !compose_open {
        if state.enabled || !state.typed.is_empty() {
            state.cancel();
        }
        return None;
    }
    if !state.enabled || state.cancelled {
        return None;
    }
    let change = delta(&state.typed, next);
    if change.backspaces == 0 && change.insert.is_empty() {
        return Some(change);
    }
    if let Err(error) = apply_delta(&change) {
        let _ = error;
    }
    state.typed = next.to_string();
    Some(change)
}

fn apply_delta(change: &AutoTypeDelta) -> Result<(), String> {
    for _ in 0..change.backspaces {
        inject::tap_key("Backspace")?;
    }
    if !change.insert.is_empty() {
        inject::type_text(&change.insert)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{delta, sync, AutoTypeState};

    #[test]
    fn delta_tracks_spacing_and_rewrites() {
        let added = delta("Hello", "Hello ");
        assert_eq!(added.backspaces, 0);
        assert_eq!(added.insert, " ");

        let pulled = delta("Hello .", "Hello.");
        assert_eq!(pulled.backspaces, 2);
        assert_eq!(pulled.insert, ".");

        let same = delta("Hi", "Hi");
        assert_eq!(same.backspaces, 0);
        assert!(same.insert.is_empty());
    }

    #[test]
    fn sync_types_while_open_and_cancels_when_closed_or_off() {
        let mut state = AutoTypeState::default();
        state.enable();
        let first = sync(&mut state, true, "Hi").expect("typed");
        assert_eq!(first.insert, "Hi");
        assert_eq!(state.typed, "Hi");

        let spaced = sync(&mut state, true, "Hi ").expect("space");
        assert_eq!(spaced.insert, " ");
        assert_eq!(state.typed, "Hi ");

        assert!(sync(&mut state, false, "Hi ").is_none());
        assert!(!state.enabled);
        assert!(state.cancelled);
        assert!(state.typed.is_empty());

        state.enable();
        let _ = sync(&mut state, true, "Go");
        state.cancel();
        assert!(sync(&mut state, true, "Gone").is_none());
        assert!(state.typed.is_empty());
    }
}
