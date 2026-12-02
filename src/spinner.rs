//! Animated terminal spinner matching `spinner()` in `@clack/prompts`.
//!
//! Runs on a lightweight `std::thread`, so it works in both synchronous and async Rust
//! applications with zero external dependencies.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::ansi::{Style, paint_one, use_color, wrap_ansi};
use crate::settings::{is_accessible, is_ci, settings};
use crate::symbols::{Symbols, is_unicode_supported};
use crate::term::{get_columns, is_tty};

const ACCESSIBLE_HEARTBEAT: Duration = Duration::from_secs(30);
const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";

/// Progress indicator displayed alongside a [`Spinner`]'s message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpinnerIndicator {
    /// Animated trailing dots (`.`, `..`, `...`).
    #[default]
    Dots,
    /// Elapsed elapsed-time badge (`[5s]`, `[1m 12s]`).
    Timer,
}

type FrameStyler = Arc<dyn Fn(&str, bool) -> String + Send + Sync>;

struct SpinnerShared {
    message: String,
    prev_message: Option<String>,
    prev_frame: String,
    origin: Instant,
    active: bool,
    stopped: bool,
    cancelled: bool,
    writer: Box<dyn Write + Send>,
}

/// Thread-safe handle for updating a running [`Spinner`]'s message from any thread.
#[derive(Clone)]
pub struct SpinnerMessageHandle {
    shared: Arc<Mutex<SpinnerShared>>,
}

impl SpinnerMessageHandle {
    /// Updates the spinner's live status message.
    pub fn set(&self, msg: impl AsRef<str>) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.message = remove_trailing_dots(msg.as_ref());
        }
    }
}

/// Animated Clack spinner with dots or timer indicator, CI fallback, and accessible mode.
pub struct Spinner {
    indicator: SpinnerIndicator,
    frames: Vec<String>,
    delay: Duration,
    style_frame: FrameStyler,
    cancel_message: Option<String>,
    error_message: Option<String>,
    with_guide: Option<bool>,
    accessible: Option<bool>,
    ci: bool,
    tty: bool,
    color: bool,
    unicode: bool,
    columns: usize,
    shared: Arc<Mutex<SpinnerShared>>,
    stop_flag: Arc<AtomicBool>,
    condvar: Arc<Condvar>,
    handle: Option<JoinHandle<()>>,
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl Spinner {
    /// Creates a new [`Spinner`] configured for the current terminal.
    pub fn new() -> Self {
        let unicode = is_unicode_supported();
        let frames = default_frames(unicode);
        let delay = default_delay(unicode);
        Self {
            indicator: SpinnerIndicator::Dots,
            frames,
            delay,
            style_frame: Arc::new(|frame, color| paint_one(Style::Magenta, frame, color)),
            cancel_message: None,
            error_message: None,
            with_guide: None,
            accessible: None,
            ci: is_ci(),
            tty: is_tty(),
            color: use_color(),
            unicode,
            columns: get_columns(),
            shared: Arc::new(Mutex::new(SpinnerShared {
                message: String::new(),
                prev_message: None,
                prev_frame: String::new(),
                origin: Instant::now(),
                active: false,
                stopped: false,
                cancelled: false,
                writer: Box::new(io::stdout()),
            })),
            stop_flag: Arc::new(AtomicBool::new(false)),
            condvar: Arc::new(Condvar::new()),
            handle: None,
        }
    }

    /// Creates a [`Spinner`] writing into a custom `Write + Send` sink (useful for tests).
    pub fn with_output<W: Write + Send + 'static>(
        writer: W,
        columns: usize,
        color: bool,
        unicode: bool,
        tty: bool,
    ) -> Self {
        let mut s = Self::new();
        s.frames = default_frames(unicode);
        s.delay = default_delay(unicode);
        s.columns = columns.max(1);
        s.color = color;
        s.unicode = unicode;
        s.tty = tty;
        s.ci = false;
        if let Ok(mut guard) = s.shared.lock() {
            guard.writer = Box::new(writer);
        }
        s
    }

    /// Selects the indicator style (`Dots` or `Timer`).
    pub fn indicator(mut self, indicator: SpinnerIndicator) -> Self {
        self.indicator = indicator;
        self
    }

    /// Overrides the animation frames.
    pub fn frames<I, S>(mut self, frames: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let list: Vec<String> = frames.into_iter().map(Into::into).collect();
        if !list.is_empty() {
            self.frames = list;
        }
        self
    }

    /// Overrides the frame interval delay.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Sets a custom styling function applied to each spinner frame.
    pub fn style_frame(mut self, f: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        self.style_frame = Arc::new(move |frame, _| f(frame));
        self
    }

    /// Sets the fallback cancellation message.
    pub fn cancel_message(mut self, msg: impl Into<String>) -> Self {
        self.cancel_message = Some(msg.into());
        self
    }

    /// Sets the fallback error message.
    pub fn error_message(mut self, msg: impl Into<String>) -> Self {
        self.error_message = Some(msg.into());
        self
    }

    /// Overrides whether the leading vertical guide bar is printed.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Overrides accessible (static, screen-reader friendly) mode.
    pub fn accessible(mut self, enabled: bool) -> Self {
        self.accessible = Some(enabled);
        self
    }

    /// Forces CI mode on or off (primarily for testing).
    pub fn ci(mut self, enabled: bool) -> Self {
        self.ci = enabled;
        self
    }

    /// Returns a cloneable thread-safe handle to update the spinner message.
    pub fn message_handle(&self) -> SpinnerMessageHandle {
        SpinnerMessageHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Starts the spinner animation with an initial `msg`.
    pub fn start(&mut self, msg: impl AsRef<str>) {
        // Stop any previous run first.
        if self.handle.is_some() {
            self.clear();
        }

        let accessible = is_accessible(self.accessible);
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let symbols = Symbols::for_unicode(self.unicode);

        {
            let Ok(mut guard) = self.shared.lock() else {
                return;
            };
            guard.active = true;
            guard.stopped = false;
            guard.cancelled = false;
            guard.message = remove_trailing_dots(msg.as_ref());
            guard.prev_message = None;
            guard.prev_frame.clear();
            guard.origin = Instant::now();

            if accessible {
                if !guard.message.is_empty() {
                    let line = format!("{}\n", guard.message);
                    let _ = guard.writer.write_all(line.as_bytes());
                    let _ = guard.writer.flush();
                }
            } else {
                if self.tty {
                    let _ = guard.writer.write_all(HIDE_CURSOR.as_bytes());
                }
                if has_guide {
                    let bar = format!("{}\n", paint_one(Style::Gray, symbols.bar, self.color));
                    let _ = guard.writer.write_all(bar.as_bytes());
                }
                let _ = guard.writer.flush();
            }
        }

        self.stop_flag.store(false, Ordering::SeqCst);

        let shared = Arc::clone(&self.shared);
        let stop_flag = Arc::clone(&self.stop_flag);
        let condvar = Arc::clone(&self.condvar);
        let frames = self.frames.clone();
        let delay = self.delay;
        let frame_styler = Arc::clone(&self.style_frame);
        let indicator = self.indicator;
        let ci = self.ci;
        let color = self.color;
        let columns = self.columns;

        let handle = thread::spawn(move || {
            let mut frame_index = 0usize;
            let mut indicator_timer = 0.0_f64;

            if accessible {
                let Ok(mut guard) = shared.lock() else {
                    return;
                };
                while !stop_flag.load(Ordering::SeqCst) && !guard.stopped {
                    let Ok((g, timeout)) = condvar.wait_timeout(guard, ACCESSIBLE_HEARTBEAT) else {
                        return;
                    };
                    guard = g;
                    if stop_flag.load(Ordering::SeqCst) || guard.stopped {
                        break;
                    }
                    if timeout.timed_out() {
                        let line = if guard.message.is_empty() {
                            "still working\n".to_owned()
                        } else {
                            format!("still working: {}\n", guard.message)
                        };
                        let _ = guard.writer.write_all(line.as_bytes());
                        let _ = guard.writer.flush();
                    }
                }
                return;
            }

            let Ok(mut guard) = shared.lock() else {
                return;
            };
            while !stop_flag.load(Ordering::SeqCst) && !guard.stopped {
                let should_draw =
                    !(ci && guard.prev_message.as_deref() == Some(guard.message.as_str()));
                if should_draw {
                    clear_prev_message(&mut guard, ci, columns);
                    let cur_msg = guard.message.clone();
                    guard.prev_message = Some(cur_msg.clone());

                    let raw_frame = frames.get(frame_index).map_or("", String::as_str);
                    let styled_frame = frame_styler(raw_frame, color);

                    let output_msg = if ci {
                        format!("{styled_frame}  {cur_msg}...")
                    } else if indicator == SpinnerIndicator::Timer {
                        format!("{styled_frame}  {cur_msg} {}", format_timer(guard.origin))
                    } else {
                        let dot_count = (indicator_timer.floor() as usize).min(3);
                        format!("{styled_frame}  {cur_msg}{}", ".".repeat(dot_count))
                    };

                    let wrapped = wrap_ansi(&output_msg, columns);
                    guard.prev_frame.clone_from(&wrapped);
                    let _ = guard.writer.write_all(wrapped.as_bytes());
                    let _ = guard.writer.flush();

                    frame_index = if frame_index + 1 < frames.len() {
                        frame_index + 1
                    } else {
                        0
                    };
                    indicator_timer = if indicator_timer < 4.0 {
                        indicator_timer + 0.125
                    } else {
                        0.0
                    };
                }

                let Ok((g, _)) = condvar.wait_timeout(guard, delay) else {
                    return;
                };
                guard = g;
            }
        });

        self.handle = Some(handle);
    }

    /// Updates the message displayed by the running spinner.
    pub fn message(&self, msg: impl AsRef<str>) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.message = remove_trailing_dots(msg.as_ref());
        }
    }

    /// Stops the spinner in a successful state (`◇` in green).
    pub fn stop(&mut self, msg: impl AsRef<str>) {
        self.finish(msg.as_ref(), 0, false);
    }

    /// Stops the spinner in a canceled state (`■` in red).
    pub fn cancel(&mut self, msg: impl AsRef<str>) {
        self.finish(msg.as_ref(), 1, false);
    }

    /// Stops the spinner in an error state (`▲` in red).
    pub fn error(&mut self, msg: impl AsRef<str>) {
        self.finish(msg.as_ref(), 2, false);
    }

    /// Clears the spinner output silently without printing a final status line.
    pub fn clear(&mut self) {
        self.finish("", 0, true);
    }

    /// Returns `true` if the spinner was stopped via [`Self::cancel`].
    pub fn is_cancelled(&self) -> bool {
        self.shared.lock().map(|g| g.cancelled).unwrap_or(false)
    }

    fn finish(&mut self, msg: &str, code: u8, silent: bool) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.shared.lock() {
            if !guard.active {
                return;
            }
            guard.stopped = true;
        }
        self.condvar.notify_all();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }

        let accessible = is_accessible(self.accessible);
        let symbols = Symbols::for_unicode(self.unicode);
        let global = settings();

        let Ok(mut guard) = self.shared.lock() else {
            return;
        };
        guard.active = false;
        guard.cancelled = code == 1;

        if !accessible {
            clear_prev_message(&mut guard, self.ci, self.columns);
        }

        let final_msg = if msg.is_empty() {
            guard.message.clone()
        } else {
            msg.to_owned()
        };

        if !silent {
            if accessible {
                let fallback = match code {
                    1 => self
                        .cancel_message
                        .as_deref()
                        .unwrap_or(global.messages.cancel.as_str()),
                    2 => self
                        .error_message
                        .as_deref()
                        .unwrap_or(global.messages.error.as_str()),
                    _ => "Done",
                };
                let text = if final_msg.is_empty() {
                    fallback.to_owned()
                } else {
                    final_msg
                };
                let line = if self.indicator == SpinnerIndicator::Timer {
                    format!("{text} {}\n", format_timer(guard.origin))
                } else {
                    format!("{text}\n")
                };
                let _ = guard.writer.write_all(line.as_bytes());
            } else {
                let step = match code {
                    0 => paint_one(Style::Green, symbols.step_submit, self.color),
                    1 => paint_one(Style::Red, symbols.step_cancel, self.color),
                    _ => paint_one(Style::Red, symbols.step_error, self.color),
                };
                let line = if self.indicator == SpinnerIndicator::Timer {
                    format!("{step}  {final_msg} {}\n", format_timer(guard.origin))
                } else {
                    format!("{step}  {final_msg}\n")
                };
                let _ = guard.writer.write_all(line.as_bytes());
            }
        }

        if !accessible && self.tty {
            let _ = guard.writer.write_all(SHOW_CURSOR.as_bytes());
        }
        let _ = guard.writer.flush();
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        let active = self.shared.lock().is_ok_and(|g| g.active);
        if active {
            self.clear();
        } else if let Some(handle) = self.handle.take() {
            self.stop_flag.store(true, Ordering::SeqCst);
            self.condvar.notify_all();
            let _ = handle.join();
        }
    }
}

/// Creates a new [`Spinner`], mirroring `spinner()` in `@clack/prompts`.
pub fn spinner() -> Spinner {
    Spinner::new()
}

fn default_frames(unicode: bool) -> Vec<String> {
    if unicode {
        ["◒", "◐", "◓", "◑"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    } else {
        ["•", "o", "O", "0"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    }
}

const fn default_delay(unicode: bool) -> Duration {
    if unicode {
        Duration::from_millis(80)
    } else {
        Duration::from_millis(120)
    }
}

fn remove_trailing_dots(msg: &str) -> String {
    msg.trim_end_matches('.').to_owned()
}

fn format_timer(origin: Instant) -> String {
    let total_secs = origin.elapsed().as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    if mins > 0 {
        format!("[{mins}m {secs}s]")
    } else {
        format!("[{secs}s]")
    }
}

fn clear_prev_message(shared: &mut SpinnerShared, ci: bool, columns: usize) {
    if shared.prev_message.is_none() {
        return;
    }
    if ci {
        let _ = shared.writer.write_all(b"\n");
    }
    let wrapped = wrap_ansi(&shared.prev_frame, columns);
    let line_count = wrapped.split('\n').count();
    if line_count > 1 {
        let up = format!("\x1b[{}A", line_count - 1);
        let _ = shared.writer.write_all(up.as_bytes());
    }
    let _ = shared.writer.write_all(b"\r\x1b[J");
}
