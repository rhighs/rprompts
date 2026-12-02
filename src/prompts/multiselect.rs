//! Multi-choice checkbox prompt matching `multiselect()` in `@clack/prompts`.

use crate::ansi::{Style, display_width, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::limit::{LimitOptionsParams, limit_options};
use crate::prompts::{OptionItem, format_multiline_label};
use crate::settings::{Action, is_action_key, settings};
use crate::symbols::{State, Symbols, format_instruction_footer};
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

/// Builder for a multi-choice checkbox prompt.
pub struct MultiSelectPrompt<T> {
    message: String,
    options: Vec<OptionItem<T>>,
    initial_values: Vec<T>,
    cursor_at: Option<T>,
    required: bool,
    max_items: Option<usize>,
    show_instructions: bool,
    with_guide: Option<bool>,
}

impl<T: Clone + PartialEq> MultiSelectPrompt<T> {
    /// Creates a new [`MultiSelectPrompt`] (`required = true` by default, matching `@clack/prompts`).
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            options: Vec::new(),
            initial_values: Vec::new(),
            cursor_at: None,
            required: true,
            max_items: None,
            show_instructions: true,
            with_guide: None,
        }
    }

    /// Appends options from an iterator of [`OptionItem<T>`].
    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.options.extend(options);
        self
    }

    /// Appends a single [`OptionItem<T>`].
    pub fn option(mut self, item: OptionItem<T>) -> Self {
        self.options.push(item);
        self
    }

    /// Marks the given values as initially selected.
    pub fn initial_values(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.initial_values.extend(values);
        self
    }

    /// Positions the initial cursor on the option matching `value`.
    pub fn cursor_at(mut self, value: T) -> Self {
        self.cursor_at = Some(value);
        self
    }

    /// Requires at least one option to be selected before submitting (default: `true`).
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Sets the maximum visible items in the sliding window.
    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    /// Shows or hides keyboard instructions beneath the option list (default: `true`).
    pub fn show_instructions(mut self, show: bool) -> Self {
        self.show_instructions = show;
        self
    }

    /// Overrides whether the vertical guide rail is rendered.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<Vec<T>> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<Vec<T>> {
        let mut selected: Vec<bool> = self
            .options
            .iter()
            .map(|o| self.initial_values.contains(&o.value))
            .collect();
        let mut cursor = self.initial_cursor();
        let mut state = State::Initial;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, state, cursor, &selected, &error_msg);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, cursor, &selected, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            if is_action_key(key, Action::Cancel) {
                let frame = self.render(io, State::Cancel, cursor, &selected, "");
                renderer.draw(io, &frame)?;
                return Err(PromptError::Cancelled);
            }
            if is_action_key(key, Action::Enter) {
                let picked: Vec<T> = self
                    .options
                    .iter()
                    .zip(&selected)
                    .filter(|&(_, &on)| on)
                    .map(|(opt, _)| opt.value.clone())
                    .collect();
                if self.required && picked.is_empty() {
                    state = State::Error;
                    error_msg = required_error_message(io.color());
                } else {
                    let frame = self.render(io, State::Submit, cursor, &selected, "");
                    renderer.draw(io, &frame)?;
                    return Ok(picked);
                }
            } else if is_action_key(key, Action::Space) {
                if let Some(opt) = self.options.get(cursor)
                    && !opt.disabled
                {
                    selected[cursor] = !selected[cursor];
                    state = State::Active;
                    error_msg.clear();
                }
            } else if matches!(key, Key::Char('a' | 'A')) {
                let all_enabled_selected = self
                    .options
                    .iter()
                    .zip(&selected)
                    .filter(|(opt, _)| !opt.disabled)
                    .all(|(_, &on)| on);
                for (opt, on) in self.options.iter().zip(&mut selected) {
                    if !opt.disabled {
                        *on = !all_enabled_selected;
                    }
                }
                state = State::Active;
                error_msg.clear();
            } else if is_action_key(key, Action::Up)
                || is_action_key(key, Action::Left)
                || matches!(key, Key::BackTab)
            {
                cursor = self.step_cursor(cursor, false);
                state = State::Active;
                error_msg.clear();
            } else if is_action_key(key, Action::Down)
                || is_action_key(key, Action::Right)
                || matches!(key, Key::Tab)
            {
                cursor = self.step_cursor(cursor, true);
                state = State::Active;
                error_msg.clear();
            }
        }
    }

    fn initial_cursor(&self) -> usize {
        if let Some(ref target) = self.cursor_at
            && let Some(idx) = self
                .options
                .iter()
                .position(|o| !o.disabled && &o.value == target)
        {
            return idx;
        }
        self.options.iter().position(|o| !o.disabled).unwrap_or(0)
    }

    fn step_cursor(&self, current: usize, forward: bool) -> usize {
        if self.options.is_empty() || self.options.iter().all(|o| o.disabled) {
            return current;
        }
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

    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        state: State,
        cursor: usize,
        selected: &[bool],
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let cols = io.columns();
        let rows = io.rows();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);

        let wrapped_message = wrap_text_with_prefix(
            cols,
            &self.message,
            &if has_guide {
                format!("{}  ", syms.state_bar(state, color))
            } else {
                String::new()
            },
            Some(&format!("{}  ", syms.state_symbol(state, color))),
            None,
            None,
        );
        let title = format!(
            "{}{wrapped_message}\n",
            if has_guide {
                format!("{gray_bar}\n")
            } else {
                String::new()
            }
        );

        let indexed: Vec<(usize, &OptionItem<T>)> = self.options.iter().enumerate().collect();
        let style_option = |(idx, option): &(usize, &OptionItem<T>), active: bool| {
            let is_sel = selected.get(*idx).copied().unwrap_or(false);
            let st = if option.disabled {
                if is_sel {
                    MultiOptState::DisabledSelected
                } else {
                    MultiOptState::Disabled
                }
            } else if active && is_sel {
                MultiOptState::ActiveSelected
            } else if is_sel {
                MultiOptState::Selected
            } else if active {
                MultiOptState::Active
            } else {
                MultiOptState::Inactive
            };
            format_multi_option(option, st, &syms, color)
        };

        match state {
            State::Submit => {
                let joined = self
                    .options
                    .iter()
                    .zip(selected)
                    .filter(|&(_, &on)| on)
                    .map(|(opt, _)| {
                        format_multi_option(opt, MultiOptState::Submitted, &syms, color)
                    })
                    .collect::<Vec<_>>()
                    .join(&paint_one(Style::Dim, ", ", color));
                let submit_text = if joined.is_empty() {
                    paint_one(Style::Dim, "none", color)
                } else {
                    joined
                };
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let wrapped = wrap_text_with_prefix(cols, &submit_text, &prefix, None, None, None);
                format!("{title}{wrapped}")
            }
            State::Cancel => {
                let joined = self
                    .options
                    .iter()
                    .zip(selected)
                    .filter(|&(_, &on)| on)
                    .map(|(opt, _)| {
                        format_multi_option(opt, MultiOptState::Cancelled, &syms, color)
                    })
                    .collect::<Vec<_>>()
                    .join(&paint_one(Style::Dim, ", ", color));
                if joined.trim().is_empty() {
                    return if has_guide {
                        format!("{title}{gray_bar}")
                    } else {
                        title
                    };
                }
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let wrapped = wrap_text_with_prefix(cols, &joined, &prefix, None, None, None);
                let tail = if has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{wrapped}{tail}")
            }
            State::Error => {
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar, color))
                } else {
                    String::new()
                };
                let footer = error
                    .split('\n')
                    .enumerate()
                    .map(|(i, ln)| {
                        if i == 0 {
                            let end = if has_guide {
                                format!("{}  ", paint_one(Style::Yellow, syms.bar_end, color))
                            } else {
                                String::new()
                            };
                            format!("{end}{}", paint_one(Style::Yellow, ln, color))
                        } else {
                            format!("   {ln}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let title_lines = title.split('\n').count();
                let footer_lines = footer.split('\n').count() + 1;
                let body = limit_options(LimitOptionsParams {
                    options: &indexed,
                    cursor,
                    max_items: self.max_items,
                    column_padding: display_width(&prefix),
                    row_padding: title_lines + footer_lines,
                    columns: cols,
                    rows,
                    color,
                    style: style_option,
                })
                .join(&format!("\n{prefix}"));
                format!("{title}{prefix}{body}\n{footer}\n")
            }
            State::Initial | State::Active | State::Validating => {
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Cyan, syms.bar, color))
                } else {
                    String::new()
                };
                let title_lines = title.split('\n').count();
                let instructions = multiselect_instructions(color);
                let footer_lines = if self.show_instructions {
                    format_instruction_footer(&instructions, has_guide, cols, &syms, color)
                } else if has_guide {
                    vec![paint_one(Style::Cyan, syms.bar_end, color)]
                } else {
                    Vec::new()
                };
                let footer_text = footer_lines.join("\n");
                let footer_count = footer_lines.len() + 1;
                let body = limit_options(LimitOptionsParams {
                    options: &indexed,
                    cursor,
                    max_items: self.max_items,
                    column_padding: display_width(&prefix),
                    row_padding: title_lines + footer_count,
                    columns: cols,
                    rows,
                    color,
                    style: style_option,
                })
                .join(&format!("\n{prefix}"));
                format!("{title}{prefix}{body}\n{footer_text}\n")
            }
        }
    }
}

pub(crate) fn multiselect_instructions(color: bool) -> Vec<String> {
    vec![
        format!("{} to navigate", paint_one(Style::Dim, "↑/↓", color)),
        format!("{} select", paint_one(Style::Dim, "Space:", color)),
        format!("{} confirm", paint_one(Style::Dim, "Enter:", color)),
    ]
}

pub(crate) fn required_error_message(color: bool) -> String {
    let space_badge = paint(
        &[Style::Gray, Style::BgWhite, Style::Inverse],
        " space ",
        color,
    );
    let enter_badge = paint(
        &[Style::Gray, Style::BgWhite, Style::Inverse],
        " enter ",
        color,
    );
    let hint = paint_one(
        Style::Dim,
        &format!("Press {space_badge} to select, {enter_badge} to submit"),
        color,
    );
    format!("Please select at least one option.\n{hint}")
}

#[derive(Clone, Copy)]
enum MultiOptState {
    Inactive,
    Active,
    Selected,
    ActiveSelected,
    Submitted,
    Cancelled,
    Disabled,
    DisabledSelected,
}

fn format_multi_option<T>(
    option: &OptionItem<T>,
    state: MultiOptState,
    syms: &Symbols,
    color: bool,
) -> String {
    let hint = option
        .hint
        .as_deref()
        .map(|h| format!(" {}", paint_one(Style::Dim, &format!("({h})"), color)))
        .unwrap_or_default();

    match state {
        MultiOptState::Disabled | MultiOptState::DisabledSelected => {
            let checkbox = if matches!(state, MultiOptState::Disabled) {
                syms.checkbox_inactive
            } else {
                syms.checkbox_selected
            };
            format!(
                "{} {}{hint}",
                paint_one(Style::Gray, checkbox, color),
                format_multiline_label(&option.label, |t| {
                    paint(&[Style::Strikethrough, Style::Gray], t, color)
                })
            )
        }
        MultiOptState::Active => format!(
            "{} {}{hint}",
            paint_one(Style::Cyan, syms.checkbox_active, color),
            option.label
        ),
        MultiOptState::Selected => format!(
            "{} {}{hint}",
            paint_one(Style::Green, syms.checkbox_selected, color),
            format_multiline_label(&option.label, |t| paint_one(Style::Dim, t, color))
        ),
        MultiOptState::Cancelled => format_multiline_label(&option.label, |t| {
            paint(&[Style::Strikethrough, Style::Dim], t, color)
        }),
        MultiOptState::ActiveSelected => format!(
            "{} {}{hint}",
            paint_one(Style::Green, syms.checkbox_selected, color),
            option.label
        ),
        MultiOptState::Submitted => {
            format_multiline_label(&option.label, |t| paint_one(Style::Dim, t, color))
        }
        MultiOptState::Inactive => format!(
            "{} {}",
            paint_one(Style::Dim, syms.checkbox_inactive, color),
            format_multiline_label(&option.label, |t| paint_one(Style::Dim, t, color))
        ),
    }
}

/// Creates a [`MultiSelectPrompt<T>`], mirroring `multiselect()` in `@clack/prompts`.
pub fn multiselect<T: Clone + PartialEq>(message: impl Into<String>) -> MultiSelectPrompt<T> {
    MultiSelectPrompt::new(message)
}
