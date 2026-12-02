//! Single-line text prompt matching `text()` in `@clack/prompts`.

use crate::ansi::{Style, paint, paint_one};
use crate::error::{PromptError, PromptResult};
use crate::prompts::{TextBuffer, render_placeholder};
use crate::settings::settings;
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

/// Builder for a single-line interactive text prompt.
pub struct TextPrompt {
    message: String,
    placeholder: Option<String>,
    default_value: Option<String>,
    initial_value: Option<String>,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl TextPrompt {
    /// Creates a new [`TextPrompt`] with the given prompt `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            placeholder: None,
            default_value: None,
            initial_value: None,
            validate: None,
            with_guide: None,
        }
    }

    /// Sets a visual hint displayed while the input is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets the fallback value returned when the user submits empty input.
    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    /// Pre-populates the editable text input with `value`.
    pub fn initial_value(mut self, value: impl Into<String>) -> Self {
        self.initial_value = Some(value.into());
        self
    }

    /// Attaches a validation closure; returning `Err(msg)` displays `msg` and keeps the prompt open.
    pub fn validate(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical Clack guide bar is rendered.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live interactive terminal.
    pub fn interact(self) -> PromptResult<String> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`] (e.g., [`crate::TestIo`]).
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<String> {
        let mut buf = TextBuffer::new(self.initial_value.as_deref().unwrap_or(""));
        let mut state = State::Initial;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        loop {
            let value = if buf.is_empty() {
                self.default_value.clone().unwrap_or_default()
            } else {
                buf.as_string()
            };
            let frame = self.render(io, state, &buf, &value, &error_msg);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, &buf, &value, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    let frame = self.render(io, State::Cancel, &buf, &value, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Enter => {
                    let candidate = if buf.is_empty() {
                        self.default_value.clone().unwrap_or_default()
                    } else {
                        buf.as_string()
                    };
                    if let Some(validate) = &self.validate {
                        match validate(&candidate) {
                            Ok(()) => {
                                let frame = self.render(io, State::Submit, &buf, &candidate, "");
                                renderer.draw(io, &frame)?;
                                return Ok(candidate);
                            }
                            Err(err) => {
                                state = State::Error;
                                error_msg = err;
                            }
                        }
                    } else {
                        let frame = self.render(io, State::Submit, &buf, &candidate, "");
                        renderer.draw(io, &frame)?;
                        return Ok(candidate);
                    }
                }
                Key::Backspace => {
                    buf.backspace();
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Delete => {
                    buf.delete();
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Left => {
                    buf.move_left();
                    state = State::Active;
                }
                Key::Right => {
                    buf.move_right();
                    state = State::Active;
                }
                Key::Home | Key::CtrlA => {
                    buf.move_home();
                    state = State::Active;
                }
                Key::End | Key::CtrlE => {
                    buf.move_end();
                    state = State::Active;
                }
                Key::CtrlU => {
                    buf.delete_to_start();
                    state = State::Active;
                    error_msg.clear();
                }
                Key::CtrlK => {
                    buf.delete_to_end();
                    state = State::Active;
                    error_msg.clear();
                }
                Key::CtrlW => {
                    buf.delete_prev_word();
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Space => {
                    buf.insert(' ');
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Char(ch) if !ch.is_control() => {
                    buf.insert(ch);
                    state = State::Active;
                    error_msg.clear();
                }
                _ => {}
            }
        }
    }

    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        state: State,
        buf: &TextBuffer,
        value: &str,
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);
        let title_prefix = format!(
            "{}{}  ",
            if has_guide {
                format!("{gray_bar}\n")
            } else {
                String::new()
            },
            syms.state_symbol(state, color)
        );
        let title = format!("{title_prefix}{}\n", self.message);

        let user_input = if buf.is_empty() {
            render_placeholder(self.placeholder.as_deref(), color)
        } else {
            buf.render_with_cursor(color)
        };

        match state {
            State::Validating => {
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
                format!(
                    "{title}{prefix}{}\n{end}  {}\n",
                    paint_one(Style::Dim, &user_input, color),
                    paint_one(Style::Dim, "Validating...", color)
                )
            }
            State::Error => {
                let err_text = if error.is_empty() {
                    String::new()
                } else {
                    format!("  {}", paint_one(Style::Yellow, error, color))
                };
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar, color))
                } else {
                    String::new()
                };
                let end = if has_guide {
                    paint_one(Style::Yellow, syms.bar_end, color)
                } else {
                    String::new()
                };
                format!(
                    "{}\n{prefix}{user_input}\n{end}{err_text}\n",
                    title.trim_end()
                )
            }
            State::Submit => {
                let value_text = if value.is_empty() {
                    String::new()
                } else {
                    format!(
                        "{}{}",
                        if has_guide { "  " } else { "" },
                        paint_one(Style::Dim, value, color)
                    )
                };
                let prefix = if has_guide { gray_bar } else { String::new() };
                format!("{title}{prefix}{value_text}")
            }
            State::Cancel => {
                let value_text = if value.is_empty() {
                    String::new()
                } else {
                    format!(
                        "  {}",
                        paint(&[Style::Strikethrough, Style::Dim], value, color)
                    )
                };
                let prefix = if has_guide {
                    gray_bar.clone()
                } else {
                    String::new()
                };
                let tail = if !value.trim().is_empty() && has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{prefix}{value_text}{tail}")
            }
            State::Initial | State::Active => {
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
                format!("{title}{prefix}{user_input}\n{end}\n")
            }
        }
    }
}

/// Creates a single-line [`TextPrompt`], mirroring `text()` in `@clack/prompts`.
pub fn text(message: impl Into<String>) -> TextPrompt {
    TextPrompt::new(message)
}
