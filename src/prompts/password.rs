use crate::ansi::{Style, paint, paint_one};
use crate::error::{PromptError, PromptResult};
use crate::prompts::{TextBuffer, guide_end, guide_prefix, prompt_header};
use crate::settings::settings;
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

pub struct PasswordPrompt {
    message: String,
    mask: Option<String>,
    clear_on_error: bool,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl PasswordPrompt {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            mask: None,
            clear_on_error: false,
            validate: None,
            with_guide: None,
        }
    }

    pub fn mask(mut self, mask: impl Into<String>) -> Self {
        self.mask = Some(mask.into());
        self
    }

    pub fn clear_on_error(mut self, enabled: bool) -> Self {
        self.clear_on_error = enabled;
        self
    }

    pub fn validate(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    pub fn interact(self) -> PromptResult<String> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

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
                    renderer.draw(io, &self.render(io, State::Cancel, &buf, ""))?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    renderer.draw(io, &self.render(io, State::Cancel, &buf, ""))?;
                    return Err(PromptError::Cancelled);
                }
                Key::Enter => {
                    let value = buf.as_string();
                    if let Some(validate) = &self.validate
                        && let Err(err) = validate(&value)
                    {
                        state = State::Error;
                        error_msg = err;
                        continue;
                    }
                    renderer.draw(io, &self.render(io, State::Submit, &buf, ""))?;
                    return Ok(value);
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
        let title = prompt_header(io.columns(), has_guide, state, &self.message, &syms, color);
        let masked = buf.masked(mask);

        match state {
            State::Error => {
                let p = guide_prefix(has_guide, Style::Yellow, &syms, color);
                let e = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar_end, color))
                } else {
                    String::new()
                };
                format!(
                    "{}\n{p}{masked}\n{e}{}",
                    title.trim_end(),
                    paint_one(Style::Yellow, error, color)
                )
            }
            State::Submit => {
                let p = guide_prefix(has_guide, Style::Gray, &syms, color);
                let val = if masked.is_empty() {
                    String::new()
                } else {
                    paint_one(Style::Dim, &masked, color)
                };
                format!("{title}{p}{val}")
            }
            State::Cancel => {
                let p = guide_prefix(has_guide, Style::Gray, &syms, color);
                let val = if masked.is_empty() {
                    String::new()
                } else {
                    paint(&[Style::Strikethrough, Style::Dim], &masked, color)
                };
                let tail = if !masked.is_empty() && has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{p}{val}{tail}")
            }
            State::Initial | State::Active | State::Validating => {
                let p = guide_prefix(has_guide, Style::Cyan, &syms, color);
                let e = guide_end(has_guide, Style::Cyan, &syms, color);
                let input = buf.render_masked_with_cursor(mask, color);
                if e.is_empty() {
                    format!("{title}{p}{input}")
                } else {
                    format!("{title}{p}{input}\n{e}")
                }
            }
        }
    }
}

pub fn password(message: impl Into<String>) -> PasswordPrompt {
    PasswordPrompt::new(message)
}
