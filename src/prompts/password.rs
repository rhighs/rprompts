//! Masked password prompt matching `password()` in `@clack/prompts`.

use crate::ansi::{Style, paint, paint_one};
use crate::error::{PromptError, PromptResult};
use crate::prompts::TextBuffer;
use crate::settings::settings;
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

/// Builder for a masked password prompt.
pub struct PasswordPrompt {
    message: String,
    mask: Option<String>,
    clear_on_error: bool,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl PasswordPrompt {
    /// Creates a new [`PasswordPrompt`].
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            mask: None,
            clear_on_error: false,
            validate: None,
            with_guide: None,
        }
    }

    /// Sets a custom masking character or string (defaults to `▪` / `•`).
    pub fn mask(mut self, mask: impl Into<String>) -> Self {
        self.mask = Some(mask.into());
        self
    }

    /// Clears the entered password whenever validation fails (default: `false`).
    pub fn clear_on_error(mut self, enabled: bool) -> Self {
        self.clear_on_error = enabled;
        self
    }

    /// Attaches a validation closure.
    pub fn validate(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical guide rail is shown.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<String> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<String> {
        let mut buf = TextBuffer::default();
        let mut state = State::Initial;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, state, &buf, &error_msg);
            if state == State::Error && self.clear_on_error {
                buf.clear();
            }
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, &buf, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    let frame = self.render(io, State::Cancel, &buf, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Enter => {
                    let value = buf.as_string();
                    if let Some(validate) = &self.validate {
                        match validate(&value) {
                            Ok(()) => {
                                let frame = self.render(io, State::Submit, &buf, "");
                                renderer.draw(io, &frame)?;
                                return Ok(value);
                            }
                            Err(err) => {
                                state = State::Error;
                                error_msg = err;
                            }
                        }
                    } else {
                        let frame = self.render(io, State::Submit, &buf, "");
                        renderer.draw(io, &frame)?;
                        return Ok(value);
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
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let mask = self.mask.as_deref().unwrap_or(syms.password_mask);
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
        let masked = buf.masked(mask);

        match state {
            State::Error => {
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar, color))
                } else {
                    String::new()
                };
                let end = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar_end, color))
                } else {
                    String::new()
                };
                format!(
                    "{}\n{prefix}{masked}\n{end}{}\n",
                    title.trim_end(),
                    paint_one(Style::Yellow, error, color)
                )
            }
            State::Submit => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let masked_text = if masked.is_empty() {
                    String::new()
                } else {
                    paint_one(Style::Dim, &masked, color)
                };
                format!("{title}{prefix}{masked_text}")
            }
            State::Cancel => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let masked_text = if masked.is_empty() {
                    String::new()
                } else {
                    paint(&[Style::Strikethrough, Style::Dim], &masked, color)
                };
                let tail = if !masked.is_empty() && has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{prefix}{masked_text}{tail}")
            }
            State::Initial | State::Active | State::Validating => {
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
                let user_input = buf.render_masked_with_cursor(mask, color);
                format!("{title}{prefix}{user_input}\n{end}\n")
            }
        }
    }
}

/// Creates a [`PasswordPrompt`], mirroring `password()` in `@clack/prompts`.
pub fn password(message: impl Into<String>) -> PasswordPrompt {
    PasswordPrompt::new(message)
}
