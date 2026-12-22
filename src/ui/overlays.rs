//! Lightweight creative overlays:
//! - 4-up Variations Gallery (`v`) — each card rendered in its own live theme!
//! - Image Mood Loader (`i`)
//! - Safe Lua Export Dialog (`e`)
//! - Seed / Hex Direct Input (`g`)
//! - Keymap & Color Science Help (`?`)

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::state::{
    ExportDialogState, ImagePickerState, InputPromptState, VariationCard,
};
use crate::app::{AppState, Overlay};
use crate::theme::TokenRole;

pub fn render_overlay(frame: &mut Frame, area: Rect, app: &AppState) {
    match &app.overlay {
        Overlay::None => {}
        Overlay::Help => render_help_overlay(frame, area, app),
        Overlay::Variations(cards) => render_variations_overlay(frame, area, app, cards),
        Overlay::ImagePicker(st) => render_image_picker(frame, area, app, st),
        Overlay::Export(st) => render_export_dialog(frame, area, app, st),
        Overlay::SeedOrHex(st) => render_seed_hex_prompt(frame, area, app, st),
    }
}

fn centered_rect(width_pct: u16, height: u16, area: Rect) -> Rect {
    let w = ((area.width as u32 * width_pct as u32) / 100)
        .max(46)
        .min(area.width.saturating_sub(4) as u32) as u16;
    let h = height.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

fn render_variations_overlay(
    frame: &mut Frame,
    area: Rect,
    app: &AppState,
    cards: &[VariationCard],
) {
    let p = &app.theme.derived;
    let modal = centered_rect(82, 24, area);
    frame.render_widget(Clear, modal);

    let outer = Block::default()
        .borders(Borders::ALL)
        .title(" Variations Gallery — press 1-4 to adopt · Space to reroll · Esc to close ")
        .title_style(app.theme.style_for("FloatTitle"))
        .border_style(app.theme.style_for("FloatBorder"))
        .style(Style::default().bg(p.bg_float.to_ratatui()));
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);

    let top_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[0]);
    let bot_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    let slots = [top_cols[0], top_cols[1], bot_cols[0], bot_cols[1]];

    for (idx, card) in cards.iter().take(4).enumerate() {
        let cp = &card.theme.derived;
        let card_bg = cp.bg.to_ratatui();
        let card_block = Block::default()
            .borders(Borders::ALL)
            .title(format!(
                " [{}] {} · {} · Lc {:.0} ",
                idx + 1,
                card.name,
                card.strategy.label(),
                card.score.min_apca
            ))
            .title_style(
                Style::default()
                    .fg(cp.accent.to_ratatui())
                    .bg(card_bg)
                    .add_modifier(Modifier::BOLD),
            )
            .border_style(Style::default().fg(cp.border.to_ratatui()).bg(card_bg))
            .style(Style::default().bg(card_bg));

        let c_inner = card_block.inner(slots[idx]);
        frame.render_widget(card_block, slots[idx]);

        // Swatch strip of this variation's 8 syntax/text pigments
        let mut swatch_spans = vec![Span::styled(" ", Style::default().bg(card_bg))];
        for role in [
            TokenRole::Fg,
            TokenRole::Comment,
            TokenRole::Keyword,
            TokenRole::Function,
            TokenRole::String,
            TokenRole::Type,
            TokenRole::Constant,
            TokenRole::Accent,
            TokenRole::Special,
        ] {
            swatch_spans.push(Span::styled(
                "██",
                Style::default()
                    .fg(card.palette.rgb(role).to_ratatui())
                    .bg(card_bg),
            ));
            swatch_spans.push(Span::styled(" ", Style::default().bg(card_bg)));
        }

        // Live mini code specimen rendered strictly in this variation's own palette!
        let mini = vec![
            Line::from(swatch_spans),
            Line::from(Span::styled(
                " // perceptual harmony",
                card.theme.style_for("@comment").bg(card_bg),
            )),
            Line::from(vec![
                Span::styled(" pub fn ", card.theme.style_for("@keyword").bg(card_bg)),
                Span::styled("glaze", card.theme.style_for("@function").bg(card_bg)),
                Span::styled("(", card.theme.style_for("@punctuation.bracket").bg(card_bg)),
                Span::styled("c", card.theme.style_for("@variable.parameter").bg(card_bg)),
                Span::styled(": ", card.theme.style_for("@punctuation.delimiter").bg(card_bg)),
                Span::styled("Oklch", card.theme.style_for("@type").bg(card_bg)),
                Span::styled(") -> ", card.theme.style_for("@operator").bg(card_bg)),
                Span::styled("Rgb", card.theme.style_for("@type").bg(card_bg)),
            ]),
            Line::from(vec![
                Span::styled("   let ", card.theme.style_for("@keyword").bg(card_bg)),
                Span::styled("tag", card.theme.style_for("@variable").bg(card_bg)),
                Span::styled(" = ", card.theme.style_for("@operator").bg(card_bg)),
                Span::styled("\"tempera\"", card.theme.style_for("@string").bg(card_bg)),
                Span::styled("; ", card.theme.style_for("@punctuation.delimiter").bg(card_bg)),
                Span::styled("68.0", card.theme.style_for("@number.float").bg(card_bg)),
            ]),
            Line::from(vec![
                Span::styled("   ●err ", card.theme.style_for("DiagnosticError").bg(card_bg)),
                Span::styled("▲wrn ", card.theme.style_for("DiagnosticWarn").bg(card_bg)),
                Span::styled("◆inf ", card.theme.style_for("DiagnosticInfo").bg(card_bg)),
                Span::styled(
                    format!("#{:08x}", card.seed),
                    Style::default().fg(cp.fg_subtle.to_ratatui()).bg(card_bg),
                ),
            ]),
        ];

        frame.render_widget(
            Paragraph::new(mini).style(Style::default().bg(card_bg)),
            c_inner,
        );
    }
}

fn render_image_picker(
    frame: &mut Frame,
    area: Rect,
    app: &AppState,
    st: &ImagePickerState,
) {
    let p = &app.theme.derived;
    let modal = centered_rect(70, 18, area);
    frame.render_widget(Clear, modal);

    let float_bg = p.bg_float.to_ratatui();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Extract Mood from Image (Oklab k-means) ")
        .title_style(app.theme.style_for("FloatTitle"))
        .border_style(app.theme.style_for("FloatBorder"))
        .style(Style::default().bg(float_bg));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            " Path: ",
            Style::default()
                .fg(p.fg_muted.to_ratatui())
                .bg(float_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{}▏", st.input),
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(p.bg_highlight.to_ratatui()),
        ),
    ]));
    lines.push(Line::from(Span::styled(
        " Type a path (png/jpg/webp) or pick a discovered image below with ↑/↓ + Enter:",
        Style::default().fg(p.fg_subtle.to_ratatui()).bg(float_bg),
    )));
    lines.push(Line::from(""));

    if st.candidates.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (No images found in cwd, ~/Pictures, or ~/Downloads — type any path above)",
            Style::default().fg(p.fg_muted.to_ratatui()).bg(float_bg),
        )));
    } else {
        let max_show = inner.height.saturating_sub(6) as usize;
        let start = st.selected.saturating_sub(max_show.saturating_sub(1));
        for (idx, path) in st.candidates.iter().enumerate().skip(start).take(max_show) {
            let is_sel = idx == st.selected && st.input.is_empty();
            let style = if is_sel {
                app.theme.style_for("PmenuSel")
            } else {
                Style::default().fg(p.fg.to_ratatui()).bg(float_bg)
            };
            let prefix = if is_sel { " ▸ " } else { "   " };
            lines.push(Line::from(Span::styled(
                format!("{prefix}{}", path.display()),
                style,
            )));
        }
    }

    if let Some(ref err) = st.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" ● {err}"),
            Style::default().fg(p.error.to_ratatui()).bg(float_bg),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(float_bg))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_export_dialog(
    frame: &mut Frame,
    area: Rect,
    app: &AppState,
    st: &ExportDialogState,
) {
    let p = &app.theme.derived;
    let modal = centered_rect(68, 13, area);
    frame.render_widget(Clear, modal);

    let float_bg = p.bg_float.to_ratatui();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Export Standalone Neovim Colorscheme ")
        .title_style(app.theme.style_for("FloatTitle"))
        .border_style(app.theme.style_for("FloatBorder"))
        .style(Style::default().bg(float_bg));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                " Theme name: ",
                Style::default()
                    .fg(p.fg_muted.to_ratatui())
                    .bg(float_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}▏", st.name_input),
                Style::default()
                    .fg(p.fg.to_ratatui())
                    .bg(p.bg_highlight.to_ratatui()),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                " Destination: ",
                Style::default().fg(p.fg_muted.to_ratatui()).bg(float_bg),
            ),
            Span::styled(
                st.target_path.display().to_string(),
                Style::default().fg(p.info.to_ratatui()).bg(float_bg),
            ),
        ]),
        Line::from(""),
    ];

    if st.exists {
        if st.confirm_overwrite {
            lines.push(Line::from(Span::styled(
                " ▲ Overwrite armed — press Enter to replace existing file.",
                Style::default()
                    .fg(p.warn.to_ratatui())
                    .bg(float_bg)
                    .add_modifier(Modifier::BOLD),
            )));
        } else {
            lines.push(Line::from(Span::styled(
                " ▲ Target file already exists (safe guard active).",
                Style::default().fg(p.warn.to_ratatui()).bg(float_bg),
            )));
            lines.push(Line::from(Span::styled(
                "   Press Tab to pick a fresh unique name, or Ctrl+f to allow overwrite.",
                Style::default().fg(p.fg_muted.to_ratatui()).bg(float_bg),
            )));
        }
    } else {
        lines.push(Line::from(Span::styled(
            " ✓ Path is free — standalone Lua with zero runtime dependencies.",
            Style::default().fg(p.diff_add.to_ratatui()).bg(float_bg),
        )));
        lines.push(Line::from(Span::styled(
            "   Press Enter to write · Esc to cancel",
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(float_bg),
        )));
    }

    if let Some(ref err) = st.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!(" ● {err}"),
            Style::default().fg(p.error.to_ratatui()).bg(float_bg),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(float_bg))
            .wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_seed_hex_prompt(
    frame: &mut Frame,
    area: Rect,
    app: &AppState,
    st: &InputPromptState,
) {
    let p = &app.theme.derived;
    let modal = centered_rect(60, 9, area);
    frame.render_widget(Clear, modal);

    let float_bg = p.bg_float.to_ratatui();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(
            " Jump Seed or Set '{}' Hex ",
            app.selected_role.label()
        ))
        .title_style(app.theme.style_for("FloatTitle"))
        .border_style(app.theme.style_for("FloatBorder"))
        .style(Style::default().bg(float_bg));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let mut lines = vec![
        Line::from(vec![
            Span::styled(" Input: ", Style::default().fg(p.fg_muted.to_ratatui()).bg(float_bg)),
            Span::styled(
                format!("{}▏", st.input),
                Style::default()
                    .fg(p.fg.to_ratatui())
                    .bg(p.bg_highlight.to_ratatui()),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            " • Type #rrggbb (6 hex digits) to set the selected pigment directly.",
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(float_bg),
        )),
        Line::from(Span::styled(
            " • Or type a seed (e.g. 4f9a2c01 or 42) to jump reproducibly.",
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(float_bg),
        )),
    ];

    if let Some(ref err) = st.error {
        lines.push(Line::from(Span::styled(
            format!(" ● {err}"),
            Style::default().fg(p.error.to_ratatui()).bg(float_bg),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(float_bg)),
        inner,
    );
}

fn render_help_overlay(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let modal = centered_rect(72, 22, area);
    frame.render_widget(Clear, modal);

    let float_bg = p.bg_float.to_ratatui();
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" tempera — Studio Keymap & Color Science (press ? or Esc to close) ")
        .title_style(app.theme.style_for("FloatTitle"))
        .border_style(app.theme.style_for("FloatBorder"))
        .style(Style::default().bg(float_bg));
    let inner = block.inner(modal);
    frame.render_widget(block, modal);

    let key = |k: &'static str, d: &'static str| -> Line<'static> {
        Line::from(vec![
            Span::styled(
                format!("  {k:<14}"),
                Style::default()
                    .fg(p.accent.to_ratatui())
                    .bg(float_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(d, Style::default().fg(p.fg.to_ratatui()).bg(float_bg)),
        ])
    };
    let head = |t: &'static str| -> Line<'static> {
        Line::from(Span::styled(
            format!("  {t}"),
            Style::default()
                .fg(p.fg_muted.to_ratatui())
                .bg(float_bg)
                .add_modifier(Modifier::BOLD),
        ))
    };

    let lines = vec![
        head("DISCOVER & EXPLORE"),
        key("Space", "Roll a new contrast-scored theme (preserves locked pigments)"),
        key("v", "Open 4-up Variations Gallery to compare mutations side-by-side"),
        key("m / M", "Cycle harmony strategy (analogous, split-comp, triadic, warm-cool, mono, tetradic)"),
        key("t", "Flip Dark / Light polarity while preserving palette soul"),
        key("i / X", "Extract mood from an image (Oklab k-means) / clear image mode"),
        Line::from(""),
        head("DIRECT OKLCH PIGMENT EDITING"),
        key("j / k", "Select pigment swatch on the bench"),
        key("l / L", "Lock or unlock selected pigment / unlock all pigments"),
        key("↑ / ↓", "Adjust perceptual Lightness (L) of selected pigment"),
        key("[ / ]", "Adjust perceptual Chroma (C) inside sRGB gamut"),
        key("← / →", "Rotate perceptual Hue (H) (Shift for coarse 15° steps)"),
        key("a / g", "Auto-snap pigment to target APCA Lc / input exact #hex or seed"),
        Line::from(""),
        head("STUDIO DIALS, PREVIEW & EXPORT"),
        key("( ) / { } / w W", "Tune global Chroma / Contrast / neutral Warmth"),
        key("Tab / 1-4 / p", "Switch code preview buffers / toggle LSP float & Pmenu preview"),
        key("u / Ctrl+r", "Undo / Redo full studio history"),
        key("e / n / q", "Export standalone Neovim Lua / toggle live Neovim RPC sync / quit"),
    ];

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(float_bg)),
        inner,
    );
}
