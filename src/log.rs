//! Structured logging along the Clack guide rail (`log::message`, `info`, `success`, `step`, `warn`, `warning`, `error`).

use std::io::{self, Write};

use crate::ansi::{Style, paint_one, use_color};
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::TerminalIo;

/// Configuration options for [`message_with`] and other `log::*_with` helpers.
#[derive(Clone, Debug)]
pub struct LogOptions {
    /// Leading symbol for the first line (defaults to gray `│`).
    pub symbol: Option<String>,
    /// Continuation symbol for spacing and subsequent lines (defaults to gray `│`).
    pub secondary_symbol: Option<String>,
    /// Number of blank guide rows printed before the message (default: `1`).
    pub spacing: usize,
    /// Override whether the vertical guide rail is printed.
    pub with_guide: Option<bool>,
}

impl Default for LogOptions {
    fn default() -> Self {
        Self {
            symbol: None,
            secondary_symbol: None,
            spacing: 1,
            with_guide: None,
        }
    }
}

impl LogOptions {
    /// Creates default [`LogOptions`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a custom leading symbol.
    pub fn symbol(mut self, sym: impl Into<String>) -> Self {
        self.symbol = Some(sym.into());
        self
    }

    /// Sets a custom continuation symbol.
    pub fn secondary_symbol(mut self, sym: impl Into<String>) -> Self {
        self.secondary_symbol = Some(sym.into());
        self
    }

    /// Sets the number of blank guide lines before the message.
    pub fn spacing(mut self, spacing: usize) -> Self {
        self.spacing = spacing;
        self
    }

    /// Enables or disables the vertical guide rail.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }
}

pub(crate) fn format_log_lines(
    lines: &[String],
    opts: &LogOptions,
    symbols: &Symbols,
    color: bool,
) -> String {
    let has_guide = opts.with_guide.unwrap_or_else(|| settings().with_guide);
    let default_bar = paint_one(Style::Gray, symbols.bar, color);
    let sym = opts.symbol.as_deref().unwrap_or(&default_bar);
    let sec = opts.secondary_symbol.as_deref().unwrap_or(&default_bar);

    let spacing_str = if has_guide { sec } else { "" };
    let prefix = if has_guide {
        format!("{sym}  ")
    } else {
        String::new()
    };
    let secondary_prefix = if has_guide {
        format!("{sec}  ")
    } else {
        String::new()
    };

    let mut parts: Vec<String> = Vec::with_capacity(opts.spacing + lines.len());
    for _ in 0..opts.spacing {
        parts.push(spacing_str.to_owned());
    }

    if let Some((first, rest)) = lines.split_first() {
        if first.is_empty() {
            parts.push(if has_guide {
                sym.to_owned()
            } else {
                String::new()
            });
        } else {
            parts.push(format!("{prefix}{first}"));
        }
        for line in rest {
            if line.is_empty() {
                parts.push(if has_guide {
                    sec.to_owned()
                } else {
                    String::new()
                });
            } else {
                parts.push(format!("{secondary_prefix}{line}"));
            }
        }
    }

    let mut rendered = parts.join("\n");
    rendered.push('\n');
    rendered
}

fn write_stdout(s: &str) -> io::Result<()> {
    let mut out = io::stdout();
    out.write_all(s.as_bytes())?;
    out.flush()
}

/// Writes a plain message aligned with the guide rail.
pub fn message(text: impl AsRef<str>) -> io::Result<()> {
    message_with(text, &LogOptions::default())
}

/// Writes a plain message using custom [`LogOptions`].
pub fn message_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let lines: Vec<String> = text.as_ref().split('\n').map(ToOwned::to_owned).collect();
    let rendered = format_log_lines(&lines, opts, &Symbols::detect(), use_color());
    write_stdout(&rendered)
}

/// Writes a sequence of pre-split lines to a custom [`TerminalIo`].
pub fn message_lines_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    lines: &[String],
    opts: &LogOptions,
) -> io::Result<()> {
    let rendered = format_log_lines(lines, opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}

/// Writes a plain message to a custom [`TerminalIo`].
pub fn message_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let lines: Vec<String> = text.as_ref().split('\n').map(ToOwned::to_owned).collect();
    message_lines_to(io, &lines, opts)
}

/// Logs an informational message (`●` in blue).
pub fn info(text: impl AsRef<str>) -> io::Result<()> {
    info_with(text, &LogOptions::default())
}

/// Logs an informational message with custom [`LogOptions`].
pub fn info_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(Style::Blue, Symbols::detect().info, use_color()));
    message_with(text, &o)
}

/// Logs an informational message to a custom [`TerminalIo`].
pub fn info_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(Style::Blue, io.symbols().info, io.color()));
    message_to(io, text, &o)
}

/// Logs a success message (`◆` in green).
pub fn success(text: impl AsRef<str>) -> io::Result<()> {
    success_with(text, &LogOptions::default())
}

/// Logs a success message with custom [`LogOptions`].
pub fn success_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(
        Style::Green,
        Symbols::detect().success,
        use_color(),
    ));
    message_with(text, &o)
}

/// Logs a success message to a custom [`TerminalIo`].
pub fn success_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(Style::Green, io.symbols().success, io.color()));
    message_to(io, text, &o)
}

/// Logs a completed step message (`◇` in green).
pub fn step(text: impl AsRef<str>) -> io::Result<()> {
    step_with(text, &LogOptions::default())
}

/// Logs a completed step message with custom [`LogOptions`].
pub fn step_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(
        Style::Green,
        Symbols::detect().step_submit,
        use_color(),
    ));
    message_with(text, &o)
}

/// Logs a completed step message to a custom [`TerminalIo`].
pub fn step_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(
        Style::Green,
        io.symbols().step_submit,
        io.color(),
    ));
    message_to(io, text, &o)
}

/// Logs a warning message (`▲` in yellow).
pub fn warn(text: impl AsRef<str>) -> io::Result<()> {
    warn_with(text, &LogOptions::default())
}

/// Logs a warning message with custom [`LogOptions`].
pub fn warn_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(
        Style::Yellow,
        Symbols::detect().warn,
        use_color(),
    ));
    message_with(text, &o)
}

/// Logs a warning message to a custom [`TerminalIo`].
pub fn warn_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(Style::Yellow, io.symbols().warn, io.color()));
    message_to(io, text, &o)
}

/// Alias for [`warn`], matching `log.warning()` in `@clack/prompts`.
pub fn warning(text: impl AsRef<str>) -> io::Result<()> {
    warn(text)
}

/// Alias for [`warn_with`].
pub fn warning_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    warn_with(text, opts)
}

/// Logs an error message (`■` in red).
pub fn error(text: impl AsRef<str>) -> io::Result<()> {
    error_with(text, &LogOptions::default())
}

/// Logs an error message with custom [`LogOptions`].
pub fn error_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(Style::Red, Symbols::detect().error, use_color()));
    message_with(text, &o)
}

/// Logs an error message to a custom [`TerminalIo`].
pub fn error_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let mut o = opts.clone();
    o.symbol = Some(paint_one(Style::Red, io.symbols().error, io.color()));
    message_to(io, text, &o)
}
