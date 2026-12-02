//! Comprehensive showcase exercising every component in `rprompts`.

use std::thread;
use std::time::Duration;

use rprompts::{
    BoxAlignment, BoxOptions, BoxWidth, DateFormat, DateValue, OptionItem, ProgressStyle,
    SelectKeyOption, SpinnerIndicator, Style, Task, autocomplete, autocomplete_multiselect,
    box_with, cancel, confirm, date, group_multiselect, intro, is_cancel, log, multiline,
    multiselect, note, outro, password, path, progress, select, select_key, spinner, stream,
    style_text, task_log, tasks, text,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    intro(style_text(
        &[Style::BgCyan, Style::Black],
        " rprompts showcase ",
    ))?;

    box_with(
        "Every @clack/prompts component in pure std Rust.\nZero dependencies. Zero unsafe.",
        "rprompts v0.1",
        &BoxOptions::new()
            .content_align(BoxAlignment::Center)
            .title_align(BoxAlignment::Center)
            .width(BoxWidth::Auto)
            .rounded(true),
    )?;

    log::info("Starting interactive walkthrough")?;
    log::step("Zero external crates linked")?;
    stream::info([
        "Streaming ",
        "tokens ",
        "cleanly ",
        "along ",
        "the ",
        "guide ",
        "rail.",
    ])?;

    macro_rules! unwrap_or_cancel {
        ($expr:expr) => {{
            let res = $expr;
            if is_cancel(&res) {
                cancel("Showcase cancelled.")?;
                return Ok(());
            }
            res?
        }};
    }

    let name = unwrap_or_cancel!(
        text("What is your name?")
            .placeholder("Ada Lovelace")
            .default_value("Ada Lovelace")
            .interact()
    );

    let _secret = unwrap_or_cancel!(
        password("Enter a demo secret (masked)")
            .clear_on_error(true)
            .validate(|v| {
                if v.is_empty() {
                    Err("Cannot be empty".into())
                } else {
                    Ok(())
                }
            })
            .interact()
    );

    let _bio = unwrap_or_cancel!(
        multiline("Write a short note (Tab to submit)")
            .placeholder("Line 1...")
            .show_submit(true)
            .interact()
    );

    let _lang = unwrap_or_cancel!(
        select("Primary language?")
            .option(OptionItem::new("rust", "Rust").hint("fast & safe"))
            .option(OptionItem::new("ts", "TypeScript"))
            .option(OptionItem::new("go", "Go"))
            .option(
                OptionItem::new("cobol", "COBOL")
                    .disabled(true)
                    .hint("deprecated")
            )
            .interact()
    );

    let _shortcut = unwrap_or_cancel!(
        select_key("Quick action?")
            .option(SelectKeyOption::new("b", "build", "Build release"))
            .option(SelectKeyOption::new("t", "test", "Run test suite"))
            .option(SelectKeyOption::new("d", "deploy", "Deploy").hint("prod"))
            .interact()
    );

    let _checks = unwrap_or_cancel!(
        multiselect("Enable checks?")
            .option(OptionItem::new("fmt", "rustfmt"))
            .option(OptionItem::new("clippy", "clippy"))
            .option(OptionItem::new("doc", "rustdoc"))
            .initial_values(["fmt", "clippy"])
            .interact()
    );

    let _stack = unwrap_or_cancel!(
        group_multiselect("Pick your stack")
            .group(
                "Frontend",
                [
                    OptionItem::new("react", "React"),
                    OptionItem::new("svelte", "Svelte"),
                ],
            )
            .group(
                "Backend",
                [
                    OptionItem::new("axum", "Axum"),
                    OptionItem::new("actix", "Actix Web"),
                ],
            )
            .group_spacing(1)
            .interact()
    );

    let _crate_pick = unwrap_or_cancel!(
        autocomplete("Search a framework")
            .placeholder("Type to filter...")
            .options([
                OptionItem::new("next", "Next.js").hint("React"),
                OptionItem::new("astro", "Astro").hint("Content"),
                OptionItem::new("svelte", "SvelteKit").hint("Compiler"),
                OptionItem::new("dioxus", "Dioxus").hint("Rust UI"),
                OptionItem::new("leptos", "Leptos").hint("Rust WASM"),
            ])
            .max_items(5)
            .interact()
    );

    let _targets = unwrap_or_cancel!(
        autocomplete_multiselect("Select deploy targets")
            .placeholder("Filter targets...")
            .options([
                OptionItem::new("linux", "Linux x86_64"),
                OptionItem::new("macos", "macOS Apple Silicon"),
                OptionItem::new("windows", "Windows x86_64"),
                OptionItem::new("wasm", "WebAssembly"),
            ])
            .interact()
    );

    let _picked_path = unwrap_or_cancel!(path("Pick a file or directory").interact());

    let _release_date = unwrap_or_cancel!(
        date("Target release date")
            .format(DateFormat::Ymd)
            .initial_value(DateValue {
                year: 2026,
                month: 12,
                day: 2,
            })
            .interact()
    );

    let run_progress = unwrap_or_cancel!(confirm("Run progress & tasks demo?").interact());
    if run_progress {
        let mut s = spinner().indicator(SpinnerIndicator::Timer);
        s.start("Warming up");
        thread::sleep(Duration::from_millis(400));
        s.stop("Warmed up");

        let mut p = progress().style(ProgressStyle::Heavy).max(10).size(30);
        p.start("Uploading artifacts");
        for step in 1..=10 {
            thread::sleep(Duration::from_millis(50));
            p.advance(1, Some(&format!("Chunk {step}/10")));
        }
        p.stop("Artifacts uploaded");

        tasks(vec![
            Task::new("Checking workspace", |msg| {
                thread::sleep(Duration::from_millis(200));
                msg("All crates clean");
                Some("Workspace checked".to_owned())
            }),
            Task::new("Skipped task", |_| None).enabled(false),
        ]);

        let tl = task_log("Running build script").limit(4);
        tl.message("compiling core...");
        thread::sleep(Duration::from_millis(120));
        tl.message("linking binary...");
        thread::sleep(Duration::from_millis(120));
        tl.success("Build script finished");
    }

    note(format!("Thanks for trying rprompts, {name}!"), "Done")?;
    outro("All components verified.")?;
    Ok(())
}
