//! Top-level lifecycle messages: [`intro`], [`outro`], and [`cancel`].

use std::io::{self, Write};

use crate::ansi::{Style, paint_one, use_color};
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::TerminalIo;

/// Configuration options shared by [`intro_with`], [`outro_with`], and [`cancel_with`].
#[derive(Clone, Copy, Debug, Default)]
pub struct MessageOptions {
    /// Override whether the Clack vertical guide bar is rendered.
    pub with_guide: Option<bool>,
}

impl MessageOptions {
    /// Creates default [`MessageOptions`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets whether the vertical guide bar is shown.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }
}

fn format_intro(title: &str, opts: MessageOptions, symbols: &Symbols, color: bool) -> String {
    let has_guide = opts.with_guide.unwrap_or_else(|| settings().with_guide);
    let prefix = if has_guide {
        format!("{}  ", paint_one(Style::Gray, symbols.bar_start, color))
    } else {
        String::new()
    };
    format!("{prefix}{title}\n")
}

fn format_outro(message: &str, opts: MessageOptions, symbols: &Symbols, color: bool) -> String {
    let has_guide = opts.with_guide.unwrap_or_else(|| settings().with_guide);
    let prefix = if has_guide {
        format!(
            "{}\n{}  ",
            paint_one(Style::Gray, symbols.bar, color),
            paint_one(Style::Gray, symbols.bar_end, color)
        )
    } else {
        String::new()
    };
    format!("{prefix}{message}\n\n")
}

fn format_cancel(
    message: Option<&str>,
    opts: MessageOptions,
    symbols: &Symbols,
    color: bool,
) -> String {
    let global = settings();
    let has_guide = opts.with_guide.unwrap_or(global.with_guide);
    let text = message.unwrap_or(global.messages.cancel.as_str());
    let prefix = if has_guide {
        format!("{}  ", paint_one(Style::Gray, symbols.bar_end, color))
    } else {
        String::new()
    };
    format!("{prefix}{}\n\n", paint_one(Style::Red, text, color))
}

fn write_stdout(s: &str) -> io::Result<()> {
    let mut out = io::stdout();
    out.write_all(s.as_bytes())?;
    out.flush()
}

/// Prints the opening Clack banner (`┌  {title}`).
pub fn intro(title: impl AsRef<str>) -> io::Result<()> {
    intro_with(title, MessageOptions::default())
}

/// Prints the opening Clack banner with custom [`MessageOptions`].
pub fn intro_with(title: impl AsRef<str>, opts: MessageOptions) -> io::Result<()> {
    let rendered = format_intro(title.as_ref(), opts, &Symbols::detect(), use_color());
    write_stdout(&rendered)
}

/// Writes the opening Clack banner to a custom [`TerminalIo`].
pub fn intro_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    title: impl AsRef<str>,
    opts: MessageOptions,
) -> io::Result<()> {
    let rendered = format_intro(title.as_ref(), opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}

/// Prints the closing Clack banner (`│\n└  {message}\n`).
pub fn outro(message: impl AsRef<str>) -> io::Result<()> {
    outro_with(message, MessageOptions::default())
}

/// Prints the closing Clack banner with custom [`MessageOptions`].
pub fn outro_with(message: impl AsRef<str>, opts: MessageOptions) -> io::Result<()> {
    let rendered = format_outro(message.as_ref(), opts, &Symbols::detect(), use_color());
    write_stdout(&rendered)
}

/// Writes the closing Clack banner to a custom [`TerminalIo`].
pub fn outro_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    message: impl AsRef<str>,
    opts: MessageOptions,
) -> io::Result<()> {
    let rendered = format_outro(message.as_ref(), opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}

/// Prints a cancellation footer (`└  {message}` in red).
///
/// Pass an empty `Option` via [`cancel_with`] to fall back to `settings().messages.cancel`.
pub fn cancel(message: impl AsRef<str>) -> io::Result<()> {
    cancel_with(Some(message.as_ref()), MessageOptions::default())
}

/// Prints a cancellation footer using custom message and [`MessageOptions`].
pub fn cancel_with(message: Option<&str>, opts: MessageOptions) -> io::Result<()> {
    let rendered = format_cancel(message, opts, &Symbols::detect(), use_color());
    write_stdout(&rendered)
}

/// Writes a cancellation footer to a custom [`TerminalIo`].
pub fn cancel_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    message: Option<&str>,
    opts: MessageOptions,
) -> io::Result<()> {
    let rendered = format_cancel(message, opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}
