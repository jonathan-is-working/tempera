//! Image-to-mood extraction using Oklab k-means quantization (`okolors`).
//!
//! Rather than naively assigning raw dominant RGB pixels to editor roles, this extracts
//! the image's atmospheric mood (neutral shadow/paper tint, chromatic richness, distinct
//! accent pigments) and synthesizes a contrast-verified Neovim `DesignPalette`.

use std::path::Path;

use anyhow::{Context, Result};
use image::imageops::FilterType;
use okolors::{Okolors, PaletteSize};

use super::contrast::solve_lightness_for_apca;
use super::harmony::{score_palette, AestheticScore, GeneratorConfig, LockMask};
use super::oklch::{hue_distance, Oklch, Rgb};
use super::rng::Rng;
use crate::theme::palette::{DesignPalette, Polarity, TokenRole};

/// Extracted mood data from an image, kept in state so the user can explore
/// multiple creative interpretations / polarity flips without re-decoding the image.
#[derive(Debug, Clone)]
pub struct ImageMood {
    pub display_name: String,
    /// Representative swatches extracted in Oklab (sorted by visual frequency).
    pub source_swatches: Vec<Rgb>,
    /// Suggested natural polarity from median image luminance.
    pub suggested_polarity: Polarity,
    /// Average chromatic richness in [0.0, 1.0].
    pub mood_chroma: f64,
    /// Dominant neutral/shadow hue used to tint editor surfaces.
    pub neutral_hue: f64,
    /// Distinct chromatic pigment anchors extracted from the image.
    pub chromatic_anchors: Vec<Oklch>,
}

/// Load and analyze an image file into a reusable `ImageMood`.
pub fn analyze_image(path: &Path) -> Result<ImageMood> {
    let img = image::open(path)
        .with_context(|| format!("failed to open image '{}'", path.display()))?;
    let display_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    analyze_dynamic_image(display_name, img)
}

/// Decode and analyze raw image bytes (used by the web studio drag-and-drop uploader).
pub fn analyze_image_bytes(display_name: String, bytes: &[u8]) -> Result<ImageMood> {
    let img = image::load_from_memory(bytes)
        .with_context(|| format!("failed to decode image '{display_name}'"))?;
    analyze_dynamic_image(display_name, img)
}

fn analyze_dynamic_image(display_name: String, img: image::DynamicImage) -> Result<ImageMood> {
    // Downscale to <= 220px on the longest edge for fast, responsive k-means clustering.
    let small = if img.width().max(img.height()) > 220 {
        img.resize(220, 220, FilterType::Triangle)
    } else {
        img
    };
    let rgb_img = small.to_rgb8();

    let quantized = Okolors::try_from(&rgb_img)
        .map_err(|e| anyhow::anyhow!("image quantization failed: {e}"))?
        .palette_size(PaletteSize::from_u8_clamped(16))
        .sort_by_frequency(true)
        .parallel(true)
        .srgb8_palette();

    let source_swatches: Vec<Rgb> = quantized
        .into_iter()
        .map(|c| Rgb::new(c.red, c.green, c.blue))
        .collect();

    Ok(build_mood_from_swatches(display_name, source_swatches))
}

/// Build an `ImageMood` directly from a frequency-sorted list of swatches (also great for tests!).
pub fn build_mood_from_swatches(display_name: String, source_swatches: Vec<Rgb>) -> ImageMood {
    let lch_list: Vec<Oklch> = source_swatches.iter().map(|c| c.to_oklch()).collect();

    // Frequency-weighted luminance & chroma (earlier entries from okolors are more frequent).
    let mut lum_sum = 0.0;
    let mut chroma_sum = 0.0;
    let mut weight_sum = 0.0;
    for (i, c) in lch_list.iter().enumerate() {
        let w = 1.0 / (1.0 + i as f64 * 0.35);
        lum_sum += c.l * w;
        chroma_sum += c.c * w;
        weight_sum += w;
    }
    let avg_l = if weight_sum > 0.0 {
        lum_sum / weight_sum
    } else {
        0.35
    };
    let avg_c = if weight_sum > 0.0 {
        chroma_sum / weight_sum
    } else {
        0.08
    };

    let suggested_polarity = if avg_l > 0.62 {
        Polarity::Light
    } else {
        Polarity::Dark
    };
    let mood_chroma = ((avg_c - 0.02) / 0.14).clamp(0.18, 0.88);

    // Pick neutral tint hue from the most prominent low-to-moderate chroma dark/mid cluster.
    let neutral_hue = lch_list
        .iter()
        .find(|c| c.c > 0.008 && c.c < 0.095)
        .or_else(|| lch_list.first())
        .map(|c| c.h)
        .unwrap_or(235.0);

    // Select perceptually distinct chromatic anchors (greedy max-min distance in Oklab + hue spread).
    let mut candidates: Vec<(usize, Oklch)> = lch_list
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, c)| c.c >= 0.032 && c.l >= 0.12 && c.l <= 0.94)
        .collect();

    // If the image is nearly monochrome, fall back to the most chromatic swatches available.
    if candidates.is_empty() {
        candidates = lch_list.iter().copied().enumerate().collect();
    }

    let mut anchors: Vec<Oklch> = Vec::new();
    // Seed with the most salient rich color (balancing frequency and chromatic presence).
    if let Some((best_idx, _)) = candidates.iter().enumerate().max_by(|(_, (i1, c1)), (_, (i2, c2))| {
        let s1 = c1.c * 2.2 + 1.0 / (1.0 + *i1 as f64 * 0.45);
        let s2 = c2.c * 2.2 + 1.0 / (1.0 + *i2 as f64 * 0.45);
        s1.total_cmp(&s2)
    }) {
        anchors.push(candidates.remove(best_idx).1);
    }

    while anchors.len() < 7 && !candidates.is_empty() {
        let mut best_pos = 0;
        let mut best_val = f64::NEG_INFINITY;

        for (pos, (freq_idx, cand)) in candidates.iter().enumerate() {
            let min_de = anchors
                .iter()
                .map(|a| a.to_oklab().delta_e(cand.to_oklab()))
                .fold(f64::INFINITY, f64::min);
            let min_hd = anchors
                .iter()
                .map(|a| hue_distance(a.h, cand.h))
                .fold(f64::INFINITY, f64::min);

            let freq_bonus = 1.0 / (1.0 + *freq_idx as f64 * 0.5);
            let score = min_de * 2.4 + (min_hd / 180.0) * 0.8 + cand.c * 1.1 + freq_bonus * 0.25;
            if score > best_val {
                best_val = score;
                best_pos = pos;
            }
        }

        let (_, chosen) = candidates.remove(best_pos);
        // Only accept if reasonably distinct from existing anchors
        let min_hd = anchors
            .iter()
            .map(|a| hue_distance(a.h, chosen.h))
            .fold(f64::INFINITY, f64::min);
        if min_hd >= 16.0 || anchors.len() < 3 {
            anchors.push(chosen);
        }
    }

    ImageMood {
        display_name,
        source_swatches,
        suggested_polarity,
        mood_chroma,
        neutral_hue,
        chromatic_anchors: anchors,
    }
}

/// Synthesize a Neovim `DesignPalette` from an `ImageMood`, respecting polarity,
/// studio contrast/chroma dials, locked pigments, and a variation seed.
pub fn synthesize_from_mood(
    mood: &ImageMood,
    seed: u64,
    cfg: &GeneratorConfig,
    existing: Option<&DesignPalette>,
    locks: &LockMask,
) -> (DesignPalette, AestheticScore) {
    let is_dark = cfg.polarity == Polarity::Dark;
    let mut best_pal = None;
    let mut best_score = AestheticScore {
        total: f64::NEG_INFINITY,
        min_apca: 0.0,
        min_distinctness: 0.0,
    };

    // Try 8 role-mapping permutations & subtle neutral interpretations, pick the highest-scoring!
    for cand_idx in 0..8u64 {
        let mut rng = Rng::new(seed).fork(cand_idx.wrapping_mul(0x9E37_79B9) ^ 0xA1B2_C3D4);

        // 1. Canvas tinted by image atmosphere (neutral hue + subtle warmth bias)
        let bg_oklch = if let (Some(ex), true) = (existing, locks.is_locked(TokenRole::Bg)) {
            ex.oklch(TokenRole::Bg)
        } else {
            let bg_l = if is_dark {
                (0.22 - cfg.contrast * 0.058 + rng.range_f64(-0.015, 0.015)).clamp(0.145, 0.25)
            } else {
                (0.946 + cfg.contrast * 0.032 + rng.range_f64(-0.008, 0.008)).clamp(0.935, 0.985)
            };
            let bg_c = if is_dark {
                (0.010 + mood.mood_chroma * 0.014).clamp(0.008, 0.026)
            } else {
                (0.006 + mood.mood_chroma * 0.011).clamp(0.005, 0.019)
            };
            let bg_h = if cfg.warmth.abs() > 0.25 {
                let target = if cfg.warmth > 0.0 { 58.0 } else { 242.0 };
                (mood.neutral_hue * 0.6 + target * 0.4).rem_euclid(360.0)
            } else {
                (mood.neutral_hue + rng.range_f64(-10.0, 10.0)).rem_euclid(360.0)
            };
            Oklch::new(bg_l, bg_c, bg_h).clamp_to_srgb_gamut()
        };
        let bg_rgb = bg_oklch.to_rgb();

        // 2. Ink (Fg) & Comment
        let fg_oklch = if let (Some(ex), true) = (existing, locks.is_locked(TokenRole::Fg)) {
            ex.oklch(TokenRole::Fg)
        } else {
            let target_lc = TokenRole::Fg.target_apca_lc(cfg.contrast);
            solve_lightness_for_apca(
                Oklch::new(0.86, 0.012, bg_oklch.h),
                bg_rgb,
                target_lc,
                is_dark,
            )
        };

        let comment_oklch = if let (Some(ex), true) =
            (existing, locks.is_locked(TokenRole::Comment))
        {
            ex.oklch(TokenRole::Comment)
        } else {
            let target_lc = TokenRole::Comment.target_apca_lc(cfg.contrast);
            solve_lightness_for_apca(
                Oklch::new(0.55, 0.022 + mood.mood_chroma * 0.015, bg_oklch.h),
                bg_rgb,
                target_lc,
                is_dark,
            )
        };

        // 3. Expand image chromatic anchors to 7 syntax slots, synthesizing harmonious companions
        //    if the photo only had 2–4 distinct hues.
        let mut pool = mood.chromatic_anchors.clone();
        if pool.is_empty() {
            pool.push(Oklch::new(0.68, 0.11, mood.neutral_hue));
        }
        let base_anchor = pool[0];
        let companion_offsets = [34.0, -34.0, 150.0, 210.0, 115.0, 245.0, 68.0];
        let mut offset_cursor = 0;
        while pool.len() < 7 {
            let synth_h = (base_anchor.h + companion_offsets[offset_cursor % companion_offsets.len()])
                .rem_euclid(360.0);
            offset_cursor += 1;
            pool.push(Oklch::new(base_anchor.l, base_anchor.c * 0.92, synth_h));
        }

        // Rotate / permute pool per candidate so Space explores different role assignments of the image mood.
        let rot = (rng.range_usize(pool.len()) + cand_idx as usize) % pool.len();
        pool.rotate_left(rot);
        if rng.next_f64() < 0.5 {
            pool.swap(0, 2);
        }

        let mut tokens = [Oklch::new(0.5, 0.0, 0.0); 10];
        tokens[TokenRole::Bg.index()] = bg_oklch;
        tokens[TokenRole::Fg.index()] = fg_oklch;
        tokens[TokenRole::Comment.index()] = comment_oklch;

        let chroma_scale = 0.65 + cfg.chroma * 0.72;
        for (idx, &role) in TokenRole::SYNTAX_ROLES.iter().enumerate() {
            if let (Some(ex), true) = (existing, locks.is_locked(role)) {
                tokens[role.index()] = ex.oklch(role);
                continue;
            }
            let src = pool[idx % pool.len()];
            let harmonized_c = (src.c * chroma_scale).clamp(0.048, 0.175);
            let hue_nudge = rng.range_f64(-6.0, 6.0);
            let target_lc = role.target_apca_lc(cfg.contrast);
            tokens[role.index()] = solve_lightness_for_apca(
                Oklch::new(0.68, harmonized_c, src.h + hue_nudge),
                bg_rgb,
                target_lc,
                is_dark,
            );
        }

        let cand = DesignPalette::new(cfg.polarity, tokens);
        let score = score_palette(&cand, cfg);
        if score.total > best_score.total {
            best_score = score;
            best_pal = Some(cand);
        }
    }

    (best_pal.expect("image synthesis produces palette"), best_score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::apca_lc;

    #[test]
    fn synthesize_from_sunset_mood_is_legible() {
        let swatches = vec![
            Rgb::new(28, 24, 38),
            Rgb::new(214, 118, 88),
            Rgb::new(240, 178, 102),
            Rgb::new(112, 134, 176),
            Rgb::new(168, 92, 118),
            Rgb::new(82, 104, 128),
        ];
        let mood = build_mood_from_swatches("sunset.png".into(), swatches);
        let cfg = GeneratorConfig::default();
        let (pal, score) = synthesize_from_mood(&mood, 7, &cfg, None, &LockMask::default());
        assert!(score.min_apca >= 54.0, "expected >= 54, got {}", score.min_apca);
        assert!(apca_lc(pal.rgb(TokenRole::Fg), pal.rgb(TokenRole::Bg)).abs() >= 72.0);
    }
}
