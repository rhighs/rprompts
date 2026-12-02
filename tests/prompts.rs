#![allow(clippy::unwrap_used, missing_docs)]

use std::fs;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rprompts::{
    Action, BoxAlignment, BoxOptions, BoxWidth, DateFormat, DateValue, Key, LogOptions,
    MessageOptions, NoteOptions, OptionItem, Progress, ProgressStyle, PromptError, SelectKeyOption,
    SettingsUpdate, Spinner, SpinnerIndicator, State, TaskLog, TestIo, autocomplete,
    autocomplete_multiselect, box_to, cancel_to, confirm, date, days_in_month, group,
    group_multiselect, intro_to, is_action_key, is_cancel, is_leap_year, log, multiline,
    multiselect, note_to, outro_to, password, path, reset_settings, select, select_key, settings,
    stream, text, update_settings,
};

#[derive(Clone, Default)]
struct SharedBuf(Arc<Mutex<Vec<u8>>>);

impl SharedBuf {
    fn text(&self) -> String {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&guard).into_owned()
    }
}

impl Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        guard.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn intro_outro_cancel_and_ascii_fallback() {
    let mut io = TestIo::new(Vec::new());
    intro_to(&mut io, "create-my-app", MessageOptions::new()).unwrap();
    outro_to(&mut io, "You're all set!", MessageOptions::new()).unwrap();
    cancel_to(&mut io, Some("Aborted."), MessageOptions::new()).unwrap();
    let out = io.output();
    assert!(out.contains("┌  create-my-app\n"), "{out}");
    assert!(out.contains("│\n└  You're all set!\n\n"), "{out}");
    assert!(out.contains("└  Aborted.\n\n"), "{out}");

    let mut ascii = TestIo::new(Vec::new()).with_unicode(false);
    intro_to(&mut ascii, "ascii-mode", MessageOptions::new()).unwrap();
    outro_to(&mut ascii, "done", MessageOptions::new()).unwrap();
    let aout = ascii.output();
    assert!(aout.contains("T  ascii-mode\n"), "{aout}");
    assert!(aout.contains("|\n—  done\n\n"), "{aout}");

    let mut no_guide = TestIo::new(Vec::new());
    intro_to(
        &mut no_guide,
        "plain",
        MessageOptions::new().with_guide(false),
    )
    .unwrap();
    assert_eq!(no_guide.output(), "plain\n");
}

#[test]
fn log_and_stream_formatting() {
    let mut io = TestIo::new(Vec::new()).with_size(24, 24);
    let opts = LogOptions::new();
    log::info_to(&mut io, "Line one\nLine two", &opts).unwrap();
    log::success_to(&mut io, "Built", &opts).unwrap();
    log::step_to(&mut io, "Step ok", &opts).unwrap();
    log::warn_to(&mut io, "Heads up", &opts).unwrap();
    log::error_to(&mut io, "Boom", &opts).unwrap();
    let out = io.output();
    assert!(out.contains("●  Line one\n│  Line two\n"), "{out}");
    assert!(out.contains("◆  Built\n"), "{out}");
    assert!(out.contains("◇  Step ok\n"), "{out}");
    assert!(out.contains("▲  Heads up\n"), "{out}");
    assert!(out.contains("■  Boom\n"), "{out}");

    let mut sio = TestIo::new(Vec::new()).with_size(20, 24);
    stream::message_to(
        &mut sio,
        ["hello ", "world ", "streaming ", "chunks!"],
        &opts,
    )
    .unwrap();
    let sout = sio.output();
    assert!(sout.contains("│  hello world "), "{sout}");
    assert!(sout.contains("\n│  "), "{sout}");
}

#[test]
fn note_and_box_rendering() {
    let mut io = TestIo::new(Vec::new()).with_size(60, 24);
    note_to(
        &mut io,
        "cd my-app\ncargo run",
        "Next steps.",
        &NoteOptions::new(),
    )
    .unwrap();
    let out = io.output();
    assert!(out.contains("◇  Next steps."), "{out}");
    assert!(out.contains("╭") || out.contains("╮"), "{out}");
    assert!(out.contains("├"), "{out}");
    assert!(out.contains("cd my-app"), "{out}");
    assert!(out.contains("cargo run"), "{out}");

    let mut bio = TestIo::new(Vec::new()).with_size(50, 24);
    box_to(
        &mut bio,
        "Hello Clack!",
        "Greeting",
        &BoxOptions::new()
            .content_align(BoxAlignment::Center)
            .title_align(BoxAlignment::Center)
            .width(BoxWidth::Auto)
            .rounded(true),
    )
    .unwrap();
    let bout = bio.output();
    assert!(bout.contains("╭"), "{bout}");
    assert!(bout.contains("Greeting"), "{bout}");
    assert!(bout.contains("Hello Clack!"), "{bout}");
    assert!(bout.contains("╯"), "{bout}");

    let mut sq = TestIo::new(Vec::new()).with_size(40, 24);
    box_to(
        &mut sq,
        "Square content",
        "Very Long Title That Should Be Truncated Here",
        &BoxOptions::new()
            .rounded(false)
            .width(BoxWidth::Fraction(0.6))
            .with_guide(false),
    )
    .unwrap();
    let sqout = sq.output();
    assert!(sqout.contains("┌"), "{sqout}");
    assert!(sqout.contains("..."), "{sqout}");
    assert!(sqout.contains("┘"), "{sqout}");
}

#[test]
fn spinner_and_progress_lifecycle() {
    let buf = SharedBuf::default();
    let mut s = Spinner::with_output(buf.clone(), 80, false, true, true)
        .indicator(SpinnerIndicator::Timer)
        .delay(Duration::from_millis(10));
    s.start("Working...");
    std::thread::sleep(Duration::from_millis(25));
    s.message("Almost done...");
    std::thread::sleep(Duration::from_millis(20));
    s.stop("Finished");
    assert!(!s.is_cancelled());
    let out = buf.text();
    assert!(out.contains("◇  Finished [0s]\n"), "{out}");

    let abuf = SharedBuf::default();
    let mut acc = Spinner::with_output(abuf.clone(), 80, false, true, false).accessible(true);
    acc.start("Fetching");
    acc.cancel("Stopped");
    assert!(acc.is_cancelled());
    let aout = abuf.text();
    assert!(aout.contains("Fetching\nStopped\n"), "{aout}");

    let pbuf = SharedBuf::default();
    let mut p = Progress::with_output(pbuf.clone(), 80, false, true, true)
        .style(ProgressStyle::Block)
        .max(10)
        .size(10)
        .delay(Duration::from_millis(10));
    p.start("Downloading");
    p.advance(5, Some("Halfway"));
    assert_eq!(
        p.draw_progress(State::Active, "Halfway"),
        "██████████ Halfway"
    );
    p.stop("Downloaded");
    assert!(pbuf.text().contains("◇  Downloaded\n"));

    let cp = Progress::with_output(SharedBuf::default(), 80, true, true, true)
        .style(ProgressStyle::Heavy)
        .max(10)
        .size(4);
    let bar = cp.draw_progress(State::Submit, "Done");
    assert!(
        bar.contains("\x1b[32m"),
        "expected green submit style: {bar:?}"
    );
    assert!(
        bar.contains("\x1b[2m"),
        "expected dim inactive segment: {bar:?}"
    );
}

#[test]
fn task_log_retains_on_error_and_clears_on_success() {
    let buf = SharedBuf::default();
    let tl = TaskLog::with_output("Installing deps", buf.clone(), 80, false, true, false)
        .limit(2)
        .retain_log(true);
    tl.message("line 1");
    tl.message("line 2\x1b[2A\x1b[2K");
    tl.message("line 3");
    let grp = tl.group("Build");
    grp.message("compiling");
    grp.error("compile failed");
    tl.error("Install failed");
    let out = buf.text();
    assert!(out.contains("◇  Installing deps"), "{out}");
    assert!(out.contains("■  Install failed"), "{out}");
    assert!(
        out.contains("line 1"),
        "retained lines should appear on error: {out}"
    );
    assert!(out.contains("line 3"), "{out}");
    assert!(
        !out.contains("\x1b[2A"),
        "destructive ANSI must be stripped"
    );

    let ok_buf = SharedBuf::default();
    let ok_tl = TaskLog::with_output("Lint", ok_buf.clone(), 80, false, true, false);
    ok_tl.message("checking files");
    ok_tl.success("All good");
    let ok_out = ok_buf.text();
    assert!(ok_out.contains("◆  All good"), "{ok_out}");
    assert!(
        !ok_out.contains("checking files"),
        "success hides log by default: {ok_out}"
    );
}

#[test]
fn text_prompt_cursor_validation_default_and_cancel() {
    // Type "hi", fail validation, backspace x2, type "rust", left, left, insert "!", enter => "ru!st"
    let mut io = TestIo::new(b"hi\r\x7f\x7frust\x1b[D\x1b[D!\r".to_vec());
    let res = text("Project name?")
        .placeholder("my-app")
        .validate(|v| {
            if v.len() < 4 {
                Err("Too short".to_owned())
            } else {
                Ok(())
            }
        })
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(res, "ru!st");
    assert!(io.plain_output().contains("Too short"));
    assert!(io.plain_output().contains("◇  Project name?"));

    // Empty enter returns default_value
    let mut io_def = TestIo::new(b"\r".to_vec());
    let def = text("Dir?")
        .default_value("./app")
        .interact_with(&mut io_def)
        .unwrap();
    assert_eq!(def, "./app");

    // Ctrl-C cancels
    let mut io_cancel = TestIo::new(b"abc\x03".to_vec());
    let cancelled = text("Cancel me").interact_with(&mut io_cancel);
    assert!(is_cancel(&cancelled));
}

#[test]
fn multiline_double_enter_and_show_submit() {
    // Double Enter submits after two lines
    let mut io = TestIo::new(b"first line\rsecond line\r\r".to_vec());
    let res = multiline("Bio?").interact_with(&mut io).unwrap();
    assert_eq!(res, "first line\nsecond line");

    // show_submit mode: Enter inserts newline, Tab focuses [ submit ], Enter submits
    let mut io2 = TestIo::new(b"a\rb\t\r".to_vec());
    let res2 = multiline("Notes?")
        .show_submit(true)
        .interact_with(&mut io2)
        .unwrap();
    assert_eq!(res2, "a\nb");
    assert!(io2.plain_output().contains("[ submit ]"));
}

#[test]
fn password_masks_and_clears_on_error() {
    let mut io = TestIo::new(b"bad\rsecret123\r".to_vec());
    let res = password("API token?")
        .mask("*")
        .clear_on_error(true)
        .validate(|s| {
            if s.len() < 6 {
                Err("Must be at least 6 chars".to_owned())
            } else {
                Ok(())
            }
        })
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(res, "secret123");
    let out = io.plain_output();
    assert!(
        !out.contains("secret123"),
        "plaintext password leaked into output: {out}"
    );
    assert!(out.contains("*********"), "{out}");
}

#[test]
fn confirm_horizontal_vertical_and_shortcuts() {
    let mut io = TestIo::new(b"n\r".to_vec());
    let res = confirm("Continue?")
        .initial_value(true)
        .interact_with(&mut io)
        .unwrap();
    assert!(!res);

    let mut io2 = TestIo::new(b"\x1b[B\r".to_vec());
    let res2 = confirm("Proceed?")
        .active("Sure")
        .inactive("Nope")
        .vertical(true)
        .initial_value(true)
        .interact_with(&mut io2)
        .unwrap();
    assert!(!res2);
    assert!(io2.plain_output().contains("Nope"));
}

#[test]
fn select_skips_disabled_and_uses_initial_value() {
    // Options: [0: disabled, 1: ts, 2: disabled, 3: rust]. Initial = rust, Up skips 2 -> lands on 1 (ts).
    let mut io = TestIo::new(b"\x1b[A\r".to_vec());
    let picked = select("Pick language")
        .option(OptionItem::new("c", "C").disabled(true))
        .option(OptionItem::new("ts", "TypeScript").hint("fast"))
        .option(OptionItem::new("java", "Java").disabled(true))
        .option(OptionItem::new("rust", "Rust").hint("zero deps"))
        .initial_value("rust")
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, "ts");
}

#[test]
fn select_key_direct_shortcut_and_case_sensitivity() {
    let mut io = TestIo::new(b"R".to_vec());
    let picked = select_key("Action?")
        .option(SelectKeyOption::new("c", "create", "Create file"))
        .option(SelectKeyOption::new("r", "remove", "Remove file"))
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, "remove");

    // Case sensitive ignores lowercase 'a', accepts 'A'
    let mut io2 = TestIo::new(b"aA".to_vec());
    let picked2 = select_key("Case test")
        .case_sensitive(true)
        .option(SelectKeyOption::new("A", "upper", "Uppercase A"))
        .interact_with(&mut io2)
        .unwrap();
    assert_eq!(picked2, "upper");
}

#[test]
fn multiselect_validation_toggle_and_all_shortcut() {
    // Enter on empty triggers required error, then 'a' selects all non-disabled, Enter submits
    let mut io = TestIo::new(b"\ra\r".to_vec());
    let picked = multiselect("Tools?")
        .option(OptionItem::new("fmt", "rustfmt"))
        .option(OptionItem::new("clippy", "clippy"))
        .option(OptionItem::new("legacy", "legacy").disabled(true))
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, vec!["fmt", "clippy"]);
    assert!(
        io.plain_output()
            .contains("Please select at least one option.")
    );
}

#[test]
fn group_multiselect_toggles_whole_group() {
    // Cursor starts on group header "Frontend"; Space toggles all Frontend items, Enter submits.
    let mut io = TestIo::new(b" \r".to_vec());
    let picked = group_multiselect("Stack?")
        .group(
            "Frontend",
            [
                OptionItem::new("react", "React"),
                OptionItem::new("solid", "Solid"),
            ],
        )
        .group("Backend", [OptionItem::new("rust", "Rust")])
        .group_spacing(1)
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, vec!["react", "solid"]);
    assert!(io.plain_output().contains("└ "));
}

#[test]
fn autocomplete_and_autocomplete_multiselect() {
    // Type "ru" -> narrows to Rust, Enter submits
    let mut io = TestIo::new(b"ru\r".to_vec());
    let picked = autocomplete("Framework?")
        .placeholder("Type to search...")
        .options([
            OptionItem::new("next", "Next.js"),
            OptionItem::new("rust", "Rust Axum").hint("fast"),
            OptionItem::new("remix", "Remix"),
        ])
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, "rust");
    assert!(io.plain_output().contains("(1 match)"));

    // Multi-select: type "a", Tab selects Astro, backspace, type "s", Tab selects SvelteKit, Enter submits
    let mut mio = TestIo::new(b"a\t\x7fsve\t\r".to_vec());
    let picked_multi = autocomplete_multiselect("Frameworks?")
        .options([
            OptionItem::new("astro", "Astro"),
            OptionItem::new("svelte", "SvelteKit"),
            OptionItem::new("next", "Next.js"),
        ])
        .required(true)
        .interact_with(&mut mio)
        .unwrap();
    assert_eq!(picked_multi, vec!["astro", "svelte"]);
    assert!(mio.plain_output().contains("2 items selected"));
}

#[test]
fn path_prompt_discovers_real_files_and_directories() {
    let dir = std::env::temp_dir().join(format!("rprompts_path_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("alpha_dir")).unwrap();
    fs::write(dir.join("beta_file.txt"), b"hello").unwrap();

    // Directory-only mode with trailing slash suggests alpha_dir
    let dir_slash = format!("{}/", dir.display());
    let mut io = TestIo::new(b"\r".to_vec());
    let picked_dir = path("Pick folder")
        .directory(true)
        .initial_value(&dir_slash)
        .interact_with(&mut io)
        .unwrap();
    assert!(picked_dir.ends_with("alpha_dir"), "{picked_dir}");

    // File + dir mode: Down selects beta_file.txt
    let mut io2 = TestIo::new(b"\x1b[B\r".to_vec());
    let picked_file = path("Pick file")
        .directory(false)
        .initial_value(&dir_slash)
        .interact_with(&mut io2)
        .unwrap();
    assert!(picked_file.ends_with("beta_file.txt"), "{picked_file}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn date_prompt_digits_leap_year_and_bounds() {
    assert!(is_leap_year(2024));
    assert!(!is_leap_year(2025));
    assert_eq!(days_in_month(2024, 2), 29);
    assert_eq!(days_in_month(2025, 2), 28);

    // Enter 2024-02-29 directly (auto-advances across yyyy -> mm -> dd)
    let mut io = TestIo::new(b"20240229\r".to_vec());
    let picked = date("Pick leap day")
        .format(DateFormat::Ymd)
        .min_date(DateValue::new(2020, 1, 1).unwrap())
        .max_date(DateValue::new(2030, 12, 31).unwrap())
        .interact_with(&mut io)
        .unwrap();
    assert_eq!(picked, DateValue::new(2024, 2, 29).unwrap());

    // Entering below min_date shows error, then Up on year fixes it
    let mut io2 = TestIo::new(b"20190510\r\x1b[D\x1b[D\x1b[A\r".to_vec());
    let picked2 = date("After 2020")
        .min_date(DateValue::new(2020, 1, 1).unwrap())
        .interact_with(&mut io2)
        .unwrap();
    assert_eq!(picked2, DateValue::new(2020, 5, 10).unwrap());
    assert!(
        io2.plain_output()
            .contains("Date must be on or after 2020-01-01")
    );
}

#[test]
fn group_invokes_on_cancel_with_completed_steps() {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_cb = Arc::clone(&seen);
    let mut io1 = TestIo::new(b"rprompts\r".to_vec());
    let mut io2 = TestIo::new(b"\x03".to_vec());

    let res = group(
        |g| {
            let name = g.step("name", text("Name?").interact_with(&mut io1))?;
            let ok = g.step("confirm", confirm("Sure?").interact_with(&mut io2))?;
            Ok((name, ok))
        },
        move |completed| {
            let mut guard = seen_cb.lock().unwrap_or_else(PoisonError::into_inner);
            *guard = completed.to_vec();
        },
    );

    assert!(matches!(res, Err(PromptError::Cancelled)));
    assert_eq!(*seen.lock().unwrap(), vec!["name".to_owned()]);
}

#[test]
fn global_settings_aliases_and_messages() {
    reset_settings();
    update_settings(
        SettingsUpdate::new()
            .alias("w", Action::Up)
            .cancel_message("Custom cancel"),
    );
    assert!(is_action_key(Key::Char('w'), Action::Up));
    assert!(is_action_key(Key::Char('k'), Action::Up));
    assert_eq!(settings().messages.cancel, "Custom cancel");
    reset_settings();
    assert_eq!(settings().messages.cancel, "Canceled");
}
