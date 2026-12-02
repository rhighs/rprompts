//! Classic `@clack/prompts` `create-my-app` interactive CLI demo in pure zero-dep Rust.

use std::thread;
use std::time::Duration;

use rprompts::{
    OptionItem, Style, cancel, confirm, intro, is_cancel, multiselect, note, outro, select,
    spinner, style_text, text,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    intro(style_text(
        &[Style::BgCyan, Style::Black],
        " create-my-app ",
    ))?;

    let dir = text("Where should we create your project?")
        .placeholder("./sparkling-solid")
        .default_value("./sparkling-solid")
        .validate(|value| {
            if value.is_empty() {
                return Err("Please enter a path.".into());
            }
            if !value.starts_with('.') {
                return Err("Please enter a relative path.".into());
            }
            Ok(())
        })
        .interact();
    if is_cancel(&dir) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }
    let dir = dir?;

    let project_type = select("Pick a project type.")
        .option(OptionItem::new("ts", "TypeScript"))
        .option(OptionItem::new("js", "JavaScript"))
        .option(OptionItem::new("rust", "Rust").hint("zero dependencies!"))
        .option(OptionItem::new("coffee", "CoffeeScript").hint("oh no"))
        .interact();
    if is_cancel(&project_type) {
        cancel("Operation cancelled.")?;
        return Ok(());
    }
    let project_type = project_type?;

    let tools = multiselect("Select additional tools.")
        .option(OptionItem::new("prettier", "Prettier").hint("recommended"))
        .option(OptionItem::new("eslint", "ESLint").hint("recommended"))
        .option(OptionItem::new("gh-action", "GitHub Action"))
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
        s.start("Installing via cargo");
        thread::sleep(Duration::from_millis(600));
        s.message("Compiling crates");
        thread::sleep(Duration::from_millis(600));
        s.stop("Installed via cargo");
    }

    let next_steps = format!(
        "cd {dir}\n{} ({project_type}, {} tools)",
        if project_type == "rust" {
            "cargo run"
        } else {
            "npm run dev"
        },
        tools.len()
    );
    note(next_steps, "Next steps.")?;
    outro("Problems? https://github.com/rhighs/prompts/issues")?;
    Ok(())
}
