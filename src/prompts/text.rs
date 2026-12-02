use crate::ansi::{Style, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::prompts::{TextBuffer, guide_end, guide_prefix, prompt_header, render_placeholder};
use crate::settings::settings;
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

pub struct TextPrompt {
    message: String,
    placeholder: Option<String>,
    default_value: Option<String>,
    initial_value: Option<String>,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl TextPrompt {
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

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    pub fn initial_value(mut self, value: impl Into<String>) -> Self {
        self.initial_value = Some(value.into());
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
            renderer.draw(io, &self.render(io, state, &buf, &value, &error_msg))?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    renderer.draw(io, &self.render(io, State::Cancel, &buf, &value, ""))?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    renderer.draw(io, &self.render(io, State::Cancel, &buf, &value, ""))?;
                    return Err(PromptError::Cancelled);
                }
                Key::Enter => {
                    if let Some(validate) = &self.validate
                        && let Err(err) = validate(&value)
                    {
                        state = State::Error;
                        error_msg = err;
                        continue;
                    }
                    renderer.draw(io, &self.render(io, State::Submit, &buf, &value, ""))?;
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
        let cols = io.columns();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);
        let title = prompt_header(cols, has_guide, state, &self.message, &syms, color);
        let user_input = if buf.is_empty() {
            render_placeholder(self.placeholder.as_deref(), color)
        } else {
            buf.render_with_cursor(color)
        };

        match state {
            State::Validating => {
                let p = guide_prefix(has_guide, Style::Cyan, &syms, color);
                let e = guide_end(has_guide, Style::Cyan, &syms, color);
                let sep = if e.is_empty() { "" } else { "  " };
                format!(
                    "{title}{p}{}\n{e}{sep}{}",
                    paint_one(Style::Dim, &user_input, color),
                    paint_one(Style::Dim, "Validating...", color)
                )
            }
            State::Error => {
                let p = guide_prefix(has_guide, Style::Yellow, &syms, color);
                let e = guide_end(has_guide, Style::Yellow, &syms, color);
                let err = if error.is_empty() {
                    String::new()
                } else {
                    let sep = if e.is_empty() { "" } else { "  " };
                    format!("{sep}{}", paint_one(Style::Yellow, error, color))
                };
                format!("{}\n{p}{user_input}\n{e}{err}", title.trim_end())
            }
            State::Submit => {
                if value.is_empty() {
                    let bar = if has_guide { gray_bar } else { String::new() };
                    return format!("{title}{bar}");
                }
                let p = guide_prefix(has_guide, Style::Gray, &syms, color);
                let dim = |s: &str| paint_one(Style::Dim, s, color);
                let wrapped = wrap_text_with_prefix(cols, value, &p, None, None, Some(&dim));
                format!("{title}{wrapped}")
            }
            State::Cancel => {
                if value.is_empty() {
                    let bar = if has_guide { gray_bar } else { String::new() };
                    return format!("{title}{bar}");
                }
                let p = guide_prefix(has_guide, Style::Gray, &syms, color);
                let strike = |s: &str| paint(&[Style::Strikethrough, Style::Dim], s, color);
                let wrapped = wrap_text_with_prefix(cols, value, &p, None, None, Some(&strike));
                let tail = if !value.trim().is_empty() && has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{wrapped}{tail}")
            }
            State::Initial | State::Active => {
                let p = guide_prefix(has_guide, Style::Cyan, &syms, color);
                let e = guide_end(has_guide, Style::Cyan, &syms, color);
                if e.is_empty() {
                    format!("{title}{p}{user_input}")
                } else {
                    format!("{title}{p}{user_input}\n{e}")
                }
            }
        }
    }
}

pub fn text(message: impl Into<String>) -> TextPrompt {
    TextPrompt::new(message)
}
