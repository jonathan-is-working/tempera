//! Keyboard-first, Vim-inspired input dispatch across main studio and overlays.

use std::io::Write;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::state::{AppState, Overlay, PreviewTab};

pub fn handle_key(app: &mut AppState, key: KeyEvent) {
    // Ctrl+C always exits cleanly
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    match app.overlay {
        Overlay::None => handle_main_key(app, key),
        Overlay::Help => handle_help_key(app, key),
        Overlay::Variations(_) => handle_variations_key(app, key),
        Overlay::ImagePicker(_) => handle_image_picker_key(app, key),
        Overlay::Export(_) => handle_export_key(app, key),
        Overlay::SeedOrHex(_) => handle_seed_hex_key(app, key),
    }
}

fn handle_main_key(app: &mut AppState, key: KeyEvent) {
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    if ctrl && key.code == KeyCode::Char('r') {
        app.redo();
        return;
    }

    match key.code {
        // Quit
        KeyCode::Char('q') => app.should_quit = true,

        // Roll / explore
        KeyCode::Char(' ') => app.roll_new(),
        KeyCode::Char('v') => app.open_variations(),
        KeyCode::Char('m') => app.next_harmony(),
        KeyCode::Char('M') => app.prev_harmony(),
        KeyCode::Char('t') => app.toggle_polarity(),

        // Pigment bench Vim navigation & locking
        KeyCode::Char('j') => app.select_next_role(),
        KeyCode::Char('k') => app.select_prev_role(),
        KeyCode::Char('l') => app.toggle_lock_selected(),
        KeyCode::Char('L') => app.unlock_all(),

        // Direct OKLCH manipulation of selected pigment
        KeyCode::Up | KeyCode::Char('+') | KeyCode::Char('=') => {
            app.nudge_selected_oklch(if shift { 0.05 } else { 0.02 }, 0.0, 0.0);
        }
        KeyCode::Down | KeyCode::Char('-') | KeyCode::Char('_') => {
            app.nudge_selected_oklch(if shift { -0.05 } else { -0.02 }, 0.0, 0.0);
        }
        KeyCode::Right | KeyCode::Char('.') | KeyCode::Char('>') => {
            app.nudge_selected_oklch(0.0, 0.0, if shift { 15.0 } else { 4.0 });
        }
        KeyCode::Left | KeyCode::Char(',') | KeyCode::Char('<') => {
            app.nudge_selected_oklch(0.0, 0.0, if shift { -15.0 } else { -4.0 });
        }
        KeyCode::Char(']') => app.nudge_selected_oklch(0.0, 0.012, 0.0),
        KeyCode::Char('[') => app.nudge_selected_oklch(0.0, -0.012, 0.0),
        KeyCode::Char('a') => app.auto_fix_selected_contrast(),

        // Global studio dials
        KeyCode::Char(')') => app.nudge_global_chroma(0.08),
        KeyCode::Char('(') => app.nudge_global_chroma(-0.08),
        KeyCode::Char('}') => app.nudge_global_contrast(0.08),
        KeyCode::Char('{') => app.nudge_global_contrast(-0.08),
        KeyCode::Char('W') => app.nudge_global_warmth(0.16),
        KeyCode::Char('w') => app.nudge_global_warmth(-0.16),

        // Preview buffer tabs & floating hover toggle
        KeyCode::Tab => app.preview_tab = app.preview_tab.next(),
        KeyCode::Char('1') => app.preview_tab = PreviewTab::Rust,
        KeyCode::Char('2') => app.preview_tab = PreviewTab::Lua,
        KeyCode::Char('3') => app.preview_tab = PreviewTab::TypeScript,
        KeyCode::Char('4') => app.preview_tab = PreviewTab::DiffAndUi,
        KeyCode::Char('p') => {
            app.show_float_preview = !app.show_float_preview;
        }

        // Undo
        KeyCode::Char('u') => app.undo(),

        // Yank selected hex via OSC-52 + toast
        KeyCode::Char('y') => {
            let hex = app.palette.rgb(app.selected_role).to_hex();
            copy_osc52(&hex);
            app.toast(format!("Yanked {} = {hex}", app.selected_role.label()));
        }

        // Overlays & integrations
        KeyCode::Char('i') => app.open_image_picker(),
        KeyCode::Char('X') => app.clear_image_mood(),
        KeyCode::Char('e') => app.open_export_dialog(),
        KeyCode::Char('g') => app.open_seed_or_hex_prompt(),
        KeyCode::Char('n') => app.toggle_nvim_live_sync(),
        KeyCode::Char('?') => app.overlay = Overlay::Help,

        _ => {}
    }
}

fn handle_help_key(app: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
            app.overlay = Overlay::None;
        }
        _ => {}
    }
}

fn handle_variations_key(app: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc | KeyCode::Char('v') | KeyCode::Char('q') => {
            app.overlay = Overlay::None;
        }
        KeyCode::Char(' ') => app.open_variations(),
        KeyCode::Char('1') => app.pick_variation(0),
        KeyCode::Char('2') => app.pick_variation(1),
        KeyCode::Char('3') => app.pick_variation(2),
        KeyCode::Char('4') => app.pick_variation(3),
        _ => {}
    }
}

fn handle_image_picker_key(app: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            app.overlay = Overlay::None;
        }
        KeyCode::Up => {
            if let Overlay::ImagePicker(ref mut st) = app.overlay {
                st.selected = st.selected.saturating_sub(1);
                st.error = None;
            }
        }
        KeyCode::Down => {
            if let Overlay::ImagePicker(ref mut st) = app.overlay {
                if !st.candidates.is_empty() {
                    st.selected = (st.selected + 1).min(st.candidates.len() - 1);
                }
                st.error = None;
            }
        }
        KeyCode::Backspace => {
            if let Overlay::ImagePicker(ref mut st) = app.overlay {
                st.input.pop();
                st.error = None;
            }
        }
        KeyCode::Enter => {
            let chosen: Option<PathBuf> = if let Overlay::ImagePicker(ref st) = app.overlay {
                let typed = st.input.trim();
                if !typed.is_empty() {
                    Some(expand_tilde(typed))
                } else {
                    st.candidates.get(st.selected).cloned()
                }
            } else {
                None
            };
            if let Some(p) = chosen {
                app.load_image_from_path(&p);
            }
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            if let Overlay::ImagePicker(ref mut st) = app.overlay {
                st.input.push(c);
                st.error = None;
            }
        }
        _ => {}
    }
}

fn handle_export_key(app: &mut AppState, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('f') {
        if let Overlay::Export(ref mut st) = app.overlay
            && st.exists
        {
            st.confirm_overwrite = !st.confirm_overwrite;
            st.error = None;
        }
        return;
    }

    match key.code {
        KeyCode::Esc => {
            app.overlay = Overlay::None;
        }
        KeyCode::Tab => {
            app.suggest_unique_export_name();
        }
        KeyCode::Enter => {
            app.execute_export();
        }
        KeyCode::Backspace => {
            if let Overlay::Export(ref mut st) = app.overlay {
                st.name_input.pop();
            }
            app.refresh_export_dialog_path();
        }
        KeyCode::Char(c) if !ctrl => {
            if let Overlay::Export(ref mut st) = app.overlay {
                st.name_input.push(c);
            }
            app.refresh_export_dialog_path();
        }
        _ => {}
    }
}

fn handle_seed_hex_key(app: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            app.overlay = Overlay::None;
        }
        KeyCode::Enter => {
            app.submit_seed_or_hex();
        }
        KeyCode::Backspace => {
            if let Overlay::SeedOrHex(ref mut st) = app.overlay {
                st.input.pop();
                st.error = None;
            }
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            if let Overlay::SeedOrHex(ref mut st) = app.overlay {
                st.input.push(c);
                st.error = None;
            }
        }
        _ => {}
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(path)
}

/// Emit an OSC 52 escape sequence to copy text into the host terminal clipboard (best-effort).
fn copy_osc52(text: &str) {
    let encoded = base64_encode(text.as_bytes());
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{encoded}\x07");
    let _ = out.flush();
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
