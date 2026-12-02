use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use crate::term::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Up,

    Down,

    Left,

    Right,

    Space,

    Enter,

    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalMessages {
    pub cancel: String,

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateSettings {
    pub month_names: Vec<String>,

    pub required: String,

    pub invalid_month: String,

    pub invalid_day_template: String,

    pub after_min_template: String,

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
    pub fn format_invalid_day(&self, days: u8, month: u8) -> String {
        let month_name = self
            .month_names
            .get(usize::from(month.saturating_sub(1)))
            .map_or("this month", String::as_str);
        self.invalid_day_template
            .replace("{days}", &days.to_string())
            .replace("{month}", month_name)
    }

    pub fn format_after_min(&self, min_iso: &str) -> String {
        self.after_min_template.replace("{min}", min_iso)
    }

    pub fn format_before_max(&self, max_iso: &str) -> String {
        self.before_max_template.replace("{max}", max_iso)
    }
}

#[derive(Clone, Debug)]
pub struct ClackSettings {
    pub aliases: HashMap<String, Action>,

    pub messages: GlobalMessages,

    pub with_guide: bool,

    pub accessible: Option<bool>,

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

#[derive(Clone, Debug, Default)]
pub struct SettingsUpdate {
    pub aliases: HashMap<String, Action>,

    pub cancel_message: Option<String>,

    pub error_message: Option<String>,

    pub with_guide: Option<bool>,

    pub accessible: Option<bool>,

    pub date: Option<DateSettings>,
}

impl SettingsUpdate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn alias(mut self, key: impl Into<String>, action: Action) -> Self {
        self.aliases.insert(key.into(), action);
        self
    }

    pub fn cancel_message(mut self, message: impl Into<String>) -> Self {
        self.cancel_message = Some(message.into());
        self
    }

    pub fn error_message(mut self, message: impl Into<String>) -> Self {
        self.error_message = Some(message.into());
        self
    }

    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    pub fn accessible(mut self, enabled: bool) -> Self {
        self.accessible = Some(enabled);
        self
    }

    pub fn date(mut self, date: DateSettings) -> Self {
        self.date = Some(date);
        self
    }
}

fn store() -> &'static RwLock<ClackSettings> {
    static SETTINGS: OnceLock<RwLock<ClackSettings>> = OnceLock::new();
    SETTINGS.get_or_init(|| RwLock::new(ClackSettings::default()))
}

pub fn settings() -> ClackSettings {
    store()
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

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

pub fn reset_settings() {
    if let Ok(mut guard) = store().write() {
        *guard = ClackSettings::default();
    }
}

pub fn is_ci() -> bool {
    std::env::var("CI").is_ok_and(|v| v == "true")
}

pub fn is_accessible(override_value: Option<bool>) -> bool {
    if let Some(v) = override_value {
        return v;
    }
    if let Some(v) = settings().accessible {
        return v;
    }
    std::env::var("ACCESSIBLE").is_ok_and(|v| !v.is_empty() && v != "0" && v != "false")
}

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
