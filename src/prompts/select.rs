use crate::ansi::{
    Style, display_width, paint, paint_one, visual_line_count, wrap_text_with_prefix,
};
use crate::error::{PromptError, PromptResult};
use crate::limit::{LimitOptionsParams, limit_options};
use crate::prompts::{OptionItem, format_multiline_label, step_index};
use crate::settings::{Action, is_action_key, settings};
use crate::symbols::{State, Symbols, format_instruction_footer};
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

pub struct SelectPrompt<T> {
    message: String,
    options: Vec<OptionItem<T>>,
    initial_value: Option<T>,
    max_items: Option<usize>,
    show_instructions: bool,
    with_guide: Option<bool>,
}

impl<T: Clone + PartialEq> SelectPrompt<T> {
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

    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.options.extend(options);
        self
    }

    pub fn option(mut self, item: OptionItem<T>) -> Self {
        self.options.push(item);
        self
    }

    pub fn initial_value(mut self, value: T) -> Self {
        self.initial_value = Some(value);
        self
    }

    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    pub fn show_instructions(mut self, show: bool) -> Self {
        self.show_instructions = show;
        self
    }

    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    pub fn interact(self) -> PromptResult<T> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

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
        step_index(self.options.len(), current, forward, |i| {
            !self.options[i].disabled
        })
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
                let title_lines = visual_line_count(title.trim_end_matches('\n'), cols);
                let instructions = vec![
                    format!("{} navigate", paint_one(Style::Dim, "up/down:", color)),
                    format!("{} confirm", paint_one(Style::Dim, "enter:", color)),
                ];
                let footer_lines = if self.show_instructions {
                    format_instruction_footer(&instructions, has_guide, cols, &syms, color)
                } else if has_guide {
                    vec![paint_one(Style::Cyan, syms.bar_end, color)]
                } else {
                    Vec::new()
                };
                let footer_text = footer_lines.join("\n");
                let footer_line_count = footer_lines.len();

                let limited = limit_options(LimitOptionsParams {
                    options: &self.options,
                    cursor,
                    max_items: self.max_items,
                    column_padding: display_width(&prefix),
                    row_padding: title_lines + footer_line_count + 1,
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
                if footer_text.is_empty() {
                    format!("{title}{prefix}{body}")
                } else {
                    format!("{title}{prefix}{body}\n{footer_text}")
                }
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

pub fn select<T: Clone + PartialEq>(message: impl Into<String>) -> SelectPrompt<T> {
    SelectPrompt::new(message)
}
