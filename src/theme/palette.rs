//! Core semantic pigment model (`DesignPalette`) and derived surfaces, diagnostics, diffs, and ANSI 16.

use crate::color::{apca_lc, solve_lightness_for_apca, Oklch, Rgb};

/// The 10 primary authorable pigments in Tempera.
/// Every other surface, UI chrome color, diff glaze, and diagnostic is derived coherently from these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenRole {
    Bg,
    Fg,
    Comment,
    Keyword,
    Function,
    String,
    Type,
    Constant,
    Accent,
    Special,
}

impl TokenRole {
    pub const ALL: [TokenRole; 10] = [
        TokenRole::Bg,
        TokenRole::Fg,
        TokenRole::Comment,
        TokenRole::Keyword,
        TokenRole::Function,
        TokenRole::String,
        TokenRole::Type,
        TokenRole::Constant,
        TokenRole::Accent,
        TokenRole::Special,
    ];

    pub const SYNTAX_ROLES: [TokenRole; 7] = [
        TokenRole::Keyword,
        TokenRole::Function,
        TokenRole::String,
        TokenRole::Type,
        TokenRole::Constant,
        TokenRole::Accent,
        TokenRole::Special,
    ];

    pub const fn index(self) -> usize {
        match self {
            TokenRole::Bg => 0,
            TokenRole::Fg => 1,
            TokenRole::Comment => 2,
            TokenRole::Keyword => 3,
            TokenRole::Function => 4,
            TokenRole::String => 5,
            TokenRole::Type => 6,
            TokenRole::Constant => 7,
            TokenRole::Accent => 8,
            TokenRole::Special => 9,
        }
    }

    pub const fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub const fn label(self) -> &'static str {
        match self {
            TokenRole::Bg => "canvas",
            TokenRole::Fg => "ink",
            TokenRole::Comment => "comment",
            TokenRole::Keyword => "keyword",
            TokenRole::Function => "function",
            TokenRole::String => "string",
            TokenRole::Type => "type",
            TokenRole::Constant => "constant",
            TokenRole::Accent => "accent",
            TokenRole::Special => "special",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            TokenRole::Bg => "Primary editor canvas & surface base",
            TokenRole::Fg => "Body text, identifiers & variables",
            TokenRole::Comment => "Comments, doc annotations & muted cues",
            TokenRole::Keyword => "Control flow, storage & language keywords",
            TokenRole::Function => "Function & method definitions and calls",
            TokenRole::String => "String literals, paths & text data",
            TokenRole::Type => "Structs, traits, interfaces & primitives",
            TokenRole::Constant => "Numbers, booleans, enums & constants",
            TokenRole::Accent => "Cursor, search, active tabs & studio focus",
            TokenRole::Special => "Macros, attributes, escapes & operators",
        }
    }

    pub const fn is_chromatic(self) -> bool {
        !matches!(self, TokenRole::Bg | TokenRole::Fg | TokenRole::Comment)
    }

    /// Target APCA |Lc| contrast for this role against `bg`, given studio contrast dial [0, 1].
    pub fn target_apca_lc(self, contrast_dial: f64) -> f64 {
        let c = contrast_dial.clamp(0.0, 1.0);
        match self {
            TokenRole::Bg => 0.0,
            TokenRole::Fg => 74.0 + c * 18.0,        // 74..92
            TokenRole::Comment => 38.0 + c * 14.0,   // 38..52
            TokenRole::Keyword => 60.0 + c * 16.0,   // 60..76
            TokenRole::Function => 62.0 + c * 16.0,  // 62..78
            TokenRole::String => 58.0 + c * 16.0,    // 58..74
            TokenRole::Type => 60.0 + c * 16.0,      // 60..76
            TokenRole::Constant => 60.0 + c * 16.0,  // 60..76
            TokenRole::Accent => 64.0 + c * 16.0,    // 64..80
            TokenRole::Special => 58.0 + c * 16.0,   // 58..74
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Dark,
    Light,
}

impl Polarity {
    pub const fn label(self) -> &'static str {
        match self {
            Polarity::Dark => "dark",
            Polarity::Light => "light",
        }
    }

    pub const fn toggled(self) -> Self {
        match self {
            Polarity::Dark => Polarity::Light,
            Polarity::Light => Polarity::Dark,
        }
    }
}

/// The 10 primary pigments stored in perceptual OKLCH so direct edits never suffer RGB quantization drift.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignPalette {
    pub polarity: Polarity,
    pub tokens: [Oklch; 10],
}

impl DesignPalette {
    pub fn new(polarity: Polarity, tokens: [Oklch; 10]) -> Self {
        Self { polarity, tokens }
    }

    pub fn oklch(&self, role: TokenRole) -> Oklch {
        self.tokens[role.index()]
    }

    pub fn set_oklch(&mut self, role: TokenRole, color: Oklch) {
        self.tokens[role.index()] = color.clamp_to_srgb_gamut();
    }

    pub fn rgb(&self, role: TokenRole) -> Rgb {
        self.tokens[role.index()].to_rgb()
    }

    /// Derive all secondary editor surfaces, diagnostics, diffs, and ANSI colors
    /// deterministically from the 10 core pigments.
    pub fn derive(&self) -> DerivedPalette {
        let bg = self.rgb(TokenRole::Bg);
        let fg = self.rgb(TokenRole::Fg);
        let comment = self.rgb(TokenRole::Comment);
        let keyword = self.rgb(TokenRole::Keyword);
        let func = self.rgb(TokenRole::Function);
        let string = self.rgb(TokenRole::String);
        let type_name = self.rgb(TokenRole::Type);
        let constant = self.rgb(TokenRole::Constant);
        let accent = self.rgb(TokenRole::Accent);
        let special = self.rgb(TokenRole::Special);

        let is_dark = self.polarity == Polarity::Dark;

        // Elevated & recessed surfaces blended cleanly in Oklab.
        let bg_lch = bg.to_oklch();
        let bg_dim = if is_dark {
            Oklch::new((bg_lch.l - 0.032).max(0.08), bg_lch.c * 0.92, bg_lch.h).to_rgb()
        } else {
            Oklch::new((bg_lch.l - 0.030).max(0.84), (bg_lch.c * 1.15).min(0.035), bg_lch.h).to_rgb()
        };
        let bg_float = if is_dark {
            Oklch::new((bg_lch.l + 0.038).min(0.36), bg_lch.c * 1.05, bg_lch.h).to_rgb()
        } else {
            Oklch::new((bg_lch.l + 0.018).min(0.992), bg_lch.c * 0.85, bg_lch.h).to_rgb()
        };
        let bg_highlight = if is_dark {
            bg.mix_oklab(fg, 0.065)
        } else {
            bg.mix_oklab(fg, 0.055)
        };
        let bg_selection = if is_dark {
            bg.mix_oklab(accent, 0.24)
        } else {
            bg.mix_oklab(accent, 0.20)
        };
        let bg_search = if is_dark {
            bg.mix_oklab(accent, 0.36)
        } else {
            bg.mix_oklab(accent, 0.30)
        };
        let border = if is_dark {
            bg.mix_oklab(fg, 0.18)
        } else {
            bg.mix_oklab(fg, 0.20)
        };

        let fg_muted = fg.mix_oklab(bg, 0.34);
        let fg_subtle = fg.mix_oklab(bg, 0.56);

        // Compute average syntax chroma to harmonize diagnostics & diffs so they feel native to the palette.
        let avg_chroma = TokenRole::SYNTAX_ROLES
            .iter()
            .map(|&r| self.oklch(r).c)
            .sum::<f64>()
            / (TokenRole::SYNTAX_ROLES.len() as f64);
        let diag_chroma = avg_chroma.clamp(0.085, 0.165);
        let diag_lc = if is_dark { 66.0 } else { 64.0 };

        // Subtle warm/cool temperature nudge from the theme's accent hue (max ±6 deg)
        // so diagnostics always remain semantically unmistakable yet cohesive.
        let temp_bias = ((accent.to_oklch().h - 180.0) / 180.0) * 5.0;

        let error = solve_lightness_for_apca(
            Oklch::new(0.65, (diag_chroma * 1.12).min(0.18), 24.0 + temp_bias * 0.6),
            bg,
            diag_lc + 2.0,
            is_dark,
        )
        .to_rgb();

        let warn = solve_lightness_for_apca(
            Oklch::new(0.75, (diag_chroma * 1.02).min(0.165), 76.0 + temp_bias * 0.5),
            bg,
            diag_lc,
            is_dark,
        )
        .to_rgb();

        let info = solve_lightness_for_apca(
            Oklch::new(0.72, diag_chroma.min(0.155), 232.0 + temp_bias * 0.5),
            bg,
            diag_lc - 2.0,
            is_dark,
        )
        .to_rgb();

        let hint = solve_lightness_for_apca(
            Oklch::new(0.72, (diag_chroma * 0.92).min(0.145), 178.0 + temp_bias * 0.5),
            bg,
            diag_lc - 4.0,
            is_dark,
        )
        .to_rgb();

        let diff_add = solve_lightness_for_apca(
            Oklch::new(0.70, (diag_chroma * 0.95).min(0.15), 146.0 + temp_bias * 0.4),
            bg,
            diag_lc - 4.0,
            is_dark,
        )
        .to_rgb();
        let diff_change = info;
        let diff_delete = error;

        let diff_glaze = if is_dark { 0.14 } else { 0.12 };
        let diff_add_bg = bg.mix_oklab(diff_add, diff_glaze);
        let diff_change_bg = bg.mix_oklab(diff_change, diff_glaze);
        let diff_delete_bg = bg.mix_oklab(diff_delete, diff_glaze);
        let diff_text_bg = bg.mix_oklab(diff_change, diff_glaze * 1.8);

        let diag_bg_mix = if is_dark { 0.13 } else { 0.10 };
        let error_bg = bg.mix_oklab(error, diag_bg_mix);
        let warn_bg = bg.mix_oklab(warn, diag_bg_mix);
        let info_bg = bg.mix_oklab(info, diag_bg_mix);
        let hint_bg = bg.mix_oklab(hint, diag_bg_mix);

        // Harmonized 16-color terminal ANSI palette
        let bright_shift = if is_dark { 0.08 } else { -0.07 };
        let make_bright = |c: Rgb| -> Rgb {
            let lch = c.to_oklch();
            Oklch::new(
                (lch.l + bright_shift).clamp(0.15, 0.94),
                (lch.c * 1.12).min(0.22),
                lch.h,
            )
            .to_rgb()
        };

        let ansi_magenta = solve_lightness_for_apca(
            Oklch::new(0.68, diag_chroma, 316.0),
            bg,
            diag_lc - 2.0,
            is_dark,
        )
        .to_rgb();

        let terminal = if is_dark {
            [
                bg_dim,
                error,
                diff_add,
                warn,
                info,
                ansi_magenta,
                hint,
                fg_muted,
                border,
                make_bright(error),
                make_bright(diff_add),
                make_bright(warn),
                make_bright(info),
                make_bright(ansi_magenta),
                make_bright(hint),
                fg,
            ]
        } else {
            [
                fg,
                error,
                diff_add,
                warn,
                info,
                ansi_magenta,
                hint,
                bg_dim,
                fg_muted,
                make_bright(error),
                make_bright(diff_add),
                make_bright(warn),
                make_bright(info),
                make_bright(ansi_magenta),
                make_bright(hint),
                bg_float,
            ]
        };

        // Pick legible foreground for solid accent badges (statusline mode pill, CurSearch, etc.)
        let on_accent = if apca_lc(bg, accent).abs() >= apca_lc(fg, accent).abs() {
            bg
        } else {
            fg
        };

        DerivedPalette {
            polarity: self.polarity,
            bg,
            bg_dim,
            bg_float,
            bg_highlight,
            bg_selection,
            bg_search,
            border,
            fg,
            fg_muted,
            fg_subtle,
            comment,
            keyword,
            func,
            string,
            type_name,
            constant,
            accent,
            special,
            on_accent,
            error,
            warn,
            info,
            hint,
            error_bg,
            warn_bg,
            info_bg,
            hint_bg,
            diff_add,
            diff_change,
            diff_delete,
            diff_add_bg,
            diff_change_bg,
            diff_delete_bg,
            diff_text_bg,
            terminal,
        }
    }
}

/// Complete resolved palette of primary + derived semantic colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedPalette {
    pub polarity: Polarity,

    // Surfaces
    pub bg: Rgb,
    pub bg_dim: Rgb,
    pub bg_float: Rgb,
    pub bg_highlight: Rgb,
    pub bg_selection: Rgb,
    pub bg_search: Rgb,
    pub border: Rgb,

    // Text
    pub fg: Rgb,
    pub fg_muted: Rgb,
    pub fg_subtle: Rgb,
    pub comment: Rgb,

    // Syntax
    pub keyword: Rgb,
    pub func: Rgb,
    pub string: Rgb,
    pub type_name: Rgb,
    pub constant: Rgb,
    pub accent: Rgb,
    pub special: Rgb,
    pub on_accent: Rgb,

    // Diagnostics
    pub error: Rgb,
    pub warn: Rgb,
    pub info: Rgb,
    pub hint: Rgb,
    pub error_bg: Rgb,
    pub warn_bg: Rgb,
    pub info_bg: Rgb,
    pub hint_bg: Rgb,

    // Diffs
    pub diff_add: Rgb,
    pub diff_change: Rgb,
    pub diff_delete: Rgb,
    pub diff_add_bg: Rgb,
    pub diff_change_bg: Rgb,
    pub diff_delete_bg: Rgb,
    pub diff_text_bg: Rgb,

    // ANSI 16
    pub terminal: [Rgb; 16],
}
