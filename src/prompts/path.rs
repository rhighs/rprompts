//! Filesystem path autocomplete prompt matching `path()` in `@clack/prompts`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::PromptResult;
use crate::prompts::OptionItem;
use crate::prompts::autocomplete::autocomplete;
use crate::term::{LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

/// Builder for a filesystem path autocomplete prompt.
pub struct PathPrompt {
    message: String,
    root: Option<PathBuf>,
    directory: bool,
    initial_value: Option<String>,
    max_items: usize,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl PathPrompt {
    /// Creates a new [`PathPrompt`] (`directory = false`, `max_items = 5`).
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            root: None,
            directory: false,
            initial_value: None,
            max_items: 5,
            validate: None,
            with_guide: None,
        }
    }

    /// Sets the starting directory for path suggestions (defaults to current working directory).
    pub fn root(mut self, root: impl Into<PathBuf>) -> Self {
        self.root = Some(root.into());
        self
    }

    /// When `true`, only directories appear in path suggestions (default: `false`).
    pub fn directory(mut self, directory_only: bool) -> Self {
        self.directory = directory_only;
        self
    }

    /// Sets the initial editable path string (defaults to `root` or current directory).
    pub fn initial_value(mut self, value: impl Into<String>) -> Self {
        self.initial_value = Some(value.into());
        self
    }

    /// Sets the maximum visible path suggestions (default: `5`).
    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = max;
        self
    }

    /// Attaches a validation closure.
    pub fn validate(mut self, f: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical guide rail is rendered.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<String> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<String> {
        let initial = self
            .initial_value
            .or_else(|| self.root.as_ref().map(|p| p.to_string_lossy().into_owned()))
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| ".".to_owned());

        let directory_only = self.directory;
        let user_validate = self.validate;

        let mut prompt = autocomplete::<String>(self.message)
            .initial_user_input(initial)
            .max_items(self.max_items)
            .complete_on_tab(true)
            .filter(|_, _| true)
            .options_fn(move |user_input| suggest_paths(user_input, directory_only))
            .validate(move |val| {
                let Some(s) = val else {
                    return Err("Please select a path".to_owned());
                };
                if s.is_empty() {
                    return Err("Please select a path".to_owned());
                }
                if let Some(v) = &user_validate {
                    return v(s);
                }
                Ok(())
            });

        if let Some(guide) = self.with_guide {
            prompt = prompt.with_guide(guide);
        }
        prompt.interact_with(io)
    }
}

pub(crate) fn suggest_paths(user_input: &str, directory_only: bool) -> Vec<OptionItem<String>> {
    if user_input.is_empty() {
        return Vec::new();
    }

    let has_trailing_sep = user_input.ends_with('/') || user_input.ends_with('\\');
    let input_path = Path::new(user_input);

    let search_path: PathBuf = match fs::symlink_metadata(input_path) {
        Ok(meta) if meta.is_dir() && (!directory_only || has_trailing_sep) => {
            input_path.to_path_buf()
        }
        _ => input_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
    };

    let prefix = if user_input.len() > 1 && has_trailing_sep {
        &user_input[..user_input.len() - 1]
    } else {
        user_input
    };

    let Ok(entries) = fs::read_dir(&search_path) else {
        return Vec::new();
    };

    let mut matched: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let entry_path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&entry_path) else {
            continue;
        };
        let is_dir = meta.is_dir();
        if directory_only && !is_dir {
            continue;
        }
        let path_str = entry_path.to_string_lossy().into_owned();
        if path_str.starts_with(prefix) {
            matched.push(path_str);
        }
    }
    matched.sort();
    matched
        .into_iter()
        .map(|p| OptionItem::new(p.clone(), p))
        .collect()
}

/// Creates a [`PathPrompt`], mirroring `path()` in `@clack/prompts`.
pub fn path(message: impl Into<String>) -> PathPrompt {
    PathPrompt::new(message)
}
