//! Top-level studio layout composition:
//! - Quiet self-themed Atelier Header
//! - Two-column tactile workspace (Pigment Bench | hairline | Live Neovim Canvas)
//! - Clean 1-line command & toast footer

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use crate::app::AppState;

use super::bench::render_pigment_bench;
use super::overlays::render_overlay;
use super::preview::render_editor_canvas;

pub fn render_studio(frame: &mut Frame, app: &AppState) {
    let area = frame.area();
    let p = &app.theme.derived;

    // Self-theming root backdrop
    frame.render_widget(
        Block::default().style(
            Style::default()
                .bg(p.bg.to_ratatui())
                .fg(p.fg.to_ratatui()),
        ),
        area,
    );

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Top atelier bar
            Constraint::Min(14),   // Main workspace
            Constraint::Length(1), // Bottom command / toast bar
        ])
        .split(area);

    render_top_bar(frame, vertical[0], app);

    let bench_width = if area.width >= 110 { 38 } else { 34 };
    let workspace = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(bench_width),
            Constraint::Length(1), // Crisp 1-column hairline separator
            Constraint::Min(36),
        ])
        .split(vertical[1]);

    render_pigment_bench(frame, workspace[0], app);
    render_hairline(frame, workspace[1], app);
    render_editor_canvas(frame, workspace[2], app);

    render_footer(frame, vertical[2], app);
    render_overlay(frame, area, app);
}

fn render_top_bar(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bar_bg = p.bg_dim.to_ratatui();

    let mut left_spans = vec![
        Span::styled(
            " ◆ tempera ",
            Style::default()
                .fg(p.accent.to_ratatui())
                .bg(bar_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("· ", Style::default().fg(p.fg_subtle.to_ratatui()).bg(bar_bg)),
        Span::styled(
            app.name.clone(),
            Style::default()
                .fg(p.fg.to_ratatui())
                .bg(bar_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  [{}]", app.cfg.polarity.label()),
            Style::default().fg(p.fg_muted.to_ratatui()).bg(bar_bg),
        ),
        Span::styled(
            format!("  {}", app.cfg.strategy.label()),
            Style::default().fg(p.special.to_ratatui()).bg(bar_bg),
        ),
        Span::styled(
            format!("  #{:08x}", app.seed),
            Style::default().fg(p.fg_subtle.to_ratatui()).bg(bar_bg),
        ),
    ];

    if let Some(ref mood) = app.image_mood {
        left_spans.push(Span::styled(
            format!("  img:{}", mood.display_name),
            Style::default().fg(p.info.to_ratatui()).bg(bar_bg),
        ));
    }

    if app.live_sync {
        left_spans.push(Span::styled(
            "  ● nvim:live",
            Style::default()
                .fg(p.diff_add.to_ratatui())
                .bg(bar_bg)
                .add_modifier(Modifier::BOLD),
        ));
    }

    // Right-aligned perceptual health pill
    let min_lc = app.score.min_apca;
    let lc_color = if min_lc >= 58.0 {
        p.diff_add
    } else if min_lc >= 46.0 {
        p.warn
    } else {
        p.error
    };
    let health_text = format!(
        "min Lc {:>2.0} · ΔE {:.2} ",
        min_lc, app.score.min_distinctness
    );

    let left_len: usize = left_spans.iter().map(|s| s.content.chars().count()).sum();
    let right_len = health_text.chars().count();
    let total_w = area.width as usize;

    if left_len + right_len + 2 <= total_w {
        let pad = total_w - left_len - right_len;
        left_spans.push(Span::styled(" ".repeat(pad), Style::default().bg(bar_bg)));
        left_spans.push(Span::styled(
            health_text,
            Style::default().fg(lc_color.to_ratatui()).bg(bar_bg),
        ));
    }

    frame.render_widget(
        Paragraph::new(Line::from(left_spans)).style(Style::default().bg(bar_bg)),
        area,
    );
}

fn render_hairline(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let lines: Vec<Line> = (0..area.height)
        .map(|_| {
            Line::from(Span::styled(
                "│",
                Style::default()
                    .fg(p.border.to_ratatui())
                    .bg(p.bg.to_ratatui()),
            ))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

fn render_footer(frame: &mut Frame, area: Rect, app: &AppState) {
    let p = &app.theme.derived;
    let bar_bg = p.bg_dim.to_ratatui();

    let line = if let Some(msg) = app.active_toast() {
        Line::from(vec![
            Span::styled(
                " ● ",
                Style::default().fg(p.accent.to_ratatui()).bg(bar_bg),
            ),
            Span::styled(
                msg.to_string(),
                Style::default()
                    .fg(p.fg.to_ratatui())
                    .bg(bar_bg)
                    .add_modifier(Modifier::BOLD),
            ),
        ])
    } else {
        let k = |txt: &'static str| {
            Span::styled(
                txt,
                Style::default()
                    .fg(p.accent.to_ratatui())
                    .bg(bar_bg)
                    .add_modifier(Modifier::BOLD),
            )
        };
        let d = |txt: &'static str| {
            Span::styled(txt, Style::default().fg(p.fg_muted.to_ratatui()).bg(bar_bg))
        };
        Line::from(vec![
            Span::styled(" ", Style::default().bg(bar_bg)),
            k("Space"),
            d(" roll  "),
            k("v"),
            d(" variations  "),
            k("l"),
            d(" lock  "),
            k("m"),
            d(" harmony  "),
            k("t"),
            d(" mode  "),
            k("i"),
            d(" image  "),
            k("e"),
            d(" export  "),
            k("n"),
            d(" nvim  "),
            k("u"),
            d(" undo  "),
            k("?"),
            d(" help  "),
            k("q"),
            d(" quit"),
        ])
    };

    frame.render_widget(
        Paragraph::new(line).style(Style::default().bg(bar_bg)),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Overlay, PreviewTab};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn render_to_string(app: &AppState, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| render_studio(f, app)).unwrap();
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..height {
            for x in 0..width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn renders_all_tabs_and_overlays_without_panicking() {
        let mut app = AppState::new(Some(0x4F9A_2C01), None, None, None, None).unwrap();

        for tab in PreviewTab::ALL {
            app.preview_tab = tab;
            let frame = render_to_string(&app, 120, 34);
            assert!(frame.contains("tempera"), "missing header on tab {tab:?}");
            assert!(frame.contains("PIGMENTS"), "missing pigment bench on tab {tab:?}");
        }

        // Toggle floating LSP hover preview
        app.preview_tab = PreviewTab::Rust;
        app.show_float_preview = true;
        let with_float = render_to_string(&app, 120, 34);
        assert!(with_float.contains("LSP Hover"));

        // Variations 4-up gallery
        app.open_variations();
        let var_screen = render_to_string(&app, 120, 34);
        assert!(var_screen.contains("Variations Gallery"));
        app.pick_variation(1);
        assert!(matches!(app.overlay, Overlay::None));

        // Help, Export, ImagePicker, SeedOrHex overlays at compact 96x28 size
        app.overlay = Overlay::Help;
        assert!(render_to_string(&app, 96, 28).contains("DISCOVER & EXPLORE"));

        app.open_export_dialog();
        assert!(render_to_string(&app, 96, 28).contains("Export Standalone Neovim Colorscheme"));

        app.open_image_picker();
        assert!(render_to_string(&app, 96, 28).contains("Extract Mood from Image"));

        app.open_seed_or_hex_prompt();
        assert!(render_to_string(&app, 96, 28).contains("Jump Seed"));
    }

    #[test]
    fn full_creative_loop_lock_mutate_flip_undo() {
        let mut app = AppState::new(Some(0xCAFE_1234), None, None, None, None).unwrap();
        let initial_kw = app.palette.rgb(crate::theme::TokenRole::Keyword);

        app.selected_role = crate::theme::TokenRole::Keyword;
        app.toggle_lock_selected();
        app.roll_new();
        assert_eq!(app.palette.rgb(crate::theme::TokenRole::Keyword), initial_kw);

        let dark_pol = app.cfg.polarity;
        app.toggle_polarity();
        assert_ne!(app.cfg.polarity, dark_pol);

        app.undo();
        assert_eq!(app.cfg.polarity, dark_pol);

        app.redo();
        assert_ne!(app.cfg.polarity, dark_pol);
    }
}

