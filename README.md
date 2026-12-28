# rprompts

Zero-dependency Rust port of `@clack/prompts`. Pure `std`, `#![forbid(unsafe_code)]`.

![the basic example](https://raw.githubusercontent.com/rhighs/rprompts/HEAD/assets/demo.gif)

Run it with `cargo run --example basic`.

## Install

```toml
[dependencies]
rprompts = "0.1"
```

## Basics

### Intro and outro

```rust
use rprompts::{intro, outro};

intro("create-app")?;
outro("Done.")?;
```

### Cancellation

```rust
use rprompts::{cancel, is_cancel, text};

let value = text("Project name").interact();
if is_cancel(&value) {
    cancel("Operation cancelled.")?;
    return Ok(());
}
let value = value?;
```

### Text

```rust
use rprompts::text;

let meaning = text("Project directory")
    .placeholder("./my-app")
    .default_value("./my-app")
    .validate(|v| {
        if v.trim().is_empty() {
            Err("Value is required.".into())
        } else {
            Ok(())
        }
    })
    .interact()?;
```

### Password

```rust
use rprompts::password;

let secret = password("API token")
    .clear_on_error(true)
    .validate(|v| {
        if v.len() < 8 {
            Err("Minimum 8 characters.".into())
        } else {
            Ok(())
        }
    })
    .interact()?;
```

### Multiline

```rust
use rprompts::multiline;

let body = multiline("Commit message")
    .placeholder("Summary...")
    .show_submit(true)
    .interact()?;
```

### Confirm

```rust
use rprompts::confirm;

let proceed = confirm("Install dependencies?")
    .initial_value(true)
    .interact()?;
```

### Select

```rust
use rprompts::{OptionItem, select};

let lang = select("Language")
    .option(OptionItem::new("rust", "Rust").hint("zero deps"))
    .option(OptionItem::new("ts", "TypeScript"))
    .option(OptionItem::new("go", "Go"))
    .interact()?;
```

### Select key

```rust
use rprompts::{SelectKeyOption, select_key};

let action = select_key("Action")
    .option(SelectKeyOption::new("b", "build", "Build"))
    .option(SelectKeyOption::new("t", "test", "Test"))
    .option(SelectKeyOption::new("d", "deploy", "Deploy"))
    .interact()?;
```

### Multiselect

```rust
use rprompts::{OptionItem, multiselect};

let tools = multiselect("Tools")
    .option(OptionItem::new("fmt", "rustfmt"))
    .option(OptionItem::new("clippy", "clippy"))
    .option(OptionItem::new("doc", "rustdoc"))
    .initial_values(["fmt", "clippy"])
    .required(false)
    .interact()?;
```

### Group multiselect

```rust
use rprompts::{OptionItem, group_multiselect};

let stack = group_multiselect("Stack")
    .group(
        "Frontend",
        [OptionItem::new("react", "React"), OptionItem::new("svelte", "Svelte")],
    )
    .group(
        "Backend",
        [OptionItem::new("axum", "Axum"), OptionItem::new("actix", "Actix")],
    )
    .interact()?;
```

### Autocomplete

```rust
use rprompts::{OptionItem, autocomplete, autocomplete_multiselect};

let framework = autocomplete("Framework")
    .placeholder("Type to search...")
    .options([
        OptionItem::new("next", "Next.js"),
        OptionItem::new("astro", "Astro"),
        OptionItem::new("dioxus", "Dioxus"),
    ])
    .interact()?;

let targets = autocomplete_multiselect("Targets")
    .options([
        OptionItem::new("linux", "Linux"),
        OptionItem::new("macos", "macOS"),
        OptionItem::new("windows", "Windows"),
    ])
    .interact()?;
```

### Path

```rust
use rprompts::path;

let dir = path("Output directory")
    .directory(true)
    .interact()?;
```

### Date

```rust
use rprompts::{DateFormat, DateValue, date};

let release = date("Release date")
    .format(DateFormat::Ymd)
    .min_date(DateValue::new(2025, 1, 1).unwrap())
    .interact()?;
```

### Spinner

```rust
use rprompts::spinner;

let mut s = spinner();
s.start("Installing packages");
s.message("Compiling crates");
s.stop("Installed packages");
```

### Progress

```rust
use rprompts::{ProgressStyle, progress};

let mut p = progress().style(ProgressStyle::Heavy).max(10).size(30);
p.start("Uploading");
p.advance(5, Some("5/10"));
p.stop("Uploaded");
```

### Tasks

```rust
use rprompts::{Task, tasks};

tasks(vec![
    Task::new("Checking workspace", |msg| {
        msg("Running checks");
        Some("Workspace ok".into())
    }),
    Task::new("Optional step", |_| None).enabled(false),
]);
```

### Task log

```rust
use rprompts::task_log;

let tl = task_log("Building").limit(5).retain_log(true);
tl.message("compiling...");
tl.success("Build succeeded");
```

### Note and box

```rust
use rprompts::{BoxAlignment, BoxOptions, box_with, note};

note("cd ./my-app\ncargo run", "Next steps")?;

box_with(
    "Build complete",
    "Status",
    &BoxOptions::new().content_align(BoxAlignment::Center),
)?;
```

### Log and stream

```rust
use rprompts::{log, stream};

log::info("Starting")?;
log::step("Configured")?;
log::warn("Fallback enabled")?;
log::error("Connection refused")?;
log::success("Done")?;

stream::info(["chunk 1 ", "chunk 2 ", "chunk 3"])?;
```

### Group

```rust
use rprompts::{cancel, confirm, group, text};

let (name, install) = group(
    |g| {
        let name = g.step("name", text("Name").interact())?;
        let install = g.step("install", confirm("Install?").interact())?;
        Ok((name, install))
    },
    |_| {
        let _ = cancel("Cancelled.");
    },
)?;
```

### Testing

```rust
use rprompts::{OptionItem, TestIo, select};

let mut io = TestIo::new(b"\x1b[B\r".to_vec());
let picked = select("Pick one")
    .option(OptionItem::new("a", "Alpha"))
    .option(OptionItem::new("b", "Beta"))
    .interact_with(&mut io)
    .unwrap();
assert_eq!(picked, "b");
```

## License

MIT
