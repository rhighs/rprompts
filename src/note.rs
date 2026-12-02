//! Callout note box integrated with the Clack guide rail, matching `note()` in `@clack/prompts`.

use std::io::{self, Write};

use crate::ansi::{Style, display_width, paint_one, use_color, wrap_ansi};
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::{TerminalIo, get_columns};

/// Custom line formatter type for [`NoteOptions`].
pub type NoteFormatter = Box<dyn Fn(&str) -> String>;

/// Options for [`note_with`] and [`note_to`].
#[derive(Default)]
pub struct NoteOptions {
    /// Override whether the leading guide bar and left T-connector are rendered.
    pub with_guide: Option<bool>,
    /// Optional line formatter applied to each wrapped content line.
    pub format: Option<NoteFormatter>,
}

impl NoteOptions {
    /// Creates default [`NoteOptions`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets whether the vertical guide rail is connected to this note.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Sets a formatter applied to every line of the note body.
    pub fn format(mut self, f: impl Fn(&str) -> String + 'static) -> Self {
        self.format = Some(Box::new(f));
        self
    }
}

fn wrap_with_format(message: &str, width: usize, format: &dyn Fn(&str) -> String) -> String {
    let wrapped = wrap_ansi(message, width);
    let lines: Vec<&str> = wrapped.split('\n').collect();
    let max_normal = lines.iter().map(|ln| display_width(ln)).max().unwrap_or(0);
    let max_formatted = lines
        .iter()
        .map(|ln| display_width(&format(ln)))
        .max()
        .unwrap_or(0);
    let adjusted = width
        .saturating_sub(max_formatted.saturating_sub(max_normal))
        .max(1);
    wrap_ansi(message, adjusted)
}

pub(crate) fn render_note(
    message: &str,
    title: &str,
    opts: &NoteOptions,
    columns: usize,
    symbols: &Symbols,
    color: bool,
) -> String {
    let has_guide = opts.with_guide.unwrap_or_else(|| settings().with_guide);
    let default_fmt = |line: &str| line.to_owned();
    let fmt: &dyn Fn(&str) -> String = opts.format.as_deref().unwrap_or(&default_fmt);

    let wrap_width = columns.saturating_sub(6).max(1);
    let wrapped = wrap_with_format(message, wrap_width, fmt);
    let mut lines: Vec<String> = Vec::new();
    lines.push(String::new());
    for line in wrapped.split('\n') {
        lines.push(fmt(line));
    }
    lines.push(String::new());

    let title_len = display_width(title);
    let max_line = lines.iter().map(|ln| display_width(ln)).max().unwrap_or(0);
    let len = max_line.max(title_len) + 2;

    let bar = paint_one(Style::Gray, symbols.bar, color);
    let body = lines
        .iter()
        .map(|ln| {
            let pad = len.saturating_sub(display_width(ln));
            format!("{bar}  {ln}{}{bar}", " ".repeat(pad))
        })
        .collect::<Vec<_>>()
        .join("\n");

    let leading_border = if has_guide {
        format!("{bar}\n")
    } else {
        String::new()
    };
    let bottom_left = if has_guide {
        symbols.connect_left
    } else {
        symbols.corner_bottom_left
    };

    let top_dashes = len.saturating_sub(title_len + 1).max(1);
    let top_right = paint_one(
        Style::Gray,
        &format!(
            "{}{}",
            symbols.bar_h.repeat(top_dashes),
            symbols.corner_top_right
        ),
        color,
    );
    let bottom_border = paint_one(
        Style::Gray,
        &format!(
            "{bottom_left}{}{}",
            symbols.bar_h.repeat(len + 2),
            symbols.corner_bottom_right
        ),
        color,
    );
    let submit_sym = paint_one(Style::Green, symbols.step_submit, color);
    let styled_title = paint_one(Style::Reset, title, color);

    format!("{leading_border}{submit_sym}  {styled_title} {top_right}\n{body}\n{bottom_border}\n")
}

/// Renders a Clack note callout box to stdout.
pub fn note(message: impl AsRef<str>, title: impl AsRef<str>) -> io::Result<()> {
    note_with(message, title, &NoteOptions::default())
}

/// Renders a Clack note callout box to stdout with custom [`NoteOptions`].
pub fn note_with(
    message: impl AsRef<str>,
    title: impl AsRef<str>,
    opts: &NoteOptions,
) -> io::Result<()> {
    let rendered = render_note(
        message.as_ref(),
        title.as_ref(),
        opts,
        get_columns(),
        &Symbols::detect(),
        use_color(),
    );
    let mut out = io::stdout();
    out.write_all(rendered.as_bytes())?;
    out.flush()
}

/// Renders a Clack note callout box to a custom [`TerminalIo`].
pub fn note_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    message: impl AsRef<str>,
    title: impl AsRef<str>,
    opts: &NoteOptions,
) -> io::Result<()> {
    let rendered = render_note(
        message.as_ref(),
        title.as_ref(),
        opts,
        io.columns(),
        &io.symbols(),
        io.color(),
    );
    io.write_str(&rendered)?;
    io.flush()
}
