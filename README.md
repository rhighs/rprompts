# rprompts

Beautiful, zero-dependency CLI prompts for Rust — a 1:1 port of [`@clack/prompts`](https://github.com/bombshell-dev/clack).

- **Zero dependencies** — pure Rust `std`, empty `[dependencies]` table, instant compile times.
- **Zero `unsafe`** — `#![forbid(unsafe_code)]` across the entire crate.
- **Works in sync and async apps** — spinners and progress bars run on lightweight `std::thread`, with no async runtime required.
- **Complete 1:1 `@clack/prompts` parity** — every interactive prompt, layout block, spinner, progress bar, task log, sliding window, Unicode/ASCII fallback, CI mode, and accessible mode.
- **Deterministic testing built in** — inject keystrokes and inspect rendered frames via `TestIo` and `interact_with`.

## Installation

```toml
[dependencies]
rprompts = "0.1"
```

## Quick Start

```rust
use rprompts::{
    OptionItem, Style, cancel, confirm, intro, is_cancel, note, outro, select, spinner,
    style_text, text,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    intro(style_text(&[Style::BgCyan, Style::Black], " create-my-app "))?;

    let dir = text("Where should we create your project?")
        .placeholder("./sparkling-solid")
        .default_value("./sparkling-solid")
        .interact();
    if is_cancel(&dir) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }
    let dir = dir?;

    let kind = select("Pick a project type.")
        .option(OptionItem::new("rust", "Rust").hint("zero dependencies!"))
        .option(OptionItem::new("ts", "TypeScript"))
        .option(OptionItem::new("js", "JavaScript"))
        .interact()?;

    if confirm("Install dependencies?").initial_value(true).interact()? {
        let mut s = spinner();
        s.start("Installing packages");
        std::thread::sleep(std::time::Duration::from_millis(800));
        s.stop("Installed packages");
    }

    note(format!("cd {dir}\ncargo run"), "Next steps.")?;
    outro(format!("Created {kind} project!"))?;
    Ok(())
}
```

## Component Parity (`@clack/prompts` ↔ `rprompts`)

| `@clack/prompts` | `rprompts` | Description |
| --- | --- | --- |
| `intro` / `outro` / `cancel` | `intro` / `outro` / `cancel` | Opening, closing, and cancellation rail banners |
| `text` | `text(msg)` | Single-line input with placeholder, default, cursor editing, and validation |
| `multiline` | `multiline(msg)` | Multi-line input with double-Enter or focusable `[ submit ]` button |
| `password` | `password(msg)` | Masked input with custom mask and `clear_on_error` |
| `confirm` | `confirm(msg)` | Inline or vertical Yes/No confirmation prompt |
| `select` | `select(msg)` | Radio selection with hints, disabled items, and sliding window |
| `selectKey` | `select_key(msg)` | Single-key shortcut badge selection with optional case sensitivity |
| `multiselect` | `multiselect(msg)` | Checkbox list with Space toggle, `a` toggle-all, and required validation |
| `groupMultiselect` | `group_multiselect(msg)` | Grouped checkbox list with selectable group headers and tree connectors |
| `autocomplete` | `autocomplete(msg)` | Search-as-you-type single select with static or dynamic options |
| `autocompleteMultiselect` | `autocomplete_multiselect(msg)` | Search-as-you-type multi-select |
| `path` | `path(msg)` | Filesystem file/directory autocomplete built on `autocomplete` |
| `date` | `date(msg)` | Interactive `yyyy`/`mm`/`dd` segment editor with min/max & leap-year validation |
| `spinner` | `spinner()` | Animated dots or elapsed-time spinner with CI and accessible modes |
| `progress` | `progress()` | Determinate progress bar (`Light`, `Heavy`, `Block`) |
| `tasks` | `tasks(vec![...])` | Sequential spinner-backed task runner |
| `taskLog` | `task_log(title)` | Live-updating log that clears on success and retains output on error |
| `note` | `note(msg, title)` | Guide-connected callout note box |
| `box` | `box_msg(msg, title)` / `box_with` | Rounded or square framed box with alignment, padding, and width control |
| `log.*` | `log::{message, info, success, step, warn, warning, error}` | Structured guide-rail logging |
| `stream.*` | `stream::{message, info, success, step, warn, warning, error}` | Live wrapped chunk streaming |
| `group` | `group(\|g\| ..., on_cancel)` | Sequential prompt group with shared cancel hook |
| `limitOptions` | `limit_options(...)` | Terminal-aware sliding window with dim `...` ellipsis |
| `isCancel` | `is_cancel(&res)` | Helper for checking `PromptError::Cancelled` |
| `updateSettings` | `update_settings(...)` | Global guide, accessibility, aliases, cancel/error text, and date localization |

## Running Examples

```bash
cargo run --example basic
cargo run --example all
```

## Testing Prompts Deterministically

Every interactive prompt supports `.interact_with(&mut TestIo::new(...))` so CLI flows can be unit-tested without a real TTY:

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

MIT — see [LICENSE](LICENSE).
