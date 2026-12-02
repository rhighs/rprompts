//! Boolean confirmation prompt matching `confirm()` in `@clack/prompts`.

use crate::ansi::{Style, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::settings::{Action, is_action_key, settings};
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

/// Builder for a Yes/No confirmation prompt.
pub struct ConfirmPrompt {
    message: String,
    active: String,
    inactive: String,
    initial_value: bool,
    vertical: bool,
    with_guide: Option<bool>,
}

impl ConfirmPrompt {
    /// Creates a new [`ConfirmPrompt`] (defaults: `active = "Yes"`, `inactive = "No"`, `initial_value = true`).
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            active: "Yes".to_owned(),
            inactive: "No".to_owned(),
            initial_value: true,
            vertical: false,
            with_guide: None,
        }
    }

    /// Sets the label for the `true` choice (default: `"Yes"`).
    pub fn active(mut self, label: impl Into<String>) -> Self {
        self.active = label.into();
        self
    }

    /// Sets the label for the `false` choice (default: `"No"`).
    pub fn inactive(mut self, label: impl Into<String>) -> Self {
        self.inactive = label.into();
        self
    }

    /// Sets the initial selected boolean value (default: `true`).
    pub fn initial_value(mut self, value: bool) -> Self {
        self.initial_value = value;
        self
    }

    /// Renders choices stacked vertically instead of inline (default: `false`).
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    /// Overrides whether the vertical guide rail is rendered.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<bool> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<bool> {
        let mut value = self.initial_value;
        let mut state = State::Initial;
        let mut renderer = FrameRenderer::new();

        let active_shortcut = self.active.chars().next().map(|c| c.to_ascii_lowercase());
        let inactive_shortcut = self.inactive.chars().next().map(|c| c.to_ascii_lowercase());

        loop {
            let frame = self.render(io, state, value);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, value);
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            if is_action_key(key, Action::Cancel) {
                let frame = self.render(io, State::Cancel, value);
                renderer.draw(io, &frame)?;
                return Err(PromptError::Cancelled);
            }
            if is_action_key(key, Action::Enter) {
                let frame = self.render(io, State::Submit, value);
                renderer.draw(io, &frame)?;
                return Ok(value);
            }
            if is_action_key(key, Action::Left)
                || is_action_key(key, Action::Right)
                || is_action_key(key, Action::Up)
                || is_action_key(key, Action::Down)
                || is_action_key(key, Action::Space)
                || matches!(key, Key::Tab | Key::BackTab)
            {
                value = !value;
                state = State::Active;
                continue;
            }
            if let Key::Char(ch) = key {
                let lower = ch.to_ascii_lowercase();
                if lower == 'y' || active_shortcut == Some(lower) {
                    value = true;
                    state = State::Active;
                } else if lower == 'n' || inactive_shortcut == Some(lower) {
                    value = false;
                    state = State::Active;
                }
            }
        }
    }

    fn render<IO: TerminalIo + ?Sized>(&self, io: &IO, state: State, value: bool) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let cols = io.columns();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);

        let title_prefix = format!("{}  ", syms.state_symbol(state, color));
        let title_prefix_bar = if has_guide {
            format!("{gray_bar}  ")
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
        let chosen = if value { &self.active } else { &self.inactive };

        match state {
            State::Submit => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                format!("{title}{prefix}{}", paint_one(Style::Dim, chosen, color))
            }
            State::Cancel => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let tail = if has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!(
                    "{title}{prefix}{}{tail}",
                    paint(&[Style::Strikethrough, Style::Dim], chosen, color)
                )
            }
            State::Initial | State::Active | State::Error | State::Validating => {
                let cyan_bar = paint_one(Style::Cyan, syms.bar, color);
                let prefix = if has_guide {
                    format!("{cyan_bar}  ")
                } else {
                    String::new()
                };
                let end = if has_guide {
                    paint_one(Style::Cyan, syms.bar_end, color)
                } else {
                    String::new()
                };

                let yes_str = if value {
                    format!(
                        "{} {}",
                        paint_one(Style::Green, syms.radio_active, color),
                        self.active
                    )
                } else {
                    format!(
                        "{} {}",
                        paint_one(Style::Dim, syms.radio_inactive, color),
                        paint_one(Style::Dim, &self.active, color)
                    )
                };
                let no_str = if value {
                    format!(
                        "{} {}",
                        paint_one(Style::Dim, syms.radio_inactive, color),
                        paint_one(Style::Dim, &self.inactive, color)
                    )
                } else {
                    format!(
                        "{} {}",
                        paint_one(Style::Green, syms.radio_active, color),
                        self.inactive
                    )
                };
                let sep = if self.vertical {
                    if has_guide {
                        format!("\n{cyan_bar}  ")
                    } else {
                        "\n".to_owned()
                    }
                } else {
                    format!(" {} ", paint_one(Style::Dim, "/", color))
                };
                format!("{title}{prefix}{yes_str}{sep}{no_str}\n{end}\n")
            }
        }
    }
}

/// Creates a [`ConfirmPrompt`], mirroring `confirm()` in `@clack/prompts`.
pub fn confirm(message: impl Into<String>) -> ConfirmPrompt {
    ConfirmPrompt::new(message)
}
