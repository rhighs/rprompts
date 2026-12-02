//! Grouped multi-choice checkbox prompt matching `groupMultiselect()` in `@clack/prompts`.

use crate::ansi::{Style, display_width, paint, paint_one, wrap_text_with_prefix};
use crate::error::{PromptError, PromptResult};
use crate::limit::{LimitOptionsParams, limit_options};
use crate::prompts::OptionItem;
use crate::prompts::multiselect::{multiselect_instructions, required_error_message};
use crate::settings::{Action, is_action_key, settings};
use crate::symbols::{State, Symbols, format_instruction_footer};
use crate::term::{FrameRenderer, Key, LiveTerminal, TerminalIo};

/// Builder for a grouped multi-select prompt (`groupMultiselect`).
pub struct GroupMultiSelectPrompt<T> {
    message: String,
    groups: Vec<(String, Vec<OptionItem<T>>)>,
    initial_values: Vec<T>,
    cursor_at: Option<T>,
    required: bool,
    selectable_groups: bool,
    group_spacing: usize,
    max_items: Option<usize>,
    show_instructions: bool,
    with_guide: Option<bool>,
}

enum FlatEntry<T> {
    GroupHeader {
        name: String,
        group_index: usize,
    },
    Item {
        group_index: usize,
        option: OptionItem<T>,
        is_last: bool,
    },
}

impl<T: Clone + PartialEq> GroupMultiSelectPrompt<T> {
    /// Creates a new [`GroupMultiSelectPrompt`] (`required = true`, `selectable_groups = true`).
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            groups: Vec::new(),
            initial_values: Vec::new(),
            cursor_at: None,
            required: true,
            selectable_groups: true,
            group_spacing: 0,
            max_items: None,
            show_instructions: true,
            with_guide: None,
        }
    }

    /// Adds a named group of options.
    pub fn group(
        mut self,
        name: impl Into<String>,
        options: impl IntoIterator<Item = OptionItem<T>>,
    ) -> Self {
        self.groups
            .push((name.into(), options.into_iter().collect()));
        self
    }

    /// Marks the given values as initially selected.
    pub fn initial_values(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.initial_values.extend(values);
        self
    }

    /// Positions the initial cursor on the item matching `value`.
    pub fn cursor_at(mut self, value: T) -> Self {
        self.cursor_at = Some(value);
        self
    }

    /// Requires at least one option to be selected before submitting (default: `true`).
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Allows toggling entire groups at once when `true` (default: `true`).
    pub fn selectable_groups(mut self, selectable: bool) -> Self {
        self.selectable_groups = selectable;
        self
    }

    /// Sets the number of blank lines rendered between groups (default: `0`).
    pub fn group_spacing(mut self, spacing: usize) -> Self {
        self.group_spacing = spacing;
        self
    }

    /// Sets the maximum visible rows in the sliding window.
    pub fn max_items(mut self, max: usize) -> Self {
        self.max_items = Some(max);
        self
    }

    /// Shows or hides keyboard instructions beneath the list (default: `true`).
    pub fn show_instructions(mut self, show: bool) -> Self {
        self.show_instructions = show;
        self
    }

    /// Overrides whether the vertical guide rail is rendered.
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
        let mut entries: Vec<FlatEntry<T>> = Vec::new();
        for (group_index, (name, items)) in self.groups.iter().enumerate() {
            entries.push(FlatEntry::GroupHeader {
                name: name.clone(),
                group_index,
            });
            let count = items.len();
            for (idx, opt) in items.iter().enumerate() {
                entries.push(FlatEntry::Item {
                    group_index,
                    option: opt.clone(),
                    is_last: idx + 1 == count,
                });
            }
        }

        let mut selected: Vec<bool> = entries
            .iter()
            .map(|e| match e {
                FlatEntry::GroupHeader { .. } => false,
                FlatEntry::Item { option, .. } => self.initial_values.contains(&option.value),
            })
            .collect();

        let is_focusable = |entry: &FlatEntry<T>| -> bool {
            match entry {
                FlatEntry::GroupHeader { .. } => self.selectable_groups,
                FlatEntry::Item { option, .. } => !option.disabled,
            }
        };

        let mut cursor = self
            .cursor_at
            .as_ref()
            .and_then(|target| {
                entries.iter().position(|e| match e {
                    FlatEntry::Item { option, .. } => !option.disabled && &option.value == target,
                    FlatEntry::GroupHeader { .. } => false,
                })
            })
            .or_else(|| entries.iter().position(is_focusable))
            .unwrap_or(0);

        let mut state = State::Initial;
        let mut error_msg = String::new();
        let mut renderer = FrameRenderer::new();

        loop {
            let frame = self.render(io, &entries, state, cursor, &selected, &error_msg);
            renderer.draw(io, &frame)?;

            let key = match io.read_key() {
                Ok(k) => k,
                Err(PromptError::Cancelled) => {
                    let frame = self.render(io, &entries, State::Cancel, cursor, &selected, "");
                    renderer.draw(io, &frame)?;
                    return Err(PromptError::Cancelled);
                }
                Err(err) => return Err(err),
            };

            if is_action_key(key, Action::Cancel) {
                let frame = self.render(io, &entries, State::Cancel, cursor, &selected, "");
                renderer.draw(io, &frame)?;
                return Err(PromptError::Cancelled);
            }
            if is_action_key(key, Action::Enter) {
                let picked: Vec<T> = entries
                    .iter()
                    .zip(&selected)
                    .filter_map(|(entry, &on)| match entry {
                        FlatEntry::Item { option, .. } if on => Some(option.value.clone()),
                        _ => None,
                    })
                    .collect();
                if self.required && picked.is_empty() {
                    state = State::Error;
                    error_msg = required_error_message(io.color());
                } else {
                    let frame = self.render(io, &entries, State::Submit, cursor, &selected, "");
                    renderer.draw(io, &frame)?;
                    return Ok(picked);
                }
            } else if is_action_key(key, Action::Space) {
                if let Some(entry) = entries.get(cursor) {
                    match entry {
                        FlatEntry::GroupHeader { group_index, .. } if self.selectable_groups => {
                            let g = *group_index;
                            let all_on = is_group_selected(&entries, &selected, g);
                            for (e, on) in entries.iter().zip(&mut selected) {
                                if let FlatEntry::Item {
                                    group_index,
                                    option,
                                    ..
                                } = e
                                    && *group_index == g
                                    && !option.disabled
                                {
                                    *on = !all_on;
                                }
                            }
                            state = State::Active;
                            error_msg.clear();
                        }
                        FlatEntry::Item { option, .. } if !option.disabled => {
                            selected[cursor] = !selected[cursor];
                            state = State::Active;
                            error_msg.clear();
                        }
                        _ => {}
                    }
                }
            } else if is_action_key(key, Action::Up)
                || is_action_key(key, Action::Left)
                || matches!(key, Key::BackTab)
            {
                cursor = step_flat_cursor(&entries, cursor, false, is_focusable);
                state = State::Active;
                error_msg.clear();
            } else if is_action_key(key, Action::Down)
                || is_action_key(key, Action::Right)
                || matches!(key, Key::Tab)
            {
                cursor = step_flat_cursor(&entries, cursor, true, is_focusable);
                state = State::Active;
                error_msg.clear();
            }
        }
    }

    fn render<IO: TerminalIo + ?Sized>(
        &self,
        io: &IO,
        entries: &[FlatEntry<T>],
        state: State,
        cursor: usize,
        selected: &[bool],
        error: &str,
    ) -> String {
        let has_guide = self.with_guide.unwrap_or_else(|| settings().with_guide);
        let syms = io.symbols();
        let color = io.color();
        let cols = io.columns();
        let rows = io.rows();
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

        let focused_group = entries.get(cursor).and_then(|e| match e {
            FlatEntry::GroupHeader { group_index, .. } => Some(*group_index),
            FlatEntry::Item { .. } => None,
        });

        let indexed: Vec<usize> = (0..entries.len()).collect();
        let style_entry = |&idx: &usize, active: bool| -> String {
            let entry = &entries[idx];
            match entry {
                FlatEntry::GroupHeader { name, group_index } => {
                    let is_sel = is_group_selected(entries, selected, *group_index);
                    let st = if active && is_sel {
                        GroupOptState::ActiveSelected
                    } else if is_sel {
                        GroupOptState::Selected
                    } else if active {
                        GroupOptState::Active
                    } else {
                        GroupOptState::Inactive
                    };
                    format_group_entry(
                        name,
                        None,
                        false,
                        false,
                        *group_index > 0,
                        st,
                        self.selectable_groups,
                        self.group_spacing,
                        cols,
                        &syms,
                        color,
                    )
                }
                FlatEntry::Item {
                    group_index,
                    option,
                    is_last,
                } => {
                    let is_sel = selected.get(idx).copied().unwrap_or(false);
                    let group_active = !active && focused_group == Some(*group_index);
                    let st = if option.disabled {
                        GroupOptState::Disabled
                    } else if group_active {
                        if is_sel {
                            GroupOptState::GroupActiveSelected
                        } else {
                            GroupOptState::GroupActive
                        }
                    } else if active && is_sel {
                        GroupOptState::ActiveSelected
                    } else if is_sel {
                        GroupOptState::Selected
                    } else if active {
                        GroupOptState::Active
                    } else {
                        GroupOptState::Inactive
                    };
                    format_group_entry(
                        &option.label,
                        option.hint.as_deref(),
                        true,
                        *is_last,
                        false,
                        st,
                        self.selectable_groups,
                        self.group_spacing,
                        cols,
                        &syms,
                        color,
                    )
                }
            }
        };

        match state {
            State::Submit => {
                let labels: Vec<String> = entries
                    .iter()
                    .zip(selected)
                    .filter_map(|(entry, &on)| match entry {
                        FlatEntry::Item { option, .. } if on => {
                            Some(paint_one(Style::Dim, &option.label, color))
                        }
                        _ => None,
                    })
                    .collect();
                let options_text = if labels.is_empty() {
                    String::new()
                } else {
                    format!("  {}", labels.join(&paint_one(Style::Dim, ", ", color)))
                };
                let bar = if has_guide { gray_bar } else { String::new() };
                format!("{title}{bar}{options_text}")
            }
            State::Cancel => {
                let labels: Vec<String> = entries
                    .iter()
                    .zip(selected)
                    .filter_map(|(entry, &on)| match entry {
                        FlatEntry::Item { option, .. } if on => Some(paint(
                            &[Style::Strikethrough, Style::Dim],
                            &option.label,
                            color,
                        )),
                        _ => None,
                    })
                    .collect();
                let joined = labels.join(&paint_one(Style::Dim, ", ", color));
                let prefix = if has_guide {
                    format!("{gray_bar}  ")
                } else {
                    String::new()
                };
                if joined.trim().is_empty() {
                    format!("{title}{prefix}")
                } else {
                    let tail = if has_guide {
                        format!("\n{gray_bar}")
                    } else {
                        String::new()
                    };
                    format!("{title}{prefix}{joined}{tail}")
                }
            }
            State::Error => {
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Yellow, syms.bar, color))
                } else {
                    String::new()
                };
                let footer = error
                    .split('\n')
                    .enumerate()
                    .map(|(i, ln)| {
                        if i == 0 {
                            let end = if has_guide {
                                format!("{}  ", paint_one(Style::Yellow, syms.bar_end, color))
                            } else {
                                String::new()
                            };
                            format!("{end}{}", paint_one(Style::Yellow, ln, color))
                        } else {
                            format!("   {ln}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let title_lines = title.split('\n').count();
                let footer_lines = footer.split('\n').count() + 1;
                let body = limit_options(LimitOptionsParams {
                    options: &indexed,
                    cursor,
                    max_items: self.max_items,
                    column_padding: display_width(&prefix),
                    row_padding: title_lines + footer_lines,
                    columns: cols,
                    rows,
                    color,
                    style: style_entry,
                })
                .join(&format!("\n{prefix}"));
                format!("{title}{prefix}{body}\n{footer}\n")
            }
            State::Initial | State::Active | State::Validating => {
                let prefix = if has_guide {
                    format!("{}  ", paint_one(Style::Cyan, syms.bar, color))
                } else {
                    String::new()
                };
                let title_lines = title.split('\n').count();
                let instructions = multiselect_instructions(color);
                let footer_lines = if self.show_instructions {
                    format_instruction_footer(&instructions, has_guide, cols, &syms, color)
                } else if has_guide {
                    vec![paint_one(Style::Cyan, syms.bar_end, color)]
                } else {
                    Vec::new()
                };
                let footer_text = footer_lines.join("\n");
                let footer_count = footer_lines.len() + 1;
                let body = limit_options(LimitOptionsParams {
                    options: &indexed,
                    cursor,
                    max_items: self.max_items,
                    column_padding: display_width(&prefix),
                    row_padding: title_lines + footer_count,
                    columns: cols,
                    rows,
                    color,
                    style: style_entry,
                })
                .join(&format!("\n{prefix}"));
                format!("{title}{prefix}{body}\n{footer_text}\n")
            }
        }
    }
}

fn is_group_selected<T>(entries: &[FlatEntry<T>], selected: &[bool], target_group: usize) -> bool {
    let mut found_enabled = false;
    for (entry, &on) in entries.iter().zip(selected) {
        if let FlatEntry::Item {
            group_index,
            option,
            ..
        } = entry
            && *group_index == target_group
            && !option.disabled
        {
            found_enabled = true;
            if !on {
                return false;
            }
        }
    }
    found_enabled
}

fn step_flat_cursor<T, F>(entries: &[FlatEntry<T>], current: usize, forward: bool, ok: F) -> usize
where
    F: Fn(&FlatEntry<T>) -> bool,
{
    if entries.is_empty() {
        return 0;
    }
    let len = entries.len();
    let mut idx = current;
    for _ in 0..len {
        idx = if forward {
            (idx + 1) % len
        } else if idx == 0 {
            len - 1
        } else {
            idx - 1
        };
        if ok(&entries[idx]) {
            return idx;
        }
    }
    current
}

#[derive(Clone, Copy)]
enum GroupOptState {
    Inactive,
    Active,
    Selected,
    ActiveSelected,
    GroupActive,
    GroupActiveSelected,
    Disabled,
}

#[allow(clippy::too_many_arguments)]
fn format_group_entry(
    label: &str,
    hint: Option<&str>,
    is_item: bool,
    is_last: bool,
    add_spacing: bool,
    state: GroupOptState,
    selectable_groups: bool,
    group_spacing: usize,
    cols: usize,
    syms: &Symbols,
    color: bool,
) -> String {
    let (prefix, prefix_end) = if is_item {
        if selectable_groups {
            if is_last {
                (format!("{} ", syms.bar_end), "  ".to_owned())
            } else {
                (format!("{} ", syms.bar), format!("{} ", syms.bar))
            }
        } else {
            ("  ".to_owned(), "  ".to_owned())
        }
    } else {
        (String::new(), String::new())
    };
    let spacing_prefix = if group_spacing > 0 && add_spacing && !is_item {
        "\n".repeat(group_spacing)
    } else {
        String::new()
    };

    let dim_prefix = paint_one(Style::Dim, &prefix, color);
    let dim_prefix_end = paint_one(Style::Dim, &prefix_end, color);
    let dim_fn = |s: &str| paint_one(Style::Dim, s, color);
    let hint_text = hint
        .map(|h| format!(" {}", paint_one(Style::Dim, &format!("({h})"), color)))
        .unwrap_or_default();

    match state {
        GroupOptState::Disabled => {
            let text = paint(&[Style::Strikethrough, Style::Gray], label, color);
            let first = format!(
                "{spacing_prefix}{dim_prefix}{} ",
                paint_one(Style::Gray, syms.checkbox_inactive, color)
            );
            wrap_text_with_prefix(
                cols,
                &format!("{text}{hint_text}"),
                &format!("{spacing_prefix}{dim_prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{dim_prefix_end} ")),
                None,
            )
        }
        GroupOptState::Active => {
            let first = format!(
                "{spacing_prefix}{dim_prefix}{} ",
                paint_one(Style::Cyan, syms.checkbox_active, color)
            );
            wrap_text_with_prefix(
                cols,
                &format!("{label}{hint_text}"),
                &format!("{spacing_prefix}{dim_prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{dim_prefix_end} ")),
                None,
            )
        }
        GroupOptState::GroupActive => {
            let first = format!(
                "{spacing_prefix}{prefix}{} ",
                paint_one(Style::Cyan, syms.checkbox_active, color)
            );
            wrap_text_with_prefix(
                cols,
                label,
                &format!("{spacing_prefix}{prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{prefix_end} ")),
                Some(&dim_fn),
            )
        }
        GroupOptState::GroupActiveSelected => {
            let first = format!(
                "{spacing_prefix}{prefix}{} ",
                paint_one(Style::Green, syms.checkbox_selected, color)
            );
            wrap_text_with_prefix(
                cols,
                label,
                &format!("{spacing_prefix}{prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{prefix_end} ")),
                Some(&dim_fn),
            )
        }
        GroupOptState::Selected => {
            let checkbox = if is_item || selectable_groups {
                format!(
                    "{} ",
                    paint_one(Style::Green, syms.checkbox_selected, color)
                )
            } else {
                String::new()
            };
            let plain_hint = hint.map(|h| format!(" ({h})")).unwrap_or_default();
            let first = format!("{spacing_prefix}{dim_prefix}{checkbox}");
            wrap_text_with_prefix(
                cols,
                &format!("{label}{plain_hint}"),
                &format!("{spacing_prefix}{dim_prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{dim_prefix_end} ")),
                Some(&dim_fn),
            )
        }
        GroupOptState::ActiveSelected => {
            let first = format!(
                "{spacing_prefix}{dim_prefix}{} ",
                paint_one(Style::Green, syms.checkbox_selected, color)
            );
            wrap_text_with_prefix(
                cols,
                &format!("{label}{hint_text}"),
                &format!("{spacing_prefix}{dim_prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{dim_prefix_end} ")),
                None,
            )
        }
        GroupOptState::Inactive => {
            let checkbox = if is_item || selectable_groups {
                format!("{} ", paint_one(Style::Dim, syms.checkbox_inactive, color))
            } else {
                String::new()
            };
            let first = format!("{spacing_prefix}{dim_prefix}{checkbox}");
            wrap_text_with_prefix(
                cols,
                label,
                &format!("{spacing_prefix}{dim_prefix} "),
                Some(&first),
                Some(&format!("{spacing_prefix}{dim_prefix_end} ")),
                Some(&dim_fn),
            )
        }
    }
}

/// Creates a [`GroupMultiSelectPrompt<T>`], mirroring `groupMultiselect()` in `@clack/prompts`.
pub fn group_multiselect<T: Clone + PartialEq>(
    message: impl Into<String>,
) -> GroupMultiSelectPrompt<T> {
    GroupMultiSelectPrompt::new(message)
}
