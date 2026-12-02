use std::io::{self, Write};

use crate::ansi::{Style, paint_one, use_color};
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::TerminalIo;

#[derive(Clone, Copy, Debug, Default)]
pub struct MessageOptions {
    pub with_guide: Option<bool>,
}

impl MessageOptions {
    pub fn new() -> Self {
        Self::default()
    }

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

pub fn intro(title: impl AsRef<str>) -> io::Result<()> {
    intro_with(title, MessageOptions::default())
}

pub fn intro_with(title: impl AsRef<str>, opts: MessageOptions) -> io::Result<()> {
    write_stdout(&format_intro(
        title.as_ref(),
        opts,
        &Symbols::detect(),
        use_color(),
    ))
}

pub fn intro_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    title: impl AsRef<str>,
    opts: MessageOptions,
) -> io::Result<()> {
    let rendered = format_intro(title.as_ref(), opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}

pub fn outro(message: impl AsRef<str>) -> io::Result<()> {
    outro_with(message, MessageOptions::default())
}

pub fn outro_with(message: impl AsRef<str>, opts: MessageOptions) -> io::Result<()> {
    write_stdout(&format_outro(
        message.as_ref(),
        opts,
        &Symbols::detect(),
        use_color(),
    ))
}

pub fn outro_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    message: impl AsRef<str>,
    opts: MessageOptions,
) -> io::Result<()> {
    let rendered = format_outro(message.as_ref(), opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}

pub fn cancel(message: impl AsRef<str>) -> io::Result<()> {
    cancel_with(Some(message.as_ref()), MessageOptions::default())
}

pub fn cancel_with(message: Option<&str>, opts: MessageOptions) -> io::Result<()> {
    write_stdout(&format_cancel(
        message,
        opts,
        &Symbols::detect(),
        use_color(),
    ))
}

pub fn cancel_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    message: Option<&str>,
    opts: MessageOptions,
) -> io::Result<()> {
    let rendered = format_cancel(message, opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}
