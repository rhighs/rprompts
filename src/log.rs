use std::io::{self, Write};

use crate::ansi::{Style, paint_one, use_color};
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::TerminalIo;

#[derive(Clone, Debug)]
pub struct LogOptions {
    pub symbol: Option<String>,
    pub secondary_symbol: Option<String>,
    pub spacing: usize,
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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn symbol(mut self, sym: impl Into<String>) -> Self {
        self.symbol = Some(sym.into());
        self
    }

    pub fn secondary_symbol(mut self, sym: impl Into<String>) -> Self {
        self.secondary_symbol = Some(sym.into());
        self
    }

    pub fn spacing(mut self, spacing: usize) -> Self {
        self.spacing = spacing;
        self
    }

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

    let mut parts = Vec::with_capacity(opts.spacing + lines.len());
    for _ in 0..opts.spacing {
        parts.push(spacing_str.to_owned());
    }

    if let Some((first, rest)) = lines.split_first() {
        parts.push(if first.is_empty() {
            if has_guide {
                sym.to_owned()
            } else {
                String::new()
            }
        } else {
            format!("{prefix}{first}")
        });
        for line in rest {
            parts.push(if line.is_empty() {
                if has_guide {
                    sec.to_owned()
                } else {
                    String::new()
                }
            } else {
                format!("{secondary_prefix}{line}")
            });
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

pub fn message(text: impl AsRef<str>) -> io::Result<()> {
    message_with(text, &LogOptions::default())
}

pub fn message_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    let lines: Vec<String> = text.as_ref().split('\n').map(ToOwned::to_owned).collect();
    write_stdout(&format_log_lines(
        &lines,
        opts,
        &Symbols::detect(),
        use_color(),
    ))
}

pub fn message_lines_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    lines: &[String],
    opts: &LogOptions,
) -> io::Result<()> {
    let rendered = format_log_lines(lines, opts, &io.symbols(), io.color());
    io.write_str(&rendered)?;
    io.flush()
}

pub fn message_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    text: impl AsRef<str>,
    opts: &LogOptions,
) -> io::Result<()> {
    let lines: Vec<String> = text.as_ref().split('\n').map(ToOwned::to_owned).collect();
    message_lines_to(io, &lines, opts)
}

macro_rules! styled_log {
    ($name:ident, $with_name:ident, $to_name:ident, $style:expr, $field:ident) => {
        pub fn $name(text: impl AsRef<str>) -> io::Result<()> {
            $with_name(text, &LogOptions::default())
        }

        pub fn $with_name(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
            let mut o = opts.clone();
            o.symbol = Some(paint_one($style, Symbols::detect().$field, use_color()));
            message_with(text, &o)
        }

        pub fn $to_name<IO: TerminalIo + ?Sized>(
            io: &mut IO,
            text: impl AsRef<str>,
            opts: &LogOptions,
        ) -> io::Result<()> {
            let mut o = opts.clone();
            o.symbol = Some(paint_one($style, io.symbols().$field, io.color()));
            message_to(io, text, &o)
        }
    };
}

styled_log!(info, info_with, info_to, Style::Blue, info);
styled_log!(success, success_with, success_to, Style::Green, success);
styled_log!(step, step_with, step_to, Style::Green, step_submit);
styled_log!(warn, warn_with, warn_to, Style::Yellow, warn);
styled_log!(error, error_with, error_to, Style::Red, error);

pub fn warning(text: impl AsRef<str>) -> io::Result<()> {
    warn(text)
}

pub fn warning_with(text: impl AsRef<str>, opts: &LogOptions) -> io::Result<()> {
    warn_with(text, opts)
}
