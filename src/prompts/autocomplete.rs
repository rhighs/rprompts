//! Searchable autocomplete single-select and multi-select prompts matching
//! `autocomplete()` and `autocompleteMultiselect()` in `@clack/prompts`.

use crate::ansi::{Style, display_width, paint, paint_one};
use crate::error::{PromptError, PromptResult};
use crate::limit::{LimitOptionsParams, limit_options};
use crate::prompts::{OptionItem, TextBuffer};
use crate::settings::settings;
use crate::symbols::{State, Symbols};
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

type FilterFn<T> = Box<dyn Fn(&str, &OptionItem<T>) -> bool>;
type DynamicOptionsFn<T> = Box<dyn Fn(&str) -> Vec<OptionItem<T>>>;
type SingleValidator<T> = Box<dyn Fn(Option<&T>) -> Result<(), String>>;
type MultiValidator<T> = Box<dyn Fn(&[T]) -> Result<(), String>>;

enum OptionSource<T> {
    Static(Vec<OptionItem<T>>),
    Dynamic(DynamicOptionsFn<T>),
}

impl<T: Clone> OptionSource<T> {
    fn resolve(&self, query: &str) -> Vec<OptionItem<T>> {
        match self {
            Self::Static(list) => list.clone(),
            Self::Dynamic(f) => f(query),
        }
    }
}

fn default_filter<T>(search: &str, opt: &OptionItem<T>) -> bool {
    if search.is_empty() {
        return true;
    }
    let q = search.to_lowercase();
    let label_match = opt.label.to_lowercase().contains(&q);
    let hint_match = opt
        .hint
        .as_deref()
        .is_some_and(|h| h.to_lowercase().contains(&q));
    label_match || hint_match
}

/// Builder for a searchable single-select autocomplete prompt.
pub struct AutocompletePrompt<T> {
    message: String,
    source: OptionSource<T>,
    placeholder: Option<String>,
    initial_value: Option<T>,
    initial_user_input: Option<String>,
    max_items: Option<usize>,
    complete_on_tab: bool,
    filter: Option<FilterFn<T>>,
    validate: Option<SingleValidator<T>>,
    with_guide: Option<bool>,
}

impl<T: Clone + PartialEq> AutocompletePrompt<T> {
    /// Creates a new [`AutocompletePrompt<T>`].
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: OptionSource::Static(Vec::new()),
            placeholder: None,
            initial_value: None,
            initial_user_input: None,
            max_items: None,
            complete_on_tab: false,
            filter: None,
            validate: None,
            with_guide: None,
        }
    }

    /// Sets static options for autocomplete.
    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.source = OptionSource::Static(options.into_iter().collect());
        self
    }

    /// Sets a dynamic options provider invoked with the current search input.
    pub fn options_fn(mut self, f: impl Fn(&str) -> Vec<OptionItem<T>> + 'static) -> Self {
        self.source = OptionSource::Dynamic(Box::new(f));
        self
    }

    /// Sets placeholder text shown when the search input is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets the initially focused option by value.
    pub fn initial_value(mut self, value: T) -> Self {
        self.initial_value = Some(value);
        self
    }

    /// Pre-populates the search input field.
    pub fn initial_user_input(mut self, input: impl Into<String>) -> Self {
        self.initial_user_input = Some(input.into());
        self
    }

    /// Sets the maximum visible suggestions in the sliding window.
    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    /// Enables completing the search text to the focused option's label on `Tab`.
    pub fn complete_on_tab(mut self, enabled: bool) -> Self {
        self.complete_on_tab = enabled;
        self
    }

    /// Overrides the matching predicate used to filter options.
    pub fn filter(mut self, f: impl Fn(&str, &OptionItem<T>) -> bool + 'static) -> Self {
        self.filter = Some(Box::new(f));
        self
    }

    /// Attaches a validation closure checked on submit.
    pub fn validate(mut self, f: impl Fn(Option<&T>) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical guide rail is shown.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<T> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<T> {
        let mut buf = TextBuffer::new(self.initial_user_input.as_deref().unwrap_or(""));
        let mut state = State::Initial;
        let mut is_navigating = false;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        let mut all_options = self.source.resolve(&buf.as_string());
        let mut filtered = self.filter_options(&buf.as_string(), &all_options);
        let mut cursor = self
            .initial_value
            .as_ref()
            .and_then(|init| {
                filtered
                    .iter()
                    .position(|o| !o.disabled && &o.value == init)
            })
            .or_else(|| filtered.iter().position(|o| !o.disabled))
            .unwrap_or(0);

        loop {
            let frame = self.render(
                io,
                state,
                &buf,
                is_navigating,
                &all_options,
                &filtered,
                cursor,
                &error_msg,
            );
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(
                        io,
                        State::Cancel,
                        &buf,
                        is_navigating,
                        &all_options,
                        &filtered,
                        cursor,
                        "",
                    );
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    let frame = self.render(
                        io,
                        State::Cancel,
                        &buf,
                        is_navigating,
                        &all_options,
                        &filtered,
                        cursor,
                        "",
                    );
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Up => {
                    if !filtered.is_empty() {
                        cursor = step_enabled(&filtered, cursor, false);
                        is_navigating = true;
                        state = State::Active;
                        error_msg.clear();
                    }
                }
                Key::Down => {
                    if !filtered.is_empty() {
                        cursor = step_enabled(&filtered, cursor, true);
                        is_navigating = true;
                        state = State::Active;
                        error_msg.clear();
                    }
                }
                Key::Tab if self.complete_on_tab => {
                    if let Some(opt) = filtered.get(cursor)
                        && !opt.disabled
                    {
                        buf.set(&opt.label);
                        is_navigating = false;
                        state = State::Active;
                        error_msg.clear();
                        all_options = self.source.resolve(&buf.as_string());
                        filtered = self.filter_options(&buf.as_string(), &all_options);
                        cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                    }
                }
                Key::Enter => {
                    let selected_opt = filtered.get(cursor).filter(|o| !o.disabled);
                    if let Some(validate) = &self.validate
                        && let Err(err) = validate(selected_opt.map(|o| &o.value))
                    {
                        state = State::Error;
                        error_msg = err;
                        continue;
                    }
                    if let Some(opt) = selected_opt {
                        let chosen = opt.value.clone();
                        let frame = self.render(
                            io,
                            State::Submit,
                            &buf,
                            is_navigating,
                            &all_options,
                            &filtered,
                            cursor,
                            "",
                        );
                        renderer.draw(io, &frame)?;
                        return Ok(chosen);
                    }
                    state = State::Error;
                    "No matching option selected".clone_into(&mut error_msg);
                }
                Key::Backspace => {
                    buf.backspace();
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Delete => {
                    buf.delete();
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Left => {
                    buf.move_left();
                    is_navigating = false;
                    state = State::Active;
                }
                Key::Right => {
                    buf.move_right();
                    is_navigating = false;
                    state = State::Active;
                }
                Key::Home | Key::CtrlA => {
                    buf.move_home();
                    is_navigating = false;
                    state = State::Active;
                }
                Key::End | Key::CtrlE => {
                    buf.move_end();
                    is_navigating = false;
                    state = State::Active;
                }
                Key::CtrlU => {
                    buf.delete_to_start();
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Space => {
                    buf.insert(' ');
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Char(ch) if !ch.is_control() => {
                    buf.insert(ch);
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                _ => {}
            }
        }
    }

    fn filter_options(&self, query: &str, all: &[OptionItem<T>]) -> Vec<OptionItem<T>> {
        all.iter()
            .filter(|opt| match &self.filter {
                Some(f) => f(query, opt),
                None => default_filter(query, opt),
            })
            .cloned()
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        state: State,
        buf: &TextBuffer,
        is_navigating: bool,
        all_options: &[OptionItem<T>],
        filtered: &[OptionItem<T>],
        cursor: usize,
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let cols = io.columns();
        let rows = io.rows();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);
        let user_input = buf.as_string();

        let mut headings: Vec<String> = Vec::new();
        if has_guide {
            headings.push(gray_bar.clone());
        }
        headings.push(format!(
            "{}  {}",
            syms.state_symbol(state, color),
            self.message
        ));

        match state {
            State::Submit => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let selected_label = filtered
                    .get(cursor)
                    .map(|o| paint_one(Style::Dim, &o.label, color))
                    .unwrap_or_default();
                headings.push(format!("{prefix}{selected_label}"));
                headings.join("\n")
            }
            State::Cancel => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                let cancelled = if user_input.trim().is_empty() {
                    String::new()
                } else {
                    paint(&[Style::Strikethrough, Style::Dim], &user_input, color)
                };
                headings.push(format!("{prefix}{cancelled}"));
                headings.join("\n")
            }
            State::Initial | State::Active | State::Error | State::Validating => {
                let bar_style = if state == State::Error {
                    Style::Yellow
                } else {
                    Style::Cyan
                };
                let guide_bar = paint_one(bar_style, syms.bar, color);
                let guide_prefix = if has_guide {
                    format!("{guide_bar}  ")
                } else {
                    String::new()
                };
                let guide_end = if has_guide {
                    paint_one(bar_style, syms.bar_end, color)
                } else {
                    String::new()
                };

                let search_text = if is_navigating {
                    if user_input.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", paint_one(Style::Dim, &user_input, color))
                    }
                } else if user_input.is_empty() {
                    if let Some(ph) = &self.placeholder {
                        format!(" {}", paint_one(Style::Dim, ph, color))
                    } else {
                        format!(" {}", buf.render_with_cursor(color))
                    }
                } else {
                    format!(" {}", buf.render_with_cursor(color))
                };

                let matches = if filtered.len() == all_options.len() {
                    String::new()
                } else {
                    let plural = if filtered.len() == 1 { "" } else { "es" };
                    paint_one(
                        Style::Dim,
                        &format!(" ({} match{plural})", filtered.len()),
                        color,
                    )
                };

                if has_guide {
                    headings.push(guide_bar);
                }
                headings.push(format!(
                    "{guide_prefix}{}{search_text}{matches}",
                    paint_one(Style::Dim, "Search:", color)
                ));
                if filtered.is_empty() && !user_input.is_empty() {
                    headings.push(format!(
                        "{guide_prefix}{}",
                        paint_one(Style::Yellow, "No matches found", color)
                    ));
                }
                if state == State::Error && !error.is_empty() {
                    headings.push(format!(
                        "{guide_prefix}{}",
                        paint_one(Style::Yellow, error, color)
                    ));
                }

                let mut instructions =
                    vec![format!("{} to select", paint_one(Style::Dim, "↑/↓", color))];
                if self.complete_on_tab {
                    instructions.push(format!("{} complete", paint_one(Style::Dim, "Tab:", color)));
                }
                instructions.push(format!(
                    "{} confirm",
                    paint_one(Style::Dim, "Enter:", color)
                ));
                instructions.push(format!(
                    "{} to search",
                    paint_one(Style::Dim, "Type:", color)
                ));

                let mut footers = vec![format!("{guide_prefix}{}", instructions.join(" • "))];
                if has_guide {
                    footers.push(guide_end);
                }

                let display_options = if filtered.is_empty() {
                    Vec::new()
                } else {
                    limit_options(LimitOptionsParams {
                        options: filtered,
                        cursor,
                        max_items: self.max_items,
                        column_padding: display_width(&guide_prefix),
                        row_padding: headings.len() + footers.len(),
                        columns: cols,
                        rows,
                        color,
                        style: |option, active| {
                            format_autocomplete_option(option, active, &syms, color)
                        },
                    })
                };

                let mut out = headings;
                for line in display_options {
                    out.push(format!("{guide_prefix}{line}"));
                }
                out.extend(footers);
                out.join("\n")
            }
        }
    }
}

/// Builder for a searchable multi-select autocomplete prompt (`autocompleteMultiselect`).
pub struct AutocompleteMultiSelectPrompt<T> {
    message: String,
    source: OptionSource<T>,
    placeholder: Option<String>,
    initial_values: Vec<T>,
    initial_user_input: Option<String>,
    required: bool,
    max_items: Option<usize>,
    filter: Option<FilterFn<T>>,
    validate: Option<MultiValidator<T>>,
    with_guide: Option<bool>,
}

impl<T: Clone + PartialEq> AutocompleteMultiSelectPrompt<T> {
    /// Creates a new [`AutocompleteMultiSelectPrompt<T>`] (`required = false` by default).
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: OptionSource::Static(Vec::new()),
            placeholder: None,
            initial_values: Vec::new(),
            initial_user_input: None,
            required: false,
            max_items: None,
            filter: None,
            validate: None,
            with_guide: None,
        }
    }

    /// Sets static options.
    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.source = OptionSource::Static(options.into_iter().collect());
        self
    }

    /// Sets a dynamic options provider.
    pub fn options_fn(mut self, f: impl Fn(&str) -> Vec<OptionItem<T>> + 'static) -> Self {
        self.source = OptionSource::Dynamic(Box::new(f));
        self
    }

    /// Sets placeholder text for the search box.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets initially selected values.
    pub fn initial_values(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.initial_values.extend(values);
        self
    }

    /// Pre-populates the search field.
    pub fn initial_user_input(mut self, input: impl Into<String>) -> Self {
        self.initial_user_input = Some(input.into());
        self
    }

    /// Requires at least one selected option when `true` (default: `false`).
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Sets maximum visible items in the sliding window.
    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    /// Overrides the filter predicate.
    pub fn filter(mut self, f: impl Fn(&str, &OptionItem<T>) -> bool + 'static) -> Self {
        self.filter = Some(Box::new(f));
        self
    }

    /// Attaches a custom validation closure.
    pub fn validate(mut self, f: impl Fn(&[T]) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    /// Overrides whether the vertical guide rail is shown.
    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    /// Runs the prompt against the live terminal.
    pub fn interact(self) -> PromptResult<Vec<T>> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    /// Runs the prompt against a custom [`TerminalIo`].
    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<Vec<T>> {
        let mut buf = TextBuffer::new(self.initial_user_input.as_deref().unwrap_or(""));
        let mut selected_values = self.initial_values.clone();
        let mut state = State::Initial;
        let mut is_navigating = false;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        let mut all_options = self.source.resolve(&buf.as_string());
        let mut filtered = self.filter_options(&buf.as_string(), &all_options);
        let mut cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);

        loop {
            let frame = self.render(
                io,
                state,
                &buf,
                is_navigating,
                &all_options,
                &filtered,
                cursor,
                &selected_values,
                &error_msg,
            );
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(
                        io,
                        State::Cancel,
                        &buf,
                        is_navigating,
                        &all_options,
                        &filtered,
                        cursor,
                        &selected_values,
                        "",
                    );
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    let frame = self.render(
                        io,
                        State::Cancel,
                        &buf,
                        is_navigating,
                        &all_options,
                        &filtered,
                        cursor,
                        &selected_values,
                        "",
                    );
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Up => {
                    if !filtered.is_empty() {
                        cursor = step_enabled(&filtered, cursor, false);
                        is_navigating = true;
                        state = State::Active;
                        error_msg.clear();
                    }
                }
                Key::Down => {
                    if !filtered.is_empty() {
                        cursor = step_enabled(&filtered, cursor, true);
                        is_navigating = true;
                        state = State::Active;
                        error_msg.clear();
                    }
                }
                Key::Tab => {
                    toggle_focused(&filtered, cursor, &mut selected_values);
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Space if is_navigating => {
                    toggle_focused(&filtered, cursor, &mut selected_values);
                    state = State::Active;
                    error_msg.clear();
                }
                Key::Enter => {
                    if self.required && selected_values.is_empty() {
                        state = State::Error;
                        "Please select at least one item".clone_into(&mut error_msg);
                        continue;
                    }
                    if let Some(validate) = &self.validate
                        && let Err(err) = validate(&selected_values)
                    {
                        state = State::Error;
                        error_msg = err;
                        continue;
                    }
                    let frame = self.render(
                        io,
                        State::Submit,
                        &buf,
                        is_navigating,
                        &all_options,
                        &filtered,
                        cursor,
                        &selected_values,
                        "",
                    );
                    renderer.draw(io, &frame)?;
                    return Ok(selected_values);
                }
                Key::Backspace => {
                    buf.backspace();
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Delete => {
                    buf.delete();
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Left => {
                    buf.move_left();
                    is_navigating = false;
                    state = State::Active;
                }
                Key::Right => {
                    buf.move_right();
                    is_navigating = false;
                    state = State::Active;
                }
                Key::Space => {
                    buf.insert(' ');
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                Key::Char(ch) if !ch.is_control() => {
                    buf.insert(ch);
                    is_navigating = false;
                    state = State::Active;
                    error_msg.clear();
                    all_options = self.source.resolve(&buf.as_string());
                    filtered = self.filter_options(&buf.as_string(), &all_options);
                    cursor = filtered.iter().position(|o| !o.disabled).unwrap_or(0);
                }
                _ => {}
            }
        }
    }

    fn filter_options(&self, query: &str, all: &[OptionItem<T>]) -> Vec<OptionItem<T>> {
        all.iter()
            .filter(|opt| match &self.filter {
                Some(f) => f(query, opt),
                None => default_filter(query, opt),
            })
            .cloned()
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        state: State,
        buf: &TextBuffer,
        is_navigating: bool,
        all_options: &[OptionItem<T>],
        filtered: &[OptionItem<T>],
        cursor: usize,
        selected_values: &[T],
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let cols = io.columns();
        let rows = io.rows();
        let gray_bar = paint_one(Style::Gray, syms.bar, color);
        let user_input = buf.as_string();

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

        match state {
            State::Submit => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                format!(
                    "{title}{prefix}{}",
                    paint_one(
                        Style::Dim,
                        &format!("{} items selected", selected_values.len()),
                        color
                    )
                )
            }
            State::Cancel => {
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                format!(
                    "{title}{prefix}{}",
                    paint(&[Style::Strikethrough, Style::Dim], &user_input, color)
                )
            }
            State::Initial | State::Active | State::Error | State::Validating => {
                let bar_style = if state == State::Error {
                    Style::Yellow
                } else {
                    Style::Cyan
                };
                let guide_bar = paint_one(bar_style, syms.bar, color);
                let guide_prefix = if has_guide {
                    format!("{guide_bar}  ")
                } else {
                    String::new()
                };
                let guide_end = if has_guide {
                    paint_one(bar_style, syms.bar_end, color)
                } else {
                    String::new()
                };

                let search_text = if is_navigating {
                    paint_one(Style::Dim, &user_input, color)
                } else if user_input.is_empty() {
                    if let Some(ph) = &self.placeholder {
                        paint_one(Style::Dim, ph, color)
                    } else {
                        buf.render_with_cursor(color)
                    }
                } else {
                    buf.render_with_cursor(color)
                };

                let matches = if filtered.len() == all_options.len() {
                    String::new()
                } else {
                    let plural = if filtered.len() == 1 { "" } else { "es" };
                    paint_one(
                        Style::Dim,
                        &format!(" ({} match{plural})", filtered.len()),
                        color,
                    )
                };

                let mut header_lines: Vec<String> = title
                    .trim_end_matches('\n')
                    .split('\n')
                    .map(ToOwned::to_owned)
                    .collect();
                if has_guide {
                    header_lines.push(guide_bar);
                }
                header_lines.push(format!(
                    "{guide_prefix}{} {search_text}{matches}",
                    paint_one(Style::Dim, "Search:", color)
                ));
                if filtered.is_empty() && !user_input.is_empty() {
                    header_lines.push(format!(
                        "{guide_prefix}{}",
                        paint_one(Style::Yellow, "No matches found", color)
                    ));
                }
                if state == State::Error && !error.is_empty() {
                    header_lines.push(format!(
                        "{guide_prefix}{}",
                        paint_one(Style::Yellow, error, color)
                    ));
                }

                let toggle_key = if is_navigating { "Space/Tab:" } else { "Tab:" };
                let instructions = [
                    format!("{} to navigate", paint_one(Style::Dim, "↑/↓", color)),
                    format!("{} select", paint_one(Style::Dim, toggle_key, color)),
                    format!("{} confirm", paint_one(Style::Dim, "Enter:", color)),
                    format!("{} to search", paint_one(Style::Dim, "Type:", color)),
                ];
                let mut footer_lines = vec![format!("{guide_prefix}{}", instructions.join(" • "))];
                if has_guide {
                    footer_lines.push(guide_end);
                }

                let focused_val = filtered.get(cursor).map(|o| &o.value);
                let display_options = if filtered.is_empty() {
                    Vec::new()
                } else {
                    limit_options(LimitOptionsParams {
                        options: filtered,
                        cursor,
                        max_items: self.max_items,
                        column_padding: display_width(&guide_prefix),
                        row_padding: header_lines.len() + footer_lines.len(),
                        columns: cols,
                        rows,
                        color,
                        style: |option, active| {
                            format_autocomplete_multi_option(
                                option,
                                active,
                                selected_values,
                                focused_val,
                                &syms,
                                color,
                            )
                        },
                    })
                };

                let mut out = header_lines;
                for line in display_options {
                    out.push(format!("{guide_prefix}{line}"));
                }
                out.extend(footer_lines);
                out.join("\n")
            }
        }
    }
}

fn step_enabled<T>(options: &[OptionItem<T>], current: usize, forward: bool) -> usize {
    if options.is_empty() || options.iter().all(|o| o.disabled) {
        return 0;
    }
    let len = options.len();
    let mut idx = current.min(len.saturating_sub(1));
    for _ in 0..len {
        idx = if forward {
            (idx + 1) % len
        } else if idx == 0 {
            len - 1
        } else {
            idx - 1
        };
        if !options[idx].disabled {
            return idx;
        }
    }
    current.min(len.saturating_sub(1))
}

fn toggle_focused<T: Clone + PartialEq>(
    filtered: &[OptionItem<T>],
    cursor: usize,
    selected: &mut Vec<T>,
) {
    if let Some(opt) = filtered.get(cursor)
        && !opt.disabled
    {
        if let Some(pos) = selected.iter().position(|v| v == &opt.value) {
            selected.remove(pos);
        } else {
            selected.push(opt.value.clone());
        }
    }
}

fn format_autocomplete_option<T>(
    option: &OptionItem<T>,
    active: bool,
    syms: &Symbols,
    color: bool,
) -> String {
    let hint = option
        .hint
        .as_deref()
        .map(|h| format!(" {}", paint_one(Style::Dim, &format!("({h})"), color)))
        .unwrap_or_default();
    if option.disabled {
        return format!(
            "{} {}{hint}",
            paint_one(Style::Gray, syms.radio_inactive, color),
            paint_one(Style::Gray, &option.label, color)
        );
    }
    if active {
        format!(
            "{} {}{hint}",
            paint_one(Style::Green, syms.radio_active, color),
            option.label
        )
    } else {
        format!(
            "{} {}",
            paint_one(Style::Dim, syms.radio_inactive, color),
            paint_one(Style::Dim, &option.label, color)
        )
    }
}

fn format_autocomplete_multi_option<T: PartialEq>(
    option: &OptionItem<T>,
    active: bool,
    selected_values: &[T],
    focused_value: Option<&T>,
    syms: &Symbols,
    color: bool,
) -> String {
    let is_selected = selected_values.contains(&option.value);
    let hint = if focused_value == Some(&option.value) {
        option
            .hint
            .as_deref()
            .map(|h| paint_one(Style::Dim, &format!(" ({h})"), color))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let checkbox = if is_selected {
        paint_one(Style::Green, syms.checkbox_selected, color)
    } else {
        paint_one(Style::Dim, syms.checkbox_inactive, color)
    };
    if option.disabled {
        return format!(
            "{} {}",
            paint_one(Style::Gray, syms.checkbox_inactive, color),
            paint(&[Style::Strikethrough, Style::Gray], &option.label, color)
        );
    }
    if active {
        format!("{checkbox} {}{hint}", option.label)
    } else {
        format!("{checkbox} {}", paint_one(Style::Dim, &option.label, color))
    }
}

/// Creates a searchable single-select [`AutocompletePrompt<T>`], mirroring `autocomplete()` in `@clack/prompts`.
pub fn autocomplete<T: Clone + PartialEq>(message: impl Into<String>) -> AutocompletePrompt<T> {
    AutocompletePrompt::new(message)
}

/// Creates a searchable multi-select [`AutocompleteMultiSelectPrompt<T>`],
/// mirroring `autocompleteMultiselect()` in `@clack/prompts`.
pub fn autocomplete_multiselect<T: Clone + PartialEq>(
    message: impl Into<String>,
) -> AutocompleteMultiSelectPrompt<T> {
    AutocompleteMultiSelectPrompt::new(message)
}
