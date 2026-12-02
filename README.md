# rprompts

Zero-dependency Rust port of `@clack/prompts`.

- Pure `std` (`[dependencies]` is empty)
- `#![forbid(unsafe_code)]`
- Works in sync and async code (`spinner` and `progress` use `std::thread`)
- In-memory test harness via `TestIo` and `interact_with`

## Install

```toml
[dependencies]
rprompts = "0.1"
```

## Usage

```rust
use rprompts::{OptionItem, cancel, confirm, intro, is_cancel, note, outro, select, spinner, text};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    intro("create-app")?;

    let dir = text("Project directory").default_value("./my-app").interact();
    if is_cancel(&dir) {
        cancel("Cancelled.")?;
        return Ok(());
    }
    let dir = dir?;

    let lang = select("Language")
        .option(OptionItem::new("rust", "Rust"))
        .option(OptionItem::new("ts", "TypeScript"))
        .interact()?;

    if confirm("Install dependencies?").initial_value(true).interact()? {
        let mut s = spinner();
        s.start("Installing");
        std::thread::sleep(std::time::Duration::from_millis(400));
        s.stop("Installed");
    }

    note(format!("cd {dir}\ncargo run"), "Next steps")?;
    outro(format!("Created {lang} project in {dir}."))?;
    Ok(())
}
```

## API

- Layout: `intro`, `outro`, `cancel`, `note`, `box_msg`, `box_with`
- Logging: `log::{message, info, success, step, warn, warning, error}`, `stream::{message, info, success, step, warn, warning, error}`
- Progress: `spinner`, `progress`, `tasks`, `task_log`
- Prompts: `text`, `multiline`, `password`, `confirm`, `select`, `select_key`, `multiselect`, `group_multiselect`, `autocomplete`, `autocomplete_multiselect`, `path`, `date`
- Helpers: `group`, `limit_options`, `is_cancel`, `update_settings`, `TestIo`

## Testing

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
