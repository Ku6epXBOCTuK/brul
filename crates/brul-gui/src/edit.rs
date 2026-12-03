use std::ops::Range;

use crate::{Image, WidgetId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub fragment: usize,
    pub offset: usize,
}

impl Position {
    pub const fn new(fragment: usize, offset: usize) -> Self {
        Self { fragment, offset }
    }
}

#[derive(Clone)]
pub enum ClipboardData {
    Text(String),
    Image(Image),
}

impl From<String> for ClipboardData {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for ClipboardData {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum EditError {
    #[error("widget {0:?} is unknown")]
    UnknownWidget(WidgetId),
    #[error("widget {0:?} is not an input")]
    NotInput(WidgetId),
}

#[derive(Clone)]
pub struct EditBuffer {
    value: String,
    caret: usize,
    anchor: usize,
    preedit: String,
    scroll: i32,
}

impl EditBuffer {
    pub fn from_text(text: impl Into<String>) -> Self {
        let text = text.into();
        let offset = text.len();
        Self {
            value: text,
            caret: offset,
            anchor: offset,
            preedit: String::new(),
            scroll: 0,
        }
    }

    pub fn text(&self) -> &str {
        &self.value
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.value = text.into();
        self.caret = self.clamp(self.caret);
        self.anchor = self.clamp(self.anchor);
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn set_caret(&mut self, offset: usize) {
        self.caret = self.clamp(offset);
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn set_anchor(&mut self, offset: usize) {
        self.anchor = self.clamp(offset);
    }

    pub fn preedit(&self) -> &str {
        &self.preedit
    }

    pub fn set_preedit(&mut self, text: impl Into<String>) {
        self.preedit = text.into();
    }

    pub fn scroll(&self) -> i32 {
        self.scroll
    }

    pub fn set_scroll(&mut self, scroll: i32) {
        self.scroll = scroll;
    }

    pub fn insert_text(&mut self, at: usize, text: &str) {
        let offset = at.min(self.value.len());
        if !self.value.is_char_boundary(offset) || text.is_empty() {
            return;
        }
        self.value.insert_str(offset, text);
        for position in [&mut self.caret, &mut self.anchor] {
            if *position >= offset {
                *position += text.len();
            }
        }
    }

    pub fn remove(&mut self, range: Range<usize>) {
        let start = self.clamp(range.start);
        let end = self.clamp(range.end);
        if start >= end {
            return;
        }
        self.value.replace_range(start..end, "");
        self.caret = self.clamp(self.caret);
        self.anchor = self.clamp(self.anchor);
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor().min(self.caret)..self.anchor().max(self.caret)
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.caret
    }

    pub fn set_selection(&mut self, anchor: usize, caret: usize) {
        self.anchor = self.clamp(anchor);
        self.caret = self.clamp(caret);
    }

    pub fn clear_selection(&mut self) {
        self.anchor = self.caret;
    }

    pub fn selected_text(&self) -> Option<&str> {
        let range = self.selection();
        if range.is_empty() {
            return None;
        }
        Some(&self.value[range])
    }

    pub fn replace_selection(&mut self) -> (usize, bool) {
        let selection = self.selection();
        if selection.is_empty() {
            return (self.caret, false);
        }
        let start = selection.start;
        self.remove(selection);
        self.caret = start;
        self.anchor = start;
        (start, true)
    }

    pub fn insert_replacing_selection(&mut self, text: &str) {
        let (start, _) = self.replace_selection();
        self.insert_text(start, text);
    }

    pub fn delete_surrounding(&mut self, before_bytes: usize, after_bytes: usize) {
        let caret = self.caret;
        let mut start = caret.saturating_sub(before_bytes);
        while start > 0 && !self.value.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = caret.saturating_add(after_bytes).min(self.value.len());
        while end < self.value.len() && !self.value.is_char_boundary(end) {
            end += 1;
        }
        if start == end {
            return;
        }
        self.value.replace_range(start..end, "");
        for position in [&mut self.caret, &mut self.anchor] {
            if *position >= end {
                *position -= end - start;
            } else if *position > start {
                *position = start;
            }
        }
        self.caret = self.clamp(self.caret);
        self.anchor = self.clamp(self.anchor);
    }

    fn clamp(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.value.len());
        while offset > 0 && !self.value.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineBreakMode {
    Keep,
    Strip,
}

pub fn normalize_paste(text: &str, line_breaks: LineBreakMode) -> String {
    match line_breaks {
        LineBreakMode::Strip => text
            .chars()
            .filter(|character| !character.is_control())
            .collect(),
        LineBreakMode::Keep => text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|character| *character == '\n' || !character.is_control())
            .collect(),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImeApplyOutcome {
    Ignored,
    PreeditChanged,
    TextChanged { value: String, caret: usize },
    PreeditCleared,
}

pub fn apply_ime(
    buffer: &mut EditBuffer,
    kind: &crate::ImeKind,
    line_breaks: LineBreakMode,
) -> ImeApplyOutcome {
    match kind {
        crate::ImeKind::Enabled | crate::ImeKind::Disabled => ImeApplyOutcome::Ignored,
        crate::ImeKind::Preedit(text) => {
            let changed = buffer.preedit() != text;
            buffer.set_preedit(text.clone());
            if changed {
                ImeApplyOutcome::PreeditChanged
            } else {
                ImeApplyOutcome::Ignored
            }
        }
        crate::ImeKind::Commit(text) => {
            let text = normalize_paste(text, line_breaks);
            let had_preedit = !buffer.preedit().is_empty();
            buffer.set_preedit(String::new());
            let before = buffer.text().to_owned();
            if !text.is_empty() {
                buffer.insert_replacing_selection(&text);
            }
            let value = buffer.text().to_owned();
            let caret = buffer.caret();
            if value != before {
                ImeApplyOutcome::TextChanged { value, caret }
            } else if had_preedit {
                ImeApplyOutcome::PreeditCleared
            } else {
                ImeApplyOutcome::Ignored
            }
        }
        crate::ImeKind::DeleteSurrounding {
            before_bytes,
            after_bytes,
        } => {
            let before = buffer.text().to_owned();
            let (_, removed) = buffer.replace_selection();
            if !removed {
                buffer.delete_surrounding(*before_bytes, *after_bytes);
            }
            let value = buffer.text().to_owned();
            let caret = buffer.caret();
            if value != before {
                ImeApplyOutcome::TextChanged { value, caret }
            } else {
                ImeApplyOutcome::Ignored
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Widget, WidgetTree};

    #[test]
    fn a_text_snapshot_exposes_its_caret_anchor_preedit_and_scroll() {
        let mut buffer = EditBuffer::from_text("hello");
        assert_eq!(buffer.text(), "hello");
        assert_eq!(buffer.caret(), 5);

        buffer.set_caret(3);
        buffer.set_anchor(1);
        buffer.set_preedit("he");
        buffer.set_scroll(7);

        assert_eq!(buffer.caret(), 3);
        assert_eq!(buffer.anchor(), 1);
        assert_eq!(buffer.preedit(), "he");
        assert_eq!(buffer.scroll(), 7);
        assert_eq!(buffer.selection(), 1..3);
    }

    #[test]
    fn insert_text_shifts_the_caret_and_the_anchor() {
        let mut buffer = EditBuffer::from_text("ab");
        buffer.set_caret(0);
        buffer.set_anchor(2);

        buffer.insert_text(0, "xy");

        assert_eq!(buffer.text(), "xyab");
        assert_eq!(buffer.caret(), 2);
        assert_eq!(buffer.anchor(), 4);
    }

    #[test]
    fn a_caret_stays_on_a_character_boundary() {
        let mut buffer = EditBuffer::from_text("a\u{20ac}b");
        buffer.set_caret(4);
        buffer.set_anchor(5);
        buffer.set_text("a");

        assert_eq!(buffer.caret(), 1);
        assert_eq!(buffer.anchor(), 1);
    }

    #[test]
    fn selected_text_returns_only_a_non_empty_selection() {
        let mut buffer = EditBuffer::from_text("hello");
        assert_eq!(buffer.selected_text(), None);
        buffer.set_anchor(1);
        buffer.set_caret(4);
        assert_eq!(buffer.selected_text(), Some("ell"));
    }

    #[test]
    fn delete_surrounding_removes_whole_characters_around_the_caret() {
        let mut buffer = EditBuffer::from_text("a\u{20ac}b");
        buffer.set_caret(4);
        buffer.set_anchor(5);
        buffer.delete_surrounding(1, 2);

        assert_eq!(buffer.text(), "a");
        assert_eq!(buffer.caret(), 1);
        assert_eq!(buffer.anchor(), 1);
        assert_eq!(buffer.selected_text(), None);
    }

    #[test]
    fn a_clipboard_from_a_string_holds_text() {
        let clipboard = ClipboardData::from(String::from("copied"));
        assert!(matches!(clipboard, ClipboardData::Text(text) if text == "copied"));
    }

    #[test]
    fn replace_selection_removes_selected_text_and_collapses_caret() {
        let mut buffer = EditBuffer::from_text("hello");
        buffer.set_selection(1, 4);
        let (start, removed) = buffer.replace_selection();
        assert_eq!((start, removed), (1, true));
        assert_eq!(buffer.text(), "ho");
        assert_eq!(buffer.caret(), 1);
        assert_eq!(buffer.anchor(), 1);
    }

    #[test]
    fn insert_replacing_selection_replaces_selection() {
        let mut buffer = EditBuffer::from_text("hello");
        buffer.set_selection(1, 4);
        buffer.insert_replacing_selection("a");
        assert_eq!(buffer.text(), "hao");
        assert_eq!(buffer.caret(), 2);
        assert_eq!(buffer.anchor(), 2);
    }

    #[test]
    fn normalize_paste_strips_control_chars_in_single_line_mode() {
        assert_eq!(normalize_paste("a\r\nb\tc", LineBreakMode::Strip), "abc");
    }

    #[test]
    fn normalize_paste_keeps_newlines_in_multiline_mode() {
        assert_eq!(normalize_paste("a\r\nb\rc", LineBreakMode::Keep), "a\nb\nc");
    }

    #[test]
    fn apply_ime_commit_replaces_selection_and_clears_preedit() {
        let mut buffer = EditBuffer::from_text("hello");
        buffer.set_selection(1, 4);
        buffer.set_preedit("x");
        let outcome = apply_ime(
            &mut buffer,
            &crate::ImeKind::Commit("Z".into()),
            LineBreakMode::Strip,
        );
        assert_eq!(
            outcome,
            ImeApplyOutcome::TextChanged {
                value: "hZo".into(),
                caret: 2
            }
        );
        assert_eq!(buffer.preedit(), "");
    }

    #[test]
    fn apply_ime_delete_surrounding_respects_selection_first() {
        let mut buffer = EditBuffer::from_text("hello");
        buffer.set_selection(1, 3);
        let outcome = apply_ime(
            &mut buffer,
            &crate::ImeKind::DeleteSurrounding {
                before_bytes: 1,
                after_bytes: 1,
            },
            LineBreakMode::Strip,
        );
        assert_eq!(
            outcome,
            ImeApplyOutcome::TextChanged {
                value: "hlo".into(),
                caret: 1
            }
        );
    }

    #[test]
    fn with_edit_rejects_unknown_and_non_input_widgets() {
        let text = Widget::text("hi");
        let text_id = text.id();
        let unknown = Widget::input("x");
        let unknown_id = unknown.id();
        let mut tree = WidgetTree::new(Widget::view(Direction::Row, vec![text]));

        assert_eq!(
            tree.with_edit(text_id, |_| ()),
            Err(EditError::NotInput(text_id))
        );
        assert_eq!(
            tree.with_edit(unknown_id, |_| ()),
            Err(EditError::UnknownWidget(unknown_id))
        );
    }
}
