//! Streaming chunk logger matching `stream` in `@clack/prompts`.

use std::io::{self, Write};

use crate::ansi::{Style, display_width, paint_one, use_color};
use crate::log::LogOptions;
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::{TerminalIo, get_columns};

fn stream_into<W, I, S>(
    mut write_fn: W,
    chunks: I,
    opts: &LogOptions,
    columns: usize,
    symbols: &Symbols,
    color: bool,
) -> io::Result<()>
where
    W: FnMut(&str) -> io::Result<()>,
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let has_guide = opts.with_guide.unwrap_or_else(|| settings().with_guide);
    let default_bar = paint_one(Style::Gray, symbols.bar, color);
    let sym = opts.symbol.as_deref().unwrap_or(&default_bar);
    let sec = opts.secondary_symbol.as_deref().unwrap_or(&default_bar);
    let prefix = if has_guide {
        format!("{sec}  ")
    } else {
        String::new()
    };
    let prefix_width = if has_guide { 3usize } else { 0usize };

    if has_guide {
        write_fn(&format!("{sec}\n{sym}  "))?;
    }

    let mut line_width = prefix_width;
    let cols = columns.max(prefix_width + 1);

    for raw in chunks {
        let chunk = raw.as_ref().replace('\n', &format!("\n{prefix}"));
        if let Some(last_nl) = chunk.rfind('\n') {
            line_width = prefix_width + display_width(&chunk[last_nl + 1..]);
            write_fn(&chunk)?;
            continue;
        }
        let chunk_len = display_width(&chunk);
        if line_width + chunk_len < cols {
            line_width += chunk_len;
            write_fn(&chunk)?;
        } else {
            let trimmed = chunk.trim_start();
            write_fn(&format!("\n{prefix}{trimmed}"))?;
            line_width = prefix_width + display_width(trimmed);
        }
    }
    write_fn("\n")
}

fn stream_stdout<I, S>(chunks: I, opts: &LogOptions) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out = io::stdout();
    stream_into(
        |s| {
            out.write_all(s.as_bytes())?;
            out.flush()
        },
        chunks,
        opts,
        get_columns(),
        &Symbols::detect(),
        use_color(),
    )
}

/// Streams chunks onto the Clack guide rail, wrapping smoothly at terminal width.
pub fn message<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    message_with(chunks, &LogOptions::default())
}

/// Streams chunks onto the Clack guide rail with custom [`LogOptions`].
pub fn message_with<I, S>(chunks: I, opts: &LogOptions) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    stream_stdout(chunks, opts)
}

/// Streams chunks into a custom [`TerminalIo`].
pub fn message_to<IO, I, S>(io: &mut IO, chunks: I, opts: &LogOptions) -> io::Result<()>
where
    IO: TerminalIo + ?Sized,
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let cols = io.columns();
    let syms = io.symbols();
    let color = io.color();
    stream_into(
        |s| {
            io.write_str(s)?;
            io.flush()
        },
        chunks,
        opts,
        cols,
        &syms,
        color,
    )
}

/// Streams chunks with a blue info icon.
pub fn info<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let opts =
        LogOptions::new().symbol(paint_one(Style::Blue, Symbols::detect().info, use_color()));
    message_with(chunks, &opts)
}

/// Streams chunks with a green success icon.
pub fn success<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let opts = LogOptions::new().symbol(paint_one(
        Style::Green,
        Symbols::detect().success,
        use_color(),
    ));
    message_with(chunks, &opts)
}

/// Streams chunks with a green step icon.
pub fn step<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let opts = LogOptions::new().symbol(paint_one(
        Style::Green,
        Symbols::detect().step_submit,
        use_color(),
    ));
    message_with(chunks, &opts)
}

/// Streams chunks with a yellow warning icon.
pub fn warn<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let opts = LogOptions::new().symbol(paint_one(
        Style::Yellow,
        Symbols::detect().warn,
        use_color(),
    ));
    message_with(chunks, &opts)
}

/// Alias for [`warn`].
pub fn warning<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    warn(chunks)
}

/// Streams chunks with a red error icon.
pub fn error<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let opts =
        LogOptions::new().symbol(paint_one(Style::Red, Symbols::detect().error, use_color()));
    message_with(chunks, &opts)
}
