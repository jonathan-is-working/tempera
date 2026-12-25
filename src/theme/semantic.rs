//! Single source of truth for semantic Neovim highlight groups.
//!
//! Compiles a `DesignPalette` into a `ResolvedTheme` consumed identically by:
//! 1. The TUI live syntax & editor preview (via `style_for(group)`).
//! 2. The standalone Neovim Lua exporter (`export/lua.rs`).

use std::collections::HashMap;

use ratatui::style::{Modifier, Style};

use super::palette::{DerivedPalette, DesignPalette};
use crate::color::Rgb;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HighlightSpec {
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub sp: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub undercurl: bool,
    pub strikethrough: bool,
    pub link: Option<&'static str>,
}

impl HighlightSpec {
    pub fn fg(c: Rgb) -> Self {
        Self {
            fg: Some(c),
            ..Self::default()
        }
    }

    pub fn bg(c: Rgb) -> Self {
        Self {
            bg: Some(c),
            ..Self::default()
        }
    }

    pub fn fg_bg(fg: Rgb, bg: Rgb) -> Self {
        Self {
            fg: Some(fg),
            bg: Some(bg),
            ..Self::default()
        }
    }

    pub fn link(target: &'static str) -> Self {
        Self {
            link: Some(target),
            ..Self::default()
        }
    }

    pub fn with_sp(mut self, c: Rgb) -> Self {
        self.sp = Some(c);
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub fn undercurl(mut self) -> Self {
        self.undercurl = true;
        self
    }

    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighlightSection {
    EditorUi,
    Diagnostics,
    DiffAndGit,
    ClassicSyntax,
    Treesitter,
    LspSemantic,
    Plugins,
}

impl HighlightSection {
    pub const fn header(self) -> &'static str {
        match self {
            HighlightSection::EditorUi => "Editor UI",
            HighlightSection::Diagnostics => "Diagnostics",
            HighlightSection::DiffAndGit => "Diff & Git",
            HighlightSection::ClassicSyntax => "Classic Syntax",
            HighlightSection::Treesitter => "Tree-sitter",
            HighlightSection::LspSemantic => "LSP Semantic Tokens",
            HighlightSection::Plugins => "Common Plugins",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HighlightEntry {
    pub section: HighlightSection,
    pub name: &'static str,
    pub spec: HighlightSpec,
}

#[derive(Debug, Clone)]
pub struct ResolvedTheme {
    pub derived: DerivedPalette,
    pub entries: Vec<HighlightEntry>,
    index: HashMap<&'static str, usize>,
}

impl ResolvedTheme {
    pub fn compile(palette: &DesignPalette) -> Self {
        let p = palette.derive();
        let mut entries = Vec::with_capacity(160);

        let mut add = |section: HighlightSection, name: &'static str, spec: HighlightSpec| {
            entries.push(HighlightEntry {
                section,
                name,
                spec,
            });
        };

        // ── Editor UI ────────────────────────────────────────────────────────
        let ui = HighlightSection::EditorUi;
        add(ui, "Normal", HighlightSpec::fg_bg(p.fg, p.bg));
        add(ui, "NormalNC", HighlightSpec::fg_bg(p.fg, p.bg));
        add(ui, "NormalFloat", HighlightSpec::fg_bg(p.fg, p.bg_float));
        add(ui, "FloatBorder", HighlightSpec::fg_bg(p.border, p.bg_float));
        add(
            ui,
            "FloatTitle",
            HighlightSpec::fg_bg(p.accent, p.bg_float).bold(),
        );
        add(ui, "CursorLine", HighlightSpec::bg(p.bg_highlight));
        add(ui, "CursorColumn", HighlightSpec::bg(p.bg_highlight));
        add(ui, "ColorColumn", HighlightSpec::bg(p.bg_dim));
        add(ui, "LineNr", HighlightSpec::fg(p.fg_subtle));
        add(ui, "CursorLineNr", HighlightSpec::fg(p.accent).bold());
        add(ui, "SignColumn", HighlightSpec::fg_bg(p.fg_subtle, p.bg));
        add(ui, "FoldColumn", HighlightSpec::fg_bg(p.fg_subtle, p.bg));
        add(
            ui,
            "Folded",
            HighlightSpec::fg_bg(p.comment, p.bg_highlight).italic(),
        );
        add(ui, "EndOfBuffer", HighlightSpec::fg(p.bg_highlight));
        add(ui, "NonText", HighlightSpec::fg(p.fg_subtle));
        add(ui, "Whitespace", HighlightSpec::fg(p.bg_highlight));
        add(ui, "SpecialKey", HighlightSpec::fg(p.fg_subtle));
        add(ui, "Conceal", HighlightSpec::fg(p.fg_subtle));

        add(ui, "Visual", HighlightSpec::bg(p.bg_selection));
        add(ui, "VisualNOS", HighlightSpec::bg(p.bg_selection));
        add(ui, "Search", HighlightSpec::fg_bg(p.fg, p.bg_search));
        add(
            ui,
            "IncSearch",
            HighlightSpec::fg_bg(p.on_accent, p.accent).bold(),
        );
        add(
            ui,
            "CurSearch",
            HighlightSpec::fg_bg(p.on_accent, p.accent).bold(),
        );
        add(
            ui,
            "Substitute",
            HighlightSpec::fg_bg(p.on_accent, p.special).bold(),
        );
        add(
            ui,
            "MatchParen",
            HighlightSpec::fg_bg(p.accent, p.bg_selection).bold(),
        );

        add(ui, "Cursor", HighlightSpec::fg_bg(p.on_accent, p.accent));
        add(ui, "lCursor", HighlightSpec::link("Cursor"));
        add(ui, "CursorIM", HighlightSpec::link("Cursor"));
        add(ui, "TermCursor", HighlightSpec::link("Cursor"));

        add(ui, "StatusLine", HighlightSpec::fg_bg(p.fg, p.bg_dim));
        add(
            ui,
            "StatusLineNC",
            HighlightSpec::fg_bg(p.fg_muted, p.bg_dim),
        );
        add(ui, "TabLine", HighlightSpec::fg_bg(p.fg_muted, p.bg_dim));
        add(ui, "TabLineFill", HighlightSpec::bg(p.bg_dim));
        add(ui, "TabLineSel", HighlightSpec::fg_bg(p.fg, p.bg).bold());
        add(ui, "WinBar", HighlightSpec::fg_bg(p.fg_muted, p.bg));
        add(ui, "WinBarNC", HighlightSpec::fg_bg(p.fg_subtle, p.bg));
        add(ui, "WinSeparator", HighlightSpec::fg(p.border));
        add(ui, "VertSplit", HighlightSpec::link("WinSeparator"));

        add(ui, "Pmenu", HighlightSpec::fg_bg(p.fg, p.bg_float));
        add(
            ui,
            "PmenuSel",
            HighlightSpec::fg_bg(p.fg, p.bg_selection).bold(),
        );
        add(ui, "PmenuSbar", HighlightSpec::bg(p.bg_dim));
        add(ui, "PmenuThumb", HighlightSpec::bg(p.border));
        add(ui, "PmenuKind", HighlightSpec::fg(p.type_name));
        add(ui, "PmenuExtra", HighlightSpec::fg(p.fg_muted));

        add(ui, "Directory", HighlightSpec::fg(p.func).bold());
        add(ui, "Title", HighlightSpec::fg(p.accent).bold());
        add(ui, "Question", HighlightSpec::fg(p.info));
        add(ui, "MoreMsg", HighlightSpec::fg(p.info));
        add(ui, "ModeMsg", HighlightSpec::fg(p.accent).bold());
        add(ui, "WarningMsg", HighlightSpec::fg(p.warn));
        add(ui, "ErrorMsg", HighlightSpec::fg(p.error).bold());
        add(ui, "QuickFixLine", HighlightSpec::bg(p.bg_selection).bold());

        add(ui, "SpellBad", HighlightSpec::default().with_sp(p.error).undercurl());
        add(ui, "SpellCap", HighlightSpec::default().with_sp(p.warn).undercurl());
        add(ui, "SpellLocal", HighlightSpec::default().with_sp(p.info).undercurl());
        add(ui, "SpellRare", HighlightSpec::default().with_sp(p.hint).undercurl());

        // ── Diagnostics ──────────────────────────────────────────────────────
        let dg = HighlightSection::Diagnostics;
        add(dg, "DiagnosticError", HighlightSpec::fg(p.error));
        add(dg, "DiagnosticWarn", HighlightSpec::fg(p.warn));
        add(dg, "DiagnosticInfo", HighlightSpec::fg(p.info));
        add(dg, "DiagnosticHint", HighlightSpec::fg(p.hint));
        add(dg, "DiagnosticOk", HighlightSpec::fg(p.diff_add));

        add(
            dg,
            "DiagnosticVirtualTextError",
            HighlightSpec::fg_bg(p.error, p.error_bg).italic(),
        );
        add(
            dg,
            "DiagnosticVirtualTextWarn",
            HighlightSpec::fg_bg(p.warn, p.warn_bg).italic(),
        );
        add(
            dg,
            "DiagnosticVirtualTextInfo",
            HighlightSpec::fg_bg(p.info, p.info_bg).italic(),
        );
        add(
            dg,
            "DiagnosticVirtualTextHint",
            HighlightSpec::fg_bg(p.hint, p.hint_bg).italic(),
        );

        add(
            dg,
            "DiagnosticUnderlineError",
            HighlightSpec::default().with_sp(p.error).undercurl(),
        );
        add(
            dg,
            "DiagnosticUnderlineWarn",
            HighlightSpec::default().with_sp(p.warn).undercurl(),
        );
        add(
            dg,
            "DiagnosticUnderlineInfo",
            HighlightSpec::default().with_sp(p.info).undercurl(),
        );
        add(
            dg,
            "DiagnosticUnderlineHint",
            HighlightSpec::default().with_sp(p.hint).undercurl(),
        );

        add(dg, "DiagnosticSignError", HighlightSpec::fg(p.error));
        add(dg, "DiagnosticSignWarn", HighlightSpec::fg(p.warn));
        add(dg, "DiagnosticSignInfo", HighlightSpec::fg(p.info));
        add(dg, "DiagnosticSignHint", HighlightSpec::fg(p.hint));

        add(dg, "LspReferenceText", HighlightSpec::bg(p.bg_highlight));
        add(ui, "LspReferenceRead", HighlightSpec::bg(p.bg_highlight));
        add(
            dg,
            "LspReferenceWrite",
            HighlightSpec::bg(p.bg_selection).underline(),
        );
        add(dg, "LspInlayHint", HighlightSpec::fg(p.fg_subtle).italic());

        // ── Diff & Git ───────────────────────────────────────────────────────
        let df = HighlightSection::DiffAndGit;
        add(df, "DiffAdd", HighlightSpec::bg(p.diff_add_bg));
        add(df, "DiffChange", HighlightSpec::bg(p.diff_change_bg));
        add(df, "DiffDelete", HighlightSpec::fg_bg(p.diff_delete, p.diff_delete_bg));
        add(df, "DiffText", HighlightSpec::bg(p.diff_text_bg).bold());

        add(df, "Added", HighlightSpec::fg(p.diff_add));
        add(df, "Changed", HighlightSpec::fg(p.diff_change));
        add(df, "Removed", HighlightSpec::fg(p.diff_delete));

        add(df, "GitSignsAdd", HighlightSpec::fg(p.diff_add));
        add(df, "GitSignsChange", HighlightSpec::fg(p.diff_change));
        add(df, "GitSignsDelete", HighlightSpec::fg(p.diff_delete));

        // ── Classic Syntax ───────────────────────────────────────────────────
        let sy = HighlightSection::ClassicSyntax;
        add(sy, "Comment", HighlightSpec::fg(p.comment).italic());
        add(sy, "Constant", HighlightSpec::fg(p.constant));
        add(sy, "String", HighlightSpec::fg(p.string));
        add(sy, "Character", HighlightSpec::fg(p.string));
        add(sy, "Number", HighlightSpec::fg(p.constant));
        add(sy, "Boolean", HighlightSpec::fg(p.constant).bold());
        add(sy, "Float", HighlightSpec::fg(p.constant));

        add(sy, "Identifier", HighlightSpec::fg(p.fg));
        add(sy, "Function", HighlightSpec::fg(p.func));

        add(sy, "Statement", HighlightSpec::fg(p.keyword));
        add(sy, "Conditional", HighlightSpec::fg(p.keyword));
        add(sy, "Repeat", HighlightSpec::fg(p.keyword));
        add(sy, "Label", HighlightSpec::fg(p.keyword));
        add(sy, "Operator", HighlightSpec::fg(p.fg_muted));
        add(sy, "Keyword", HighlightSpec::fg(p.keyword));
        add(sy, "Exception", HighlightSpec::fg(p.keyword));

        add(sy, "PreProc", HighlightSpec::fg(p.special));
        add(sy, "Include", HighlightSpec::fg(p.keyword));
        add(sy, "Define", HighlightSpec::fg(p.special));
        add(sy, "Macro", HighlightSpec::fg(p.special));
        add(sy, "PreCondit", HighlightSpec::fg(p.special));

        add(sy, "Type", HighlightSpec::fg(p.type_name));
        add(sy, "StorageClass", HighlightSpec::fg(p.keyword));
        add(sy, "Structure", HighlightSpec::fg(p.type_name));
        add(sy, "Typedef", HighlightSpec::fg(p.type_name));

        add(sy, "Special", HighlightSpec::fg(p.special));
        add(sy, "SpecialChar", HighlightSpec::fg(p.special));
        add(sy, "Tag", HighlightSpec::fg(p.accent));
        add(sy, "Delimiter", HighlightSpec::fg(p.fg_muted));
        add(sy, "SpecialComment", HighlightSpec::fg(p.comment).bold().italic());
        add(sy, "Debug", HighlightSpec::fg(p.warn));

        add(sy, "Underlined", HighlightSpec::fg(p.info).underline());
        add(sy, "Ignore", HighlightSpec::fg(p.fg_subtle));
        add(sy, "Error", HighlightSpec::fg(p.error).bold());
        add(
            sy,
            "Todo",
            HighlightSpec::fg_bg(p.on_accent, p.accent).bold(),
        );

        // ── Tree-sitter ──────────────────────────────────────────────────────
        let ts = HighlightSection::Treesitter;
        add(ts, "@comment", HighlightSpec::link("Comment"));
        add(
            ts,
            "@comment.documentation",
            HighlightSpec::fg(p.comment).italic(),
        );
        add(ts, "@comment.error", HighlightSpec::fg(p.error).bold());
        add(ts, "@comment.warning", HighlightSpec::fg(p.warn).bold());
        add(ts, "@comment.todo", HighlightSpec::link("Todo"));
        add(ts, "@comment.note", HighlightSpec::fg(p.info).bold());

        add(ts, "@keyword", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.function", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.return", HighlightSpec::fg(p.keyword).italic());
        add(ts, "@keyword.coroutine", HighlightSpec::fg(p.keyword).italic());
        add(ts, "@keyword.conditional", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.repeat", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.import", HighlightSpec::fg(p.special));
        add(ts, "@keyword.operator", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.exception", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.storage", HighlightSpec::fg(p.keyword));
        add(ts, "@keyword.directive", HighlightSpec::fg(p.special));

        add(ts, "@function", HighlightSpec::fg(p.func));
        add(ts, "@function.call", HighlightSpec::fg(p.func));
        add(ts, "@function.method", HighlightSpec::fg(p.func));
        add(ts, "@function.method.call", HighlightSpec::fg(p.func));
        add(ts, "@function.builtin", HighlightSpec::fg(p.special));
        add(ts, "@function.macro", HighlightSpec::fg(p.special));
        add(ts, "@constructor", HighlightSpec::fg(p.type_name));

        add(ts, "@variable", HighlightSpec::fg(p.fg));
        add(ts, "@variable.builtin", HighlightSpec::fg(p.special).italic());
        add(
            ts,
            "@variable.parameter",
            HighlightSpec::fg(p.fg.mix_oklab(p.accent, 0.25)).italic(),
        );
        add(ts, "@variable.member", HighlightSpec::fg(p.fg));
        add(ts, "@property", HighlightSpec::fg(p.fg));

        add(ts, "@type", HighlightSpec::fg(p.type_name));
        add(ts, "@type.builtin", HighlightSpec::fg(p.type_name).italic());
        add(ts, "@type.definition", HighlightSpec::fg(p.type_name).bold());
        add(ts, "@type.qualifier", HighlightSpec::fg(p.keyword));
        add(ts, "@module", HighlightSpec::fg(p.type_name));
        add(ts, "@attribute", HighlightSpec::fg(p.special));
        add(ts, "@label", HighlightSpec::fg(p.accent));

        add(ts, "@string", HighlightSpec::fg(p.string));
        add(
            ts,
            "@string.documentation",
            HighlightSpec::fg(p.comment).italic(),
        );
        add(ts, "@string.escape", HighlightSpec::fg(p.special).bold());
        add(ts, "@string.regexp", HighlightSpec::fg(p.special));
        add(ts, "@string.special", HighlightSpec::fg(p.special));
        add(ts, "@character", HighlightSpec::fg(p.string));
        add(ts, "@character.special", HighlightSpec::fg(p.special));

        add(ts, "@number", HighlightSpec::fg(p.constant));
        add(ts, "@number.float", HighlightSpec::fg(p.constant));
        add(ts, "@boolean", HighlightSpec::fg(p.constant).bold());
        add(ts, "@constant", HighlightSpec::fg(p.constant));
        add(ts, "@constant.builtin", HighlightSpec::fg(p.constant).bold());
        add(ts, "@constant.macro", HighlightSpec::fg(p.special));

        add(ts, "@operator", HighlightSpec::fg(p.fg_muted));
        add(ts, "@punctuation.delimiter", HighlightSpec::fg(p.fg_muted));
        add(ts, "@punctuation.bracket", HighlightSpec::fg(p.fg_muted));
        add(ts, "@punctuation.special", HighlightSpec::fg(p.special));

        add(ts, "@tag", HighlightSpec::fg(p.keyword));
        add(ts, "@tag.attribute", HighlightSpec::fg(p.type_name).italic());
        add(ts, "@tag.delimiter", HighlightSpec::fg(p.fg_muted));

        add(ts, "@markup.heading", HighlightSpec::fg(p.accent).bold());
        add(ts, "@markup.strong", HighlightSpec::fg(p.fg).bold());
        add(ts, "@markup.italic", HighlightSpec::fg(p.fg).italic());
        add(ts, "@markup.strikethrough", HighlightSpec::fg(p.fg_muted).strikethrough());
        add(ts, "@markup.link", HighlightSpec::fg(p.info).underline());
        add(ts, "@markup.link.label", HighlightSpec::fg(p.func));
        add(ts, "@markup.raw", HighlightSpec::fg(p.string));
        add(ts, "@markup.list", HighlightSpec::fg(p.accent));
        add(ts, "@markup.quote", HighlightSpec::fg(p.fg_muted).italic());

        add(ts, "@diff.plus", HighlightSpec::link("Added"));
        add(ts, "@diff.minus", HighlightSpec::link("Removed"));
        add(ts, "@diff.delta", HighlightSpec::link("Changed"));

        // ── LSP Semantic Tokens ──────────────────────────────────────────────
        let lsp = HighlightSection::LspSemantic;
        add(lsp, "@lsp.type.class", HighlightSpec::link("@type"));
        add(lsp, "@lsp.type.decorator", HighlightSpec::link("@attribute"));
        add(lsp, "@lsp.type.enum", HighlightSpec::link("@type"));
        add(lsp, "@lsp.type.enumMember", HighlightSpec::link("@constant"));
        add(lsp, "@lsp.type.function", HighlightSpec::link("@function"));
        add(lsp, "@lsp.type.interface", HighlightSpec::link("@type"));
        add(lsp, "@lsp.type.macro", HighlightSpec::link("@function.macro"));
        add(lsp, "@lsp.type.method", HighlightSpec::link("@function.method"));
        add(lsp, "@lsp.type.namespace", HighlightSpec::link("@module"));
        add(lsp, "@lsp.type.parameter", HighlightSpec::link("@variable.parameter"));
        add(lsp, "@lsp.type.property", HighlightSpec::link("@property"));
        add(lsp, "@lsp.type.struct", HighlightSpec::link("@type"));
        add(lsp, "@lsp.type.type", HighlightSpec::link("@type"));
        add(lsp, "@lsp.type.typeParameter", HighlightSpec::link("@type.definition"));
        add(lsp, "@lsp.type.variable", HighlightSpec::link("@variable"));
        add(lsp, "@lsp.mod.deprecated", HighlightSpec::default().strikethrough());
        add(lsp, "@lsp.mod.readonly", HighlightSpec::link("@constant"));

        // ── Common Plugins ───────────────────────────────────────────────────
        let pl = HighlightSection::Plugins;
        add(pl, "TelescopeNormal", HighlightSpec::link("NormalFloat"));
        add(pl, "TelescopeBorder", HighlightSpec::link("FloatBorder"));
        add(pl, "TelescopeTitle", HighlightSpec::link("FloatTitle"));
        add(pl, "TelescopeSelection", HighlightSpec::link("PmenuSel"));
        add(pl, "TelescopeMatching", HighlightSpec::fg(p.accent).bold());

        add(pl, "BlinkCmpMenu", HighlightSpec::link("Pmenu"));
        add(pl, "BlinkCmpMenuBorder", HighlightSpec::link("FloatBorder"));
        add(pl, "BlinkCmpMenuSelection", HighlightSpec::link("PmenuSel"));
        add(pl, "BlinkCmpLabelMatch", HighlightSpec::fg(p.accent).bold());

        add(pl, "CmpItemAbbrMatch", HighlightSpec::fg(p.accent).bold());
        add(pl, "CmpItemKind", HighlightSpec::fg(p.type_name));

        add(pl, "IblIndent", HighlightSpec::fg(p.bg_highlight));
        add(pl, "IblScope", HighlightSpec::fg(p.border));

        add(pl, "WhichKey", HighlightSpec::fg(p.fg));
        add(pl, "WhichKeyGroup", HighlightSpec::fg(p.func));
        add(pl, "WhichKeyDesc", HighlightSpec::fg(p.accent));
        add(pl, "WhichKeyNormal", HighlightSpec::bg(p.bg_dim));
        add(pl, "WhichKeySeparator", HighlightSpec::fg(p.fg_subtle));

        // render-markdown.nvim. Headings have no colored band: its defaults borrow the diff colors.
        let heading = |c| HighlightSpec::fg(c).bold();
        add(pl, "RenderMarkdownH1", heading(p.accent));
        add(pl, "RenderMarkdownH2", heading(p.func));
        add(pl, "RenderMarkdownH3", heading(p.string));
        add(pl, "RenderMarkdownH4", HighlightSpec::fg(p.fg_muted));
        add(pl, "RenderMarkdownH5", HighlightSpec::fg(p.fg_muted));
        add(pl, "RenderMarkdownH6", HighlightSpec::fg(p.fg_muted));
        add(pl, "RenderMarkdownH1Bg", HighlightSpec::link("RenderMarkdownH1"));
        add(pl, "RenderMarkdownH2Bg", HighlightSpec::link("RenderMarkdownH2"));
        add(pl, "RenderMarkdownH3Bg", HighlightSpec::link("RenderMarkdownH3"));
        add(pl, "RenderMarkdownH4Bg", HighlightSpec::link("RenderMarkdownH4"));
        add(pl, "RenderMarkdownH5Bg", HighlightSpec::link("RenderMarkdownH5"));
        add(pl, "RenderMarkdownH6Bg", HighlightSpec::link("RenderMarkdownH6"));
        add(pl, "RenderMarkdownCode", HighlightSpec::bg(p.bg_dim));
        add(pl, "RenderMarkdownCodeBorder", HighlightSpec::fg_bg(p.border, p.bg_dim));
        add(pl, "RenderMarkdownCodeInline", HighlightSpec::fg_bg(p.string, p.bg_dim));
        add(pl, "RenderMarkdownBullet", HighlightSpec::fg(p.accent));
        add(pl, "RenderMarkdownUnchecked", HighlightSpec::fg(p.fg_muted));
        add(pl, "RenderMarkdownChecked", HighlightSpec::fg(p.diff_add));
        add(pl, "RenderMarkdownTodo", HighlightSpec::fg(p.warn));
        add(pl, "RenderMarkdownLink", HighlightSpec::link("@markup.link.label"));
        add(pl, "RenderMarkdownQuote", HighlightSpec::fg(p.border));
        add(pl, "RenderMarkdownDash", HighlightSpec::fg(p.border));
        add(pl, "RenderMarkdownTableHead", HighlightSpec::fg(p.accent));
        add(pl, "RenderMarkdownTableRow", HighlightSpec::fg(p.border));

        let mut index = HashMap::with_capacity(entries.len());
        for (i, e) in entries.iter().enumerate() {
            index.insert(e.name, i);
        }

        Self {
            derived: p,
            entries,
            index,
        }
    }

    /// Resolve a highlight group name (following `link` chains safely) into a Ratatui `Style`.
    pub fn style_for(&self, group: &str) -> Style {
        let mut current = group;
        for _ in 0..8 {
            let Some(&idx) = self.index.get(current) else {
                break;
            };
            let spec = &self.entries[idx].spec;
            if let Some(target) = spec.link {
                current = target;
                continue;
            }
            let mut st = Style::default();
            if let Some(fg) = spec.fg {
                st = st.fg(fg.to_ratatui());
            }
            if let Some(bg) = spec.bg {
                st = st.bg(bg.to_ratatui());
            }
            if spec.bold {
                st = st.add_modifier(Modifier::BOLD);
            }
            if spec.italic {
                st = st.add_modifier(Modifier::ITALIC);
            }
            if spec.underline || spec.undercurl {
                st = st.add_modifier(Modifier::UNDERLINED);
            }
            if spec.strikethrough {
                st = st.add_modifier(Modifier::CROSSED_OUT);
            }
            return st;
        }
        Style::default().fg(self.derived.fg.to_ratatui())
    }
}
