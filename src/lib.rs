#![forbid(unsafe_code)]

pub mod ansi;
pub mod box_msg;
pub mod error;
pub mod group;
pub mod limit;
pub mod log;
pub mod messages;
pub mod note;
pub mod progress;
pub mod prompts;
pub mod settings;
pub mod spinner;
pub mod stream;
pub mod symbols;
pub mod task;
pub mod task_log;
pub mod term;

pub use ansi::{Style, display_width, strip_ansi, style_text, use_color, wrap_ansi};
pub use box_msg::{BoxAlignment, BoxOptions, BoxWidth, box_msg, box_to, box_with};
pub use error::{PromptError, PromptResult, is_cancel};
pub use group::{GroupBuilder, GroupContext, group};
pub use limit::{LimitOptionsParams, limit_options};
pub use log::LogOptions;
pub use messages::{
    MessageOptions, cancel, cancel_to, cancel_with, intro, intro_to, intro_with, outro, outro_to,
    outro_with,
};
pub use note::{NoteOptions, note, note_to, note_with};
pub use progress::{Progress, ProgressStyle, progress};
pub use prompts::OptionItem;
pub use prompts::autocomplete::{
    AutocompleteMultiSelectPrompt, AutocompletePrompt, autocomplete, autocomplete_multiselect,
};
pub use prompts::confirm::{ConfirmPrompt, confirm};
pub use prompts::date::{DateFormat, DatePrompt, DateValue, date, days_in_month, is_leap_year};
pub use prompts::group_multiselect::{GroupMultiSelectPrompt, group_multiselect};
pub use prompts::multiline::{MultiLinePrompt, multiline};
pub use prompts::multiselect::{MultiSelectPrompt, multiselect};
pub use prompts::password::{PasswordPrompt, password};
pub use prompts::path::{PathPrompt, path};
pub use prompts::select::{SelectPrompt, select};
pub use prompts::select_key::{SelectKeyOption, SelectKeyPrompt, select_key};
pub use prompts::text::{TextPrompt, text};
pub use settings::{
    Action, ClackSettings, DateSettings, GlobalMessages, SettingsUpdate, is_accessible,
    is_action_key, is_ci, reset_settings, settings, update_settings,
};
pub use spinner::{Spinner, SpinnerIndicator, SpinnerMessageHandle, spinner};
pub use symbols::{State, Symbols, is_unicode_supported, symbol, symbol_bar};
pub use task::{Task, TasksOptions, tasks, tasks_with};
pub use task_log::{TaskLog, TaskLogGroup, task_log};
pub use term::{Key, LiveTerminal, TerminalIo, TestIo, get_columns, get_rows, is_tty};
