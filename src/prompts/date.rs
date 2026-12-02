//! Interactive date segment picker matching `date()` in `@clack/prompts`.

use std::fmt;

use crate::ansi::{Style, paint, paint_one};
use crate::error::{PromptError, PromptResult};
use crate::settings::settings;
use crate::symbols::State;
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type Validator = Box<dyn Fn(Option<DateValue>) -> Result<(), String>>;

/// Calendar date value (`year`, `month`, `day`) with zero external dependencies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateValue {
    /// Four-digit calendar year (e.g. `2026`).
    pub year: i32,
    /// Calendar month in `1..=12`.
    pub month: u8,
    /// Day of month in `1..=31` (validated against month/leap year).
    pub day: u8,
}

impl DateValue {
    /// Constructs a validated [`DateValue`], returning `None` for out-of-range dates.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        let max_day = days_in_month(year, month);
        if day == 0 || day > max_day {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// Formats the date as ISO-8601 (`YYYY-MM-DD`).
    pub fn iso_string(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Formats the date according to `format`.
    pub fn format(self, format: DateFormat) -> String {
        let sep = format.separator();
        format
            .segments()
            .iter()
            .map(|seg| match seg {
                SegmentKind::Year => format!("{:04}", self.year),
                SegmentKind::Month => format!("{:02}", self.month),
                SegmentKind::Day => format!("{:02}", self.day),
            })
            .collect::<Vec<_>>()
            .join(sep)
    }
}

impl fmt::Display for DateValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.iso_string())
    }
}

/// Segment ordering and separator used by [`DatePrompt`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateFormat {
    /// ISO order `YYYY-MM-DD` (default).
    #[default]
    Ymd,
    /// US order `MM/DD/YYYY`.
    Mdy,
    /// European slash order `DD/MM/YYYY`.
    Dmy,
    /// Slash ISO order `YYYY/MM/DD`.
    YmdSlash,
    /// European dot order `DD.MM.YYYY`.
    DmyDot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentKind {
    Year,
    Month,
    Day,
}

impl SegmentKind {
    const fn width(self) -> usize {
        match self {
            Self::Year => 4,
            Self::Month | Self::Day => 2,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Year => "yyyy",
            Self::Month => "mm",
            Self::Day => "dd",
        }
    }
}

impl DateFormat {
    const fn segments(self) -> [SegmentKind; 3] {
        match self {
            Self::Ymd | Self::YmdSlash => [SegmentKind::Year, SegmentKind::Month, SegmentKind::Day],
            Self::Mdy => [SegmentKind::Month, SegmentKind::Day, SegmentKind::Year],
            Self::Dmy | Self::DmyDot => [SegmentKind::Day, SegmentKind::Month, SegmentKind::Year],
        }
    }

    const fn separator(self) -> &'static str {
        match self {
            Self::Ymd => "-",
            Self::Mdy | Self::Dmy | Self::YmdSlash => "/",
            Self::DmyDot => ".",
        }
    }
}

/// Returns `true` if `year` is a Gregorian leap year.
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns the number of days in `month` (`1..=12`) for `year`.
pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 31,
    }
}

struct DateState {
    year_digits: String,
    month_digits: String,
    day_digits: String,
    seg_index: usize,
    replace_on_digit: bool,
    inline_error: Option<String>,
}

impl DateState {
    fn from_initial(initial: Option<DateValue>) -> Self {
        match initial {
            Some(d) => Self {
                year_digits: format!("{:04}", d.year),
                month_digits: format!("{:02}", d.month),
                day_digits: format!("{:02}", d.day),
                seg_index: 0,
                replace_on_digit: true,
                inline_error: None,
            },
            None => Self {
                year_digits: String::new(),
                month_digits: String::new(),
                day_digits: String::new(),
                seg_index: 0,
                replace_on_digit: false,
                inline_error: None,
            },
        }
    }

    fn segment_ref(&self, kind: SegmentKind) -> &str {
        match kind {
            SegmentKind::Year => &self.year_digits,
            SegmentKind::Month => &self.month_digits,
            SegmentKind::Day => &self.day_digits,
        }
    }

    fn segment_mut(&mut self, kind: SegmentKind) -> &mut String {
        match kind {
            SegmentKind::Year => &mut self.year_digits,
            SegmentKind::Month => &mut self.month_digits,
            SegmentKind::Day => &mut self.day_digits,
        }
    }

    fn push_digit(&mut self, format: DateFormat, digit: char) {
        let segs = format.segments();
        let kind = segs[self.seg_index];
        let max_len = kind.width();
        let should_clear = self.replace_on_digit || self.segment_ref(kind).len() >= max_len;
        if should_clear {
            self.segment_mut(kind).clear();
            self.replace_on_digit = false;
        }
        self.segment_mut(kind).push(digit);
        let filled = self.segment_ref(kind).len() >= max_len;
        self.refresh_inline_error();
        if filled && self.seg_index + 1 < 3 && self.inline_error.is_none() {
            self.seg_index += 1;
            self.replace_on_digit = true;
        }
    }

    fn backspace(&mut self, format: DateFormat) {
        let segs = format.segments();
        let kind = segs[self.seg_index];
        if self.segment_ref(kind).is_empty() && self.seg_index > 0 {
            self.seg_index -= 1;
            let prev = segs[self.seg_index];
            self.segment_mut(prev).pop();
        } else {
            self.segment_mut(kind).pop();
        }
        self.replace_on_digit = false;
        self.refresh_inline_error();
    }

    fn step_segment_value(&mut self, format: DateFormat, delta: i32) {
        let kind = format.segments()[self.seg_index];
        match kind {
            SegmentKind::Year => {
                let current = self.year_digits.parse::<i32>().unwrap_or(2026);
                let next = (current + delta).clamp(1, 9999);
                self.year_digits = format!("{next:04}");
            }
            SegmentKind::Month => {
                let current = self.month_digits.parse::<i32>().unwrap_or(0);
                let next = if current == 0 {
                    if delta >= 0 { 1 } else { 12 }
                } else {
                    let v = current + delta;
                    if v < 1 {
                        12
                    } else if v > 12 {
                        1
                    } else {
                        v
                    }
                };
                self.month_digits = format!("{next:02}");
            }
            SegmentKind::Day => {
                let year = self.year_digits.parse::<i32>().unwrap_or(2024);
                let month = self
                    .month_digits
                    .parse::<u8>()
                    .ok()
                    .filter(|&m| (1..=12).contains(&m))
                    .unwrap_or(1);
                let max_day = i32::from(days_in_month(year, month));
                let current = self.day_digits.parse::<i32>().unwrap_or(0);
                let next = if current == 0 {
                    if delta >= 0 { 1 } else { max_day }
                } else {
                    let v = current + delta;
                    if v < 1 {
                        max_day
                    } else if v > max_day {
                        1
                    } else {
                        v
                    }
                };
                self.day_digits = format!("{next:02}");
            }
        }
        self.replace_on_digit = true;
        self.refresh_inline_error();
    }

    fn refresh_inline_error(&mut self) {
        let date_cfg = settings().date;
        if let Ok(m) = self.month_digits.parse::<u16>()
            && (m > 12 || (self.month_digits.len() == 2 && m == 0))
        {
            self.inline_error = Some(date_cfg.invalid_month);
            return;
        }
        if let Ok(d) = self.day_digits.parse::<u16>() {
            let month = self
                .month_digits
                .parse::<u8>()
                .ok()
                .filter(|&m| (1..=12).contains(&m));
            let year = self.year_digits.parse::<i32>().unwrap_or(2024);
            let max_day = month.map_or(31, |m| days_in_month(year, m));
            if d > u16::from(max_day) || (self.day_digits.len() == 2 && d == 0) {
                let msg = match month {
                    Some(m) => date_cfg.format_invalid_day(max_day, m),
                    None => format!("There are only {max_day} days in a month"),
                };
                self.inline_error = Some(msg);
                return;
            }
        }
        self.inline_error = None;
    }

    fn to_date_value(&self) -> Option<DateValue> {
        if self.year_digits.is_empty() || self.month_digits.is_empty() || self.day_digits.is_empty()
        {
            return None;
        }
        let y = self.year_digits.parse::<i32>().ok()?;
        let m = self.month_digits.parse::<u8>().ok()?;
        let d = self.day_digits.parse::<u8>().ok()?;
        DateValue::new(y, m, d)
    }

    fn render_segments(&self, format: DateFormat, state: State, color: bool) -> String {
        if matches!(state, State::Submit | State::Cancel) {
            return self
                .to_date_value()
                .map(|d| d.format(format))
                .unwrap_or_default();
        }
        let sep = paint_one(Style::Gray, format.separator(), color);
        format
            .segments()
            .iter()
            .enumerate()
            .map(|(i, &kind)| {
                let raw = self.segment_ref(kind);
                let is_active = i == self.seg_index;
                if raw.is_empty() {
                    if is_active {
                        paint_one(Style::Inverse, kind.label(), color)
                    } else {
                        paint_one(Style::Dim, kind.label(), color)
                    }
                } else {
                    let padded = format!("{raw:_<width$}", width = kind.width());
                    if is_active {
                        paint_one(Style::Inverse, &padded.replace('_', " "), color)
                    } else {
                        padded.replace('_', &paint_one(Style::Dim, " ", color))
                    }
                }
            })
            .collect::<Vec<_>>()
            .join(&sep)
    }
}

/// Builder for an interactive date picker prompt (`date`).
pub struct DatePrompt {
    message: String,
    format: DateFormat,
    initial_value: Option<DateValue>,
    default_value: Option<DateValue>,
    min_date: Option<DateValue>,
    max_date: Option<DateValue>,
    validate: Option<Validator>,
    with_guide: Option<bool>,
}

impl DatePrompt {
    /// Creates a new [`DatePrompt`] (`DateFormat::Ymd` by default).
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            format: DateFormat::Ymd,
            initial_value: None,
            default_value: None,
            min_date: None,
            max_date: None,
            validate: None,
            with_guide: None,
        }
    }

    /// Selects the date segment ordering and separator.
    pub fn format(mut self, format: DateFormat) -> Self {
        self.format = format;
        self
    }

    /// Pre-populates the editable date segments.
    pub fn initial_value(mut self, date: DateValue) -> Self {
        self.initial_value = Some(date);
        self
    }

    /// Fallback date returned when submitting blank segments.
    pub fn default_value(mut self, date: DateValue) -> Self {
        self.default_value = Some(date);
        self
    }

    /// Sets the inclusive minimum allowed date.
    pub fn min_date(mut self, min: DateValue) -> Self {
        self.min_date = Some(min);
        self
    }

    /// Sets the inclusive maximum allowed date.
    pub fn max_date(mut self, max: DateValue) -> Self {
        self.max_date = Some(max);
        self
    }

    /// Attaches a custom validation closure.
    pub fn validate(
        mut self,
        f: impl Fn(Option<DateValue>) -> Result<(), String> + 'static,
    ) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical guide rail is rendered.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<DateValue> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<DateValue> {
        let mut ds = DateState::from_initial(self.initial_value);
        let mut state = State::Initial;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, state, &ds, &error_msg);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, State::Cancel, &ds, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    let frame = self.render(io, State::Cancel, &ds, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Left | Key::BackTab => {
                    ds.seg_index = ds.seg_index.saturating_sub(1);
                    ds.replace_on_digit = true;
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Right | Key::Tab => {
                    if ds.seg_index < 2 {
                        ds.seg_index += 1;
                    }
                    ds.replace_on_digit = true;
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Up => {
                    ds.step_segment_value(self.format, 1);
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Down => {
                    ds.step_segment_value(self.format, -1);
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Backspace | Key::Delete => {
                    ds.backspace(self.format);
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Char(ch) if ch.is_ascii_digit() => {
                    ds.push_digit(self.format, ch);
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Char('-' | '/' | '.') => {
                    if ds.seg_index < 2 {
                        ds.seg_index += 1;
                        ds.replace_on_digit = true;
                    }
                    state = State::Active;
                }
                Key::Enter => {
                    let candidate = ds.to_date_value().or(self.default_value);
                    match self.validate_date(&ds, candidate) {
                        Ok(valid) => {
                            let final_state = DateState::from_initial(Some(valid));
                            let frame = self.render(io, State::Submit, &final_state, "");
                            renderer.draw(io, &frame)?;
                            return Ok(valid);
                        }
                        Err(err) => {
                            state = State::Error;
                            error_msg = err;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn validate_date(&self, ds: &DateState, value: Option<DateValue>) -> Result<DateValue, String> {
        if let Some(inline) = &ds.inline_error {
            return Err(inline.clone());
        }
        let date_cfg = settings().date;
        let Some(date) = value else {
            if let Some(v) = &self.validate {
                v(None)?;
            }
            return Err(date_cfg.required);
        };
        if let Some(min) = self.min_date
            && date < min
        {
            return Err(date_cfg.format_after_min(&min.iso_string()));
        }
        if let Some(max) = self.max_date
            && date > max
        {
            return Err(date_cfg.format_before_max(&max.iso_string()));
        }
        if let Some(v) = &self.validate {
            v(Some(date))?;
        }
        Ok(date)
    }

    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        state: State,
        ds: &DateState,
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);
        let title = format!(
            "{}{}  {}\n",
            if has_guide {
                format!("{gray_bar}\n")
            } else {
                String::new()
            },
            syms.state_symbol(state, color),
            self.message
        );
        let render_state = if state == State::Initial {
            State::Active
        } else {
            state
        };
        let user_input = ds.render_segments(self.format, render_state, color);
        let formatted_value = ds
            .to_date_value()
            .map(|d| d.format(self.format))
            .unwrap_or_default();

        match state {
            State::Error => {
                let err_text = if error.is_empty() {
                    String::new()
                } else {
                    format!("  {}", paint_one(Style::Yellow, error, color))
                };
                let bar = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar, color))
                } else {
                    String::new()
                };
                let bar_end = if has_guide {
                    paint_one(Style::Yellow, syms.bar_end, color)
                } else {
                    String::new()
                };
                format!(
                    "{}\n{bar}{user_input}\n{bar_end}{err_text}\n",
                    title.trim_end()
                )
            }
            State::Submit => {
                let val_text = if formatted_value.is_empty() {
                    String::new()
                } else {
                    format!("  {}", paint_one(Style::Dim, &formatted_value, color))
                };
                let bar = if has_guide { gray_bar } else { String::new() };
                format!("{title}{bar}{val_text}")
            }
            State::Cancel => {
                let val_text = if formatted_value.is_empty() {
                    String::new()
                } else {
                    format!(
                        "  {}",
                        paint(&[Style::Strikethrough, Style::Dim], &formatted_value, color)
                    )
                };
                let bar = if has_guide {
                    gray_bar.clone()
                } else {
                    String::new()
                };
                let tail = if !formatted_value.trim().is_empty() && has_guide {
                    format!("\n{gray_bar}")
                } else {
                    String::new()
                };
                format!("{title}{bar}{val_text}{tail}")
            }
            State::Initial | State::Active | State::Validating => {
                let bar = if has_guide {
                    format!("{}  ", paint_one(Style::Cyan, syms.bar, color))
                } else {
                    String::new()
                };
                let bar_end = if has_guide {
                    paint_one(Style::Cyan, syms.bar_end, color)
                } else {
                    String::new()
                };
                let inline = ds
                    .inline_error
                    .as_deref()
                    .map(|e| format!("\n{bar}{}", paint_one(Style::Yellow, e, color)))
                    .unwrap_or_default();
                format!("{title}{bar}{user_input}{inline}\n{bar_end}\n")
            }
        }
    }
}

/// Creates a [`DatePrompt`], mirroring `date()` in `@clack/prompts`.
pub fn date(message: impl Into<String>) -> DatePrompt {
    DatePrompt::new(message)
}
