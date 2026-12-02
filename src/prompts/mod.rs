//! All interactive prompts matching `@clack/prompts` 1:1.

pub mod autocomplete;
pub mod confirm;
pub mod date;
pub mod group_multiselect;
pub mod multiline;
pub mod multiselect;
pub mod password;
pub mod path;
pub mod select;
pub mod select_key;
pub mod text;

use std::fmt;

use crate::ansi::{Style, paint, paint_one};

/// An option item shared by [`crate::select`], [`crate::multiselect`],
/// [`crate::group_multiselect`], [`crate::autocomplete`], and [`crate::autocomplete_multiselect`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionItem<T> {
    /// Underlying value returned when this option is chosen.
    pub value: T,
    /// User-facing label rendered in the list.
    pub label: String,
    /// Optional dim hint rendered next to the active/selected option.
    pub hint: Option<String>,
    /// When `true`, the option is shown grayed out and cannot be chosen.
    pub disabled: bool,
}

impl<T> OptionItem<T> {
    /// Creates a new enabled [`OptionItem`] with an explicit `label`.
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
            hint: None,
            disabled: false,
        }
    }

    /// Creates a new enabled [`OptionItem`] using `value`'s [`fmt::Display`] as its label.
    pub fn from_value(value: T) -> Self
    where
        T: fmt::Display,
    {
        let label = value.to_string();
        Self {
            value,
            label,
            hint: None,
            disabled: false,
        }
    }

    /// Attaches a dim hint shown when the option is focused.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Marks the option as disabled (visible, non-selectable).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Shared single-line UTF-8 cursor-editing buffer used by text, password, and autocomplete prompts.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextBuffer {
    chars: Vec<char>,
    cursor: usize,
}

impl TextBuffer {
    pub(crate) fn new(initial: &str) -> Self {
        let chars: Vec<char> = initial.chars().collect();
        let cursor = chars.len();
        Self { chars, cursor }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub(crate) fn as_string(&self) -> String {
        self.chars.iter().collect()
    }

    pub(crate) fn set(&mut self, text: &str) {
        self.chars = text.chars().collect();
        self.cursor = self.chars.len();
    }

    pub(crate) fn clear(&mut self) {
        self.chars.clear();
        self.cursor = 0;
    }

    pub(crate) fn insert(&mut self, ch: char) {
        self.chars.insert(self.cursor, ch);
        self.cursor += 1;
    }

    pub(crate) fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    pub(crate) fn delete(&mut self) {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }

    pub(crate) fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub(crate) fn move_right(&mut self) {
        if self.cursor < self.chars.len() {
            self.cursor += 1;
        }
    }

    pub(crate) fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub(crate) fn move_end(&mut self) {
        self.cursor = self.chars.len();
    }

    pub(crate) fn delete_to_start(&mut self) {
        self.chars.drain(0..self.cursor);
        self.cursor = 0;
    }

    pub(crate) fn delete_to_end(&mut self) {
        self.chars.truncate(self.cursor);
    }

    pub(crate) fn delete_prev_word(&mut self) {
        while self.cursor > 0 && self.chars[self.cursor - 1].is_whitespace() {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
        while self.cursor > 0 && !self.chars[self.cursor - 1].is_whitespace() {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    /// Renders the buffer with Clack's inverse cursor block at the current position.
    pub(crate) fn render_with_cursor(&self, color: bool) -> String {
        let before: String = self.chars[..self.cursor].iter().collect();
        if self.cursor >= self.chars.len() {
            let block = paint(&[Style::Inverse, Style::Hidden], "_", color);
            format!("{before}{block}")
        } else {
            let cur = self.chars[self.cursor].to_string();
            let after: String = self.chars[self.cursor + 1..].iter().collect();
            format!("{before}{}{after}", paint_one(Style::Inverse, &cur, color))
        }
    }

    /// Renders a masked copy of the buffer with an inverse cursor block.
    pub(crate) fn render_masked_with_cursor(&self, mask: &str, color: bool) -> String {
        let before = mask.repeat(self.cursor);
        if self.cursor >= self.chars.len() {
            let block = paint(&[Style::Inverse, Style::Hidden], "_", color);
            format!("{before}{block}")
        } else {
            let after = mask.repeat(self.chars.len() - self.cursor - 1);
            format!("{before}{}{after}", paint_one(Style::Inverse, mask, color))
        }
    }

    pub(crate) fn masked(&self, mask: &str) -> String {
        mask.repeat(self.chars.len())
    }
}

/// Formats an empty placeholder the way `@clack/prompts` does: first character inverted, rest dim.
pub(crate) fn render_placeholder(placeholder: Option<&str>, color: bool) -> String {
    match placeholder {
        Some(p) if !p.is_empty() => {
            let mut chars = p.chars();
            let first = chars.next().map_or_else(String::new, |c| c.to_string());
            let rest: String = chars.collect();
            format!(
                "{}{}",
                paint_one(Style::Inverse, &first, color),
                paint_one(Style::Dim, &rest, color)
            )
        }
        _ => paint(&[Style::Inverse, Style::Hidden], "_", color),
    }
}

/// Formats each line of a potentially multi-line label individually.
pub(crate) fn format_multiline_label(label: &str, f: impl Fn(&str) -> String) -> String {
    if !label.contains('\n') {
        return f(label);
    }
    label.split('\n').map(f).collect::<Vec<_>>().join("\n")
}
