//! Zero-dependency, zero-`unsafe` terminal I/O, key decoding, raw mode, and test harness.

use std::io::{self, Cursor, IsTerminal, Read, Write};

use crate::ansi::{use_color, visual_line_count};
use crate::error::{PromptError, PromptResult};
use crate::symbols::{Symbols, is_unicode_supported};

const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";

/// Decoded terminal keyboard event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Home key.
    Home,
    /// End key.
    End,
    /// Page Up key.
    PageUp,
    /// Page Down key.
    PageDown,
    /// Enter / Return key (`\r` or `\n`).
    Enter,
    /// Explicit newline chord (`Shift+Enter` or `Alt+Enter`).
    Newline,
    /// Tab key (`\t`).
    Tab,
    /// Shift+Tab (`\x1b[Z`).
    BackTab,
    /// Space bar (`' '`).
    Space,
    /// Backspace (`0x7f` or `0x08`).
    Backspace,
    /// Forward delete (`\x1b[3~`).
    Delete,
    /// Escape key.
    Escape,
    /// `Ctrl+C` (`0x03`).
    CtrlC,
    /// `Ctrl+D` (`0x04`).
    CtrlD,
    /// `Ctrl+A` (`0x01`).
    CtrlA,
    /// `Ctrl+E` (`0x05`).
    CtrlE,
    /// `Ctrl+U` (`0x15`).
    CtrlU,
    /// `Ctrl+K` (`0x0b`).
    CtrlK,
    /// `Ctrl+W` (`0x17`).
    CtrlW,
    /// Printable Unicode character.
    Char(char),
}

/// Abstraction over live terminal I/O and deterministic in-memory test I/O.
pub trait TerminalIo {
    /// Reads the next decoded keyboard event.
    fn read_key(&mut self) -> PromptResult<Key>;

    /// Writes text to the output stream.
    fn write_str(&mut self, s: &str) -> io::Result<()>;

    /// Flushes the output stream.
    fn flush(&mut self) -> io::Result<()>;

    /// Terminal width in columns.
    fn columns(&self) -> usize;

    /// Terminal height in rows.
    fn rows(&self) -> usize;

    /// Returns `true` if the output is an interactive TTY.
    fn is_tty(&self) -> bool;

    /// Returns `true` if ANSI color sequences should be emitted.
    fn color(&self) -> bool;

    /// Returns `true` if Unicode glyphs should be used instead of ASCII fallbacks.
    fn unicode(&self) -> bool;

    /// Returns the active [`Symbols`] table for this terminal.
    fn symbols(&self) -> Symbols {
        Symbols::for_unicode(self.unicode())
    }

    /// Hides the terminal cursor if supported.
    fn hide_cursor(&mut self) -> io::Result<()> {
        if self.is_tty() {
            self.write_str(HIDE_CURSOR)?;
            self.flush()?;
        }
        Ok(())
    }

    /// Shows the terminal cursor if supported.
    fn show_cursor(&mut self) -> io::Result<()> {
        if self.is_tty() {
            self.write_str(SHOW_CURSOR)?;
            self.flush()?;
        }
        Ok(())
    }

    /// Moves cursor up `lines` rows, returns to column 0, and erases to end of screen.
    fn clear_lines(&mut self, lines: usize) -> io::Result<()> {
        if lines > 0 {
            self.write_str(&format!("\x1b[{lines}A\r\x1b[J"))?;
        }
        Ok(())
    }
}

/// Queries the current terminal dimensions `(columns, rows)` without `unsafe` or external crates.
pub fn terminal_size() -> (usize, usize) {
    #[cfg(unix)]
    {
        if let Ok(tty) = open_tty_out()
            && let Ok(output) = std::process::Command::new("stty")
                .arg("size")
                .stdin(std::process::Stdio::from(tty))
                .output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            let mut parts = text.split_whitespace();
            if let (Some(r), Some(c)) = (parts.next(), parts.next())
                && let (Ok(rows), Ok(cols)) = (r.parse::<usize>(), c.parse::<usize>())
                && rows > 0
                && cols > 0
            {
                return (cols, rows);
            }
        }
    }
    let cols = std::env::var("COLUMNS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(80);
    let rows = std::env::var("LINES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(24);
    (cols, rows)
}

/// Returns the current terminal width in columns.
pub fn get_columns() -> usize {
    terminal_size().0
}

/// Returns the current terminal height in rows.
pub fn get_rows() -> usize {
    terminal_size().1
}

/// Returns `true` if stdout is attached to a TTY.
pub fn is_tty() -> bool {
    io::stdout().is_terminal()
}

#[cfg(unix)]
fn open_tty() -> io::Result<std::fs::File> {
    if io::stdin().is_terminal() {
        std::fs::File::open("/dev/fd/0").or_else(|_| std::fs::File::open("/dev/tty"))
    } else {
        std::fs::File::open("/dev/tty")
    }
}

#[cfg(unix)]
fn open_tty_out() -> io::Result<std::fs::File> {
    if io::stdout().is_terminal() {
        std::fs::File::open("/dev/fd/1").or_else(|_| open_tty())
    } else {
        open_tty()
    }
}

/// Live interactive terminal session with RAII raw-mode and cursor restoration.
pub struct LiveTerminal {
    #[cfg(unix)]
    tty: Option<std::fs::File>,
    #[cfg(unix)]
    saved_stty: Option<String>,
    #[cfg(not(unix))]
    stdin: io::Stdin,
    stdout: io::Stdout,
    color: bool,
    unicode: bool,
    tty_out: bool,
    raw_active: bool,
}

impl LiveTerminal {
    /// Opens an interactive terminal session, entering raw mode on Unix TTYs.
    pub fn enter() -> PromptResult<Self> {
        let color = use_color();
        let unicode = is_unicode_supported();
        let tty_out = io::stdout().is_terminal();

        #[cfg(unix)]
        {
            match open_tty() {
                Ok(tty) => {
                    let saved_stty = tty
                        .try_clone()
                        .ok()
                        .and_then(|clone| {
                            std::process::Command::new("stty")
                                .arg("-g")
                                .stdin(std::process::Stdio::from(clone))
                                .output()
                                .ok()
                        })
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                        .filter(|s| !s.is_empty());

                    let mut raw_active = false;
                    if let Ok(clone) = tty.try_clone()
                        && let Ok(status) = std::process::Command::new("stty")
                            .args(["-icanon", "-echo", "-isig", "min", "0", "time", "1"])
                            .stdin(std::process::Stdio::from(clone))
                            .status()
                    {
                        raw_active = status.success();
                    }

                    let mut term = Self {
                        tty: Some(tty),
                        saved_stty,
                        stdout: io::stdout(),
                        color,
                        unicode,
                        tty_out,
                        raw_active,
                    };
                    let _ = term.hide_cursor();
                    Ok(term)
                }
                Err(_) => Ok(Self {
                    tty: None,
                    saved_stty: None,
                    stdout: io::stdout(),
                    color,
                    unicode,
                    tty_out,
                    raw_active: false,
                }),
            }
        }

        #[cfg(not(unix))]
        {
            let mut term = Self {
                stdin: io::stdin(),
                stdout: io::stdout(),
                color,
                unicode,
                tty_out,
                raw_active: false,
            };
            let _ = term.hide_cursor();
            Ok(term)
        }
    }
}

impl Drop for LiveTerminal {
    fn drop(&mut self) {
        let _ = self.show_cursor();
        #[cfg(unix)]
        if let (Some(tty), Some(saved)) = (&self.tty, &self.saved_stty)
            && let Ok(clone) = tty.try_clone()
        {
            let _ = std::process::Command::new("stty")
                .arg(saved)
                .stdin(std::process::Stdio::from(clone))
                .status();
        }
    }
}

impl TerminalIo for LiveTerminal {
    fn read_key(&mut self) -> PromptResult<Key> {
        #[cfg(unix)]
        {
            if let Some(tty) = &mut self.tty {
                read_key_from_reader(tty, self.raw_active)
            } else {
                let mut stdin = io::stdin();
                read_key_from_reader(&mut stdin, false)
            }
        }
        #[cfg(not(unix))]
        {
            read_key_from_reader(&mut self.stdin, self.raw_active)
        }
    }

    fn write_str(&mut self, s: &str) -> io::Result<()> {
        self.stdout.write_all(s.as_bytes())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stdout.flush()
    }

    fn columns(&self) -> usize {
        get_columns()
    }

    fn rows(&self) -> usize {
        get_rows()
    }

    fn is_tty(&self) -> bool {
        self.tty_out
    }

    fn color(&self) -> bool {
        self.color
    }

    fn unicode(&self) -> bool {
        self.unicode
    }
}

/// Deterministic in-memory terminal for unit tests and custom I/O integration.
#[derive(Clone, Debug)]
pub struct TestIo {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
    columns: usize,
    rows: usize,
    tty: bool,
    color: bool,
    unicode: bool,
}

impl TestIo {
    /// Creates a new [`TestIo`] fed by raw keystroke `bytes`.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            input: Cursor::new(bytes.into()),
            output: Vec::new(),
            columns: 80,
            rows: 24,
            tty: true,
            color: false,
            unicode: true,
        }
    }

    /// Sets the virtual terminal dimensions.
    pub fn with_size(mut self, columns: usize, rows: usize) -> Self {
        self.columns = columns.max(1);
        self.rows = rows.max(1);
        self
    }

    /// Enables or disables ANSI color output.
    pub fn with_color(mut self, enabled: bool) -> Self {
        self.color = enabled;
        self
    }

    /// Enables or disables Unicode glyphs (false forces ASCII fallback).
    pub fn with_unicode(mut self, enabled: bool) -> Self {
        self.unicode = enabled;
        self
    }

    /// Sets whether this terminal reports itself as a TTY.
    pub fn with_tty(mut self, tty: bool) -> Self {
        self.tty = tty;
        self
    }

    /// Returns the captured output decoded as UTF-8.
    pub fn output(&self) -> String {
        String::from_utf8_lossy(&self.output).into_owned()
    }

    /// Returns the captured output with all ANSI escape sequences stripped.
    pub fn plain_output(&self) -> String {
        crate::ansi::strip_ansi(&self.output())
    }

    /// Clears the captured output buffer.
    pub fn clear_output(&mut self) {
        self.output.clear();
    }
}

impl TerminalIo for TestIo {
    fn read_key(&mut self) -> PromptResult<Key> {
        read_key_from_reader(&mut self.input, false)
    }

    fn write_str(&mut self, s: &str) -> io::Result<()> {
        self.output.extend_from_slice(s.as_bytes());
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn columns(&self) -> usize {
        self.columns
    }

    fn rows(&self) -> usize {
        self.rows
    }

    fn is_tty(&self) -> bool {
        self.tty
    }

    fn color(&self) -> bool {
        self.color
    }

    fn unicode(&self) -> bool {
        self.unicode
    }
}

/// Helper that tracks previous prompt frame height and redraws cleanly in place.
#[derive(Debug, Default)]
pub(crate) struct FrameRenderer {
    prev_rows: usize,
}

impl FrameRenderer {
    pub(crate) fn new() -> Self {
        Self { prev_rows: 0 }
    }

    /// Redraws `frame` in place, clearing the previously rendered lines first.
    ///
    /// Expects `frame` WITHOUT a trailing newline unless intended as a blank line;
    /// writes a single trailing newline after `frame`.
    pub(crate) fn draw<IO: TerminalIo + ?Sized>(
        &mut self,
        io: &mut IO,
        frame: &str,
    ) -> io::Result<()> {
        if self.prev_rows > 0 {
            io.clear_lines(self.prev_rows)?;
        }
        io.write_str(frame)?;
        io.write_str("\n")?;
        io.flush()?;
        self.prev_rows = visual_line_count(frame, io.columns());
        Ok(())
    }
}

/// Decodes a single key event (including ANSI CSI/SS3 escape sequences and multi-byte UTF-8)
/// from `reader`.
pub fn read_key_from_reader<R: Read>(reader: &mut R, retry_zero: bool) -> PromptResult<Key> {
    let mut b = [0u8; 1];
    loop {
        match reader.read(&mut b) {
            Ok(0) if retry_zero => {}
            Ok(0) => return Err(PromptError::Cancelled),
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(PromptError::Io(e)),
        }
    }

    Ok(match b[0] {
        0x01 => Key::CtrlA,
        0x03 => Key::CtrlC,
        0x04 => Key::CtrlD,
        0x05 => Key::CtrlE,
        0x0b => Key::CtrlK,
        0x15 => Key::CtrlU,
        0x17 => Key::CtrlW,
        0x0d | 0x0a => Key::Enter,
        0x7f | 0x08 => Key::Backspace,
        b' ' => Key::Space,
        b'\t' => Key::Tab,
        0x1b => read_escape_sequence(reader),
        first if first < 0x80 => Key::Char(char::from(first)),
        first => read_utf8_char(first, reader),
    })
}

fn read_escape_sequence<R: Read>(reader: &mut R) -> Key {
    let mut b2 = [0u8; 1];
    let Ok(1) = reader.read(&mut b2) else {
        return Key::Escape;
    };
    match b2[0] {
        b'\r' | b'\n' => Key::Newline,
        b'[' => read_csi(reader),
        b'O' => {
            let mut b3 = [0u8; 1];
            match reader.read(&mut b3) {
                Ok(1) => match b3[0] {
                    b'A' => Key::Up,
                    b'B' => Key::Down,
                    b'C' => Key::Right,
                    b'D' => Key::Left,
                    b'H' => Key::Home,
                    b'F' => Key::End,
                    _ => Key::Escape,
                },
                _ => Key::Escape,
            }
        }
        _ => Key::Escape,
    }
}

fn read_csi<R: Read>(reader: &mut R) -> Key {
    let mut seq = Vec::with_capacity(8);
    let mut buf = [0u8; 1];
    while seq.len() < 16 {
        let Ok(1) = reader.read(&mut buf) else {
            break;
        };
        let byte = buf[0];
        seq.push(byte);
        if (0x40..=0x7e).contains(&byte) {
            break;
        }
    }
    match seq.as_slice() {
        b"A" => Key::Up,
        b"B" => Key::Down,
        b"C" => Key::Right,
        b"D" => Key::Left,
        b"H" | b"1~" | b"7~" => Key::Home,
        b"F" | b"4~" | b"8~" => Key::End,
        b"3~" => Key::Delete,
        b"5~" => Key::PageUp,
        b"6~" => Key::PageDown,
        b"Z" => Key::BackTab,
        // Kitty/CSI-u Shift+Enter or Alt+Enter
        b"13;2u" | b"13;3u" | b"27;2;13~" => Key::Newline,
        _ => {
            // Handle modified arrows like \x1b[1;2A etc.
            match seq.last().copied() {
                Some(b'A') => Key::Up,
                Some(b'B') => Key::Down,
                Some(b'C') => Key::Right,
                Some(b'D') => Key::Left,
                Some(b'H') => Key::Home,
                Some(b'F') => Key::End,
                _ => Key::Escape,
            }
        }
    }
}

fn read_utf8_char<R: Read>(first: u8, reader: &mut R) -> Key {
    let total_len = if first & 0b1110_0000 == 0b1100_0000 {
        2
    } else if first & 0b1111_0000 == 0b1110_0000 {
        3
    } else if first & 0b1111_1000 == 0b1111_0000 {
        4
    } else {
        return Key::Char('\u{FFFD}');
    };

    let mut bytes = [0u8; 4];
    bytes[0] = first;
    for slot in &mut bytes[1..total_len] {
        let mut b = [0u8; 1];
        if reader.read(&mut b).ok() != Some(1) {
            return Key::Char('\u{FFFD}');
        }
        *slot = b[0];
    }
    match std::str::from_utf8(&bytes[..total_len])
        .ok()
        .and_then(|s| s.chars().next())
    {
        Some(ch) => Key::Char(ch),
        None => Key::Char('\u{FFFD}'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_arrows_escape_utf8_and_special_keys() {
        let mut io =
            TestIo::new(b"\x1b[A\x1b[B\x1b[C\x1b[D\x1b[Z\x1b[3~\x1b\r\xc3\xa9\x03".to_vec());
        assert_eq!(io.read_key().ok(), Some(Key::Up));
        assert_eq!(io.read_key().ok(), Some(Key::Down));
        assert_eq!(io.read_key().ok(), Some(Key::Right));
        assert_eq!(io.read_key().ok(), Some(Key::Left));
        assert_eq!(io.read_key().ok(), Some(Key::BackTab));
        assert_eq!(io.read_key().ok(), Some(Key::Delete));
        assert_eq!(io.read_key().ok(), Some(Key::Newline));
        assert_eq!(io.read_key().ok(), Some(Key::Char('é')));
        assert_eq!(io.read_key().ok(), Some(Key::CtrlC));
        assert!(matches!(io.read_key(), Err(PromptError::Cancelled)));
    }
}
