use crate::ansi::{Style, display_width, paint, paint_one, visual_line_count};
use crate::error::{PromptError, PromptResult};
use crate::limit::{LimitOptionsParams, limit_options};
use crate::prompts::{OptionItem, TextBuffer, prompt_header, step_index};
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
    opt.label.to_lowercase().contains(&q)
        || opt
            .hint
            .as_deref()
            .is_some_and(|h| h.to_lowercase().contains(&q))
}

struct SearchState<T> {
    buf: TextBuffer,
    all: Vec<OptionItem<T>>,
    filtered: Vec<OptionItem<T>>,
    cursor: usize,
    navigating: bool,
    state: State,
    error: String,
}

impl<T: Clone + PartialEq> SearchState<T> {
    fn new(
        source: &OptionSource<T>,
        filter: Option<&FilterFn<T>>,
        initial_input: Option<&str>,
        initial_value: Option<&T>,
    ) -> Self {
        let buf = TextBuffer::new(initial_input.unwrap_or(""));
        let query = buf.as_string();
        let all = source.resolve(&query);
        let filtered = apply_filter(&query, &all, filter);
        let cursor = initial_value
            .and_then(|init| {
                filtered
                    .iter()
                    .position(|o| !o.disabled && &o.value == init)
            })
            .or_else(|| filtered.iter().position(|o| !o.disabled))
            .unwrap_or(0);
        Self {
            buf,
            all,
            filtered,
            cursor,
            navigating: false,
            state: State::Initial,
            error: String::new(),
        }
    }

    fn refresh(&mut self, source: &OptionSource<T>, filter: Option<&FilterFn<T>>) {
        let query = self.buf.as_string();
        self.all = source.resolve(&query);
        self.filtered = apply_filter(&query, &self.all, filter);
        self.cursor = self.filtered.iter().position(|o| !o.disabled).unwrap_or(0);
    }

    fn apply_edit_key(
        &mut self,
        key: Key,
        source: &OptionSource<T>,
        filter: Option<&FilterFn<T>>,
    ) -> bool {
        let mut mutated = false;
        match key {
            Key::Backspace => {
                self.buf.backspace();
                mutated = true;
            }
            Key::Delete => {
                self.buf.delete();
                mutated = true;
            }
            Key::CtrlU => {
                self.buf.delete_to_start();
                mutated = true;
            }
            Key::Space => {
                self.buf.insert(' ');
                mutated = true;
            }
            Key::Char(ch) if !ch.is_control() => {
                self.buf.insert(ch);
                mutated = true;
            }
            Key::Left => self.buf.move_left(),
            Key::Right => self.buf.move_right(),
            Key::Home | Key::CtrlA => self.buf.move_home(),
            Key::End | Key::CtrlE => self.buf.move_end(),
            _ => return false,
        }
        self.navigating = false;
        self.state = State::Active;
        if mutated {
            self.error.clear();
            self.refresh(source, filter);
        }
        true
    }

    fn move_cursor(&mut self, forward: bool) {
        if !self.filtered.is_empty() {
            self.cursor = step_enabled(&self.filtered, self.cursor, forward);
            self.navigating = true;
            self.state = State::Active;
            self.error.clear();
        }
    }
}

fn apply_filter<T: Clone>(
    query: &str,
    all: &[OptionItem<T>],
    filter: Option<&FilterFn<T>>,
) -> Vec<OptionItem<T>> {
    all.iter()
        .filter(|opt| match filter {
            Some(f) => f(query, opt),
            None => default_filter(query, opt),
        })
        .cloned()
        .collect()
}

struct ActiveView<'a> {
    has_guide: bool,
    message: &'a str,
    placeholder: Option<&'a str>,
    instructions: &'a [String],
    max_items: Option<usize>,
}

fn render_active_body<T, IO, F>(
    io: &IO,
    view: &ActiveView<'_>,
    ss: &SearchState<T>,
    style_item: F,
) -> String
where
    IO: TerminalIo + ?Sized,
    F: FnMut(&OptionItem<T>, bool) -> String,
{
    let (cols, rows, syms, color) = (io.columns(), io.rows(), io.symbols(), io.color());
    let has_guide = view.has_guide;
    let message = view.message;
    let placeholder = view.placeholder;
    let instructions = view.instructions;
    let max_items = view.max_items;
    let bar_style = if ss.state == State::Error {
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

    let user_input = ss.buf.as_string();
    let search_text = if ss.navigating {
        paint_one(Style::Dim, &user_input, color)
    } else if user_input.is_empty() {
        match placeholder {
            Some(ph) => paint_one(Style::Dim, ph, color),
            None => ss.buf.render_with_cursor(color),
        }
    } else {
        ss.buf.render_with_cursor(color)
    };

    let matches = if ss.filtered.len() == ss.all.len() {
        String::new()
    } else {
        let plural = if ss.filtered.len() == 1 { "" } else { "es" };
        paint_one(
            Style::Dim,
            &format!(" ({} match{plural})", ss.filtered.len()),
            color,
        )
    };

    let title = prompt_header(cols, has_guide, ss.state, message, &syms, color);
    let mut lines: Vec<String> = title
        .trim_end_matches('\n')
        .split('\n')
        .map(ToOwned::to_owned)
        .collect();
    if has_guide {
        lines.push(guide_bar);
    }
    let sep = if search_text.is_empty() { "" } else { " " };
    lines.push(format!(
        "{guide_prefix}{}{sep}{search_text}{matches}",
        paint_one(Style::Dim, "Search:", color)
    ));
    if ss.filtered.is_empty() && !user_input.is_empty() {
        lines.push(format!(
            "{guide_prefix}{}",
            paint_one(Style::Yellow, "No matches found", color)
        ));
    }
    if ss.state == State::Error && !ss.error.is_empty() {
        lines.push(format!(
            "{guide_prefix}{}",
            paint_one(Style::Yellow, &ss.error, color)
        ));
    }

    let mut footers = vec![format!("{guide_prefix}{}", instructions.join(" / "))];
    if has_guide {
        footers.push(guide_end);
    }

    let items = if ss.filtered.is_empty() {
        Vec::new()
    } else {
        limit_options(LimitOptionsParams {
            options: &ss.filtered,
            cursor: ss.cursor,
            max_items,
            column_padding: display_width(&guide_prefix),
            row_padding: visual_line_count(&lines.join("\n"), cols)
                + visual_line_count(&footers.join("\n"), cols)
                + 1,
            columns: cols,
            rows,
            color,
            style: style_item,
        })
    };

    for line in items {
        lines.push(format!("{guide_prefix}{line}"));
    }
    lines.extend(footers);
    lines.join("\n")
}

fn render_terminal_frame(
    cols: usize,
    has_guide: bool,
    message: &str,
    state: State,
    body: &str,
    syms: &Symbols,
    color: bool,
) -> String {
    let gray_bar = paint_one(Style::Gray, syms.bar, color);
    let prefix = if has_guide {
        format!("{gray_bar}  ")
    } else {
        String::new()
    };
    let head = prompt_header(cols, has_guide, state, message, syms, color);
    let tail = if state == State::Cancel && has_guide && !body.trim().is_empty() {
        format!("\n{gray_bar}")
    } else {
        String::new()
    };
    format!("{head}{prefix}{body}{tail}")
}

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

    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.source = OptionSource::Static(options.into_iter().collect());
        self
    }

    pub fn options_fn(mut self, f: impl Fn(&str) -> Vec<OptionItem<T>> + 'static) -> Self {
        self.source = OptionSource::Dynamic(Box::new(f));
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn initial_value(mut self, value: T) -> Self {
        self.initial_value = Some(value);
        self
    }

    pub fn initial_user_input(mut self, input: impl Into<String>) -> Self {
        self.initial_user_input = Some(input.into());
        self
    }

    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    pub fn complete_on_tab(mut self, enabled: bool) -> Self {
        self.complete_on_tab = enabled;
        self
    }

    pub fn filter(mut self, f: impl Fn(&str, &OptionItem<T>) -> bool + 'static) -> Self {
        self.filter = Some(Box::new(f));
        self
    }

    pub fn validate(mut self, f: impl Fn(Option<&T>) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    pub fn interact(self) -> PromptResult<T> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<T> {
        let mut ss = SearchState::new(
            &self.source,
            self.filter.as_ref(),
            self.initial_user_input.as_deref(),
            self.initial_value.as_ref(),
        );
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, &ss);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    ss.state = State::Cancel;
                    let frame = self.render(io, &ss);
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    ss.state = State::Cancel;
                    let frame = self.render(io, &ss);
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Up => ss.move_cursor(false),
                Key::Down => ss.move_cursor(true),
                Key::Tab if self.complete_on_tab => {
                    if let Some(opt) = ss.filtered.get(ss.cursor)
                        && !opt.disabled
                    {
                        ss.buf.set(&opt.label);
                        ss.navigating = false;
                        ss.state = State::Active;
                        ss.error.clear();
                        ss.refresh(&self.source, self.filter.as_ref());
                    }
                }
                Key::Enter => {
                    let selected = ss.filtered.get(ss.cursor).filter(|o| !o.disabled);
                    if let Some(validate) = &self.validate
                        && let Err(err) = validate(selected.map(|o| &o.value))
                    {
                        ss.state = State::Error;
                        ss.error = err;
                        continue;
                    }
                    if let Some(opt) = selected {
                        let chosen = opt.value.clone();
                        ss.state = State::Submit;
                        let frame = self.render(io, &ss);
                        renderer.draw(io, &frame)?;
                        return Ok(chosen);
                    }
                    ss.state = State::Error;
                    "No matching option selected".clone_into(&mut ss.error);
                }
                other => {
                    ss.apply_edit_key(other, &self.source, self.filter.as_ref());
                }
            }
        }
    }

    fn render<IO: TerminalIo + ?Sized>(&self, io: &IO, ss: &SearchState<T>) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        match ss.state {
            State::Submit => {
                let label = ss
                    .filtered
                    .get(ss.cursor)
                    .map(|o| paint_one(Style::Dim, &o.label, color))
                    .unwrap_or_default();
                render_terminal_frame(
                    io.columns(),
                    has_guide,
                    &self.message,
                    State::Submit,
                    &label,
                    &syms,
                    color,
                )
            }
            State::Cancel => {
                let input = ss.buf.as_string();
                let text = if input.trim().is_empty() {
                    String::new()
                } else {
                    paint(&[Style::Strikethrough, Style::Dim], &input, color)
                };
                render_terminal_frame(
                    io.columns(),
                    has_guide,
                    &self.message,
                    State::Cancel,
                    &text,
                    &syms,
                    color,
                )
            }
            _ => {
                let mut instructions = vec![format!(
                    "{} select",
                    paint_one(Style::Dim, "up/down:", color)
                )];
                if self.complete_on_tab {
                    instructions.push(format!("{} complete", paint_one(Style::Dim, "tab:", color)));
                }
                instructions.push(format!(
                    "{} confirm",
                    paint_one(Style::Dim, "enter:", color)
                ));
                instructions.push(format!("{} search", paint_one(Style::Dim, "type:", color)));

                let view = ActiveView {
                    has_guide,
                    message: &self.message,
                    placeholder: self.placeholder.as_deref(),
                    instructions: &instructions,
                    max_items: self.max_items,
                };
                render_active_body(io, &view, ss, |option, active| {
                    format_single_option(option, active, &syms, color)
                })
            }
        }
    }
}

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

    pub fn options(mut self, options: impl IntoIterator<Item = OptionItem<T>>) -> Self {
        self.source = OptionSource::Static(options.into_iter().collect());
        self
    }

    pub fn options_fn(mut self, f: impl Fn(&str) -> Vec<OptionItem<T>> + 'static) -> Self {
        self.source = OptionSource::Dynamic(Box::new(f));
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn initial_values(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.initial_values.extend(values);
        self
    }

    pub fn initial_user_input(mut self, input: impl Into<String>) -> Self {
        self.initial_user_input = Some(input.into());
        self
    }

    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    pub fn filter(mut self, f: impl Fn(&str, &OptionItem<T>) -> bool + 'static) -> Self {
        self.filter = Some(Box::new(f));
        self
    }

    pub fn validate(mut self, f: impl Fn(&[T]) -> Result<(), String> + 'static) -> Self {
        self.validate = Some(Box::new(f));
        self
    }

    pub fn with_guide(mut self, enabled: bool) -> Self {
        self.with_guide = Some(enabled);
        self
    }

    pub fn interact(self) -> PromptResult<Vec<T>> {
        let mut term = LiveTerminal::enter()?;
        self.interact_with(&mut term)
    }

    pub fn interact_with<IO: TerminalIo + ?Sized>(self, io: &mut IO) -> PromptResult<Vec<T>> {
        let mut ss = SearchState::new(
            &self.source,
            self.filter.as_ref(),
            self.initial_user_input.as_deref(),
            None,
        );
        let mut selected = self.initial_values.clone();
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, &ss, &selected);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    ss.state = State::Cancel;
                    let frame = self.render(io, &ss, &selected);
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            match key {
                Key::CtrlC | Key::CtrlD | Key::Escape => {
                    ss.state = State::Cancel;
                    let frame = self.render(io, &ss, &selected);
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Key::Up => ss.move_cursor(false),
                Key::Down => ss.move_cursor(true),
                Key::Tab => {
                    toggle_focused(&ss.filtered, ss.cursor, &mut selected);
                    ss.state = State::Active;
                    ss.error.clear();
                }
                Key::Space if ss.navigating => {
                    toggle_focused(&ss.filtered, ss.cursor, &mut selected);
                    ss.state = State::Active;
                    ss.error.clear();
                }
                Key::Enter => {
                    if self.required && selected.is_empty() {
                        ss.state = State::Error;
                        "Please select at least one item".clone_into(&mut ss.error);
                        continue;
                    }
                    if let Some(validate) = &self.validate
                        && let Err(err) = validate(&selected)
                    {
                        ss.state = State::Error;
                        ss.error = err;
                        continue;
                    }
                    ss.state = State::Submit;
                    let frame = self.render(io, &ss, &selected);
                    renderer.draw(io, &frame)?;
                    return Ok(selected);
                }
                other => {
                    ss.apply_edit_key(other, &self.source, self.filter.as_ref());
                }
            }
        }
    }

    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        ss: &SearchState<T>,
        selected: &[T],
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        match ss.state {
            State::Submit => {
                let text = paint_one(
                    Style::Dim,
                    &format!("{} items selected", selected.len()),
                    color,
                );
                render_terminal_frame(
                    io.columns(),
                    has_guide,
                    &self.message,
                    State::Submit,
                    &text,
                    &syms,
                    color,
                )
            }
            State::Cancel => {
                let text = paint(
                    &[Style::Strikethrough, Style::Dim],
                    &ss.buf.as_string(),
                    color,
                );
                render_terminal_frame(
                    io.columns(),
                    has_guide,
                    &self.message,
                    State::Cancel,
                    &text,
                    &syms,
                    color,
                )
            }
            _ => {
                let toggle = if ss.navigating { "space/tab:" } else { "tab:" };
                let instructions = [
                    format!("{} navigate", paint_one(Style::Dim, "up/down:", color)),
                    format!("{} select", paint_one(Style::Dim, toggle, color)),
                    format!("{} confirm", paint_one(Style::Dim, "enter:", color)),
                    format!("{} search", paint_one(Style::Dim, "type:", color)),
                ];
                let focused = ss.filtered.get(ss.cursor).map(|o| &o.value);
                let view = ActiveView {
                    has_guide,
                    message: &self.message,
                    placeholder: self.placeholder.as_deref(),
                    instructions: &instructions,
                    max_items: self.max_items,
                };
                render_active_body(io, &view, ss, |option, active| {
                    format_multi_option(option, active, selected, focused, &syms, color)
                })
            }
        }
    }
}

fn step_enabled<T>(options: &[OptionItem<T>], current: usize, forward: bool) -> usize {
    step_index(options.len(), current, forward, |i| !options[i].disabled)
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

fn format_single_option<T>(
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

fn format_multi_option<T: PartialEq>(
    option: &OptionItem<T>,
    active: bool,
    selected: &[T],
    focused: Option<&T>,
    syms: &Symbols,
    color: bool,
) -> String {
    let is_selected = selected.contains(&option.value);
    let hint = if focused == Some(&option.value) {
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

pub fn autocomplete<T: Clone + PartialEq>(message: impl Into<String>) -> AutocompletePrompt<T> {
    AutocompletePrompt::new(message)
}

pub fn autocomplete_multiselect<T: Clone + PartialEq>(
    message: impl Into<String>,
) -> AutocompleteMultiSelectPrompt<T> {
    AutocompleteMultiSelectPrompt::new(message)
}
