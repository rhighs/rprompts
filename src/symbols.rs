use crate::ansi::{Style, paint_one, use_color};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Initial,
    Active,
    Validating,
    Error,
    Submit,
    Cancel,
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbols {
    pub step_active: &'static str,
    pub step_cancel: &'static str,
    pub step_error: &'static str,
    pub step_submit: &'static str,
    pub bar_start: &'static str,
    pub bar: &'static str,
    pub bar_end: &'static str,
    pub bar_start_right: &'static str,
    pub bar_end_right: &'static str,
    pub radio_active: &'static str,
    pub radio_inactive: &'static str,
    pub checkbox_active: &'static str,
    pub checkbox_selected: &'static str,
    pub checkbox_inactive: &'static str,
    pub password_mask: &'static str,
    pub bar_h: &'static str,
    pub corner_top_right: &'static str,
    pub connect_left: &'static str,
    pub corner_bottom_right: &'static str,
    pub corner_bottom_left: &'static str,
    pub corner_top_left: &'static str,
    pub info: &'static str,
    pub success: &'static str,
    pub warn: &'static str,
    pub error: &'static str,
}

impl Symbols {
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

    pub const ASCII: Self = Self {
        step_active: "*",
        step_cancel: "x",
        step_error: "x",
        step_submit: "o",
        bar_start: "T",
        bar: "|",
        bar_end: "-",
        bar_start_right: "T",
        bar_end_right: "-",
        radio_active: ">",
        radio_inactive: " ",
        checkbox_active: "[*]",
        checkbox_selected: "[+]",
        checkbox_inactive: "[ ]",
        password_mask: "*",
        bar_h: "-",
        corner_top_right: "+",
        connect_left: "+",
        corner_bottom_right: "+",
        corner_bottom_left: "+",
        corner_top_left: "+",
        info: "i",
        success: "*",
        warn: "!",
        error: "x",
    };

    pub const fn for_unicode(unicode: bool) -> Self {
        if unicode { Self::UNICODE } else { Self::ASCII }
    }

    pub fn detect() -> Self {
        Self::for_unicode(is_unicode_supported())
    }

    pub fn state_symbol(&self, state: State, color: bool) -> String {
        match state {
            State::Initial | State::Active => paint_one(Style::Cyan, self.step_active, color),
            State::Cancel => paint_one(Style::Red, self.step_cancel, color),
            State::Error => paint_one(Style::Yellow, self.step_error, color),
            State::Submit => paint_one(Style::Green, self.step_submit, color),
            State::Validating => paint_one(Style::Dim, self.step_active, color),
        }
    }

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

pub fn symbol(state: State) -> String {
    Symbols::detect().state_symbol(state, use_color())
}

pub fn symbol_bar(state: State) -> String {
    Symbols::detect().state_bar(state, use_color())
}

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
    let joined = instructions.join(" / ");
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
