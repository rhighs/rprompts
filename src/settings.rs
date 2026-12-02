//! Global settings, key aliases, accessibility, and date localization matching `@clack/core`.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use crate::term::Key;

/// High-level navigation/control actions used by Clack prompts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Move selection up.
    Up,
    /// Move selection down.
    Down,
    /// Move cursor/selection left.
    Left,
    /// Move cursor/selection right.
    Right,
    /// Toggle option or insert space.
    Space,
    /// Confirm / submit.
    Enter,
    /// Cancel active prompt.
    Cancel,
}

/// Default status messages used when a spinner or prompt is canceled or errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalMessages {
    /// Message shown on cancellation (default: `"Canceled"`).
    pub cancel: String,
    /// Message shown on error (default: `"Something went wrong"`).
    pub error: String,
}

impl Default for GlobalMessages {
    fn default() -> Self {
        Self {
            cancel: "Canceled".to_owned(),
            error: "Something went wrong".to_owned(),
        }
    }
}

/// Localization settings for the [`crate::date`] prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateSettings {
    /// Month names (12 entries, January through December).
    pub month_names: Vec<String>,
    /// Shown when no date has been entered.
    pub required: String,
    /// Shown when month > 12 or month == 0.
    pub invalid_month: String,
    /// Template for invalid day messages; `{days}` and `{month}` are replaced.
    pub invalid_day_template: String,
    /// Template for minimum-date errors; `{min}` is replaced with `YYYY-MM-DD`.
    pub after_min_template: String,
    /// Template for maximum-date errors; `{max}` is replaced with `YYYY-MM-DD`.
    pub before_max_template: String,
}

impl Default for DateSettings {
    fn default() -> Self {
        Self {
            month_names: vec![
                "January".to_owned(),
                "February".to_owned(),
                "March".to_owned(),
                "April".to_owned(),
                "May".to_owned(),
                "June".to_owned(),
                "July".to_owned(),
                "August".to_owned(),
                "September".to_owned(),
                "October".to_owned(),
                "November".to_owned(),
                "December".to_owned(),
            ],
            required: "Please enter a valid date".to_owned(),
            invalid_month: "There are only 12 months in a year".to_owned(),
            invalid_day_template: "There are only {days} days in {month}".to_owned(),
            after_min_template: "Date must be on or after {min}".to_owned(),
            before_max_template: "Date must be on or before {max}".to_owned(),
        }
    }
}

impl DateSettings {
    /// Formats the invalid-day message for `days` and 1-based `month`.
    pub fn format_invalid_day(&self, days: u8, month: u8) -> String {
        let month_name = self
            .month_names
            .get(usize::from(month.saturating_sub(1)))
            .map_or("this month", String::as_str);
        self.invalid_day_template
            .replace("{days}", &days.to_string())
            .replace("{month}", month_name)
    }

    /// Formats the minimum-date message for `min_iso` (`YYYY-MM-DD`).
    pub fn format_after_min(&self, min_iso: &str) -> String {
        self.after_min_template.replace("{min}", min_iso)
    }

    /// Formats the maximum-date message for `max_iso` (`YYYY-MM-DD`).
    pub fn format_before_max(&self, max_iso: &str) -> String {
        self.before_max_template.replace("{max}", max_iso)
    }
}

/// Global in-memory configuration for Clack prompts.
#[derive(Clone, Debug)]
pub struct ClackSettings {
    /// Custom character/key aliases mapped to [`Action`]s.
    ///
    /// Defaults to vim navigation (`k` -> Up, `j` -> Down, `h` -> Left, `l` -> Right)
    /// plus `escape` and `ctrl+c` -> Cancel.
    pub aliases: HashMap<String, Action>,
    /// Global default cancel and error messages.
    pub messages: GlobalMessages,
    /// Whether the vertical Clack guide bar (`│`) is rendered by default (`true`).
    pub with_guide: bool,
    /// Optional explicit override for accessible (static, screen-reader friendly) mode.
    pub accessible: Option<bool>,
    /// Localization messages for the `date` prompt.
    pub date: DateSettings,
}

impl Default for ClackSettings {
    fn default() -> Self {
        let mut aliases = HashMap::new();
        aliases.insert("k".to_owned(), Action::Up);
        aliases.insert("j".to_owned(), Action::Down);
        aliases.insert("h".to_owned(), Action::Left);
        aliases.insert("l".to_owned(), Action::Right);
        aliases.insert("\x03".to_owned(), Action::Cancel);
        aliases.insert("escape".to_owned(), Action::Cancel);
        Self {
            aliases,
            messages: GlobalMessages::default(),
            with_guide: true,
            accessible: None,
            date: DateSettings::default(),
        }
    }
}

/// Partial update passed to [`update_settings`].
#[derive(Clone, Debug, Default)]
pub struct SettingsUpdate {
    /// Additional aliases to register (existing aliases are preserved, matching `@clack/core`).
    pub aliases: HashMap<String, Action>,
    /// Override default cancel message.
    pub cancel_message: Option<String>,
    /// Override default error message.
    pub error_message: Option<String>,
    /// Enable or disable the guide rail globally.
    pub with_guide: Option<bool>,
    /// Force accessible output on or off globally.
    pub accessible: Option<bool>,
    /// Replace date localization settings.
    pub date: Option<DateSettings>,
}

impl SettingsUpdate {
    /// Creates an empty [`SettingsUpdate`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an additional alias for an [`Action`].
    pub fn alias(mut self, key: impl Into<String>, action: Action) -> Self {
        self.aliases.insert(key.into(), action);
        self
    }

    /// Sets the default cancellation message.
    pub fn cancel_message(mut self, message: impl Into<String>) -> Self {
        self.cancel_message = Some(message.into());
        self
    }

    /// Sets the default error message.
    pub fn error_message(mut self, message: impl Into<String>) -> Self {
        self.error_message = Some(message.into());
        self
    }

    /// Enables or disables the vertical guide rail globally.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Forces accessible output on or off globally.
    pub fn accessible(mut self, enabled: bool) -> Self {
        self.accessible = Some(enabled);
        self
    }

    /// Replaces date localization strings.
    pub fn date(mut self, date: DateSettings) -> Self {
        self.date = Some(date);
        self
    }
}

fn store() -> &'static RwLock<ClackSettings> {
    static SETTINGS: OnceLock<RwLock<ClackSettings>> = OnceLock::new();
    SETTINGS.get_or_init(|| RwLock::new(ClackSettings::default()))
}

/// Returns a snapshot of the current global [`ClackSettings`].
pub fn settings() -> ClackSettings {
    store()
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

/// Updates the global [`ClackSettings`], mirroring `updateSettings()` in `@clack/prompts`.
pub fn update_settings(update: SettingsUpdate) {
    if let Ok(mut guard) = store().write() {
        for (alias, action) in update.aliases {
            guard.aliases.entry(alias).or_insert(action);
        }
        if let Some(msg) = update.cancel_message {
            guard.messages.cancel = msg;
        }
        if let Some(msg) = update.error_message {
            guard.messages.error = msg;
        }
        if let Some(guide) = update.with_guide {
            guard.with_guide = guide;
        }
        if let Some(acc) = update.accessible {
            guard.accessible = Some(acc);
        }
        if let Some(date) = update.date {
            guard.date = date;
        }
    }
}

/// Resets global [`ClackSettings`] back to defaults.
pub fn reset_settings() {
    if let Ok(mut guard) = store().write() {
        *guard = ClackSettings::default();
    }
}

/// Returns `true` if running in a CI environment (`CI=true`).
pub fn is_ci() -> bool {
    std::env::var("CI").is_ok_and(|v| v == "true")
}

/// Resolves whether accessible (static, screen-reader friendly) output is enabled.
///
/// Precedence: per-call override > global `accessible` setting > `ACCESSIBLE` env var.
pub fn is_accessible(override_value: Option<bool>) -> bool {
    if let Some(v) = override_value {
        return v;
    }
    if let Some(v) = settings().accessible {
        return v;
    }
    std::env::var("ACCESSIBLE").is_ok_and(|v| !v.is_empty() && v != "0" && v != "false")
}

/// Checks whether `key` maps to `action` (either directly or via configured aliases).
pub fn is_action_key(key: Key, action: Action) -> bool {
    let direct = matches!(
        (key, action),
        (Key::Up, Action::Up)
            | (Key::Down, Action::Down)
            | (Key::Left, Action::Left)
            | (Key::Right, Action::Right)
            | (Key::Space, Action::Space)
            | (Key::Enter, Action::Enter)
            | (Key::CtrlC | Key::CtrlD, Action::Cancel)
    );
    if direct {
        return true;
    }
    let current = settings();
    let alias_key = match key {
        Key::Escape => Some("escape".to_owned()),
        Key::Char(c) => Some(c.to_string()),
        _ => None,
    };
    alias_key
        .and_then(|k| current.aliases.get(&k).copied())
        .is_some_and(|mapped| mapped == action)
}
