//! Live-updating task log that clears on success and remains visible on error,
//! matching `taskLog()` in `@clack/prompts`.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use crate::ansi::{Style, display_width, paint_one, strip_destructive_ansi, use_color};
use crate::log::{LogOptions, format_log_lines};
use crate::settings::is_ci;
use crate::symbols::{Symbols, is_unicode_supported};
use crate::term::{get_columns, is_tty};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufferStatus {
    Success,
    Error,
}

#[derive(Clone, Debug)]
struct BufferResult {
    status: BufferStatus,
    message: String,
}

#[derive(Clone, Debug)]
struct BufferEntry {
    header: Option<String>,
    value: String,
    full: String,
    result: Option<BufferResult>,
}

struct TaskLogInner {
    title: String,
    limit: Option<usize>,
    spacing: usize,
    retain_log: bool,
    columns: usize,
    color: bool,
    unicode: bool,
    is_tty: bool,
    started: bool,
    last_message_was_raw: bool,
    buffers: Vec<BufferEntry>,
    writer: Box<dyn Write + Send>,
}

impl TaskLogInner {
    fn symbols(&self) -> Symbols {
        Symbols::for_unicode(self.unicode)
    }

    fn secondary_symbol(&self) -> String {
        paint_one(Style::Gray, self.symbols().bar, self.color)
    }

    fn ensure_started(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let sec = self.secondary_symbol();
        let submit = paint_one(Style::Green, self.symbols().step_submit, self.color);
        let _ = self.writer.write_all(format!("{sec}\n").as_bytes());
        let _ = self
            .writer
            .write_all(format!("{submit}  {}\n", self.title).as_bytes());
        for _ in 0..self.spacing {
            let _ = self.writer.write_all(format!("{sec}\n").as_bytes());
        }
        let _ = self.writer.flush();
    }

    fn clear(&mut self, clear_title: bool) {
        if self.buffers.is_empty() {
            return;
        }
        let bar_size = 3usize;
        let cols = self.columns.max(1);
        let mut lines = 0usize;
        if clear_title {
            lines += self.spacing + 2;
        }
        for buf in &self.buffers {
            let mut text = match &buf.result {
                Some(res) => res.message.clone(),
                None => buf.value.clone(),
            };
            if text.is_empty() {
                continue;
            }
            if buf.result.is_none()
                && let Some(header) = &buf.header
                && !header.is_empty()
            {
                text.push('\n');
                text.push_str(header);
            }
            let height: usize = text
                .split('\n')
                .map(|line| {
                    if line.is_empty() {
                        1
                    } else {
                        (display_width(line) + bar_size).div_ceil(cols)
                    }
                })
                .sum();
            lines += height;
        }
        if lines > 0 {
            let erase = erase_lines(lines + 1);
            let _ = self.writer.write_all(erase.as_bytes());
            let _ = self.writer.flush();
        }
    }

    fn print_buffer(&mut self, idx: usize, message_spacing: Option<usize>, full: bool) {
        let Some(buf) = self.buffers.get(idx).cloned() else {
            return;
        };
        let sec = self.secondary_symbol();
        let syms = self.symbols();
        let color = self.color;

        if let Some(header) = &buf.header
            && !header.is_empty()
        {
            let lines: Vec<String> = header
                .split('\n')
                .map(|l| paint_one(Style::Bold, l, color))
                .collect();
            let opts = LogOptions::new()
                .symbol(sec.clone())
                .secondary_symbol(sec.clone())
                .spacing(0);
            let rendered = format_log_lines(&lines, &opts, &syms, color);
            let _ = self.writer.write_all(rendered.as_bytes());
        }

        let messages = if full && !buf.full.is_empty() {
            format!("{}\n{}", buf.full, buf.value)
        } else {
            buf.value
        };
        let lines: Vec<String> = messages
            .split('\n')
            .map(|l| paint_one(Style::Dim, l, color))
            .collect();
        let opts = LogOptions::new()
            .symbol(sec.clone())
            .secondary_symbol(sec)
            .spacing(message_spacing.unwrap_or(self.spacing));
        let rendered = format_log_lines(&lines, &opts, &syms, color);
        let _ = self.writer.write_all(rendered.as_bytes());
        let _ = self.writer.flush();
    }

    fn print_buffers(&mut self) {
        let len = self.buffers.len();
        let sec = self.secondary_symbol();
        let syms = self.symbols();
        let color = self.color;
        for idx in 0..len {
            let res = self.buffers[idx].result.clone();
            if let Some(result) = res {
                let sym = match result.status {
                    BufferStatus::Error => paint_one(Style::Red, syms.error, color),
                    BufferStatus::Success => paint_one(Style::Green, syms.success, color),
                };
                let opts = LogOptions::new()
                    .symbol(sym)
                    .secondary_symbol(sec.clone())
                    .spacing(0);
                let lines: Vec<String> =
                    result.message.split('\n').map(ToOwned::to_owned).collect();
                let rendered = format_log_lines(&lines, &opts, &syms, color);
                let _ = self.writer.write_all(rendered.as_bytes());
                let _ = self.writer.flush();
            } else if !self.buffers[idx].value.is_empty() {
                self.print_buffer(idx, Some(0), false);
            }
        }
    }

    fn render_final_buffers(&mut self) {
        let len = self.buffers.len();
        let retain = self.retain_log;
        for idx in 0..len {
            let empty_header = self.buffers[idx]
                .header
                .as_deref()
                .is_none_or(str::is_empty);
            if empty_header && self.buffers[idx].value.is_empty() {
                continue;
            }
            let use_full = retain && !self.buffers[idx].full.is_empty();
            self.print_buffer(idx, None, use_full);
        }
    }

    fn append_message(&mut self, idx: usize, msg: &str, raw: bool) {
        self.ensure_started();
        if self.is_tty {
            self.clear(false);
        }
        let cleaned = strip_destructive_ansi(msg);
        if let Some(buf) = self.buffers.get_mut(idx) {
            if (!raw || !self.last_message_was_raw) && !buf.value.is_empty() {
                buf.value.push('\n');
            }
            buf.value.push_str(&cleaned);
            self.last_message_was_raw = raw;
            if let Some(limit) = self.limit {
                let mut lines: Vec<&str> = buf.value.split('\n').collect();
                if lines.len() > limit {
                    let remove_count = lines.len() - limit;
                    let removed: Vec<&str> = lines.drain(0..remove_count).collect();
                    if self.retain_log {
                        if !buf.full.is_empty() {
                            buf.full.push('\n');
                        }
                        buf.full.push_str(&removed.join("\n"));
                    }
                    buf.value = lines.join("\n");
                }
            }
        }
        if self.is_tty {
            self.print_buffers();
        }
    }

    fn complete_group(&mut self, idx: usize, status: BufferStatus, message: String) {
        self.ensure_started();
        if self.is_tty {
            self.clear(false);
        }
        if let Some(buf) = self.buffers.get_mut(idx) {
            buf.result = Some(BufferResult { status, message });
        }
        if self.is_tty {
            self.print_buffers();
        }
    }

    fn finish(&mut self, status: BufferStatus, message: &str, show_log: bool) {
        self.ensure_started();
        if self.is_tty {
            self.clear(true);
        }
        let sec = self.secondary_symbol();
        let syms = self.symbols();
        let color = self.color;
        let sym = match status {
            BufferStatus::Error => paint_one(Style::Red, syms.error, color),
            BufferStatus::Success => paint_one(Style::Green, syms.success, color),
        };
        let opts = LogOptions::new()
            .symbol(sym)
            .secondary_symbol(sec)
            .spacing(1);
        let lines: Vec<String> = message.split('\n').map(ToOwned::to_owned).collect();
        let rendered = format_log_lines(&lines, &opts, &syms, color);
        let _ = self.writer.write_all(rendered.as_bytes());
        let _ = self.writer.flush();

        if show_log {
            self.render_final_buffers();
        }
        self.buffers.truncate(1);
        if let Some(root) = self.buffers.first_mut() {
            root.value.clear();
            root.full.clear();
        }
    }
}

/// Live-updating task log with optional line limit, log retention, and named sub-groups.
#[derive(Clone)]
pub struct TaskLog {
    inner: Arc<Mutex<TaskLogInner>>,
}

/// Handle to a named sub-group inside a [`TaskLog`].
#[derive(Clone)]
pub struct TaskLogGroup {
    inner: Arc<Mutex<TaskLogInner>>,
    index: usize,
}

impl TaskLog {
    /// Creates a new [`TaskLog`] with the given `title`.
    pub fn new(title: impl Into<String>) -> Self {
        let unicode = is_unicode_supported();
        Self {
            inner: Arc::new(Mutex::new(TaskLogInner {
                title: title.into(),
                limit: None,
                spacing: 1,
                retain_log: false,
                columns: get_columns(),
                color: use_color(),
                unicode,
                is_tty: !is_ci() && is_tty(),
                started: false,
                last_message_was_raw: false,
                buffers: vec![BufferEntry {
                    header: None,
                    value: String::new(),
                    full: String::new(),
                    result: None,
                }],
                writer: Box::new(io::stdout()),
            })),
        }
    }

    /// Creates a [`TaskLog`] writing to a custom `Write + Send` sink (useful for tests).
    pub fn with_output<W: Write + Send + 'static>(
        title: impl Into<String>,
        writer: W,
        columns: usize,
        color: bool,
        unicode: bool,
        tty: bool,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TaskLogInner {
                title: title.into(),
                limit: None,
                spacing: 1,
                retain_log: false,
                columns: columns.max(1),
                color,
                unicode,
                is_tty: tty,
                started: false,
                last_message_was_raw: false,
                buffers: vec![BufferEntry {
                    header: None,
                    value: String::new(),
                    full: String::new(),
                    result: None,
                }],
                writer: Box::new(writer),
            })),
        }
    }

    /// Caps the number of live lines displayed per buffer.
    pub fn limit(self, limit: usize) -> Self {
        if let Ok(mut guard) = self.inner.lock() {
            guard.limit = Some(limit);
        }
        self
    }

    /// Sets the number of blank guide lines below the title (default: `1`).
    pub fn spacing(self, spacing: usize) -> Self {
        if let Ok(mut guard) = self.inner.lock() {
            guard.spacing = spacing;
        }
        self
    }

    /// When `true`, lines trimmed by `limit` are preserved and printed if the log is shown at completion.
    pub fn retain_log(self, retain: bool) -> Self {
        if let Ok(mut guard) = self.inner.lock() {
            guard.retain_log = retain;
        }
        self
    }

    /// Explicitly prints the task log header (also triggered automatically on first message).
    pub fn start(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.ensure_started();
        }
    }

    /// Appends a line (or multi-line string) to the root log buffer.
    pub fn message(&self, msg: impl AsRef<str>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.append_message(0, msg.as_ref(), false);
        }
    }

    /// Appends raw text without inserting a newline before it when the previous call was also raw.
    pub fn message_raw(&self, msg: impl AsRef<str>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.append_message(0, msg.as_ref(), true);
        }
    }

    /// Creates a named sub-group within this task log.
    pub fn group(&self, name: impl Into<String>) -> TaskLogGroup {
        let index = if let Ok(mut guard) = self.inner.lock() {
            guard.ensure_started();
            guard.buffers.push(BufferEntry {
                header: Some(name.into()),
                value: String::new(),
                full: String::new(),
                result: None,
            });
            guard.buffers.len() - 1
        } else {
            0
        };
        TaskLogGroup {
            inner: Arc::clone(&self.inner),
            index,
        }
    }

    /// Completes the task log as successful, clearing buffered output by default.
    pub fn success(&self, message: impl AsRef<str>) {
        self.success_with(message, false);
    }

    /// Completes the task log as successful, optionally keeping buffered output visible.
    pub fn success_with(&self, message: impl AsRef<str>, show_log: bool) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.finish(BufferStatus::Success, message.as_ref(), show_log);
        }
    }

    /// Completes the task log as failed, retaining buffered output by default.
    pub fn error(&self, message: impl AsRef<str>) {
        self.error_with(message, true);
    }

    /// Completes the task log as failed, controlling whether buffered output is printed.
    pub fn error_with(&self, message: impl AsRef<str>, show_log: bool) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.finish(BufferStatus::Error, message.as_ref(), show_log);
        }
    }
}

impl TaskLogGroup {
    /// Appends a message to this sub-group.
    pub fn message(&self, msg: impl AsRef<str>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.append_message(self.index, msg.as_ref(), false);
        }
    }

    /// Appends raw text to this sub-group.
    pub fn message_raw(&self, msg: impl AsRef<str>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.append_message(self.index, msg.as_ref(), true);
        }
    }

    /// Marks this sub-group as succeeded.
    pub fn success(&self, message: impl AsRef<str>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.complete_group(
                self.index,
                BufferStatus::Success,
                message.as_ref().to_owned(),
            );
        }
    }

    /// Marks this sub-group as failed.
    pub fn error(&self, message: impl AsRef<str>) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.complete_group(self.index, BufferStatus::Error, message.as_ref().to_owned());
        }
    }
}

/// Creates a new [`TaskLog`], mirroring `taskLog()` in `@clack/prompts`.
pub fn task_log(title: impl Into<String>) -> TaskLog {
    TaskLog::new(title)
}

fn erase_lines(count: usize) -> String {
    let mut out = String::new();
    for i in 0..count {
        out.push_str("\x1b[2K");
        if i + 1 < count {
            out.push_str("\x1b[1A");
        }
    }
    if count > 0 {
        out.push('\r');
    }
    out
}
