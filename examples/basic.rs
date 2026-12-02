use std::thread;
use std::time::Duration;

use rprompts::{
    OptionItem, Style, cancel, confirm, intro, is_cancel, multiselect, note, outro, select,
    spinner, style_text, text,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    intro(style_text(&[Style::BgCyan, Style::Black], " create-app "))?;

    let dir = text("Project directory")
        .placeholder("./my-app")
        .default_value("./my-app")
        .validate(|value| {
            if value.is_empty() {
                return Err("Enter a path.".into());
            }
            if !value.starts_with('.') {
                return Err("Enter a relative path.".into());
            }
            Ok(())
        })
        .interact();
    if is_cancel(&dir) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }
    let dir = dir?;

    let lang = select("Language")
        .option(OptionItem::new("rust", "Rust"))
        .option(OptionItem::new("ts", "TypeScript"))
        .option(OptionItem::new("go", "Go"))
        .interact();
    if is_cancel(&lang) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }
    let lang = lang?;

    let tools = multiselect("Tools")
        .option(OptionItem::new("fmt", "Formatter"))
        .option(OptionItem::new("lint", "Linter"))
        .option(OptionItem::new("ci", "CI workflow"))
        .required(false)
        .interact();
    if is_cancel(&tools) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }
    let tools = tools?;

    let install = confirm("Install dependencies?")
        .initial_value(true)
        .interact();
    if is_cancel(&install) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }

    if install? {
        let mut s = spinner();
        s.start("Installing packages");
        thread::sleep(Duration::from_millis(500));
        s.message("Building workspace");
        thread::sleep(Duration::from_millis(500));
        s.stop("Installed packages");
    }

    let next_steps = format!("cd {dir}\ncargo run ({lang}, {} tools)", tools.len());
    note(next_steps, "Next steps")?;
    outro("Done.")?;
    Ok(())
}
