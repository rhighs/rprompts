use crate::error::{PromptError, PromptResult};

type CancelCallback = Box<dyn FnMut(&[String])>;

pub struct GroupContext {
    completed: Vec<String>,
    on_cancel: Option<CancelCallback>,
}

impl GroupContext {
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

    pub fn completed(&self) -> &[String] {
        &self.completed
    }
}

#[derive(Default)]
pub struct GroupBuilder {
    on_cancel: Option<CancelCallback>,
}

impl GroupBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_cancel(mut self, f: impl FnMut(&[String]) + 'static) -> Self {
        self.on_cancel = Some(Box::new(f));
        self
    }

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

pub fn group<T>(
    body: impl FnOnce(&mut GroupContext) -> PromptResult<T>,
    on_cancel: impl FnMut(&[String]) + 'static,
) -> PromptResult<T> {
    GroupBuilder::new().on_cancel(on_cancel).run(body)
}
