use crate::ansi::{Style, paint_one, wrap_ansi};

pub struct LimitOptionsParams<'a, T, F>
where
    F: FnMut(&T, bool) -> String,
{
    pub options: &'a [T],
    pub cursor: usize,
    pub style: F,
    pub max_items: Option<usize>,
    pub column_padding: usize,
    pub row_padding: usize,
    pub columns: usize,
    pub rows: usize,
    pub color: bool,
}

fn trim_lines(
    groups: &[Vec<String>],
    initial_line_count: usize,
    start_index: usize,
    end_index: usize,
    max_lines: usize,
    from_end: bool,
) -> (usize, usize) {
    let mut line_count = initial_line_count;
    let mut removals = 0usize;
    if from_end {
        let mut i = end_index;
        while i > start_index {
            i -= 1;
            if let Some(group) = groups.get(i) {
                line_count = line_count.saturating_sub(group.len());
            }
            removals += 1;
            if line_count <= max_lines {
                break;
            }
        }
    } else {
        for group in groups.iter().take(end_index).skip(start_index) {
            line_count = line_count.saturating_sub(group.len());
            removals += 1;
            if line_count <= max_lines {
                break;
            }
        }
    }
    (line_count, removals)
}

pub fn limit_options<T, F>(mut params: LimitOptionsParams<'_, T, F>) -> Vec<String>
where
    F: FnMut(&T, bool) -> String,
{
    if params.options.is_empty() {
        return Vec::new();
    }

    let max_width = params.columns.saturating_sub(params.column_padding).max(1);
    let overflow_format = paint_one(Style::Dim, "...", params.color);
    let cursor = params.cursor.min(params.options.len() - 1);

    let output_max_items = params.rows.saturating_sub(params.row_padding);
    if output_max_items <= 1 {
        let styled = (params.style)(&params.options[cursor], true);
        return wrap_ansi(&styled, max_width)
            .split('\n')
            .map(ToOwned::to_owned)
            .collect();
    }

    let user_max = params.max_items.map_or(usize::MAX, |m| m.max(5));
    let computed_max_items = user_max.min(output_max_items).max(1);

    let mut sliding_window_location = 0usize;
    let lead = computed_max_items.saturating_sub(3);
    if cursor >= lead {
        let desired = cursor.saturating_add(3).saturating_sub(computed_max_items);
        let max_start = params.options.len().saturating_sub(computed_max_items);
        sliding_window_location = desired.min(max_start);
    }

    let mut should_render_top_ellipsis = computed_max_items < params.options.len()
        && sliding_window_location > 0
        && output_max_items >= 3;
    let mut should_render_bottom_ellipsis = computed_max_items < params.options.len()
        && sliding_window_location + computed_max_items < params.options.len()
        && output_max_items >= 2;

    if should_render_top_ellipsis && should_render_bottom_ellipsis && output_max_items < 3 {
        should_render_top_ellipsis = false;
    }

    let sliding_window_end =
        (sliding_window_location + computed_max_items).min(params.options.len());
    let mut start_with_ellipsis = sliding_window_location + usize::from(should_render_top_ellipsis);
    let mut end_with_ellipsis =
        sliding_window_end.saturating_sub(usize::from(should_render_bottom_ellipsis));

    if cursor < start_with_ellipsis {
        start_with_ellipsis = cursor;
        should_render_top_ellipsis = false;
    }
    if cursor >= end_with_ellipsis {
        end_with_ellipsis = (cursor + 1).min(params.options.len());
        should_render_bottom_ellipsis = false;
    }

    let mut line_groups: Vec<Vec<String>> = Vec::new();
    let mut line_count =
        usize::from(should_render_top_ellipsis) + usize::from(should_render_bottom_ellipsis);

    for i in start_with_ellipsis..end_with_ellipsis {
        let styled = (params.style)(&params.options[i], i == cursor);
        let wrapped: Vec<String> = wrap_ansi(&styled, max_width)
            .split('\n')
            .map(ToOwned::to_owned)
            .collect();
        line_count += wrapped.len();
        line_groups.push(wrapped);
    }

    if line_count > output_max_items {
        let mut preceding_removals = 0usize;
        let mut following_removals = 0usize;
        let mut new_line_count = line_count;
        let cursor_group_index = cursor.saturating_sub(start_with_ellipsis);
        let mut adjusted_max = output_max_items;

        if should_render_top_ellipsis {
            (new_line_count, preceding_removals) = trim_lines(
                &line_groups,
                new_line_count,
                0,
                cursor_group_index.min(line_groups.len()),
                adjusted_max,
                false,
            );
            if new_line_count > adjusted_max {
                if !should_render_bottom_ellipsis && cursor_group_index + 1 < line_groups.len() {
                    adjusted_max = adjusted_max.saturating_sub(1);
                }
                (_, following_removals) = trim_lines(
                    &line_groups,
                    new_line_count,
                    (cursor_group_index + 1).min(line_groups.len()),
                    line_groups.len(),
                    adjusted_max,
                    true,
                );
            }
        } else {
            if !should_render_bottom_ellipsis && cursor_group_index + 1 < line_groups.len() {
                adjusted_max = adjusted_max.saturating_sub(1);
            }
            (new_line_count, following_removals) = trim_lines(
                &line_groups,
                new_line_count,
                (cursor_group_index + 1).min(line_groups.len()),
                line_groups.len(),
                adjusted_max,
                true,
            );
            if new_line_count > adjusted_max {
                if cursor_group_index > 0 {
                    adjusted_max = adjusted_max.saturating_sub(1);
                }
                (_, preceding_removals) = trim_lines(
                    &line_groups,
                    new_line_count,
                    0,
                    cursor_group_index.min(line_groups.len()),
                    adjusted_max,
                    false,
                );
            }
        }

        if preceding_removals > 0 {
            should_render_top_ellipsis = true;
            let drain_end = preceding_removals.min(line_groups.len());
            line_groups.drain(0..drain_end);
        }
        if following_removals > 0 {
            should_render_bottom_ellipsis = true;
            let keep = line_groups.len().saturating_sub(following_removals);
            line_groups.truncate(keep);
        }
    }

    let content_lines: usize = line_groups.iter().map(Vec::len).sum();
    if content_lines
        + usize::from(should_render_top_ellipsis)
        + usize::from(should_render_bottom_ellipsis)
        > output_max_items
        && should_render_top_ellipsis
    {
        should_render_top_ellipsis = false;
    }
    if content_lines
        + usize::from(should_render_top_ellipsis)
        + usize::from(should_render_bottom_ellipsis)
        > output_max_items
        && should_render_bottom_ellipsis
    {
        should_render_bottom_ellipsis = false;
    }

    let mut result = Vec::new();
    if should_render_top_ellipsis {
        result.push(overflow_format.clone());
    }
    for group in line_groups {
        result.extend(group);
    }
    if should_render_bottom_ellipsis {
        result.push(overflow_format);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_window_renders_ellipsis_and_keeps_cursor_visible() {
        let items: Vec<String> = (0..12).map(|i| format!("item-{i}")).collect();
        let lines = limit_options(LimitOptionsParams {
            options: &items,
            cursor: 6,
            style: |s, active| if active { format!("> {s}") } else { s.clone() },
            max_items: Some(5),
            column_padding: 0,
            row_padding: 4,
            columns: 80,
            rows: 24,
            color: false,
        });
        assert_eq!(lines.first().map(String::as_str), Some("..."));
        assert_eq!(lines.last().map(String::as_str), Some("..."));
        assert!(lines.iter().any(|l| l == "> item-6"), "{lines:?}");
    }
}
