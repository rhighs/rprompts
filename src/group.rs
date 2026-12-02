//! Sequential prompt group runner matching `group()` in `@clack/prompts`.

use crate::error::{PromptError, PromptResult};

type CancelCallback = Box<dyn FnMut(&[String])>;

/// Context passed into a [`group`] closure so every prompt can share a single cancellation handler.
pub struct GroupContext {
    completed: Vec<String>,
    on_cancel: Option<CancelCallback>,
}

impl GroupContext {
    /// Runs a named prompt step; if it returns [`PromptError::Cancelled`], invokes `on_cancel`
    /// with the list of completed step names before propagating the cancellation error.
    pub fn step<T>(&mut self, name: impl Into<String>, res: PromptResult<T>) -> PromptResult<T> {
        let name = name.into();
        match res {
            Ok(val) => {
                self.completed.push(name);
                Ok(val)
            }
            Err(PromptError::Cancelled) => {
                if let Some(cb) = &mut self.on_cancel {
                    cb(&self.completed);
                }
                Err(PromptError::Cancelled)
            }
            Err(err) => Err(err),
        }
    }

    /// Returns the names of steps completed so far in this group.
    pub fn completed(&self) -> &[String] {
        &self.completed
    }
}

/// Builder for running a sequential prompt group with an `on_cancel` hook.
#[derive(Default)]
pub struct GroupBuilder {
    on_cancel: Option<CancelCallback>,
}

impl GroupBuilder {
    /// Creates a new [`GroupBuilder`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a callback invoked when any step in the group is canceled.
    pub fn on_cancel(mut self, f: impl FnMut(&[String]) + 'static) -> Self {
        self.on_cancel = Some(Box::new(f));
        self
    }

    /// Executes `body` with a [`GroupContext`].
    pub fn run<T>(
        self,
        body: impl FnOnce(&mut GroupContext) -> PromptResult<T>,
    ) -> PromptResult<T> {
        let mut ctx = GroupContext {
            completed: Vec::new(),
            on_cancel: self.on_cancel,
        };
        body(&mut ctx)
    }
}

/// Runs a sequential group of prompts with a shared cancellation handler.
///
/// Mirrors `group()` from `@clack/prompts` in idiomatic, strongly-typed Rust:
///
/// ```no_run
/// use rprompts::{cancel, confirm, group, text};
///
/// # fn demo() -> rprompts::PromptResult<()> {
/// let (name, install) = group(
///     |g| {
///         let name = g.step("name", text("Project name?").placeholder("my-app").interact())?;
///         let install = g.step("install", confirm("Install dependencies?").interact())?;
///         Ok((name, install))
///     },
///     |_completed| {
///         let _ = cancel("Operation cancelled.");
///     },
/// )?;
/// # let _ = (name, install);
/// # Ok(())
/// # }
/// ```
pub fn group<T>(
    body: impl FnOnce(&mut GroupContext) -> PromptResult<T>,
    on_cancel: impl FnMut(&[String]) + 'static,
) -> PromptResult<T> {
    GroupBuilder::new().on_cancel(on_cancel).run(body)
}
