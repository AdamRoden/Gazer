//! Borrow the Speak keyboard, and copy soundboard items across topics.
//!
//! Qt `ComposeBorrow` lends the compose keyboard to Settings search and the
//! settings file browser. Phrase borrow for a style or tag name lives beside
//! that. Copying a phrase onto another topic keeps the label, icon, and clip.

use gazer_core::{Soundboard, SoundboardButton};

/// Guest keyboard / settings-file borrow of the Speak page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BorrowState {
    pub guest_keys: bool,
    pub borrowed_compose: bool,
    pub settings_files: bool,
    pub guest_query: String,
}

impl BorrowState {
    #[must_use]
    pub fn keyboard_borrowed(&self) -> bool {
        self.guest_keys || self.settings_files
    }

    pub fn begin_guest(&mut self, compose_was_open: bool) {
        self.guest_keys = true;
        if !compose_was_open {
            self.borrowed_compose = true;
        }
    }

    pub fn end_guest(&mut self) -> bool {
        self.guest_keys = false;
        self.release()
    }

    pub fn begin_settings_files(&mut self, compose_was_open: bool) {
        self.settings_files = true;
        if !compose_was_open {
            self.borrowed_compose = true;
        }
    }

    pub fn end_settings_files(&mut self) -> bool {
        self.settings_files = false;
        self.release()
    }

    /// True when Compose was opened only for the borrow and should close.
    fn release(&mut self) -> bool {
        if self.keyboard_borrowed() {
            return false;
        }
        let close = self.borrowed_compose;
        self.borrowed_compose = false;
        close
    }

    pub fn insert_guest(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.guest_query.push_str(text);
    }

    pub fn guest_command(&mut self, command: &str) {
        match command {
            "backspace" | "compose.backspace" => {
                self.guest_query.pop();
            }
            "space" => self.guest_query.push(' '),
            "enter" => {}
            _ => {}
        }
    }
}

/// Copy `button_id` onto `topic_id`, keeping label, icon, colors, and clip.
pub fn copy_button_to_topic(
    board: &mut Soundboard,
    button_id: &str,
    topic_id: &str,
) -> Result<String, String> {
    let source = board
        .find_button(button_id)
        .cloned()
        .ok_or_else(|| "Unknown button".to_string())?;
    if board.find_topic(topic_id).is_none() {
        return Err("Unknown topic".to_string());
    }
    let previous = board.active_topic_id.clone();
    if !board.set_active_topic(topic_id) {
        return Err("Unknown topic".to_string());
    }
    let Some((row, col)) = board.first_empty_cell() else {
        let _ = board.set_active_topic(&previous);
        return Err("Board is full".to_string());
    };
    let seed = SoundboardButton {
        id: String::new(),
        label: source.label,
        icon: source.icon,
        color: source.color,
        border_color: source.border_color,
        source_text: source.source_text,
        utterance_text: source.utterance_text,
        clip_id: source.clip_id,
        action_type: source.action_type,
        action_voice_id: source.action_voice_id,
        action_style: source.action_style,
        action_tag: source.action_tag,
        action_command: source.action_command,
        col,
        row,
        col_span: source.col_span.max(1),
        row_span: source.row_span.max(1),
    };
    let id = board.assign_cell(row, col, seed)?;
    let _ = board.set_active_topic(&previous);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::{copy_button_to_topic, BorrowState};
    use gazer_core::Soundboard;

    #[test]
    fn guest_keyboard_borrow_opens_and_releases_compose() {
        let mut borrow = BorrowState::default();
        borrow.begin_guest(false);
        assert!(borrow.keyboard_borrowed());
        assert!(borrow.borrowed_compose);
        borrow.insert_guest("scan");
        borrow.guest_command("backspace");
        assert_eq!(borrow.guest_query, "sca");
        borrow.guest_command("space");
        assert_eq!(borrow.guest_query, "sca ");
        assert!(borrow.end_guest());
        assert!(!borrow.keyboard_borrowed());
    }

    #[test]
    fn copy_keeps_label_icon_and_clip_on_the_other_topic() {
        let mut board = Soundboard::starters();
        let source_id = board.topics[0].buttons[0].id.clone();
        board.topics[0].buttons[0].icon = "favorite".to_string();
        board.topics[0].buttons[0].clip_id = "clip-ada".to_string();
        board.topics[0].buttons[0].label = "Hello".to_string();
        let dest = board.topics[1].id.clone();
        let before = board.find_topic(&dest).unwrap().buttons.len();
        let copied = copy_button_to_topic(&mut board, &source_id, &dest).expect("copy");
        let topic = board.find_topic(&dest).unwrap();
        assert_eq!(topic.buttons.len(), before + 1);
        let button = board.find_button(&copied).unwrap();
        assert_eq!(button.label, "Hello");
        assert_eq!(button.icon, "favorite");
        assert_eq!(button.clip_id, "clip-ada");
        assert_eq!(board.active_topic_id, board.topics[0].id);
    }
}
