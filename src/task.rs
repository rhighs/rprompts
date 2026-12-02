//! Sequential spinner-backed task runner matching `tasks()` in `@clack/prompts`.

use crate::spinner::spinner;

type TaskCallback = Box<dyn FnOnce(&dyn Fn(&str)) -> Option<String>>;

/// A single sequential task executed by [`tasks`].
pub struct Task {
    /// Initial title displayed while the task runs.
    pub title: String,
    /// When `false`, the task is skipped.
    pub enabled: bool,
    run: TaskCallback,
}

impl Task {
    /// Creates an enabled [`Task`] with a closure that receives a `message` updater callback
    /// and returns an optional completion message (defaults to `title`).
    pub fn new<F, R>(title: impl Into<String>, run: F) -> Self
    where
        F: FnOnce(&dyn Fn(&str)) -> R + 'static,
        R: Into<Option<String>>,
    {
        Self {
            title: title.into(),
            enabled: true,
            run: Box::new(move |update| run(update).into()),
        }
    }

    /// Controls whether this task runs (`true`) or is skipped (`false`).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// Configuration for [`tasks_with`].
#[derive(Clone, Copy, Debug, Default)]
pub struct TasksOptions {
    /// Override whether the vertical guide rail is shown.
    pub with_guide: Option<bool>,
    /// Override accessible mode.
    pub accessible: Option<bool>,
}

/// Runs a sequence of [`Task`]s, displaying a Clack [`crate::Spinner`] for each enabled task.
pub fn tasks(items: Vec<Task>) {
    tasks_with(items, TasksOptions::default());
}

/// Runs a sequence of [`Task`]s with custom [`TasksOptions`].
pub fn tasks_with(items: Vec<Task>, opts: TasksOptions) {
    for task in items {
        if !task.enabled {
            continue;
        }
        let mut spin = spinner();
        if let Some(guide) = opts.with_guide {
            spin = spin.with_guide(guide);
        }
        if let Some(acc) = opts.accessible {
            spin = spin.accessible(acc);
        }
        spin.start(&task.title);
        let handle = spin.message_handle();
        let updater = move |msg: &str| handle.set(msg);
        let finished = (task.run)(&updater);
        let stop_msg = finished.filter(|s| !s.is_empty()).unwrap_or(task.title);
        spin.stop(stop_msg);
    }
}
