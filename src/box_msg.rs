use std::fmt::Write as _;
use std::io::{self, Write};

use crate::ansi::{
    Style, display_width, paint_one, sanitize_control_text, truncate_visible, use_color, wrap_ansi,
};
use crate::settings::settings;
use crate::symbols::Symbols;
use crate::term::{TerminalIo, get_columns};

pub type BorderFormatter = Box<dyn Fn(&str) -> String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxAlignment {
    #[default]
    Left,

    Center,

    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BoxWidth {
    #[default]
    Auto,

    Fraction(f64),
}

pub struct BoxOptions {
    pub content_align: BoxAlignment,

    pub title_align: BoxAlignment,

    pub width: BoxWidth,

    pub title_padding: usize,

    pub content_padding: usize,

    pub rounded: bool,

    pub with_guide: Option<bool>,

    pub format_border: Option<BorderFormatter>,
}

impl Default for BoxOptions {
    fn default() -> Self {
        Self {
            content_align: BoxAlignment::Left,
            title_align: BoxAlignment::Left,
            width: BoxWidth::Auto,
            title_padding: 1,
            content_padding: 2,
            rounded: true,
            with_guide: None,
            format_border: None,
        }
    }
}

impl BoxOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn content_align(mut self, align: BoxAlignment) -> Self {
        self.content_align = align;
        self
    }

    pub fn title_align(mut self, align: BoxAlignment) -> Self {
        self.title_align = align;
        self
    }

    pub fn width(mut self, width: BoxWidth) -> Self {
        self.width = width;
        self
    }

    pub fn title_padding(mut self, padding: usize) -> Self {
        self.title_padding = padding;
        self
    }

    pub fn content_padding(mut self, padding: usize) -> Self {
        self.content_padding = padding;
        self
    }

    pub fn rounded(mut self, rounded: bool) -> Self {
        self.rounded = rounded;
        self
    }

    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    pub fn format_border(mut self, f: impl Fn(&str) -> String + 'static) -> Self {
        self.format_border = Some(Box::new(f));
        self
    }
}

fn padding_for_line(
    line_len: usize,
    inner_width: usize,
    padding: usize,
    align: BoxAlignment,
) -> (usize, usize) {
    let left = match align {
        BoxAlignment::Left => padding.min(inner_width.saturating_sub(line_len)),
        BoxAlignment::Center => inner_width.saturating_sub(line_len) / 2,
        BoxAlignment::Right => inner_width.saturating_sub(line_len).saturating_sub(padding),
    };
    let right = inner_width.saturating_sub(left + line_len);
    (left, right)
}

pub(crate) fn render_box(
    message: &str,
    title: &str,
    opts: &BoxOptions,
    columns: usize,
    symbols: &Symbols,
    color: bool,
) -> String {
    let border_total_width = 2usize;
    let has_guide = opts.with_guide.unwrap_or_else(|| settings().with_guide);
    let line_prefix = if has_guide {
        format!("{} ", paint_one(Style::Gray, symbols.bar, color))
    } else {
        String::new()
    };

    let default_fmt = |s: &str| s.to_owned();
    let fmt_border: &dyn Fn(&str) -> String = opts.format_border.as_deref().unwrap_or(&default_fmt);

    let corners = if opts.rounded {
        [
            fmt_border(symbols.corner_top_left),
            fmt_border(symbols.corner_top_right),
            fmt_border(symbols.corner_bottom_left),
            fmt_border(symbols.corner_bottom_right),
        ]
    } else {
        [
            fmt_border(symbols.bar_start),
            fmt_border(symbols.bar_start_right),
            fmt_border(symbols.bar_end),
            fmt_border(symbols.bar_end_right),
        ]
    };
    let h_sym = fmt_border(symbols.bar_h);
    let v_sym = fmt_border(symbols.bar);

    let clean_message = sanitize_control_text(message);
    let clean_title = sanitize_control_text(title).replace('\n', " ");

    let line_prefix_width = display_width(&line_prefix);
    let title_width = display_width(&clean_title);
    let max_box_width = columns.saturating_sub(line_prefix_width).max(4);

    let frac = match opts.width {
        BoxWidth::Auto => 1.0,
        BoxWidth::Fraction(f) => {
            if f.is_nan() {
                1.0
            } else {
                f.clamp(0.1, 1.0)
            }
        }
    };
    let mut box_width = ((columns as f64 * frac).floor() as usize)
        .saturating_sub(line_prefix_width)
        .clamp(4, max_box_width);

    if opts.width == BoxWidth::Auto {
        let mut longest = title_width + opts.title_padding * 2;
        for line in clean_message.split('\n') {
            longest = longest.max(display_width(line) + opts.content_padding * 2);
        }
        let candidate = longest + border_total_width;
        if candidate < box_width {
            box_width = candidate.max(4);
        }
    }

    if box_width % 2 != 0 {
        if box_width < max_box_width {
            box_width += 1;
        } else if box_width > 4 {
            box_width -= 1;
        }
    }

    let inner_width = box_width.saturating_sub(border_total_width).max(2);
    let max_title_len = inner_width.saturating_sub(opts.title_padding * 2);
    let truncated_title = if title_width > max_title_len {
        if max_title_len >= 3 {
            format!("{}...", truncate_visible(&clean_title, max_title_len - 3))
        } else {
            truncate_visible(&clean_title, max_title_len)
        }
    } else {
        clean_title
    };

    let (title_pad_left, title_pad_right) = padding_for_line(
        display_width(&truncated_title),
        inner_width,
        opts.title_padding,
        opts.title_align,
    );

    let content_wrap_width = inner_width.saturating_sub(opts.content_padding * 2).max(1);
    let wrapped = wrap_ansi(&clean_message, content_wrap_width);

    let mut out = String::new();
    let _ = writeln!(
        out,
        "{line_prefix}{}{}{}{}{}",
        corners[0],
        h_sym.repeat(title_pad_left),
        truncated_title,
        h_sym.repeat(title_pad_right),
        corners[1]
    );
    for line in wrapped.split('\n') {
        let (pad_l, pad_r) = padding_for_line(
            display_width(line),
            inner_width,
            opts.content_padding,
            opts.content_align,
        );
        let _ = writeln!(
            out,
            "{line_prefix}{v_sym}{}{line}{}{v_sym}",
            " ".repeat(pad_l),
            " ".repeat(pad_r)
        );
    }
    let _ = writeln!(
        out,
        "{line_prefix}{}{}{}",
        corners[2],
        h_sym.repeat(inner_width),
        corners[3]
    );
    out
}

pub fn box_msg(message: impl AsRef<str>, title: impl AsRef<str>) -> io::Result<()> {
    box_with(message, title, &BoxOptions::default())
}

pub fn box_with(
    message: impl AsRef<str>,
    title: impl AsRef<str>,
    opts: &BoxOptions,
) -> io::Result<()> {
    let rendered = render_box(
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

pub fn box_to<IO: TerminalIo + ?Sized>(
    io: &mut IO,
    message: impl AsRef<str>,
    title: impl AsRef<str>,
    opts: &BoxOptions,
) -> io::Result<()> {
    let rendered = render_box(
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
