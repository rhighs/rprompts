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
    let prefix_width = if has_guide { 3 } else { 0 };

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

pub fn message<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    message_with(chunks, &LogOptions::default())
}

pub fn message_with<I, S>(chunks: I, opts: &LogOptions) -> io::Result<()>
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

pub fn message_to<IO, I, S>(io: &mut IO, chunks: I, opts: &LogOptions) -> io::Result<()>
where
    IO: TerminalIo + ?Sized,
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let (cols, syms, color) = (io.columns(), io.symbols(), io.color());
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

macro_rules! styled_stream {
    ($name:ident, $style:expr, $field:ident) => {
        pub fn $name<I, S>(chunks: I) -> io::Result<()>
        where
            I: IntoIterator<Item = S>,
            S: AsRef<str>,
        {
            let opts =
                LogOptions::new().symbol(paint_one($style, Symbols::detect().$field, use_color()));
            message_with(chunks, &opts)
        }
    };
}

styled_stream!(info, Style::Blue, info);
styled_stream!(success, Style::Green, success);
styled_stream!(step, Style::Green, step_submit);
styled_stream!(warn, Style::Yellow, warn);
styled_stream!(error, Style::Red, error);

pub fn warning<I, S>(chunks: I) -> io::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    warn(chunks)
}
