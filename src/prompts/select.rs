//! Single-choice radio selection prompt matching `select()` in `@clack/prompts`.

use crate::ansi::{Style, display_width, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::limit::{LimitOptionsParams, limit_options};
use crate::prompts::{OptionItem, format_multiline_label};
use crate::settings::{Action, is_action_key, settings};
use crate::symbols::{State, Symbols, format_instruction_footer};
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

/// Builder for a single-choice interactive selection prompt.
pub struct SelectPrompt<T> {
    message: String,
    options: Vec<OptionItem<T>>,
    initial_value: Option<T>,
    max_items: Option<usize>,
    show_instructions: bool,
    with_guide: Option<bool>,
}

impl<T: Clone + PartialEq> SelectPrompt<T> {
    /// Creates a new [`SelectPrompt`] with the given `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            options: Vec::new(),
            initial_value: None,
            max_items: None,
            show_instructions: true,
            with_guide: None,
        }
    }

    /// Replaces or appends options from an iterator of [`OptionItem<T>`].
    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.options.extend(options);
        self
    }

    /// Appends a single [`OptionItem<T>`].
    pub fn option(mut self, item: OptionItem<T>) -> Self {
        self.options.push(item);
        self
    }

    /// Sets the initially focused option by value.
    pub fn initial_value(mut self, value: T) -> Self {
        self.initial_value = Some(value);
        self
    }

    /// Sets the maximum visible items in the sliding window (clamped to `>= 5`).
    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    /// Shows or hides keyboard instructions beneath the option list (default: `true`).
    pub fn show_instructions(mut self, show: bool) -> Self {
        self.show_instructions = show;
        self
    }

    /// Overrides whether the vertical Clack guide bar is rendered.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live interactive terminal.
    pub fn interact(self) -> PromptResult<T> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<T> {
        if self.options.is_empty() || self.options.iter().all(|o| o.disabled) {
            return Err(PromptError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "select prompt requires at least one enabled option",
            )));
        }

        let mut cursor = self.initial_cursor();
        let mut state = State::Initial;
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, state, cursor);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, cursor);
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            if is_action_key(key, Action::Cancel) {
                let frame = self.render(io, State::Cancel, cursor);
                renderer.draw(io, &frame)?;
                return Err(PromptError::Cancelled);
            }
            if is_action_key(key, Action::Enter) {
                if !self.options[cursor].disabled {
                    let frame = self.render(io, State::Submit, cursor);
                    renderer.draw(io, &frame)?;
                    return Ok(self.options[cursor].value.clone());
                }
            } else if is_action_key(key, Action::Up) || is_action_key(key, Action::Left) {
                cursor = self.step_cursor(cursor, false);
                state = State::Active;
            } else if is_action_key(key, Action::Down)
                || is_action_key(key, Action::Right)
                || matches!(key, Key::Tab)
            {
                cursor = self.step_cursor(cursor, true);
                state = State::Active;
            } else if matches!(key, Key::BackTab) {
                cursor = self.step_cursor(cursor, false);
                state = State::Active;
            } else if matches!(key, Key::Home) {
                if let Some(idx) = self.options.iter().position(|o| !o.disabled) {
                    cursor = idx;
                    state = State::Active;
                }
            } else if matches!(key, Key::End)
                && let Some(idx) = self.options.iter().rposition(|o| !o.disabled)
            {
                cursor = idx;
                state = State::Active;
            }
        }
    }

    fn initial_cursor(&self) -> usize {
        if let Some(ref initial) = self.initial_value
            && let Some(idx) = self
                .options
                .iter()
                .position(|o| !o.disabled && &o.value == initial)
        {
            return idx;
        }
        self.options.iter().position(|o| !o.disabled).unwrap_or(0)
    }

    fn step_cursor(&self, current: usize, forward: bool) -> usize {
        let len = self.options.len();
        let mut idx = current;
        for _ in 0..len {
            idx = if forward {
                (idx + 1) % len
            } else if idx == 0 {
                len - 1
            } else {
                idx - 1
            };
            if !self.options[idx].disabled {
                return idx;
            }
        }
        current
    }

    fn render<IO: TerminalIo + ?Sized>(&self, io: &IO, state: State, cursor: usize) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let cols = io.columns();
        let rows = io.rows();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);

        let title_prefix = format!("{}  ", syms.state_symbol(state, color));
        let title_prefix_bar = if has_guide {
            format!("{}  ", syms.state_bar(state, color))
        } else {
            String::new()
        };
        let message_lines = wrap_text_with_prefix(
            cols,
            &self.message,
            &title_prefix_bar,
            Some(&title_prefix),
            None,
            None,
        );
        let title = format!(
            "{}{message_lines}\n",
            if has_guide {
                format!("{gray_bar}\n")
            } else {
                String::new()
            }
        );

        match state {
            State::Submit => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let label = format_option(&self.options[cursor], OptState::Selected, &syms, color);
                let wrapped = wrap_text_with_prefix(cols, &label, &prefix, None, None, None);
                format!("{title}{wrapped}")
            }
            State::Cancel => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let label = format_option(&self.options[cursor], OptState::Cancelled, &syms, color);
                let wrapped = wrap_text_with_prefix(cols, &label, &prefix, None, None, None);
                let tail = if has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{wrapped}{tail}")
            }
            State::Initial | State::Active | State::Error | State::Validating => {
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Cyan, syms.bar, color))
                } else {
                    String::new()
                };
                let title_lines = title.split('\n').count();
                let instructions = vec![
                    format!("{} to navigate", paint_one(Style::Dim, "↑/↓", color)),
                    format!("{} confirm", paint_one(Style::Dim, "Enter:", color)),
                ];
                let footer_lines = if self.show_instructions {
                    format_instruction_footer(&instructions, has_guide, cols, &syms, color)
                } else if has_guide {
                    vec![paint_one(Style::Cyan, syms.bar_end, color)]
                } else {
                    Vec::new()
                };
                let footer_text = footer_lines.join("\n");
                let footer_line_count = footer_lines.len() + 1;

                let limited = limit_options(LimitOptionsParams {
                    options: &self.options,
                    cursor,
                    max_items: self.max_items,
                    column_padding: display_width(&prefix),
                    row_padding: title_lines + footer_line_count,
                    columns: cols,
                    rows,
                    color,
                    style: |item, active| {
                        let st = if item.disabled {
                            OptState::Disabled
                        } else if active {
                            OptState::Active
                        } else {
                            OptState::Inactive
                        };
                        format_option(item, st, &syms, color)
                    },
                });
                let body = limited.join(&format!("\n{prefix}"));
                format!("{title}{prefix}{body}\n{footer_text}\n")
            }
        }
    }
}

#[derive(Clone, Copy)]
enum OptState {
    Inactive,
    Active,
    Selected,
    Cancelled,
    Disabled,
}

fn format_option<T>(
    option: &OptionItem<T>,
    state: OptState,
    syms: &Symbols,
    color: bool,
) -> String {
    match state {
        OptState::Disabled => {
            let hint = option
                .hint
                .as_deref()
                .map(|h| format!(" {}", paint_one(Style::Dim, &format!("({h})"), color)))
                .unwrap_or_default();
            format!(
                "{} {}{hint}",
                paint_one(Style::Gray, syms.radio_inactive, color),
                format_multiline_label(&option.label, |t| paint_one(Style::Gray, t, color))
            )
        }
        OptState::Selected => {
            format_multiline_label(&option.label, |t| paint_one(Style::Dim, t, color))
        }
        OptState::Active => {
            let hint = option
                .hint
                .as_deref()
                .map(|h| format!(" {}", paint_one(Style::Dim, &format!("({h})"), color)))
                .unwrap_or_default();
            format!(
                "{} {}{hint}",
                paint_one(Style::Green, syms.radio_active, color),
                option.label
            )
        }
        OptState::Cancelled => format_multiline_label(&option.label, |t| {
            paint(&[Style::Strikethrough, Style::Dim], t, color)
        }),
        OptState::Inactive => format!(
            "{} {}",
            paint_one(Style::Dim, syms.radio_inactive, color),
            format_multiline_label(&option.label, |t| paint_one(Style::Dim, t, color))
        ),
    }
}

/// Creates a [`SelectPrompt<T>`], mirroring `select()` in `@clack/prompts`.
pub fn select<T: Clone + PartialEq>(message: impl Into<String>) -> SelectPrompt<T> {
    SelectPrompt::new(message)
}
