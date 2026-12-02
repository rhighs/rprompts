use crate::ansi::{Style, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::prompts::step_index;
use crate::settings::{Action, is_action_key, settings};
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectKeyOption<T> {
    pub key: String,

    pub value: T,

    pub label: String,

    pub hint: Option<String>,

    pub disabled: bool,
}

impl<T> SelectKeyOption<T> {
    pub fn new(key: impl Into<String>, value: T, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value,
            label: label.into(),
            hint: None,
            disabled: false,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

pub struct SelectKeyPrompt<T> {
    message: String,
    options: Vec<SelectKeyOption<T>>,
    initial_value: Option<T>,
    case_sensitive: bool,
    with_guide: Option<bool>,
}

impl<T: Clone + PartialEq> SelectKeyPrompt<T> {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            options: Vec::new(),
            initial_value: None,
            case_sensitive: false,
            with_guide: None,
        }
    }

    pub fn options(mut self, options: impl IntoIterator<Item = SelectKeyOption<T>>) -> Self {
        self.options.extend(options);
        self
    }

    pub fn option(mut self, opt: SelectKeyOption<T>) -> Self {
        self.options.push(opt);
        self
    }

    pub fn initial_value(mut self, value: T) -> Self {
        self.initial_value = Some(value);
        self
    }

    pub fn case_sensitive(mut self, case_sensitive: bool) -> Self {
        self.case_sensitive = case_sensitive;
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
                "select_key prompt requires at least one enabled option",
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

            if matches!(key, Key::CtrlC | Key::CtrlD | Key::Escape) {
                let frame = self.render(io, State::Cancel, cursor);
                renderer.draw(io, &frame)?;
                return Err(PromptError::Cancelled);
            }

            if let Key::Char(ch) = key {
                let pressed = ch.to_string();
                let found = self.options.iter().position(|opt| {
                    if opt.disabled {
                        return false;
                    }
                    if self.case_sensitive {
                        opt.key == pressed
                    } else {
                        opt.key.eq_ignore_ascii_case(&pressed)
                    }
                });
                if let Some(idx) = found {
                    cursor = idx;
                    let frame = self.render(io, State::Submit, cursor);
                    renderer.draw(io, &frame)?;
                    return Ok(self.options[cursor].value.clone());
                }
            }

            if is_action_key(key, Action::Enter) {
                if !self.options[cursor].disabled {
                    let frame = self.render(io, State::Submit, cursor);
                    renderer.draw(io, &frame)?;
                    return Ok(self.options[cursor].value.clone());
                }
            } else if matches!(key, Key::Up | Key::Left | Key::BackTab) {
                cursor = self.step_cursor(cursor, false);
                state = State::Active;
            } else if matches!(key, Key::Down | Key::Right | Key::Tab) {
                cursor = self.step_cursor(cursor, true);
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
        let gray_bar = paint_one(Style::Gray, syms.bar, color);
        let title = format!(
            "{}{}  {}\n",
            if has_guide {
                format!("{gray_bar}\n")
            } else {
                String::new()
            },
            syms.state_symbol(state, color),
            self.message
        );

        match state {
            State::Submit => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let label = format_key_option(&self.options[cursor], KeyOptState::Selected, color);
                let wrapped = wrap_text_with_prefix(cols, &label, &prefix, None, None, None);
                format!("{title}{wrapped}")
            }
            State::Cancel => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let label = format_key_option(&self.options[cursor], KeyOptState::Cancelled, color);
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
                let end = if has_guide {
                    paint_one(Style::Cyan, syms.bar_end, color)
                } else {
                    String::new()
                };
                let body = self
                    .options
                    .iter()
                    .enumerate()
                    .map(|(i, option)| {
                        let st = if option.disabled {
                            KeyOptState::Disabled
                        } else if i == cursor {
                            KeyOptState::Active
                        } else {
                            KeyOptState::Inactive
                        };
                        let text = format_key_option(option, st, color);
                        wrap_text_with_prefix(cols, &text, &prefix, None, None, None)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("{title}{body}\n{end}\n")
            }
        }
    }
}

#[derive(Clone, Copy)]
enum KeyOptState {
    Inactive,
    Active,
    Selected,
    Cancelled,
    Disabled,
}

fn format_key_option<T>(option: &SelectKeyOption<T>, state: KeyOptState, color: bool) -> String {
    let badge = format!(" {} ", option.key);
    let hint = option
        .hint
        .as_deref()
        .map(|h| format!(" {}", paint_one(Style::Dim, &format!("({h})"), color)))
        .unwrap_or_default();

    match state {
        KeyOptState::Disabled => format!(
            "{} {}{hint}",
            paint_one(Style::Dim, &badge, color),
            paint_one(Style::Gray, &option.label, color)
        ),
        KeyOptState::Selected => paint_one(Style::Dim, &option.label, color),
        KeyOptState::Cancelled => paint(&[Style::Strikethrough, Style::Dim], &option.label, color),
        KeyOptState::Active => format!(
            "{} {}{hint}",
            paint(&[Style::BgCyan, Style::Black], &badge, color),
            option.label
        ),
        KeyOptState::Inactive => format!(
            "{} {}{hint}",
            paint(
                &[Style::Gray, Style::BgWhite, Style::Inverse],
                &badge,
                color
            ),
            option.label
        ),
    }
}

pub fn select_key<T: Clone + PartialEq>(message: impl Into<String>) -> SelectKeyPrompt<T> {
    SelectKeyPrompt::new(message)
}
