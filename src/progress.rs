//! Determinate progress bar built on [`Spinner`], matching `progress()` in `@clack/prompts`.

use std::io::Write;
use std::time::Duration;

use crate::ansi::{Style, paint_one, use_color};
use crate::spinner::{Spinner, SpinnerIndicator};
use crate::symbols::{State, is_unicode_supported};

/// Visual bar character style for [`Progress`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressStyle {
    /// Thin horizontal rule (`─` / `-`).
    Light,
    /// Heavy horizontal bar (`━` / `=`, default).
    #[default]
    Heavy,
    /// Solid block bar (`█` / `#`).
    Block,
}

impl ProgressStyle {
    const fn glyph(self, unicode: bool) -> &'static str {
        match (self, unicode) {
            (Self::Light, true) => "─",
            (Self::Light, false) => "-",
            (Self::Heavy, true) => "━",
            (Self::Heavy, false) => "=",
            (Self::Block, true) => "█",
            (Self::Block, false) => "#",
        }
    }
}

/// Determinate progress bar layered on Clack's [`Spinner`].
pub struct Progress {
    spinner: Spinner,
    style: ProgressStyle,
    max: u64,
    size: usize,
    value: u64,
    previous_message: String,
    color: bool,
    unicode: bool,
}

impl Default for Progress {
    fn default() -> Self {
        Self::new()
    }
}

impl Progress {
    /// Creates a new [`Progress`] bar (`Heavy` style, `max = 100`, `size = 40`).
    pub fn new() -> Self {
        Self {
            spinner: Spinner::new(),
            style: ProgressStyle::Heavy,
            max: 100,
            size: 40,
            value: 0,
            previous_message: String::new(),
            color: use_color(),
            unicode: is_unicode_supported(),
        }
    }

    /// Creates a [`Progress`] writing to a custom `Write + Send` sink (useful for tests).
    pub fn with_output<W: Write + Send + 'static>(
        writer: W,
        columns: usize,
        color: bool,
        unicode: bool,
        tty: bool,
    ) -> Self {
        Self {
            spinner: Spinner::with_output(writer, columns, color, unicode, tty),
            style: ProgressStyle::Heavy,
            max: 100,
            size: 40,
            value: 0,
            previous_message: String::new(),
            color,
            unicode,
        }
    }

    /// Sets the bar drawing style (`Light`, `Heavy`, or `Block`).
    pub fn style(mut self, style: ProgressStyle) -> Self {
        self.style = style;
        self
    }

    /// Sets the maximum progress value (clamped to `>= 1`).
    pub fn max(mut self, max: u64) -> Self {
        self.max = max.max(1);
        self
    }

    /// Sets the rendered bar width in columns (clamped to `>= 1`).
    pub fn size(mut self, size: usize) -> Self {
        self.size = size.max(1);
        self
    }

    /// Sets the spinner indicator (`Dots` or `Timer`).
    pub fn indicator(mut self, indicator: SpinnerIndicator) -> Self {
        self.spinner = self.spinner.indicator(indicator);
        self
    }

    /// Overrides the spinner frame delay.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.spinner = self.spinner.delay(delay);
        self
    }

    /// Overrides whether the vertical guide rail is printed.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.spinner = self.spinner.with_guide(enabled);
        self
    }

    /// Overrides accessible mode.
    pub fn accessible(mut self, enabled: bool) -> Self {
        self.spinner = self.spinner.accessible(enabled);
        self
    }

    /// Formats the progress bar string for a given [`State`] and message.
    pub fn draw_progress(&self, state: State, msg: &str) -> String {
        let ratio = (self.value.min(self.max) as f64) / (self.max as f64);
        let active = (ratio * (self.size as f64)).floor() as usize;
        let remaining = self.size.saturating_sub(active);
        let ch = self.style.glyph(self.unicode);

        let bar_style = match state {
            State::Error | State::Cancel => Style::Red,
            State::Submit => Style::Green,
            State::Initial | State::Active | State::Validating => Style::Magenta,
        };
        let active_part = paint_one(bar_style, &ch.repeat(active), self.color);
        let inactive_part = paint_one(Style::Dim, &ch.repeat(remaining), self.color);
        format!("{active_part}{inactive_part} {msg}")
    }

    /// Starts the progress bar with an initial `msg`.
    pub fn start(&mut self, msg: impl AsRef<str>) {
        self.value = 0;
        msg.as_ref().clone_into(&mut self.previous_message);
        let line = self.draw_progress(State::Initial, &self.previous_message);
        self.spinner.start(line);
    }

    /// Advances the bar by `step` units, optionally updating the status message.
    pub fn advance(&mut self, step: u64, msg: Option<&str>) {
        self.value = self.value.saturating_add(step).min(self.max);
        if let Some(m) = msg {
            m.clone_into(&mut self.previous_message);
        }
        let line = self.draw_progress(State::Active, &self.previous_message);
        self.spinner.message(line);
    }

    /// Updates the status message without advancing progress.
    pub fn message(&mut self, msg: impl AsRef<str>) {
        self.advance(0, Some(msg.as_ref()));
    }

    /// Stops the progress bar in a successful state.
    pub fn stop(&mut self, msg: impl AsRef<str>) {
        self.spinner.stop(msg);
    }

    /// Stops the progress bar in a canceled state.
    pub fn cancel(&mut self, msg: impl AsRef<str>) {
        self.spinner.cancel(msg);
    }

    /// Stops the progress bar in an error state.
    pub fn error(&mut self, msg: impl AsRef<str>) {
        self.spinner.error(msg);
    }

    /// Clears the progress bar silently.
    pub fn clear(&mut self) {
        self.spinner.clear();
    }

    /// Returns `true` if the progress bar was canceled.
    pub fn is_cancelled(&self) -> bool {
        self.spinner.is_cancelled()
    }
}

/// Creates a new [`Progress`] bar, mirroring `progress()` in `@clack/prompts`.
pub fn progress() -> Progress {
    Progress::new()
}
