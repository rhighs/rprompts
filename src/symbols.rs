//! Prompt lifecycle states and Unicode/ASCII symbols matching `@clack/prompts`.

use crate::ansi::{Style, paint_one, use_color};

/// Lifecycle state of an interactive prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Initial state before the first user keystroke.
    Initial,
    /// Prompt is active and receiving input.
    Active,
    /// Prompt is validating submitted input.
    Validating,
    /// Last submission failed validation; prompt displays an error message.
    Error,
    /// User confirmed and submitted the value.
    Submit,
    /// User canceled the prompt.
    Cancel,
}

/// Detects whether the current terminal supports Unicode box-drawing and geometric glyphs.
///
/// Matches the detection heuristics of `is-unicode-supported` used by `@clack/prompts`.
pub fn is_unicode_supported() -> bool {
    #[cfg(not(windows))]
    {
        !std::env::var("TERM").is_ok_and(|t| t == "linux")
    }
    #[cfg(windows)]
    {
        std::env::var_os("WT_SESSION").is_some()
            || std::env::var_os("TERMINUS_SUBLIME").is_some()
            || std::env::var("ConEmuTask").is_ok_and(|v| v == "{cmd::Cmder}")
            || std::env::var("TERM_PROGRAM").is_ok_and(|v| v == "Terminus-Sublime" || v == "vscode")
            || std::env::var("TERM").is_ok_and(|v| v == "xterm-256color" || v == "alacritty")
            || std::env::var("TERMINAL_EMULATOR").is_ok_and(|v| v == "JetBrains-JediTerm")
            || std::env::var("CI").is_ok_and(|v| !v.is_empty() && v != "0" && v != "false")
    }
}

/// Complete symbol table for Clack guides, controls, and status icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbols {
    /// Active step glyph (`◆` / `*`).
    pub step_active: &'static str,
    /// Canceled step glyph (`■` / `x`).
    pub step_cancel: &'static str,
    /// Error step glyph (`▲` / `x`).
    pub step_error: &'static str,
    /// Submitted step glyph (`◇` / `o`).
    pub step_submit: &'static str,

    /// Top guide bar start (`┌` / `T`).
    pub bar_start: &'static str,
    /// Vertical guide bar (`│` / `|`).
    pub bar: &'static str,
    /// Bottom guide bar end (`└` / `—`).
    pub bar_end: &'static str,
    /// Top-right square corner (`┐` / `T`).
    pub bar_start_right: &'static str,
    /// Bottom-right square corner (`┘` / `—`).
    pub bar_end_right: &'static str,

    /// Selected radio indicator (`●` / `>`).
    pub radio_active: &'static str,
    /// Unselected radio indicator (`○` / ` `).
    pub radio_inactive: &'static str,
    /// Focused unselected checkbox (`◻` / `[•]`).
    pub checkbox_active: &'static str,
    /// Selected checkbox (`◼` / `[+]`).
    pub checkbox_selected: &'static str,
    /// Unfocused unselected checkbox (`◻` / `[ ]`).
    pub checkbox_inactive: &'static str,
    /// Default password masking character (`▪` / `•`).
    pub password_mask: &'static str,

    /// Horizontal bar (`─` / `-`).
    pub bar_h: &'static str,
    /// Rounded top-right corner (`╮` / `+`).
    pub corner_top_right: &'static str,
    /// Guide left T-connector (`├` / `+`).
    pub connect_left: &'static str,
    /// Rounded bottom-right corner (`╯` / `+`).
    pub corner_bottom_right: &'static str,
    /// Rounded bottom-left corner (`╰` / `+`).
    pub corner_bottom_left: &'static str,
    /// Rounded top-left corner (`╭` / `+`).
    pub corner_top_left: &'static str,

    /// Info icon (`●` / `•`).
    pub info: &'static str,
    /// Success icon (`◆` / `*`).
    pub success: &'static str,
    /// Warning icon (`▲` / `!`).
    pub warn: &'static str,
    /// Error icon (`■` / `x`).
    pub error: &'static str,
}

impl Symbols {
    /// Full Unicode Clack glyph set.
    pub const UNICODE: Self = Self {
        step_active: "◆",
        step_cancel: "■",
        step_error: "▲",
        step_submit: "◇",
        bar_start: "┌",
        bar: "│",
        bar_end: "└",
        bar_start_right: "┐",
        bar_end_right: "┘",
        radio_active: "●",
        radio_inactive: "○",
        checkbox_active: "◻",
        checkbox_selected: "◼",
        checkbox_inactive: "◻",
        password_mask: "▪",
        bar_h: "─",
        corner_top_right: "╮",
        connect_left: "├",
        corner_bottom_right: "╯",
        corner_bottom_left: "╰",
        corner_top_left: "╭",
        info: "●",
        success: "◆",
        warn: "▲",
        error: "■",
    };

    /// ASCII fallback glyph set matching `@clack/prompts`.
    pub const ASCII: Self = Self {
        step_active: "*",
        step_cancel: "x",
        step_error: "x",
        step_submit: "o",
        bar_start: "T",
        bar: "|",
        bar_end: "—",
        bar_start_right: "T",
        bar_end_right: "—",
        radio_active: ">",
        radio_inactive: " ",
        checkbox_active: "[•]",
        checkbox_selected: "[+]",
        checkbox_inactive: "[ ]",
        password_mask: "•",
        bar_h: "-",
        corner_top_right: "+",
        connect_left: "+",
        corner_bottom_right: "+",
        corner_bottom_left: "+",
        corner_top_left: "+",
        info: "•",
        success: "*",
        warn: "!",
        error: "x",
    };

    /// Returns [`Self::UNICODE`] or [`Self::ASCII`] according to `unicode`.
    pub const fn for_unicode(unicode: bool) -> Self {
        if unicode { Self::UNICODE } else { Self::ASCII }
    }

    /// Detects the active glyph set for the current environment.
    pub fn detect() -> Self {
        Self::for_unicode(is_unicode_supported())
    }

    /// Renders the styled step symbol for `state`.
    pub fn state_symbol(&self, state: State, color: bool) -> String {
        match state {
            State::Initial | State::Active => paint_one(Style::Cyan, self.step_active, color),
            State::Cancel => paint_one(Style::Red, self.step_cancel, color),
            State::Error => paint_one(Style::Yellow, self.step_error, color),
            State::Submit => paint_one(Style::Green, self.step_submit, color),
            State::Validating => paint_one(Style::Dim, self.step_active, color),
        }
    }

    /// Renders the styled guide bar for `state`.
    pub fn state_bar(&self, state: State, color: bool) -> String {
        match state {
            State::Initial | State::Active => paint_one(Style::Cyan, self.bar, color),
            State::Cancel => paint_one(Style::Red, self.bar, color),
            State::Error => paint_one(Style::Yellow, self.bar, color),
            State::Submit => paint_one(Style::Green, self.bar, color),
            State::Validating => paint_one(Style::Dim, self.bar, color),
        }
    }
}

/// Returns the styled Clack step symbol for `state` using detected terminal capabilities.
pub fn symbol(state: State) -> String {
    Symbols::detect().state_symbol(state, use_color())
}

/// Returns the styled Clack guide bar for `state` using detected terminal capabilities.
pub fn symbol_bar(state: State) -> String {
    Symbols::detect().state_bar(state, use_color())
}

/// Formats keyboard instructions beneath interactive prompts.
///
/// Mirrors `formatInstructionFooter` in `@clack/prompts`.
pub(crate) fn format_instruction_footer(
    instructions: &[String],
    has_guide: bool,
    columns: usize,
    symbols: &Symbols,
    color: bool,
) -> Vec<String> {
    let guide_prefix = if has_guide {
        format!("{}  ", paint_one(Style::Cyan, symbols.bar, color))
    } else {
        String::new()
    };
    let joined = instructions.join(" • ");
    let mut lines: Vec<String> =
        crate::ansi::wrap_text_with_prefix(columns, &joined, &guide_prefix, None, None, None)
            .split('\n')
            .map(ToOwned::to_owned)
            .collect();
    if has_guide {
        lines.push(paint_one(Style::Cyan, symbols.bar_end, color));
    }
    lines
}
