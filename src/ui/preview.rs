//! Convincing Neovim editor viewport rendered purely from `ResolvedTheme` highlight groups.
//!
//! Includes sign column (Git signs + diagnostic markers), line numbers (`LineNr` / `CursorLineNr`),
//! `CursorLine`, `Visual` selection, `Search` / `CurSearch` hits, inline LSP virtual text,
//! realistic multi-language code buffers, diff view, floating LSP hover/Pmenu overlay, and statusline.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

use crate::app::{AppState, PreviewTab};
use crate::theme::ResolvedTheme;

#[derive(Clone, Copy)]
enum GutterSign {
    None,
    GitAdd,
    GitChange,
    GitDelete,
    DiagError,
    DiagWarn,
    DiagInfo,
}

#[derive(Clone, Copy)]
enum LineBg {
    Normal,
    CursorLine,
    DiffAdd,
    DiffDelete,
    DiffChange,
}

struct PreviewLine {
    sign: GutterSign,
    line_bg: LineBg,
    tokens: Vec<(&'static str, &'static str)>,
}

impl PreviewLine {
    fn code(tokens: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            sign: GutterSign::None,
            line_bg: LineBg::Normal,
            tokens,
        }
    }

    fn with_sign(mut self, sign: GutterSign) -> Self {
        self.sign = sign;
        self
    }

    fn with_bg(mut self, line_bg: LineBg) -> Self {
        self.line_bg = line_bg;
        self
    }
}

pub fn render_editor_canvas(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bg_style = Style::default().bg(p.bg.to_ratatui()).fg(p.fg.to_ratatui());
    frame.render_widget(Block::default().style(bg_style), area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Buffer tab strip
            Constraint::Min(6),    // Code viewport
            Constraint::Length(1), // Neovim statusline
        ])
        .split(area);

    render_tab_bar(frame, chunks[0], app);

    if app.preview_tab == PreviewTab::DiffAndUi {
        render_diff_and_matrix(frame, chunks[1], app);
    } else {
        let lines = match app.preview_tab {
            PreviewTab::Rust => rust_buffer(),
            PreviewTab::Lua => lua_buffer(),
            PreviewTab::TypeScript => tsx_buffer(),
            PreviewTab::DiffAndUi => unreachable!(),
        };
        render_code_buffer(frame, chunks[1], &app.theme, &lines);
    }

    if app.show_float_preview && chunks[1].width >= 44 && chunks[1].height >= 12 {
        render_floating_lsp_preview(frame, chunks[1], &app.theme);
    }

    render_statusline(frame, chunks[2], app);
}

fn render_tab_bar(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let tab_fill = app.theme.style_for("TabLineFill");
    frame.render_widget(Block::default().style(tab_fill), area);

    let mut spans: Vec<Span> = Vec::new();
    for tab in PreviewTab::ALL {
        let active = tab == app.preview_tab;
        if active {
            spans.push(Span::styled(
                "▎",
                Style::default()
                    .fg(p.accent.to_ratatui())
                    .bg(p.bg.to_ratatui()),
            ));
            spans.push(Span::styled(
                format!(" {} ", tab.title()),
                app.theme.style_for("TabLineSel"),
            ));
        } else {
            spans.push(Span::styled(
                format!("  {} ", tab.title()),
                app.theme.style_for("TabLine"),
            ));
        }
    }

    // Subtle right hint for floating popup toggle
    let float_badge = if app.show_float_preview {
        "  [p] float:on"
    } else {
        "  [p] float"
    };
    spans.push(Span::styled(
        float_badge,
        Style::default()
            .fg(if app.show_float_preview {
                p.accent.to_ratatui()
            } else {
                p.fg_subtle.to_ratatui()
            })
            .bg(p.bg_dim.to_ratatui()),
    ));

    frame.render_widget(Paragraph::new(Line::from(spans)).style(tab_fill), area);
}

fn render_code_buffer(frame: &mut Frame, area: Rect, theme: &ResolvedTheme, buf: &[PreviewLine]) {
    let p = &theme.derived;
    let visible_rows = area.height as usize;
    let mut rendered: Vec<Line> = Vec::with_capacity(visible_rows);

    for idx in 0..visible_rows {
        if let Some(pl) = buf.get(idx) {
            let base_bg = match pl.line_bg {
                LineBg::Normal => p.bg,
                LineBg::CursorLine => p.bg_highlight,
                LineBg::DiffAdd => p.diff_add_bg,
                LineBg::DiffDelete => p.diff_delete_bg,
                LineBg::DiffChange => p.diff_change_bg,
            };
            let base_bg_rt = base_bg.to_ratatui();

            let mut spans: Vec<Span> = Vec::with_capacity(pl.tokens.len() + 4);

            // Sign column (2 chars)
            let (sign_txt, sign_style) = match pl.sign {
                GutterSign::None => ("  ", Style::default().bg(p.bg.to_ratatui())),
                GutterSign::GitAdd => (
                    "▎ ",
                    theme.style_for("GitSignsAdd").bg(p.bg.to_ratatui()),
                ),
                GutterSign::GitChange => (
                    "▎ ",
                    theme.style_for("GitSignsChange").bg(p.bg.to_ratatui()),
                ),
                GutterSign::GitDelete => (
                    "▁ ",
                    theme.style_for("GitSignsDelete").bg(p.bg.to_ratatui()),
                ),
                GutterSign::DiagError => (
                    "● ",
                    theme.style_for("DiagnosticSignError").bg(p.bg.to_ratatui()),
                ),
                GutterSign::DiagWarn => (
                    "▲ ",
                    theme.style_for("DiagnosticSignWarn").bg(p.bg.to_ratatui()),
                ),
                GutterSign::DiagInfo => (
                    "◆ ",
                    theme.style_for("DiagnosticSignInfo").bg(p.bg.to_ratatui()),
                ),
            };
            spans.push(Span::styled(sign_txt, sign_style));

            // Line number column
            let is_cursor = matches!(pl.line_bg, LineBg::CursorLine);
            let nr_style = if is_cursor {
                theme.style_for("CursorLineNr").bg(base_bg_rt)
            } else {
                theme.style_for("LineNr").bg(p.bg.to_ratatui())
            };
            spans.push(Span::styled(format!("{:>2} ", idx + 1), nr_style));
            spans.push(Span::styled(" ", Style::default().bg(base_bg_rt)));

            // Semantic tokens
            let mut col_used: usize = 6;
            for &(text, group) in &pl.tokens {
                let mut st = theme.style_for(group);
                if st.bg.is_none() {
                    st = st.bg(base_bg_rt);
                }
                col_used += text.chars().count();
                spans.push(Span::styled(text, st));
            }

            // Fill remaining width so CursorLine / DiffAdd background extends edge-to-edge
            let width = area.width as usize;
            if col_used < width {
                spans.push(Span::styled(
                    " ".repeat(width - col_used),
                    Style::default().bg(base_bg_rt),
                ));
            }

            rendered.push(Line::from(spans));
        } else {
            rendered.push(Line::from(vec![
                Span::styled("   ~", theme.style_for("EndOfBuffer")),
            ]));
        }
    }

    frame.render_widget(
        Paragraph::new(rendered).style(Style::default().bg(p.bg.to_ratatui())),
        area,
    );
}

fn render_diff_and_matrix(frame: &mut Frame, area: Rect, app: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(11), Constraint::Length(8)])
        .split(area);

    render_code_buffer(frame, chunks[0], &app.theme, &diff_buffer());

    // Bottom surface + ANSI + diagnostic specimen sheet
    let p = &app.theme.derived;
    let sep_line = "─".repeat(chunks[1].width as usize);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        sep_line,
        Style::default().fg(p.border.to_ratatui()),
    )));

    // Surfaces row
    lines.push(Line::from(vec![
        Span::styled("  surfaces  ", Style::default().fg(p.fg_muted.to_ratatui())),
        Span::styled(
            " bg_dim ",
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(p.bg_dim.to_ratatui()),
        ),
        Span::raw(" "),
        Span::styled(
            " bg_float ",
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(p.bg_float.to_ratatui()),
        ),
        Span::raw(" "),
        Span::styled(
            " cursorline ",
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(p.bg_highlight.to_ratatui()),
        ),
        Span::raw(" "),
        Span::styled(
            " visual ",
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(p.bg_selection.to_ratatui()),
        ),
        Span::raw(" "),
        Span::styled(
            " search ",
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(p.bg_search.to_ratatui()),
        ),
        Span::raw(" "),
        Span::styled(
            " cur ",
            Style::default()
                .fg(p.on_accent.to_ratatui())
                .bg(p.accent.to_ratatui())
                .add_modifier(Modifier::BOLD),
        ),
    ]));

    // Diagnostics row
    lines.push(Line::from(vec![
        Span::styled("  diagnose  ", Style::default().fg(p.fg_muted.to_ratatui())),
        Span::styled(
            " ● error ",
            app.theme.style_for("DiagnosticVirtualTextError"),
        ),
        Span::raw(" "),
        Span::styled(
            " ▲ warning ",
            app.theme.style_for("DiagnosticVirtualTextWarn"),
        ),
        Span::raw(" "),
        Span::styled(
            " ◆ info ",
            app.theme.style_for("DiagnosticVirtualTextInfo"),
        ),
        Span::raw(" "),
        Span::styled(
            " · hint ",
            app.theme.style_for("DiagnosticVirtualTextHint"),
        ),
    ]));

    // Terminal ANSI 0..7 & 8..15
    let mut ansi_normal = vec![Span::styled(
        "  ansi 0-7  ",
        Style::default().fg(p.fg_muted.to_ratatui()),
    )];
    for c in &p.terminal[0..8] {
        ansi_normal.push(Span::styled("███", Style::default().fg(c.to_ratatui())));
        ansi_normal.push(Span::raw(" "));
    }
    lines.push(Line::from(ansi_normal));

    let mut ansi_bright = vec![Span::styled(
        "  ansi 8+   ",
        Style::default().fg(p.fg_muted.to_ratatui()),
    )];
    for c in &p.terminal[8..16] {
        ansi_bright.push(Span::styled("███", Style::default().fg(c.to_ratatui())));
        ansi_bright.push(Span::raw(" "));
    }
    lines.push(Line::from(ansi_bright));

    // Image mood swatches if active
    if let Some(ref mood) = app.image_mood {
        let mut img_row = vec![Span::styled(
            "  img mood  ",
            Style::default().fg(p.fg_muted.to_ratatui()),
        )];
        for c in mood.source_swatches.iter().take(12) {
            img_row.push(Span::styled("██", Style::default().fg(c.to_ratatui())));
            img_row.push(Span::raw(" "));
        }
        lines.push(Line::from(img_row));
    } else {
        lines.push(Line::from(vec![
            Span::styled("  typography ", Style::default().fg(p.fg_muted.to_ratatui())),
            Span::styled("bold ", Style::default().fg(p.fg.to_ratatui()).add_modifier(Modifier::BOLD)),
            Span::styled("italic ", Style::default().fg(p.comment.to_ratatui()).add_modifier(Modifier::ITALIC)),
            Span::styled("underlined ", app.theme.style_for("Underlined")),
            Span::styled("deprecated", app.theme.style_for("@lsp.mod.deprecated")),
        ]));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(p.bg.to_ratatui())),
        chunks[1],
    );
}

fn render_floating_lsp_preview(frame: &mut Frame, canvas: Rect, theme: &ResolvedTheme) {
    let p = &theme.derived;
    let w = 42u16.min(canvas.width.saturating_sub(4));
    let h = 10u16.min(canvas.height.saturating_sub(2));
    let x = canvas.x + canvas.width.saturating_sub(w + 2);
    let y = canvas.y + canvas.height.saturating_sub(h + 1);
    let rect = Rect::new(x, y, w, h);

    frame.render_widget(Clear, rect);

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" LSP Hover & Pmenu ")
        .title_style(theme.style_for("FloatTitle"))
        .border_style(theme.style_for("FloatBorder"))
        .style(theme.style_for("NormalFloat"));

    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let float_bg = p.bg_float.to_ratatui();
    let lines = vec![
        Line::from(vec![
            Span::styled("fn ", theme.style_for("@keyword").bg(float_bg)),
            Span::styled("solve_apca", theme.style_for("@function").bg(float_bg)),
            Span::styled("(", theme.style_for("@punctuation.bracket").bg(float_bg)),
            Span::styled("target", theme.style_for("@variable.parameter").bg(float_bg)),
            Span::styled(": ", theme.style_for("@punctuation.delimiter").bg(float_bg)),
            Span::styled("f64", theme.style_for("@type.builtin").bg(float_bg)),
            Span::styled(") -> ", theme.style_for("@operator").bg(float_bg)),
            Span::styled("Oklch", theme.style_for("@type").bg(float_bg)),
        ]),
        Line::from(Span::styled(
            "Binary-searches L to guarantee |Lc|.",
            theme.style_for("@comment").bg(float_bg),
        )),
        Line::from(Span::styled(
            "────────────────────────────────────────",
            Style::default().fg(p.border.to_ratatui()).bg(float_bg),
        )),
        Line::from(vec![
            Span::styled("  solve_apca       ", theme.style_for("PmenuSel")),
            Span::styled("Method  ", theme.style_for("PmenuKind").bg(p.bg_selection.to_ratatui())),
            Span::styled("oklch", theme.style_for("PmenuExtra").bg(p.bg_selection.to_ratatui())),
        ]),
        Line::from(vec![
            Span::styled("  mix_oklab        ", theme.style_for("Pmenu")),
            Span::styled("Method  ", theme.style_for("PmenuKind").bg(float_bg)),
            Span::styled("oklch", theme.style_for("PmenuExtra").bg(float_bg)),
        ]),
        Line::from(vec![
            Span::styled("  clamp_gamut      ", theme.style_for("Pmenu")),
            Span::styled("Method  ", theme.style_for("PmenuKind").bg(float_bg)),
            Span::styled("oklch", theme.style_for("PmenuExtra").bg(float_bg)),
        ]),
    ];

    frame.render_widget(
        Paragraph::new(lines).style(theme.style_for("NormalFloat")),
        inner,
    );
}

fn render_statusline(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let sl = app.theme.style_for("StatusLine");
    let mode_style = Style::default()
        .fg(p.on_accent.to_ratatui())
        .bg(p.accent.to_ratatui())
        .add_modifier(Modifier::BOLD);

    let left = Line::from(vec![
        Span::styled(" NORMAL ", mode_style),
        Span::styled(
            format!("  {} ", app.preview_tab.filename()),
            sl.add_modifier(Modifier::BOLD),
        ),
        Span::styled("  main ", Style::default().fg(p.fg_muted.to_ratatui()).bg(p.bg_dim.to_ratatui())),
        Span::styled("●1 ", app.theme.style_for("DiagnosticError").bg(p.bg_dim.to_ratatui())),
        Span::styled("▲1 ", app.theme.style_for("DiagnosticWarn").bg(p.bg_dim.to_ratatui())),
        Span::styled("◆1", app.theme.style_for("DiagnosticInfo").bg(p.bg_dim.to_ratatui())),
        Span::styled(
            format!("   {}   utf-8", app.preview_tab.filetype()),
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(p.bg_dim.to_ratatui()),
        ),
    ]);

    frame.render_widget(Paragraph::new(left).style(sl), area);
}

fn rust_buffer() -> Vec<PreviewLine> {
    vec![
        PreviewLine::code(vec![
            ("/// Synthesize a perceptual pigment harmonized in OKLCH.", "@comment.documentation"),
        ]),
        PreviewLine::code(vec![
            ("#[derive(", "@attribute"),
            ("Debug", "@type"),
            (", ", "@punctuation.delimiter"),
            ("Clone", "@type"),
            (", ", "@punctuation.delimiter"),
            ("Copy", "@type"),
            (")]", "@attribute"),
        ]),
        PreviewLine::code(vec![
            ("pub ", "@keyword"),
            ("struct ", "@keyword"),
            ("Pigment", "@type.definition"),
            (" {", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("    pub ", "@keyword"),
            ("lightness", "@variable.member"),
            (": ", "@punctuation.delimiter"),
            ("f64", "@type.builtin"),
            (",", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![
            ("    pub ", "@keyword"),
            ("chroma", "@variable.member"),
            (": ", "@punctuation.delimiter"),
            ("f64", "@type.builtin"),
            (",", "@punctuation.delimiter"),
            ("    // perceptually uniform", "@comment"),
        ])
        .with_sign(GutterSign::GitAdd),
        PreviewLine::code(vec![
            ("    pub ", "@keyword"),
            ("hue_deg", "@variable.member"),
            (": ", "@punctuation.delimiter"),
            ("f64", "@type.builtin"),
            (",", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![("}", "@punctuation.bracket")]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("impl ", "@keyword"),
            ("Pigment", "@type"),
            (" {", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("    pub ", "@keyword"),
            ("const ", "@keyword"),
            ("MIN_LC", "@constant"),
            (": ", "@punctuation.delimiter"),
            ("f64", "@type.builtin"),
            (" = ", "@operator"),
            ("64.0", "@number.float"),
            (";", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("    pub ", "@keyword"),
            ("fn ", "@keyword.function"),
            ("glaze", "@function"),
            ("(", "@punctuation.bracket"),
            ("&self", "@variable.builtin"),
            (", ", "@punctuation.delimiter"),
            ("canvas", "@variable.parameter"),
            (": ", "@punctuation.delimiter"),
            ("Rgb", "@type"),
            (", ", "@punctuation.delimiter"),
            ("vivid", "@variable.parameter"),
            (": ", "@punctuation.delimiter"),
            ("bool", "@type.builtin"),
            (") -> ", "@operator"),
            ("Result", "@type"),
            ("<", "@punctuation.bracket"),
            ("Rgb", "@type"),
            ("> {", "@punctuation.bracket"),
        ])
        .with_sign(GutterSign::GitChange)
        .with_bg(LineBg::CursorLine),
        PreviewLine::code(vec![
            ("        let ", "@keyword"),
            ("target", "@variable"),
            (" = ", "@operator"),
            ("if ", "@keyword.conditional"),
            ("vivid", "@variable"),
            (" { ", "@punctuation.bracket"),
            ("Self", "@type"),
            ("::", "@punctuation.delimiter"),
            ("MIN_LC", "@constant"),
            (" + ", "@operator"),
            ("8.0", "@number.float"),
            (" } ", "@punctuation.bracket"),
            ("else", "@keyword.conditional"),
            (" { ", "@punctuation.bracket"),
            ("Self", "@type"),
            ("::", "@punctuation.delimiter"),
            ("MIN_LC", "@constant"),
            (" };", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("        let ", "@keyword"),
            ("label", "@variable"),
            (" = ", "@operator"),
            ("\"tempera::", "@string"),
            ("\\x1b", "@string.escape"),
            ("oklch\"", "@string"),
            (";", "@punctuation.delimiter"),
            ("  ▲ unused variable `label`", "DiagnosticVirtualTextWarn"),
        ])
        .with_sign(GutterSign::DiagWarn),
        PreviewLine::code(vec![
            ("        let ", "@keyword"),
            ("mapped", "@variable"),
            (" = ", "@operator"),
            ("self", "@variable.builtin"),
            (".", "@punctuation.delimiter"),
            ("solve_apca", "@function.method.call"),
            ("(", "@punctuation.bracket"),
            ("canvas", "Visual"),
            (", ", "Visual"),
            ("target", "Visual"),
            (")", "@punctuation.bracket"),
            ("?;", "@operator"),
        ])
        .with_sign(GutterSign::GitAdd),
        PreviewLine::code(vec![
            ("        match ", "@keyword.conditional"),
            ("mapped", "@variable"),
            (".", "@punctuation.delimiter"),
            ("is_in_gamut", "@function.method.call"),
            ("() {", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("            true", "@boolean"),
            (" => ", "@operator"),
            ("Ok", "@constructor"),
            ("(", "@punctuation.bracket"),
            ("mapped", "CurSearch"),
            (".", "@punctuation.delimiter"),
            ("to_rgb", "@function.method.call"),
            ("()),", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("            false", "@boolean"),
            (" => ", "@operator"),
            ("bail!", "@function.macro"),
            ("(", "@punctuation.bracket"),
            ("\"out of sRGB gamut: {}\"", "@string"),
            (", ", "@punctuation.delimiter"),
            ("mapped", "Search"),
            ("),", "@punctuation.bracket"),
            ("  ● gamut fallback", "DiagnosticVirtualTextError"),
        ])
        .with_sign(GutterSign::DiagError),
        PreviewLine::code(vec![("        }", "@punctuation.bracket")]),
        PreviewLine::code(vec![("    }", "@punctuation.bracket")]),
        PreviewLine::code(vec![("}", "@punctuation.bracket")]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("// ", "@comment"),
            ("TODO", "@comment.todo"),
            (" verify dark & light polarity balance", "@comment"),
        ])
        .with_sign(GutterSign::DiagInfo),
    ]
}

fn lua_buffer() -> Vec<PreviewLine> {
    vec![
        PreviewLine::code(vec![
            ("-- Standalone Neovim colorscheme module", "@comment"),
        ]),
        PreviewLine::code(vec![
            ("local ", "@keyword"),
            ("M", "@variable"),
            (" = ", "@operator"),
            ("{}", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("local ", "@keyword"),
            ("defaults", "@variable"),
            (" = {", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("  contrast", "@property"),
            (" = ", "@operator"),
            ("0.55", "@number.float"),
            (",", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![
            ("  transparent", "@property"),
            (" = ", "@operator"),
            ("false", "@boolean"),
            (",", "@punctuation.delimiter"),
        ])
        .with_sign(GutterSign::GitAdd),
        PreviewLine::code(vec![
            ("  italic_comments", "@property"),
            (" = ", "@operator"),
            ("true", "@boolean"),
            (",", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![("}", "@punctuation.bracket")]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("function ", "@keyword.function"),
            ("M", "@module"),
            (".", "@punctuation.delimiter"),
            ("apply", "@function"),
            ("(", "@punctuation.bracket"),
            ("palette", "@variable.parameter"),
            (", ", "@punctuation.delimiter"),
            ("opts", "@variable.parameter"),
            (")", "@punctuation.bracket"),
        ])
        .with_bg(LineBg::CursorLine)
        .with_sign(GutterSign::GitChange),
        PreviewLine::code(vec![
            ("  local ", "@keyword"),
            ("cfg", "@variable"),
            (" = ", "@operator"),
            ("vim", "@variable.builtin"),
            (".", "@punctuation.delimiter"),
            ("tbl_deep_extend", "@function.call"),
            ("(", "@punctuation.bracket"),
            ("\"force\"", "@string"),
            (", ", "@punctuation.delimiter"),
            ("defaults", "Visual"),
            (", ", "Visual"),
            ("opts", "Visual"),
            (" or ", "@keyword.operator"),
            ("{})", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("  for ", "@keyword.repeat"),
            ("group", "@variable"),
            (", ", "@punctuation.delimiter"),
            ("spec", "@variable"),
            (" in ", "@keyword.repeat"),
            ("pairs", "@function.builtin"),
            ("(", "@punctuation.bracket"),
            ("palette", "CurSearch"),
            (".", "@punctuation.delimiter"),
            ("groups", "@property"),
            (") ", "@punctuation.bracket"),
            ("do", "@keyword.repeat"),
        ]),
        PreviewLine::code(vec![
            ("    vim", "@variable.builtin"),
            (".", "@punctuation.delimiter"),
            ("api", "@property"),
            (".", "@punctuation.delimiter"),
            ("nvim_set_hl", "@function.call"),
            ("(", "@punctuation.bracket"),
            ("0", "@number"),
            (", ", "@punctuation.delimiter"),
            ("group", "@variable"),
            (", ", "@punctuation.delimiter"),
            ("spec", "@variable"),
            (")", "@punctuation.bracket"),
            ("  ◆ 142 groups applied", "DiagnosticVirtualTextInfo"),
        ])
        .with_sign(GutterSign::DiagInfo),
        PreviewLine::code(vec![("  end", "@keyword.repeat")]),
        PreviewLine::code(vec![
            ("  return ", "@keyword.return"),
            ("cfg", "@variable"),
        ]),
        PreviewLine::code(vec![("end", "@keyword.function")]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("return ", "@keyword.return"),
            ("M", "@variable"),
        ]),
    ]
}

fn tsx_buffer() -> Vec<PreviewLine> {
    vec![
        PreviewLine::code(vec![
            ("import ", "@keyword.import"),
            ("{ ", "@punctuation.bracket"),
            ("useMemo", "@function"),
            (" } ", "@punctuation.bracket"),
            ("from ", "@keyword.import"),
            ("\"react\"", "@string"),
            (";", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("interface ", "@keyword"),
            ("SwatchProps", "@type.definition"),
            (" {", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("  role", "@property"),
            (": ", "@punctuation.delimiter"),
            ("string", "@type.builtin"),
            (";", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![
            ("  hex", "@property"),
            (": ", "@punctuation.delimiter"),
            ("`#${string}`", "@string"),
            (";", "@punctuation.delimiter"),
        ])
        .with_sign(GutterSign::GitAdd),
        PreviewLine::code(vec![
            ("  contrastLc", "@property"),
            (": ", "@punctuation.delimiter"),
            ("number", "@type.builtin"),
            (";", "@punctuation.delimiter"),
        ]),
        PreviewLine::code(vec![("}", "@punctuation.bracket")]),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("export ", "@keyword"),
            ("function ", "@keyword.function"),
            ("PigmentChip", "@function"),
            ("({ ", "@punctuation.bracket"),
            ("role", "@variable.parameter"),
            (", ", "@punctuation.delimiter"),
            ("hex", "@variable.parameter"),
            (", ", "@punctuation.delimiter"),
            ("contrastLc", "@variable.parameter"),
            (" }: ", "@punctuation.delimiter"),
            ("SwatchProps", "@type"),
            (") {", "@punctuation.bracket"),
        ])
        .with_bg(LineBg::CursorLine),
        PreviewLine::code(vec![
            ("  const ", "@keyword"),
            ("passing", "@variable"),
            (" = ", "@operator"),
            ("useMemo", "@function.call"),
            ("(() => ", "@operator"),
            ("Math", "@type"),
            (".", "@punctuation.delimiter"),
            ("abs", "@function.method.call"),
            ("(", "@punctuation.bracket"),
            ("contrastLc", "CurSearch"),
            (") >= ", "@operator"),
            ("60", "@number"),
            (", [", "@punctuation.bracket"),
            ("contrastLc", "Search"),
            ("]);", "@punctuation.bracket"),
        ])
        .with_sign(GutterSign::GitChange),
        PreviewLine::code(vec![]),
        PreviewLine::code(vec![
            ("  return ", "@keyword.return"),
            ("(", "@punctuation.bracket"),
        ]),
        PreviewLine::code(vec![
            ("    <", "@tag.delimiter"),
            ("article", "@tag"),
            (" data-passing", "@tag.attribute"),
            ("=", "@operator"),
            ("{", "@punctuation.special"),
            ("passing", "@variable"),
            ("}", "@punctuation.special"),
            (">", "@tag.delimiter"),
        ]),
        PreviewLine::code(vec![
            ("      <", "@tag.delimiter"),
            ("span", "@tag"),
            (" className", "@tag.attribute"),
            ("=", "@operator"),
            ("\"swatch-label\"", "@string"),
            (">", "@tag.delimiter"),
            ("{", "@punctuation.special"),
            ("role", "Visual"),
            ("}", "@punctuation.special"),
            ("</", "@tag.delimiter"),
            ("span", "@tag"),
            (">", "@tag.delimiter"),
        ]),
        PreviewLine::code(vec![
            ("      <", "@tag.delimiter"),
            ("code", "@tag"),
            (">", "@tag.delimiter"),
            ("{", "@punctuation.special"),
            ("hex", "@variable"),
            ("}", "@punctuation.special"),
            ("</", "@tag.delimiter"),
            ("code", "@tag"),
            (">", "@tag.delimiter"),
            ("  ▲ verify light polarity", "DiagnosticVirtualTextWarn"),
        ])
        .with_sign(GutterSign::DiagWarn),
        PreviewLine::code(vec![
            ("    </", "@tag.delimiter"),
            ("article", "@tag"),
            (">", "@tag.delimiter"),
        ]),
        PreviewLine::code(vec![("  );", "@punctuation.bracket")]),
        PreviewLine::code(vec![("}", "@punctuation.bracket")]),
    ]
}

fn diff_buffer() -> Vec<PreviewLine> {
    vec![
        PreviewLine::code(vec![
            ("diff --git a/src/harmony.rs b/src/harmony.rs", "@comment"),
        ]),
        PreviewLine::code(vec![
            ("@@ -42,7 +42,9 @@ fn score_candidate(pal: &Palette) -> f64", "@markup.heading"),
        ]),
        PreviewLine::code(vec![
            ("  let bg = pal.rgb(TokenRole::Bg);", "@variable"),
        ]),
        PreviewLine::code(vec![
            ("- let contrast = naive_rgb_distance(fg, bg);", "Removed"),
        ])
        .with_sign(GutterSign::GitDelete)
        .with_bg(LineBg::DiffDelete),
        PreviewLine::code(vec![
            ("+ let contrast = ", "Added"),
            ("apca_lc", "@function.call"),
            ("(fg, bg).", "@punctuation.bracket"),
            ("abs", "@function.method.call"),
            ("();", "@punctuation.bracket"),
        ])
        .with_sign(GutterSign::GitAdd)
        .with_bg(LineBg::DiffAdd),
        PreviewLine::code(vec![
            ("+ let chroma_ok = ", "Added"),
            ("gamut_safe_chroma", "@function.call"),
            ("(l, h);", "@punctuation.bracket"),
        ])
        .with_sign(GutterSign::GitAdd)
        .with_bg(LineBg::DiffAdd),
        PreviewLine::code(vec![
            ("~ score += ", "Changed"),
            ("distinctness_bonus", "DiffText"),
            ("(pal) * 180.0;", "@number.float"),
        ])
        .with_sign(GutterSign::GitChange)
        .with_bg(LineBg::DiffChange),
        PreviewLine::code(vec![
            ("  return score;", "@keyword.return"),
        ]),
    ]
}
