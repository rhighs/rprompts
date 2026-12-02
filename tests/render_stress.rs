#![allow(clippy::unwrap_used)]

use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rprompts::{
    BoxAlignment, BoxOptions, BoxWidth, DateFormat, DateValue, Key, LimitOptionsParams, LogOptions,
    MessageOptions, NoteOptions, OptionItem, Progress, ProgressStyle, SelectKeyOption, Spinner,
    TaskLog, TestIo, autocomplete, autocomplete_multiselect, box_to, cancel_to, confirm, date,
    display_width, group_multiselect, intro_to, is_cancel, limit_options, log, multiline,
    multiselect, note_to, outro_to, password, select, select_key, stream, text,
};

#[derive(Clone, Default)]
struct SharedBuf(Arc<Mutex<Vec<u8>>>);

impl SharedBuf {
    fn text(&self) -> String {
        let g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&g).into_owned()
    }
}

impl Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        g.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct VtScreen {
    cols: usize,
    rows: usize,
    grid: Vec<Vec<char>>,
    scrollback: Vec<String>,
    row: usize,
    col: usize,
    pending_wrap: bool,
    cursor_visible: bool,
    active_sgr: bool,
}

impl VtScreen {
    fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols: cols.max(1),
            rows: rows.max(1),
            grid: vec![vec![' '; cols.max(1)]; rows.max(1)],
            scrollback: Vec::new(),
            row: 0,
            col: 0,
            pending_wrap: false,
            cursor_visible: true,
            active_sgr: false,
        }
    }

    fn feed(&mut self, data: &str) {
        let chars: Vec<char> = data.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '\x1b' && i + 1 < chars.len() && chars[i + 1] == '[' {
                i += 2;
                let mut params = String::new();
                while i < chars.len() && !('@'..='~').contains(&chars[i]) {
                    params.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    let cmd = chars[i];
                    i += 1;
                    self.handle_csi(&params, cmd);
                }
                continue;
            }
            let ch = chars[i];
            i += 1;
            match ch {
                '\r' => {
                    self.col = 0;
                    self.pending_wrap = false;
                }
                '\n' => {
                    self.col = 0;
                    self.pending_wrap = false;
                    self.newline();
                }
                '\t' => {
                    let next_stop = ((self.col / 8) + 1) * 8;
                    let spaces = next_stop.saturating_sub(self.col);
                    for _ in 0..spaces {
                        self.put_char(' ', 1);
                    }
                }
                c => {
                    let w = rprompts::ansi::char_width(c);
                    if w > 0 {
                        self.put_char(c, w);
                    }
                }
            }
        }
    }

    fn newline(&mut self) {
        if self.row + 1 < self.rows {
            self.row += 1;
        } else {
            let evicted = self.grid.remove(0);
            let line: String = evicted.into_iter().collect();
            self.scrollback.push(line.trim_end().to_owned());
            self.grid.push(vec![' '; self.cols]);
        }
    }

    fn put_char(&mut self, ch: char, width: usize) {
        if self.pending_wrap || (self.col + width > self.cols && self.col > 0) {
            self.col = 0;
            self.pending_wrap = false;
            self.newline();
        }
        if self.col < self.cols {
            self.grid[self.row][self.col] = ch;
            if width == 2 && self.col + 1 < self.cols {
                self.grid[self.row][self.col + 1] = '\0';
            }
        }
        self.col += width;
        if self.col >= self.cols {
            self.col = self.cols;
            self.pending_wrap = true;
        }
    }

    fn handle_csi(&mut self, params: &str, cmd: char) {
        if params == "?25" {
            match cmd {
                'l' => self.cursor_visible = false,
                'h' => self.cursor_visible = true,
                _ => {}
            }
            return;
        }
        let n = params.parse::<usize>().ok();
        match cmd {
            'A' => {
                let delta = n.unwrap_or(1).max(1);
                self.row = self.row.saturating_sub(delta);
                self.pending_wrap = false;
            }
            'B' => {
                let delta = n.unwrap_or(1).max(1);
                self.row = (self.row + delta).min(self.rows - 1);
                self.pending_wrap = false;
            }
            'J' => {
                let mode = n.unwrap_or(0);
                if mode == 0 {
                    for c in self.col..self.cols {
                        self.grid[self.row][c] = ' ';
                    }
                    for r in (self.row + 1)..self.rows {
                        self.grid[r].fill(' ');
                    }
                } else if mode == 2 {
                    for r in 0..self.rows {
                        self.grid[r].fill(' ');
                    }
                }
            }
            'K' => {
                let mode = n.unwrap_or(0);
                if mode == 2 {
                    self.grid[self.row].fill(' ');
                } else if mode == 0 {
                    for c in self.col..self.cols {
                        self.grid[self.row][c] = ' ';
                    }
                }
            }
            'm' => {
                self.active_sgr = !(params.is_empty() || params == "0");
            }
            _ => {}
        }
    }

    fn all_lines(&self) -> Vec<String> {
        let mut out = self.scrollback.clone();
        for row in &self.grid {
            let line: String = row.iter().copied().filter(|&c| c != '\0').collect();
            out.push(line.trim_end().to_owned());
        }
        while out.last().is_some_and(String::is_empty) {
            out.pop();
        }
        out
    }

    fn dump(&self) -> String {
        self.all_lines().join("\n")
    }
}

#[test]
fn vt_no_ghost_lines_across_long_session_at_80x24() {
    let mut io = TestIo::new(
        [
            b"bad\r".as_slice(),
            b"\x7f\x7f\x7f./my-project\r".as_slice(),
            b"\x1b[B\x1b[B\x1b[A\r".as_slice(),
            b"\r \x1b[B \r".as_slice(),
            b"n\r".as_slice(),
        ]
        .concat(),
    )
    .with_size(80, 24)
    .with_color(true);

    intro_to(&mut io, "app", MessageOptions::new()).unwrap();
    let dir = text("Directory")
        .placeholder("./default")
        .validate(|v| {
            if v.starts_with('.') {
                Ok(())
            } else {
                Err("Must start with .".into())
            }
        })
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(dir, "./my-project");

    let lang = select("Language")
        .option(OptionItem::new("a", "Alpha"))
        .option(OptionItem::new("b", "Beta"))
        .option(OptionItem::new("c", "Gamma"))
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(lang, "b");

    let tools = multiselect("Tools")
        .option(OptionItem::new("fmt", "rustfmt"))
        .option(OptionItem::new("clippy", "clippy"))
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(tools, vec!["fmt", "clippy"]);

    let ok = confirm("Proceed?").interact_with(&mut io).unwrap();
    assert!(!ok);
    outro_to(&mut io, "Done.", MessageOptions::new()).unwrap();

    let mut vt = VtScreen::new(80, 24);
    vt.feed(&io.output());
    let lines = vt.all_lines();
    let dump = vt.dump();

    assert!(vt.scrollback.is_empty(), "unexpected scrollback:\n{dump}");
    assert!(!vt.active_sgr, "leaked open ANSI color sequence");
    assert_eq!(
        lines,
        vec![
            "┌  app",
            "│",
            "◇  Directory",
            "│  ./my-project",
            "│",
            "◇  Language",
            "│  Beta",
            "│",
            "◇  Tools",
            "│  rustfmt, clippy",
            "│",
            "◇  Proceed?",
            "│  No",
            "│",
            "└  Done.",
        ],
        "unexpected final screen:\n{dump}"
    );
}

#[test]
fn vt_narrow_terminal_wrapping_erases_cleanly_with_wide_utf8() {
    let mut io = TestIo::new(
        [
            "abcd日本語efghijklmnopqrstuvwxyz0123456789".as_bytes(),
            b"\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\r",
        ]
        .concat(),
    )
    .with_size(24, 24)
    .with_color(true);

    let res = text("Enter a very long prompt label that wraps nicely")
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(res, "abcd日本語efghijklmnopqrstuvwxyz");

    let mut vt = VtScreen::new(24, 24);
    vt.feed(&io.output());
    let dump = vt.dump();
    assert!(
        !dump.contains("0123456789"),
        "ghost characters survived erase:\n{dump}"
    );
    assert!(
        !dump.contains('└'),
        "active bottom corner leaked after submit:\n{dump}"
    );
    assert!(!vt.active_sgr, "leaked open SGR");
    for line in vt.all_lines() {
        assert!(
            line.starts_with('│') || line.starts_with('◇') || line.contains("efgh"),
            "broken guide rail on wrapped line: {line:?}\nfull:\n{dump}"
        );
    }
}

#[test]
fn vt_unknown_csi_and_focus_sequences_never_cancel_prompt() {
    let mut io = TestIo::new(
        [
            b"\x1b[I".as_slice(),
            b"\x1b[O".as_slice(),
            b"\x1b[15~".as_slice(),
            b"\x1b[<64;10;5M".as_slice(),
            b"\x1bOP".as_slice(),
            b"hello\r".as_slice(),
        ]
        .concat(),
    );
    let res = text("Focus safe?").interact_with(&mut io).unwrap();
    assert_eq!(res, "hello");

    let mut io_esc = TestIo::new(b"\x1b".to_vec());
    assert!(is_cancel(&text("Bare esc").interact_with(&mut io_esc)));
}

#[test]
fn vt_select_sliding_window_25_items_short_terminal_no_ghosts() {
    let mut keys = Vec::new();
    for _ in 0..24 {
        keys.extend_from_slice(b"\x1b[B");
    }
    keys.extend_from_slice(b"\x1b[B\x1b[A\r");
    let mut io = TestIo::new(keys).with_size(32, 12).with_color(true);

    let opts: Vec<OptionItem<usize>> = (0..25)
        .map(|i| OptionItem::new(i, format!("Option number {i:02} with extra text")))
        .collect();
    let picked = select("Pick one of 25")
        .options(opts)
        .max_items(5)
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, 24);

    let mut vt = VtScreen::new(32, 12);
    vt.feed(&io.output());
    let dump = vt.dump();
    assert!(
        vt.scrollback.is_empty(),
        "short terminal overflowed into scrollback:\n{:?}\nscreen:\n{dump}",
        vt.scrollback
    );
    assert!(dump.contains("Option number 24"), "{dump}");
    assert!(!dump.contains("Option number 00"), "ghost item:\n{dump}");
    assert!(!dump.contains("..."), "ghost ellipsis:\n{dump}");
}

#[test]
fn vt_spinner_clear_leaves_zero_stray_guide_lines() {
    let buf = SharedBuf::default();
    let mut s =
        Spinner::with_output(buf.clone(), 40, true, true, true).delay(Duration::from_millis(10));
    s.start("Long spinning message that wraps across narrow terminal width");
    std::thread::sleep(Duration::from_millis(35));
    s.clear();

    let mut vt = VtScreen::new(40, 12);
    vt.feed(&buf.text());
    assert!(vt.cursor_visible, "cursor stayed hidden after clear");
    assert!(
        vt.all_lines().is_empty(),
        "spinner.clear() left stray output:\n{}",
        vt.dump()
    );
}

#[test]
fn vt_spinner_ci_mode_has_no_ansi_cursor_escapes() {
    let buf = SharedBuf::default();
    let mut s = Spinner::with_output(buf.clone(), 80, false, true, false)
        .ci(true)
        .delay(Duration::from_millis(10));
    s.start("Step 1");
    std::thread::sleep(Duration::from_millis(25));
    s.message("Step 2");
    std::thread::sleep(Duration::from_millis(25));
    s.stop("Done");
    let raw = buf.text();
    assert!(
        !raw.contains("\x1b[") && !raw.contains('\r'),
        "CI mode emitted cursor escapes: {raw:?}"
    );
    assert!(raw.contains("Step 1..."), "{raw}");
    assert!(raw.contains("Step 2..."), "{raw}");
    assert!(raw.contains("◇  Done\n"), "{raw}");
}

#[test]
fn vt_task_log_tty_clears_completely_on_success_even_with_wrapping_title_and_groups() {
    let buf = SharedBuf::default();
    let tl = TaskLog::with_output(
        "A very long task log title that wraps on narrow terminals",
        buf.clone(),
        30,
        true,
        true,
        true,
    )
    .limit(3);
    tl.message("first log line that is also pretty long and wraps");
    tl.message("second line");
    let g = tl.group("Subgroup");
    g.message("sub line 1");
    g.success("sub ok");
    tl.success("All finished");

    let mut vt = VtScreen::new(30, 20);
    vt.feed(&buf.text());
    let lines = vt.all_lines();
    assert_eq!(
        lines,
        vec!["│", "◆  All finished"],
        "ghost lines:\n{}",
        vt.dump()
    );
}

#[test]
fn vt_note_and_box_borders_align_across_widths_ansi_wide_chars_and_crlf() {
    for cols in [14usize, 24, 40, 80] {
        let mut nio = TestIo::new(Vec::new()).with_size(cols, 24).with_color(true);
        note_to(
            &mut nio,
            "line 1\r\n\tindented\r\n日本語 wide text\n\x1b[32mcolored line\x1b[0m",
            "Title\nIgnored",
            &NoteOptions::new(),
        )
        .unwrap();
        let plain = nio.plain_output();
        let box_lines: Vec<&str> = plain.lines().skip(1).collect();
        let expected_w = display_width(box_lines[0]);
        for line in &box_lines {
            assert_eq!(
                display_width(line),
                expected_w,
                "note border misaligned at cols={cols}:\n{plain}"
            );
            assert!(
                display_width(line) <= cols,
                "note overflowed cols={cols} (w={}):\n{plain}",
                display_width(line)
            );
        }

        let mut bio = TestIo::new(Vec::new()).with_size(cols, 24).with_color(true);
        box_to(
            &mut bio,
            "hello\r\n\t日本語\nworld",
            "Very Long Box Title Here",
            &BoxOptions::new()
                .content_align(BoxAlignment::Center)
                .title_align(BoxAlignment::Right)
                .width(BoxWidth::Auto)
                .rounded(true),
        )
        .unwrap();
        let bplain = bio.plain_output();
        let blines: Vec<&str> = bplain.lines().collect();
        let bw = display_width(blines[0]);
        for line in &blines {
            assert_eq!(
                display_width(line),
                bw,
                "box border misaligned at cols={cols}:\n{bplain}"
            );
            assert!(
                display_width(line) <= cols,
                "box overflowed cols={cols} (w={}):\n{bplain}",
                display_width(line)
            );
        }
    }

    let mut nan_io = TestIo::new(Vec::new()).with_size(40, 24);
    box_to(
        &mut nan_io,
        "nan guard",
        "title",
        &BoxOptions::new().width(BoxWidth::Fraction(f64::NAN)),
    )
    .unwrap();
    assert!(nan_io.plain_output().contains("nan guard"));
}

#[test]
fn vt_multiline_cancel_and_no_guide_error_render_cleanly() {
    let mut io = TestIo::new(b"line one\rline two\x03".to_vec()).with_size(40, 24);
    let res = multiline("Description").interact_with(&mut io);
    assert!(is_cancel(&res));
    cancel_to(&mut io, Some("Cancelled."), MessageOptions::new()).unwrap();

    let mut vt = VtScreen::new(40, 24);
    vt.feed(&io.output());
    let lines = vt.all_lines();
    assert_eq!(
        lines,
        vec![
            "│",
            "■  Description",
            "│  line one",
            "│  line two",
            "│",
            "└  Cancelled.",
        ],
        "broken cancel rail:\n{}",
        vt.dump()
    );

    let mut io2 = TestIo::new(b"\r\rvalid\r\r".to_vec()).with_size(40, 24);
    let res2 = multiline("No guide")
        .with_guide(false)
        .validate(|s| {
            if s.is_empty() {
                Err("Required".into())
            } else {
                Ok(())
            }
        })
        .interact_with(&mut io2)
        .unwrap();
    assert_eq!(res2, "valid");
    assert!(
        !io2.plain_output().contains('└'),
        "guide corner leaked when with_guide=false:\n{}",
        io2.plain_output()
    );
}

#[test]
fn vt_autocomplete_cancel_zero_matches_and_tab_complete() {
    let mut io = TestIo::new(b"zzz\x1b[A\x1b[B\t\r\x7f\x7f\x7fru\t\r".to_vec())
        .with_size(50, 20)
        .with_color(true);
    let picked = autocomplete("Crate")
        .options([
            OptionItem::new("serde", "serde"),
            OptionItem::new("rust", "rust-std"),
        ])
        .complete_on_tab(true)
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, "rust");

    let mut vt = VtScreen::new(50, 20);
    vt.feed(&io.output());
    assert_eq!(
        vt.all_lines(),
        vec!["│", "◇  Crate", "│  rust-std"],
        "ghost lines in autocomplete:\n{}",
        vt.dump()
    );

    let mut cio = TestIo::new(b"abc\x03".to_vec()).with_size(50, 20);
    assert!(is_cancel(
        &autocomplete("Search")
            .options([OptionItem::new("abc", "abc")])
            .interact_with(&mut cio)
    ));
    cancel_to(&mut cio, Some("Aborted."), MessageOptions::new()).unwrap();
    let mut cvt = VtScreen::new(50, 20);
    cvt.feed(&cio.output());
    assert_eq!(
        cvt.all_lines(),
        vec!["│", "■  Search", "│  abc", "│", "└  Aborted."],
        "broken autocomplete cancel rail:\n{}",
        cvt.dump()
    );
}

#[test]
fn vt_group_multiselect_narrow_wrapping_and_selectable_false() {
    let mut io = TestIo::new(b"\x1b[B \r".to_vec())
        .with_size(26, 20)
        .with_color(true);
    let picked = group_multiselect("Pick grouped items with a longer prompt title")
        .selectable_groups(false)
        .group_spacing(1)
        .group(
            "Group A",
            [
                OptionItem::new("a1", "Alpha option with long description"),
                OptionItem::new("a2", "Beta option"),
            ],
        )
        .group("Group B", [OptionItem::new("b1", "Gamma")])
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, vec!["a2"]);

    let mut vt = VtScreen::new(26, 20);
    vt.feed(&io.output());
    let dump = vt.dump();
    assert!(vt.scrollback.is_empty(), "overflowed:\n{dump}");
    assert!(!dump.contains("Group A"), "ghost group leaked:\n{dump}");
    assert!(dump.contains("Beta option"), "{dump}");
}

#[test]
fn vt_date_all_formats_inline_errors_and_clear_redraw() {
    let mut io = TestIo::new(b"02292025\x7f4\r".to_vec())
        .with_size(50, 20)
        .with_color(true);
    let d = date("Birthday")
        .format(DateFormat::Mdy)
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(d, DateValue::new(2024, 2, 29).unwrap());
    assert!(
        io.plain_output()
            .contains("There are only 28 days in February")
    );

    let mut vt = VtScreen::new(50, 20);
    vt.feed(&io.output());
    assert_eq!(
        vt.all_lines(),
        vec!["│", "◇  Birthday", "│  02/29/2024"],
        "date ghost line:\n{}",
        vt.dump()
    );

    let mut io_dmy = TestIo::new(b"15082026\r".to_vec());
    let d2 = date("EU date")
        .format(DateFormat::DmyDot)
        .interact_with(&mut io_dmy)
        .unwrap();
    assert_eq!(d2, DateValue::new(2026, 8, 15).unwrap());
    assert!(io_dmy.plain_output().contains("15.08.2026"));
}

#[test]
fn vt_select_key_password_and_progress_clean_screens() {
    let mut io = TestIo::new(b"\x1b[B\r".to_vec()).with_size(40, 16);
    let k = select_key("Mode")
        .option(SelectKeyOption::new("a", "alpha", "Alpha"))
        .option(SelectKeyOption::new("b", "beta", "Beta"))
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(k, "beta");
    let mut vt = VtScreen::new(40, 16);
    vt.feed(&io.output());
    assert_eq!(vt.all_lines(), vec!["│", "◇  Mode", "│  Beta"]);

    let mut pio = TestIo::new(b"short\rlongenough\r".to_vec())
        .with_size(40, 16)
        .with_color(true);
    let pw = password("Token")
        .clear_on_error(true)
        .validate(|s| {
            if s.len() < 8 {
                Err("Too short".into())
            } else {
                Ok(())
            }
        })
        .interact_with(&mut pio)
        .unwrap();
    assert_eq!(pw, "longenough");
    let mut pvt = VtScreen::new(40, 16);
    pvt.feed(&pio.output());
    assert_eq!(pvt.all_lines(), vec!["│", "◇  Token", "│  ▪▪▪▪▪▪▪▪▪▪"]);

    let pbuf = SharedBuf::default();
    let mut pr = Progress::with_output(pbuf.clone(), 28, true, true, true)
        .style(ProgressStyle::Heavy)
        .max(4)
        .size(20)
        .delay(Duration::from_millis(10));
    pr.start("Sync");
    std::thread::sleep(Duration::from_millis(25));
    pr.advance(2, Some("Half"));
    std::thread::sleep(Duration::from_millis(25));
    pr.stop("Synced");
    let mut bar_vt = VtScreen::new(28, 12);
    bar_vt.feed(&pbuf.text());
    assert_eq!(
        bar_vt.all_lines(),
        vec!["│", "◇  Synced"],
        "progress ghost lines:\n{}",
        bar_vt.dump()
    );
}

#[test]
fn limit_options_tiny_terminal_never_exceeds_available_rows() {
    let items: Vec<String> = (0..15).map(|i| format!("item {i}")).collect();
    let out = limit_options(LimitOptionsParams {
        options: &items,
        cursor: 7,
        style: |s, _| s.clone(),
        max_items: None,
        column_padding: 0,
        row_padding: 6,
        columns: 40,
        rows: 8,
        color: false,
    });
    assert!(
        out.len() <= 2,
        "expected <= 2 rows, got {}: {out:?}",
        out.len()
    );
    assert!(out.iter().any(|l| l == "item 7"), "{out:?}");

    let tiny = limit_options(LimitOptionsParams {
        options: &items,
        cursor: 7,
        style: |s, _| s.clone(),
        max_items: None,
        column_padding: 0,
        row_padding: 10,
        columns: 40,
        rows: 6,
        color: false,
    });
    assert_eq!(tiny, vec!["item 7"]);
}

#[test]
fn edge_cases_empty_and_all_disabled_do_not_panic() {
    let mut io = TestIo::new(b"\r".to_vec());
    assert!(select::<&str>("Empty").interact_with(&mut io).is_err());

    let mut io2 = TestIo::new(b"\r".to_vec());
    assert!(
        select("All disabled")
            .option(OptionItem::new("a", "A").disabled(true))
            .interact_with(&mut io2)
            .is_err()
    );

    let mut io3 = TestIo::new(b"\r".to_vec());
    let ms = multiselect::<&str>("Empty multi")
        .required(false)
        .interact_with(&mut io3)
        .unwrap();
    assert_eq!(ms, Vec::<&str>::new());

    let mut io4 = TestIo::new(b"\r".to_vec());
    let gm = group_multiselect::<&str>("Empty group")
        .required(false)
        .interact_with(&mut io4)
        .unwrap();
    assert_eq!(gm, Vec::<&str>::new());

    let mut io5 = TestIo::new(b"\r".to_vec());
    let am = autocomplete_multiselect::<&str>("Empty auto multi")
        .interact_with(&mut io5)
        .unwrap();
    assert_eq!(am, Vec::<&str>::new());

    let mut sio = TestIo::new(Vec::new()).with_size(12, 12);
    log::message_to(&mut sio, "", &LogOptions::new()).unwrap();
    stream::message_to(&mut sio, ["", "a\nb\r\nc"], &LogOptions::new()).unwrap();
    assert!(sio.plain_output().contains('a'));
    let _ = Key::Escape;
}

#[test]
fn vt_exact_column_boundary_grow_and_shrink_no_ghosts() {
    let exact21 = "123456789012345678901";
    let mut keys = Vec::new();
    keys.extend_from_slice(exact21.as_bytes());
    keys.extend_from_slice(b"XYZ\x7f\x7f\x7f\x7f\r");
    let mut io = TestIo::new(keys).with_size(24, 16).with_color(true);
    let val = text("Exact").interact_with(&mut io).unwrap();
    assert_eq!(val, "12345678901234567890");

    let mut vt = VtScreen::new(24, 16);
    vt.feed(&io.output());
    assert!(vt.scrollback.is_empty(), "scrollback: {:?}", vt.scrollback);
    assert_eq!(
        vt.all_lines(),
        vec!["│", "◇  Exact", "│  12345678901234567890"],
        "ghosts:\n{}",
        vt.dump()
    );
}

#[test]
fn vt_autocomplete_narrow_short_28x11_never_scrolls() {
    let mut keys = Vec::new();
    for _ in 0..12 {
        keys.extend_from_slice(b"\x1b[B");
    }
    keys.extend_from_slice(b"15\r");
    let mut io = TestIo::new(keys).with_size(28, 11).with_color(true);
    let opts: Vec<OptionItem<usize>> = (0..20)
        .map(|i| OptionItem::new(i, format!("package-item-{i:02}-long-name")))
        .collect();
    let picked = autocomplete("Choose package name")
        .options(opts)
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, 15);

    let mut vt = VtScreen::new(28, 11);
    vt.feed(&io.output());
    assert!(
        vt.scrollback.is_empty(),
        "narrow autocomplete overflowed into scrollback: {:?}\nscreen:\n{}",
        vt.scrollback,
        vt.dump()
    );
    assert!(vt.dump().contains("package-item-15-long-name"));
}

#[test]
fn vt_spinner_instant_stop_drop_and_clear_then_warn() {
    let buf = SharedBuf::default();
    {
        let mut s = Spinner::with_output(buf.clone(), 40, false, true, true);
        s.start("Immediate drop");
    }
    let mut vt = VtScreen::new(40, 12);
    vt.feed(&buf.text());
    assert!(vt.cursor_visible);
    assert!(
        vt.all_lines().is_empty(),
        "drop left output:\n{}",
        vt.dump()
    );

    let buf2 = SharedBuf::default();
    let mut s2 = Spinner::with_output(buf2.clone(), 40, false, true, true);
    s2.start("Instant stop");
    s2.stop("Finished immediately");
    let mut vt2 = VtScreen::new(40, 12);
    vt2.feed(&buf2.text());
    assert_eq!(vt2.all_lines(), vec!["│", "◇  Finished immediately"]);

    let buf3 = SharedBuf::default();
    let mut s3 =
        Spinner::with_output(buf3.clone(), 40, false, true, true).delay(Duration::from_millis(10));
    s3.start("Trying service");
    std::thread::sleep(Duration::from_millis(25));
    s3.clear();
    let mut warn_io = TestIo::new(Vec::new()).with_size(40, 12);
    log::warn_to(&mut warn_io, "Service unavailable", &LogOptions::new()).unwrap();
    let combined = format!("{}{}", buf3.text(), warn_io.output());
    let mut vt3 = VtScreen::new(40, 12);
    vt3.feed(&combined);
    assert_eq!(
        vt3.all_lines(),
        vec!["│", "▲  Service unavailable"],
        "double guide bar after clear:\n{}",
        vt3.dump()
    );
}

#[test]
fn vt_non_tty_never_emits_cursor_up_or_erase_escapes() {
    let mut io = TestIo::new(b"\x1b[B\r".to_vec()).with_tty(false);
    let picked = select("Pipe test")
        .option(OptionItem::new("a", "A"))
        .option(OptionItem::new("b", "B"))
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, "b");
    assert!(
        !io.output().contains("\x1b["),
        "non-TTY emitted ANSI escapes: {:?}",
        io.output()
    );
}

#[test]
fn vt_task_log_error_retains_full_log_and_strips_destructive_ansi() {
    let buf = SharedBuf::default();
    let tl = TaskLog::with_output("Build", buf.clone(), 40, false, true, true)
        .limit(2)
        .retain_log(true);
    tl.message("step 1\x1b[2J\x1b[H");
    tl.message_raw("partA");
    tl.message_raw("+partB");
    tl.message("step 3");
    tl.error("Build failed");

    let mut vt = VtScreen::new(40, 20);
    vt.feed(&buf.text());
    let dump = vt.dump();
    assert!(dump.contains("■  Build failed"), "{dump}");
    assert!(dump.contains("step 1"), "{dump}");
    assert!(dump.contains("partA+partB"), "{dump}");
    assert!(dump.contains("step 3"), "{dump}");
    assert!(!dump.contains("◇  Build"), "old title leaked:\n{dump}");
}

#[test]
fn vt_text_ctrl_editing_and_multiline_cursor_motion() {
    let mut io = TestIo::new(b"hello world\x17rust\x01!\x05?\r".to_vec()).with_size(40, 12);
    let res = text("Edit").interact_with(&mut io).unwrap();
    assert_eq!(res, "!hello rust?");

    let mut mio = TestIo::new(b"abcd\ref\x1b[A\x1b[CX\x1b[BY\r\r".to_vec()).with_size(40, 12);
    let mres = multiline("Lines").interact_with(&mut mio).unwrap();
    assert_eq!(mres, "abcXd\nefY");

    let mut mvt = VtScreen::new(40, 12);
    mvt.feed(&mio.output());
    assert_eq!(
        mvt.all_lines(),
        vec!["│", "◇  Lines", "│  abcXd", "│  efY"],
        "multiline ghosts:\n{}",
        mvt.dump()
    );
}
