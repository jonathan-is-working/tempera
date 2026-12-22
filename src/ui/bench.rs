//! Left studio column: The Pigment Bench.
//! Displays the 10 living semantic pigments, a live OKLCH spectrum inspector
//! (truecolor Lightness, Chroma, and Hue ribbons), and global tone controls.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use crate::app::AppState;
use crate::color::{apca_lc, wcag_contrast, Oklch};
use crate::theme::TokenRole;

pub fn render_pigment_bench(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bench_bg = p.bg_dim;
    let base_style = Style::default()
        .bg(bench_bg.to_ratatui())
        .fg(p.fg.to_ratatui());
    frame.render_widget(Block::default().style(base_style), area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(12), // Section header + 10 pigment rows + breathing space
            Constraint::Length(9),  // Live OKLCH spectrum inspector for selected pigment
            Constraint::Min(5),     // Global studio dials + derived diagnostics strip
        ])
        .split(area);

    render_swatch_list(frame, chunks[0], app);
    render_oklch_inspector(frame, chunks[1], app);
    render_studio_dials(frame, chunks[2], app);
}

fn render_swatch_list(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bg_dim = p.bg_dim.to_ratatui();
    let canvas_rgb = app.palette.rgb(TokenRole::Bg);

    let mut lines: Vec<Line> = Vec::with_capacity(12);

    // Subtle bench header
    let lock_note = if app.locks.any_locked() {
        format!("  {} locked", app.locks.count())
    } else {
        "  l lock · j/k move".to_string()
    };
    lines.push(Line::from(vec![
        Span::styled(
            "  PIGMENTS",
            Style::default()
                .fg(p.fg_muted.to_ratatui())
                .bg(bg_dim)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            lock_note,
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim),
        ),
    ]));

    for role in TokenRole::ALL {
        let rgb = app.palette.rgb(role);
        let selected = role == app.selected_role;
        let locked = app.locks.is_locked(role);
        let row_bg = if selected {
            p.bg_highlight.to_ratatui()
        } else {
            bg_dim
        };

        let marker = if selected {
            Span::styled(
                "▎",
                Style::default().fg(p.accent.to_ratatui()).bg(row_bg),
            )
        } else {
            Span::styled(" ", Style::default().bg(row_bg))
        };

        let lock_span = if locked {
            Span::styled(
                "● ",
                Style::default().fg(p.accent.to_ratatui()).bg(row_bg),
            )
        } else {
            Span::styled(
                "· ",
                Style::default().fg(p.fg_subtle.to_ratatui()).bg(row_bg),
            )
        };

        // Generous truecolor pigment chip
        let swatch = Span::styled("████", Style::default().fg(rgb.to_ratatui()).bg(row_bg));

        let label_style = if selected {
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(row_bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg.to_ratatui()).bg(row_bg)
        };

        let hex_style = Style::default().fg(p.fg_muted.to_ratatui()).bg(row_bg);

        // APCA contrast readout against canvas
        let lc_span = if role == TokenRole::Bg {
            Span::styled(
                format!("{:>6}", p.polarity.label()),
                Style::default().fg(p.fg_subtle.to_ratatui()).bg(row_bg),
            )
        } else {
            let lc = apca_lc(rgb, canvas_rgb).abs();
            let lc_color = if role == TokenRole::Comment {
                if lc >= 34.0 { p.diff_add } else { p.warn }
            } else if lc >= 58.0 {
                p.diff_add
            } else if lc >= 45.0 {
                p.warn
            } else {
                p.error
            };
            Span::styled(
                format!(" Lc{:>2.0}", lc),
                Style::default().fg(lc_color.to_ratatui()).bg(row_bg),
            )
        };

        let mut spans = vec![
            marker,
            Span::styled(" ", Style::default().bg(row_bg)),
            swatch,
            Span::styled(" ", Style::default().bg(row_bg)),
            lock_span,
            Span::styled(format!("{:<9}", role.label()), label_style),
            Span::styled(rgb.to_hex(), hex_style),
            lc_span,
        ];

        // Pad to full column width so selected row highlight spans cleanly edge-to-edge
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        let w = area.width as usize;
        if used < w {
            spans.push(Span::styled(
                " ".repeat(w - used),
                Style::default().bg(row_bg),
            ));
        }

        lines.push(Line::from(spans));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(bg_dim)),
        area,
    );
}

fn render_oklch_inspector(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bg_dim = p.bg_dim.to_ratatui();
    let role = app.selected_role;
    let lch = app.palette.oklch(role);
    let rgb = app.palette.rgb(role);
    let canvas_rgb = app.palette.rgb(TokenRole::Bg);
    let max_c = Oklch::max_chroma(lch.l, lch.h).max(0.01);

    let bar_w = (area.width as usize).saturating_sub(14).clamp(12, 26);

    let sep = "─".repeat(area.width.saturating_sub(4) as usize);
    let mut lines: Vec<Line> = Vec::with_capacity(9);

    lines.push(Line::from(Span::styled(
        format!("  {sep}"),
        Style::default().fg(p.border.to_ratatui()).bg(bg_dim),
    )));

    // Header: selected pigment + WCAG / APCA summary
    let metric = if role == TokenRole::Bg {
        "canvas base".to_string()
    } else {
        let ratio = wcag_contrast(rgb, canvas_rgb);
        let lc = apca_lc(rgb, canvas_rgb).abs();
        format!("Lc {lc:.0} · {ratio:.1}:1")
    };
    lines.push(Line::from(vec![
        Span::styled("  ", Style::default().bg(bg_dim)),
        Span::styled("██ ", Style::default().fg(rgb.to_ratatui()).bg(bg_dim)),
        Span::styled(
            format!("{:<9}", role.label()),
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(bg_dim)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(metric, Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim)),
    ]));

    // Role semantic description
    let desc = role.description();
    let max_desc = area.width.saturating_sub(4) as usize;
    let truncated_desc: String = desc.chars().take(max_desc).collect();
    lines.push(Line::from(Span::styled(
        format!("  {truncated_desc}"),
        Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim),
    )));

    lines.push(Line::from(Span::styled("", Style::default().bg(bg_dim))));

    // 1. Lightness truecolor bar (↑/↓)
    lines.push(build_gradient_bar(
        "L",
        format!("{:.2}", lch.l),
        bar_w,
        lch.l.clamp(0.0, 1.0),
        p,
        |t| Oklch::new(0.08 + t * 0.88, lch.c, lch.h).to_rgb(),
    ));

    // 2. Chroma truecolor bar ([/])
    let c_pos = (lch.c / max_c).clamp(0.0, 1.0);
    lines.push(build_gradient_bar(
        "C",
        format!("{:.3}", lch.c),
        bar_w,
        c_pos,
        p,
        |t| Oklch::new(lch.l, t * max_c, lch.h).to_rgb(),
    ));

    // 3. Hue truecolor perceptual rainbow bar (←/→)
    let h_pos = (lch.h / 360.0).clamp(0.0, 1.0);
    let preview_c = lch.c.max(0.09);
    let preview_l = lch.l.clamp(0.45, 0.78);
    lines.push(build_gradient_bar(
        "H",
        format!("{:>3.0}°", lch.h),
        bar_w,
        h_pos,
        p,
        |t| Oklch::new(preview_l, preview_c, t * 360.0).to_rgb(),
    ));

    // Direct nudge hint
    lines.push(Line::from(Span::styled(
        "  ↑↓ L · [/] C · ←→ H · a auto-Lc",
        Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim),
    )));

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(bg_dim)),
        area,
    );
}

fn build_gradient_bar<F>(
    axis: &'static str,
    val_text: String,
    width: usize,
    pos: f64,
    p: &crate::theme::DerivedPalette,
    sample: F,
) -> Line<'static>
where
    F: Fn(f64) -> crate::color::Rgb,
{
    let bg_dim = p.bg_dim.to_ratatui();
    let marker_idx = ((pos * (width.saturating_sub(1)) as f64).round() as usize)
        .min(width.saturating_sub(1));

    let mut spans = Vec::with_capacity(width + 4);
    spans.push(Span::styled(
        format!("  {axis} "),
        Style::default()
            .fg(p.fg_muted.to_ratatui())
            .bg(bg_dim)
            .add_modifier(Modifier::BOLD),
    ));

    for i in 0..width {
        let t = if width <= 1 {
            0.0
        } else {
            i as f64 / (width - 1) as f64
        };
        let c = sample(t);
        if i == marker_idx {
            spans.push(Span::styled(
                "◆",
                Style::default()
                    .fg(p.fg.to_ratatui())
                    .bg(c.to_ratatui())
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled("━", Style::default().fg(c.to_ratatui()).bg(bg_dim)));
        }
    }

    spans.push(Span::styled(
        format!(" {:>5}", val_text),
        Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim),
    ));

    Line::from(spans)
}

fn render_studio_dials(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bg_dim = p.bg_dim.to_ratatui();
    let bar_w = (area.width as usize).saturating_sub(18).clamp(8, 18);
    let sep = "─".repeat(area.width.saturating_sub(4) as usize);

    let meter = |ratio: f64| -> (String, String) {
        let filled = ((ratio.clamp(0.0, 1.0) * bar_w as f64).round() as usize).min(bar_w);
        ("━".repeat(filled), "─".repeat(bar_w - filled))
    };

    let (cf, ce) = meter(app.cfg.chroma);
    let (kf, ke) = meter(app.cfg.contrast);
    let (wf, we) = meter((app.cfg.warmth + 1.0) * 0.5);

    let mut lines = vec![
        Line::from(Span::styled(
            format!("  {sep}"),
            Style::default().fg(p.border.to_ratatui()).bg(bg_dim),
        )),
        Line::from(vec![
            Span::styled("  chroma   ", Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim)),
            Span::styled(cf, Style::default().fg(p.accent.to_ratatui()).bg(bg_dim)),
            Span::styled(ce, Style::default().fg(p.border.to_ratatui()).bg(bg_dim)),
            Span::styled("  ( )", Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim)),
        ]),
        Line::from(vec![
            Span::styled("  contrast ", Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim)),
            Span::styled(kf, Style::default().fg(p.accent.to_ratatui()).bg(bg_dim)),
            Span::styled(ke, Style::default().fg(p.border.to_ratatui()).bg(bg_dim)),
            Span::styled("  { }", Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim)),
        ]),
        Line::from(vec![
            Span::styled("  warmth   ", Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim)),
            Span::styled(wf, Style::default().fg(p.accent.to_ratatui()).bg(bg_dim)),
            Span::styled(we, Style::default().fg(p.border.to_ratatui()).bg(bg_dim)),
            Span::styled("  w W", Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim)),
        ]),
        Line::from(vec![
            Span::styled("  signals  ", Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim)),
            Span::styled("●E ", Style::default().fg(p.error.to_ratatui()).bg(bg_dim)),
            Span::styled("▲W ", Style::default().fg(p.warn.to_ratatui()).bg(bg_dim)),
            Span::styled("◆I ", Style::default().fg(p.info.to_ratatui()).bg(bg_dim)),
            Span::styled("·H  ", Style::default().fg(p.hint.to_ratatui()).bg(bg_dim)),
            Span::styled("+ ", Style::default().fg(p.diff_add.to_ratatui()).bg(bg_dim)),
            Span::styled("~ ", Style::default().fg(p.diff_change.to_ratatui()).bg(bg_dim)),
            Span::styled("-", Style::default().fg(p.diff_delete.to_ratatui()).bg(bg_dim)),
        ]),
    ];

    if let Some(ref mood) = app.image_mood {
        let mut dots = vec![Span::styled(
            "  image    ",
            Style::default().fg(p.fg_muted.to_ratatui()).bg(bg_dim),
        )];
        for c in mood.source_swatches.iter().take(7) {
            dots.push(Span::styled("●", Style::default().fg(c.to_ratatui()).bg(bg_dim)));
            dots.push(Span::styled(" ", Style::default().bg(bg_dim)));
        }
        dots.push(Span::styled(
            "X clr",
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(bg_dim),
        ));
        lines.push(Line::from(dots));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(bg_dim)),
        area,
    );
}
