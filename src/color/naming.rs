//! Evocative, deterministic theme naming derived from palette hue, warmth, chroma, and polarity.

use crate::theme::palette::{DesignPalette, Polarity, TokenRole};

/// Generate a tasteful, valid Neovim `:colorscheme` slug for the given palette & seed.
pub fn name_palette(palette: &DesignPalette, seed: u64) -> String {
    let accent = palette.oklch(TokenRole::Accent);
    let keyword = palette.oklch(TokenRole::Keyword);
    let bg = palette.oklch(TokenRole::Bg);

    let pigment = hue_pigment_word(accent.h, accent.c, (seed & 0xFF) as usize);
    let surface = surface_word(palette.polarity, bg.h, bg.c, ((seed >> 8) & 0xFF) as usize);

    // Avoid duplicate words like "slate-slate"
    if pigment == surface {
        let alt = hue_pigment_word(keyword.h, keyword.c, ((seed >> 16) & 0xFF) as usize);
        if alt != surface {
            return format!("{alt}-{surface}");
        }
        return format!("{pigment}-studio");
    }
    format!("{pigment}-{surface}")
}

/// Sanitize any user-entered string into a clean Neovim colorscheme identifier (`[a-z0-9_-]`).
pub fn sanitize_scheme_name(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_sep = false;
        } else if (lower == '-' || lower == '_' || lower == ' ') && !prev_sep {
            out.push('-');
            prev_sep = true;
        }
    }
    while out.ends_with('-') || out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "tempera-theme".to_string()
    } else if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("t-{out}")
    } else {
        out
    }
}

fn hue_pigment_word(hue: f64, chroma: f64, pick: usize) -> &'static str {
    if chroma < 0.038 {
        const MONO: &[&str] = &["graphite", "pewter", "silver", "quartz", "ash", "flint"];
        return MONO[pick % MONO.len()];
    }
    let h = hue.rem_euclid(360.0);
    let bucket: &[&str] = if !(20.0..345.0).contains(&h) {
        &["crimson", "carmine", "garnet", "rose", "ruby"]
    } else if h < 48.0 {
        &["ember", "vermilion", "terracotta", "sienna", "coral"]
    } else if h < 80.0 {
        &["ochre", "amber", "saffron", "honey", "copper"]
    } else if h < 118.0 {
        &["citron", "olive", "lichen", "gilt", "chartreuse"]
    } else if h < 162.0 {
        &["moss", "sage", "fern", "jade", "cypress"]
    } else if h < 205.0 {
        &["verdigris", "teal", "lagoon", "fjord", "patina"]
    } else if h < 252.0 {
        &["cobalt", "cerulean", "azure", "glacier", "slate"]
    } else if h < 292.0 {
        &["indigo", "iris", "periwinkle", "ultramarine", "dusk"]
    } else {
        &["plum", "mulberry", "orchid", "amethyst", "mauve"]
    };
    bucket[pick % bucket.len()]
}

fn surface_word(polarity: Polarity, bg_hue: f64, bg_chroma: f64, pick: usize) -> &'static str {
    let warm = (0.0..110.0).contains(&bg_hue) || bg_hue > 315.0;
    let list: &[&str] = match (polarity, warm, bg_chroma < 0.012) {
        (Polarity::Dark, _, true) => &["ink", "charcoal", "obsidian", "soot", "carbon"],
        (Polarity::Dark, true, false) => &["umber", "hearth", "walnut", "basalt", "dusk"],
        (Polarity::Dark, false, false) => &["midnight", "slate", "abyss", "nocturne", "velvet"],
        (Polarity::Light, _, true) => &["chalk", "alabaster", "paper", "plaster", "ivory"],
        (Polarity::Light, true, false) => &["parchment", "linen", "vellum", "sand", "bone"],
        (Polarity::Light, false, false) => &["mist", "frost", "porcelain", "cloud", "quartz"],
    };
    list[pick % list.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_handles_weird_input() {
        assert_eq!(sanitize_scheme_name("  Ember Slate!! "), "ember-slate");
        assert_eq!(sanitize_scheme_name("123test"), "t-123test");
        assert_eq!(sanitize_scheme_name("   "), "tempera-theme");
    }
}
