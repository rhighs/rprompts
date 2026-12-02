//! Zero-dependency ANSI SGR styling, escape stripping, display width, and ANSI-aware wrapping.

use std::io::{self, IsTerminal};

/// ANSI SGR styling attributes matching Node's `util.styleText` palette used by `@clack/prompts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Reset all attributes (`\x1b[0m`).
    Reset,
    /// Bold (`\x1b[1m`).
    Bold,
    /// Dim / faint (`\x1b[2m`).
    Dim,
    /// Inverse video (`\x1b[7m`).
    Inverse,
    /// Hidden / invisible (`\x1b[8m`).
    Hidden,
    /// Strikethrough (`\x1b[9m`).
    Strikethrough,
    /// Red foreground (`\x1b[31m`).
    Red,
    /// Green foreground (`\x1b[32m`).
    Green,
    /// Yellow foreground (`\x1b[33m`).
    Yellow,
    /// Blue foreground (`\x1b[34m`).
    Blue,
    /// Magenta foreground (`\x1b[35m`).
    Magenta,
    /// Cyan foreground (`\x1b[36m`).
    Cyan,
    /// Gray / bright black foreground (`\x1b[90m`).
    Gray,
    /// Black foreground (`\x1b[30m`).
    Black,
    /// Cyan background (`\x1b[46m`).
    BgCyan,
    /// White background (`\x1b[47m`).
    BgWhite,
}

impl Style {
    const fn code(self) -> &'static str {
        match self {
            Self::Reset => "0",
            Self::Bold => "1",
            Self::Dim => "2",
            Self::Inverse => "7",
            Self::Hidden => "8",
            Self::Strikethrough => "9",
            Self::Black => "30",
            Self::Red => "31",
            Self::Green => "32",
            Self::Yellow => "33",
            Self::Blue => "34",
            Self::Magenta => "35",
            Self::Cyan => "36",
            Self::Gray => "90",
            Self::BgCyan => "46",
            Self::BgWhite => "47",
        }
    }
}

/// Detects whether ANSI colors should be emitted on stdout.
///
/// Honors `NO_COLOR`, `FORCE_COLOR`, `TERM=dumb`, and whether stdout is a TTY.
pub fn use_color() -> bool {
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    if let Ok(force) = std::env::var("FORCE_COLOR") {
        let trimmed = force.trim();
        if trimmed == "0" || trimmed.eq_ignore_ascii_case("false") {
            return false;
        }
        if !trimmed.is_empty() {
            return true;
        }
    }
    if std::env::var("TERM").is_ok_and(|t| t == "dumb") {
        return false;
    }
    io::stdout().is_terminal()
}

/// Applies one or more [`Style`] attributes to `text` when `enabled` is `true`.
pub fn paint(styles: &[Style], text: &str, enabled: bool) -> String {
    if !enabled || styles.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + styles.len() * 4 + 8);
    out.push_str("\x1b[");
    for (idx, style) in styles.iter().enumerate() {
        if idx > 0 {
            out.push(';');
        }
        out.push_str(style.code());
    }
    out.push('m');
    out.push_str(text);
    out.push_str("\x1b[0m");
    out
}

/// Convenience helper for applying a single [`Style`] when `enabled` is `true`.
pub fn paint_one(style: Style, text: &str, enabled: bool) -> String {
    paint(&[style], text, enabled)
}

/// Styles `text` using the detected terminal color support.
pub fn style_text(styles: &[Style], text: &str) -> String {
    paint(styles, text, use_color())
}

/// Removes ANSI CSI and OSC escape sequences from `input`.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    // CSI: parameter bytes 0x30..=0x3F, intermediate 0x20..=0x2F, final 0x40..=0x7E.
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    let _ = chars.next();
                    // OSC terminated by BEL (\x07) or ST (\x1b\\).
                    while let Some(next) = chars.next() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' && chars.peek() == Some(&'\\') {
                            let _ = chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    let _ = chars.next();
                }
                None => {}
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Strips cursor-movement and screen-erasure ANSI sequences while keeping SGR colors intact.
///
/// Mirrors `stripDestructiveANSI` in `@clack/prompts`'s `task-log.ts`.
pub fn strip_destructive_ansi(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            let mut j = i + 2;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b';') {
                j += 1;
            }
            if j < bytes.len()
                && matches!(
                    bytes[j],
                    b'A' | b'B'
                        | b'C'
                        | b'D'
                        | b'E'
                        | b'F'
                        | b'G'
                        | b'H'
                        | b'f'
                        | b'J'
                        | b'K'
                        | b'S'
                        | b'T'
                        | b's'
                        | b'u'
                )
            {
                i = j + 1;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Approximate terminal column width of a single Unicode scalar value.
pub fn char_width(ch: char) -> usize {
    let cp = ch as u32;
    if cp == 0 || cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    // Zero-width combining marks, format chars, variation selectors, joiners.
    if matches!(
        cp,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xE0100..=0xE01EF
    ) {
        return 0;
    }
    // Wide East Asian & Emoji blocks.
    if matches!(
        cp,
        0x1100..=0x115F
            | 0x2329..=0x232A
            | 0x2E80..=0x303E
            | 0x3040..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFD
    ) {
        return 2;
    }
    1
}

/// Returns the visible column width of `text`, ignoring ANSI escape sequences.
pub fn display_width(text: &str) -> usize {
    strip_ansi(text).chars().map(char_width).sum()
}

/// Truncates `text` to at most `max_width` visible columns, preserving ANSI sequences.
pub fn truncate_visible(text: &str, max_width: usize) -> String {
    let mut out = String::new();
    let mut width = 0usize;
    let mut saw_ansi = false;
    let mut iter = text.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if ch == '\x1b' {
            saw_ansi = true;
            let start = idx;
            let mut end = idx + ch.len_utf8();
            if let Some(&(_, '[')) = iter.peek() {
                let _ = iter.next();
                for (i, c) in iter.by_ref() {
                    end = i + c.len_utf8();
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            out.push_str(&text[start..end]);
            continue;
        }
        let w = char_width(ch);
        if width + w > max_width {
            break;
        }
        width += w;
        out.push(ch);
    }
    if saw_ansi && !out.ends_with("\x1b[0m") {
        out.push_str("\x1b[0m");
    }
    out
}

#[derive(Clone, Debug)]
enum Token<'a> {
    Ansi(&'a str),
    Char(char, usize),
}

fn tokenize(line: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut iter = line.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if ch == '\x1b' {
            let start = idx;
            let mut end = idx + ch.len_utf8();
            match iter.peek().copied() {
                Some((_, '[')) => {
                    let _ = iter.next();
                    for (i, c) in iter.by_ref() {
                        end = i + c.len_utf8();
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some((_, ']')) => {
                    let _ = iter.next();
                    while let Some((i, c)) = iter.next() {
                        end = i + c.len_utf8();
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b'
                            && let Some(&(i2, '\\')) = iter.peek()
                        {
                            let _ = iter.next();
                            end = i2 + 1;
                            break;
                        }
                    }
                }
                Some((i, c)) => {
                    let _ = iter.next();
                    end = i + c.len_utf8();
                }
                None => {}
            }
            tokens.push(Token::Ansi(&line[start..end]));
        } else {
            tokens.push(Token::Char(ch, char_width(ch)));
        }
    }
    tokens
}

fn update_active_sgr(active: &mut Vec<String>, seq: &str) {
    if !seq.starts_with("\x1b[") || !seq.ends_with('m') {
        return;
    }
    let body = &seq[2..seq.len() - 1];
    if body.is_empty() || body == "0" {
        active.clear();
    } else {
        active.push(seq.to_owned());
    }
}

/// Wraps `text` to `max_width` columns with hard wrapping while preserving ANSI styling.
///
/// Mirrors `wrapAnsi(text, maxWidth, { hard: true, trim: false })` used throughout `@clack/prompts`.
pub fn wrap_ansi(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return text.to_owned();
    }
    let mut result_lines = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            result_lines.push(String::new());
            continue;
        }
        let tokens = tokenize(raw_line);
        let mut active_sgr: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut current_width = 0usize;

        // Group tokens into word-like segments (whitespace vs non-whitespace) so we prefer
        // breaking on spaces when a word fits on the next line, and hard-break otherwise.
        let mut idx = 0usize;
        while idx < tokens.len() {
            // Consume ANSI tokens immediately into the current line.
            if let Token::Ansi(seq) = tokens[idx] {
                current.push_str(seq);
                update_active_sgr(&mut active_sgr, seq);
                idx += 1;
                continue;
            }

            // Collect a run of either spaces or non-space characters (plus embedded ANSI codes).
            let is_space = matches!(tokens[idx], Token::Char(' ', _));
            let seg_start = idx;
            let mut seg_width = 0usize;
            while idx < tokens.len() {
                match tokens[idx] {
                    Token::Ansi(_) => {
                        if idx == seg_start {
                            break;
                        }
                        idx += 1;
                    }
                    Token::Char(c, w) => {
                        if (c == ' ') != is_space {
                            break;
                        }
                        seg_width += w;
                        idx += 1;
                    }
                }
            }
            let segment = &tokens[seg_start..idx];

            if !is_space
                && current_width > 0
                && current_width + seg_width > max_width
                && seg_width <= max_width
            {
                // Move whole word onto the next line.
                if !active_sgr.is_empty() {
                    current.push_str("\x1b[0m");
                }
                result_lines.push(current);
                current = active_sgr.concat();
                current_width = 0;
            }

            for tok in segment {
                match *tok {
                    Token::Ansi(seq) => {
                        current.push_str(seq);
                        update_active_sgr(&mut active_sgr, seq);
                    }
                    Token::Char(ch, w) => {
                        if current_width > 0 && current_width + w > max_width {
                            if !active_sgr.is_empty() {
                                current.push_str("\x1b[0m");
                            }
                            result_lines.push(current);
                            current = active_sgr.concat();
                            current_width = 0;
                            if is_space {
                                continue;
                            }
                        }
                        current.push(ch);
                        current_width += w;
                    }
                }
            }
        }
        result_lines.push(current);
    }
    result_lines.join("\n")
}

/// Wraps `text` to fit within `columns` and prepends line prefixes to each wrapped line.
///
/// Mirrors `@clack/core`'s `wrapTextWithPrefix`.
pub fn wrap_text_with_prefix(
    columns: usize,
    text: &str,
    prefix: &str,
    first_line_prefix: Option<&str>,
    last_line_prefix: Option<&str>,
    format: Option<&dyn Fn(&str) -> String>,
) -> String {
    let first = first_line_prefix.unwrap_or(prefix);
    let last = last_line_prefix.unwrap_or(prefix);
    let max_prefix = display_width(prefix)
        .max(display_width(first))
        .max(display_width(last));
    let avail = columns.saturating_sub(max_prefix).max(1);
    let wrapped = wrap_ansi(text, avail);
    let lines: Vec<&str> = wrapped.split('\n').collect();
    let count = lines.len();
    let mut out = Vec::with_capacity(count);
    for (idx, line) in lines.into_iter().enumerate() {
        let line_prefix = if idx == 0 {
            first
        } else if idx + 1 == count {
            last
        } else {
            prefix
        };
        let formatted = match format {
            Some(f) => f(line),
            None => line.to_owned(),
        };
        out.push(format!("{line_prefix}{formatted}"));
    }
    out.join("\n")
}

/// Counts how many visual terminal rows `frame` occupies at `columns` width.
pub fn visual_line_count(frame: &str, columns: usize) -> usize {
    let cols = columns.max(1);
    frame
        .split('\n')
        .map(|line| {
            let w = display_width(line);
            if w == 0 { 1 } else { w.div_ceil(cols) }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_removes_sgr_and_osc() {
        let styled = "\x1b[36mhello\x1b[0m \x1b]8;;https://example.com\x07link\x1b]8;;\x07";
        assert_eq!(strip_ansi(styled), "hello link");
        assert_eq!(display_width(styled), 10);
    }

    #[test]
    fn strip_destructive_ansi_keeps_colors() {
        let input = "\x1b[2A\x1b[2K\x1b[32mok\x1b[0m\x1b[1G";
        assert_eq!(strip_destructive_ansi(input), "\x1b[32mok\x1b[0m");
    }

    #[test]
    fn wrap_ansi_preserves_color_across_lines() {
        let text = "\x1b[33mhello world again\x1b[0m";
        let wrapped = wrap_ansi(text, 10);
        let lines: Vec<&str> = wrapped.split('\n').collect();
        assert_eq!(lines.len(), 3);
        for line in &lines {
            assert!(display_width(line) <= 10, "line too wide: {line:?}");
        }
        assert!(lines[1].starts_with("\x1b[33m"));
    }

    #[test]
    fn wrap_text_with_prefix_applies_first_and_body_prefixes() {
        let out =
            wrap_text_with_prefix(20, "hello world from clack", "|  ", Some("*  "), None, None);
        let lines: Vec<&str> = out.split('\n').collect();
        assert!(lines[0].starts_with("*  "));
        assert!(lines[1].starts_with("|  "));
    }
}
