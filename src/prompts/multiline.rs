//! Multi-line text prompt matching `multiline()` in `@clack/prompts`.

use crate::ansi::{Style, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::prompts::render_placeholder;
use crate::settings::settings;
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Input,
    Submit,
}

#[derive(Clone, Debug)]
struct MultiLineBuffer {
    lines: Vec<Vec<char>>,
    row: usize,
    col: usize,
}

impl MultiLineBuffer {
    fn new(initial: &str) -> Self {
        let lines: Vec<Vec<char>> = if initial.is_empty() {
            vec![Vec::new()]
        } else {
            initial.split('\n').map(|l| l.chars().collect()).collect()
        };
        let row = lines.len().saturating_sub(1);
        let col = lines.get(row).map_or(0, Vec::len);
        Self { lines, row, col }
    }

    fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].is_empty()
    }

    fn as_string(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn insert_char(&mut self, ch: char) {
        self.lines[self.row].insert(self.col, ch);
        self.col += 1;
    }

    fn insert_newline(&mut self) {
        let tail = self.lines[self.row].split_off(self.col);
        self.row += 1;
        self.col = 0;
        self.lines.insert(self.row, tail);
    }

    fn backspace(&mut self) {
        if self.col > 0 {
            self.col -= 1;
            self.lines[self.row].remove(self.col);
        } else if self.row > 0 {
            let current = self.lines.remove(self.row);
            self.row -= 1;
            self.col = self.lines[self.row].len();
            self.lines[self.row].extend(current);
        }
    }

    fn delete(&mut self) {
        if self.col < self.lines[self.row].len() {
            self.lines[self.row].remove(self.col);
        } else if self.row + 1 < self.lines.len() {
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].extend(next);
        }
    }

    fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.lines[self.row].len();
        }
    }

    fn move_right(&mut self) {
        if self.col < self.lines[self.row].len() {
            self.col += 1;
        } else if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        }
    }

    fn move_up(&mut self) {
        if self.row > 0 {
            self.row -= 1;
            self.col = self.col.min(self.lines[self.row].len());
        }
    }

    fn move_down(&mut self) {
        if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = self.col.min(self.lines[self.row].len());
        }
    }

    fn move_home(&mut self) {
        self.col = 0;
    }

    fn move_end(&mut self) {
        self.col = self.lines[self.row].len();
    }

    fn render_with_cursor(&self, show_cursor: bool, color: bool) -> String {
        let mut out = Vec::with_capacity(self.lines.len());
        for (r, line) in self.lines.iter().enumerate() {
            if show_cursor && r == self.row {
                let before: String = line[..self.col].iter().collect();
                if self.col >= line.len() {
                    let block = paint(&[Style::Inverse, Style::Hidden], "_", color);
                    out.push(format!("{before}{block}"));
                } else {
                    let cur = line[self.col].to_string();
                    let after: String = line[self.col + 1..].iter().collect();
                    out.push(format!(
                        "{before}{}{after}",
                        paint_one(Style::Inverse, &cur, color)
                    ));
                }
            } else {
                out.push(line.iter().collect());
            }
        }
        out.join("\n")
    }
}

/// Builder for a multi-line interactive text prompt.
///
/// By default (`show_submit = false`), pressing `Enter` twice submits the input.
/// When `show_submit = true`, pressing `Tab` focuses `[ submit ]` and `Enter` submits.
pub struct MultiLinePrompt {
    message: String,
    placeholder: Option<String>,
    default_value: Option<String>,
    initial_value: Option<String>,
    show_submit: bool,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl MultiLinePrompt {
    /// Creates a new [`MultiLinePrompt`].
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            placeholder: None,
            default_value: None,
            initial_value: None,
            show_submit: false,
            validate: None,
            with_guide: None,
        }
    }

    /// Sets a visual hint shown while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets the fallback value returned when submitting empty input.
    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    /// Pre-populates the multi-line editor with `value`.
    pub fn initial_value(mut self, value: impl Into<String>) -> Self {
        self.initial_value = Some(value.into());
        self
    }

    /// Shows a `[ submit ]` button focusable with `Tab` instead of double-Enter submission.
    pub fn show_submit(mut self, enabled: bool) -> Self {
        self.show_submit = enabled;
        self
    }

    /// Attaches a validation closure.
    pub fn validate(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical guide rail is rendered.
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
        let mut buf = MultiLineBuffer::new(self.initial_value.as_deref().unwrap_or(""));
        let mut state = State::Initial;
        let mut focus = Focus::Input;
        let mut error_msg = String::new();
        let mut last_was_enter = false;
        let mut renderer = FrameRenderer::new();

        loop {
            let value = if buf.is_empty() {
                self.default_value.clone().unwrap_or_default()
            } else {
                buf.as_string()
            };
            let frame = self.render(io, state, focus, &buf, &value, &error_msg);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, focus, &buf, &value, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    let frame = self.render(io, State::Cancel, focus, &buf, &value, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Tab | Key::BackTab if self.show_submit => {
                    focus = match focus {
                        Focus::Input => Focus::Submit,
                        Focus::Submit => Focus::Input,
                    };
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::Enter => {
                    if self.show_submit {
                        if focus == Focus::Submit {
                            if let Some(res) = self.try_submit(
                                io,
                                &mut renderer,
                                &buf,
                                focus,
                                &mut state,
                                &mut error_msg,
                            )? {
                                return Ok(res);
                            }
                        } else {
                            buf.insert_newline();
                            state = State::Active;
                            error_msg.clear();
                        }
                    } else if last_was_enter || buf.is_empty() {
                        // Trim the extra trailing blank line created by the first Enter in a double-Enter.
                        if last_was_enter && buf.lines.len() > 1 && buf.lines[buf.row].is_empty() {
                            buf.backspace();
                        }
                        last_was_enter = false;
                        if let Some(res) = self.try_submit(
                            io,
                            &mut renderer,
                            &buf,
                            focus,
                            &mut state,
                            &mut error_msg,
                        )? {
                            return Ok(res);
                        }
                    } else {
                        buf.insert_newline();
                        last_was_enter = true;
                        state = State::Active;
                        error_msg.clear();
                    }
                }
                Key::Space if self.show_submit && focus == Focus::Submit => {
                    if let Some(res) =
                        self.try_submit(io, &mut renderer, &buf, focus, &mut state, &mut error_msg)?
                    {
                        return Ok(res);
                    }
                }
                Key::Newline => {
                    focus = Focus::Input;
                    buf.insert_newline();
                    last_was_enter = false;
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Backspace => {
                    focus = Focus::Input;
                    buf.backspace();
                    last_was_enter = false;
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Delete => {
                    focus = Focus::Input;
                    buf.delete();
                    last_was_enter = false;
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Up => {
                    focus = Focus::Input;
                    buf.move_up();
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::Down => {
                    focus = Focus::Input;
                    buf.move_down();
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::Left => {
                    focus = Focus::Input;
                    buf.move_left();
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::Right => {
                    focus = Focus::Input;
                    buf.move_right();
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::Home | Key::CtrlA => {
                    focus = Focus::Input;
                    buf.move_home();
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::End | Key::CtrlE => {
                    focus = Focus::Input;
                    buf.move_end();
                    last_was_enter = false;
                    state = State::Active;
                }
                Key::Space => {
                    focus = Focus::Input;
                    buf.insert_char(' ');
                    last_was_enter = false;
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Char(ch) if !ch.is_control() => {
                    focus = Focus::Input;
                    buf.insert_char(ch);
                    last_was_enter = false;
                    state = State::Active;
                    error_msg.clear();
                }
                _ => {}
            }
        }
    }

    fn try_submit<IO: TerminalIo + ?Sized>(
        &self,
        io: &mut IO,
        renderer: &mut FrameRenderer,
        buf: &MultiLineBuffer,
        focus: Focus,
        state: &mut State,
        error_msg: &mut String,
    ) -> PromptResult<Option<String>> {
        let candidate = if buf.is_empty() {
            self.default_value.clone().unwrap_or_default()
        } else {
            buf.as_string()
        };
        if let Some(validate) = &self.validate
            && let Err(err) = validate(&candidate)
        {
            *state = State::Error;
            *error_msg = err;
            return Ok(None);
        }
        let frame = self.render(io, State::Submit, focus, buf, &candidate, "");
        renderer.draw(io, &frame)?;
        Ok(Some(candidate))
    }

    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        state: State,
        focus: Focus,
        buf: &MultiLineBuffer,
        value: &str,
        error: &str,
    ) -> String {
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

        let user_input = if buf.is_empty() {
            render_placeholder(self.placeholder.as_deref(), color)
        } else {
            buf.render_with_cursor(focus == Focus::Input, color)
        };

        let submit_button = if self.show_submit {
            let btn_style = if focus == Focus::Submit {
                Style::Cyan
            } else {
                Style::Dim
            };
            format!("\n  {}", paint_one(btn_style, "[ submit ]", color))
        } else {
            String::new()
        };

        match state {
            State::Error => {
                let prefix = format!("{}  ", paint_one(Style::Yellow, syms.bar, color));
                let lines = if has_guide {
                    wrap_text_with_prefix(cols, &user_input, &prefix, None, None, None)
                } else {
                    user_input
                };
                let end = paint_one(Style::Yellow, syms.bar_end, color);
                format!(
                    "{title}{lines}\n{end}  {}{submit_button}\n",
                    paint_one(Style::Yellow, error, color)
                )
            }
            State::Submit => {
                let prefix = format!("{gray_bar}  ");
                let dim = |s: &str| paint_one(Style::Dim, s, color);
                let lines = if has_guide {
                    wrap_text_with_prefix(cols, value, &prefix, None, None, Some(&dim))
                } else if value.is_empty() {
                    String::new()
                } else {
                    dim(value)
                };
                format!("{title}{lines}")
            }
            State::Cancel => {
                let prefix = format!("{gray_bar}  ");
                let strike = |s: &str| paint(&[Style::Strikethrough, Style::Dim], s, color);
                let lines = if has_guide {
                    wrap_text_with_prefix(cols, value, &prefix, None, None, Some(&strike))
                } else if value.is_empty() {
                    String::new()
                } else {
                    strike(value)
                };
                format!("{title}{lines}")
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
                let lines = if has_guide {
                    wrap_text_with_prefix(cols, &user_input, &prefix, None, None, None)
                } else {
                    user_input
                };
                format!("{title}{lines}\n{end}{submit_button}\n")
            }
        }
    }
}

/// Creates a [`MultiLinePrompt`], mirroring `multiline()` in `@clack/prompts`.
pub fn multiline(message: impl Into<String>) -> MultiLinePrompt {
    MultiLinePrompt::new(message)
}
