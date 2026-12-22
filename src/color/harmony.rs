//! Procedural OKLCH harmony generation, lock-aware mutation, polarity translation,
//! and perceptual aesthetic candidate scoring.

use super::contrast::{apca_lc, solve_lightness_for_apca};
use super::oklch::{hue_distance, Oklch};
use super::rng::Rng;
use crate::theme::palette::{DesignPalette, Polarity, TokenRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarmonyStrategy {
    Analogous,
    SplitComplementary,
    Triadic,
    WarmCool,
    MonochromeAccent,
    TetradicSoft,
}

impl HarmonyStrategy {
    #[cfg(test)]
    pub const ALL: [HarmonyStrategy; 6] = [
        HarmonyStrategy::Analogous,
        HarmonyStrategy::SplitComplementary,
        HarmonyStrategy::Triadic,
        HarmonyStrategy::WarmCool,
        HarmonyStrategy::MonochromeAccent,
        HarmonyStrategy::TetradicSoft,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            HarmonyStrategy::Analogous => "analogous",
            HarmonyStrategy::SplitComplementary => "split-comp",
            HarmonyStrategy::Triadic => "triadic",
            HarmonyStrategy::WarmCool => "warm-cool",
            HarmonyStrategy::MonochromeAccent => "mono-accent",
            HarmonyStrategy::TetradicSoft => "tetradic",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            HarmonyStrategy::Analogous => HarmonyStrategy::SplitComplementary,
            HarmonyStrategy::SplitComplementary => HarmonyStrategy::Triadic,
            HarmonyStrategy::Triadic => HarmonyStrategy::WarmCool,
            HarmonyStrategy::WarmCool => HarmonyStrategy::MonochromeAccent,
            HarmonyStrategy::MonochromeAccent => HarmonyStrategy::TetradicSoft,
            HarmonyStrategy::TetradicSoft => HarmonyStrategy::Analogous,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            HarmonyStrategy::Analogous => HarmonyStrategy::TetradicSoft,
            HarmonyStrategy::SplitComplementary => HarmonyStrategy::Analogous,
            HarmonyStrategy::Triadic => HarmonyStrategy::SplitComplementary,
            HarmonyStrategy::WarmCool => HarmonyStrategy::Triadic,
            HarmonyStrategy::MonochromeAccent => HarmonyStrategy::WarmCool,
            HarmonyStrategy::TetradicSoft => HarmonyStrategy::MonochromeAccent,
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "analogous" | "analog" => Some(Self::Analogous),
            "split-comp" | "split" | "split-complementary" => Some(Self::SplitComplementary),
            "triadic" | "triad" => Some(Self::Triadic),
            "warm-cool" | "warmcool" | "duotone" => Some(Self::WarmCool),
            "mono-accent" | "mono" | "monochrome" => Some(Self::MonochromeAccent),
            "tetradic" | "tetra" => Some(Self::TetradicSoft),
            _ => None,
        }
    }
}

/// Global aesthetic controls that shape both procedural and image-derived palettes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeneratorConfig {
    pub polarity: Polarity,
    pub strategy: HarmonyStrategy,
    /// Global vibrance/chroma envelope in [0.0, 1.0]. Default ~0.52.
    pub chroma: f64,
    /// Global contrast dial in [0.0, 1.0]. Default ~0.55.
    pub contrast: f64,
    /// Neutral temperature bias in [-1.0, 1.0] (-1 = cool slate, 0 = natural, +1 = warm umber/parchment).
    pub warmth: f64,
}

impl Default for GeneratorConfig {
    fn default() -> Self {
        Self {
            polarity: Polarity::Dark,
            strategy: HarmonyStrategy::SplitComplementary,
            chroma: 0.52,
            contrast: 0.55,
            warmth: 0.0,
        }
    }
}

/// Locked colors preserved across mutations & re-generations.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LockMask {
    pub locked: [bool; 10],
}

impl LockMask {
    pub fn is_locked(&self, role: TokenRole) -> bool {
        self.locked[role.index()]
    }

    pub fn toggle(&mut self, role: TokenRole) {
        let idx = role.index();
        self.locked[idx] = !self.locked[idx];
    }

    pub fn clear(&mut self) {
        self.locked = [false; 10];
    }

    pub fn any_locked(&self) -> bool {
        self.locked.iter().any(|&v| v)
    }

    pub fn count(&self) -> usize {
        self.locked.iter().filter(|&&v| v).count()
    }
}

/// Aesthetic quality score breakdown for candidate selection and UI diagnostics.
#[derive(Debug, Clone, Copy)]
pub struct AestheticScore {
    pub total: f64,
    pub min_apca: f64,
    pub min_distinctness: f64,
}

/// Deterministically generate a high-taste `DesignPalette` by generating N=12 candidates
/// from `seed` and selecting the highest-scoring palette under perceptual criteria.
/// If `existing` + `locks` contain locked pigments, those pigments are preserved verbatim
/// and act as gravitational anchors for the generated harmony.
pub fn generate_palette(
    seed: u64,
    cfg: &GeneratorConfig,
    existing: Option<&DesignPalette>,
    locks: &LockMask,
) -> (DesignPalette, AestheticScore) {
    const CANDIDATES: u64 = 12;

    let mut best_palette: Option<DesignPalette> = None;
    let mut best_score = AestheticScore {
        total: f64::NEG_INFINITY,
        min_apca: 0.0,
        min_distinctness: 0.0,
    };

    for i in 0..CANDIDATES {
        let mut rng = Rng::new(seed).fork(i.wrapping_mul(0x9E37_79B9) ^ 0x517C_C1B7);
        let cand = build_candidate(&mut rng, cfg, existing, locks);
        let score = score_palette(&cand, cfg);
        if score.total > best_score.total {
            best_score = score;
            best_palette = Some(cand);
        }
    }

    (
        best_palette.expect("at least one candidate is generated"),
        best_score,
    )
}

/// Translate an existing palette cleanly into the opposite polarity (Dark <-> Light),
/// preserving its hue identity, warmth character, and chroma feel.
pub fn flip_polarity(
    palette: &DesignPalette,
    cfg: &GeneratorConfig,
    locks: &LockMask,
) -> DesignPalette {
    let target_polarity = cfg.polarity;
    let is_dark = target_polarity == Polarity::Dark;

    let mut tokens = palette.tokens;

    // 1. Canvas background: preserve tint hue, shift lightness to tasteful dark or paper light.
    if !locks.is_locked(TokenRole::Bg) {
        let old_bg = palette.oklch(TokenRole::Bg);
        let new_l = if is_dark {
            0.185 + (1.0 - cfg.contrast) * 0.045
        } else {
            0.955 + cfg.contrast * 0.022
        };
        let new_c = if is_dark {
            old_bg.c.clamp(0.008, 0.024)
        } else {
            old_bg.c.clamp(0.006, 0.018)
        };
        tokens[TokenRole::Bg.index()] = Oklch::new(new_l, new_c, old_bg.h).clamp_to_srgb_gamut();
    }

    let bg_rgb = tokens[TokenRole::Bg.index()].to_rgb();

    // 2. Re-solve every unlocked token's lightness via APCA against the new canvas,
    // preserving exact hue and adapting chroma slightly for light-mode ink depth.
    for role in TokenRole::ALL {
        if role == TokenRole::Bg || locks.is_locked(role) {
            continue;
        }
        let old = palette.oklch(role);
        let chroma_scale = if is_dark { 1.0 } else { 0.94 };
        let target_lc = role.target_apca_lc(cfg.contrast);
        let adjusted = Oklch::new(old.l, old.c * chroma_scale, old.h);
        tokens[role.index()] = solve_lightness_for_apca(adjusted, bg_rgb, target_lc, is_dark);
    }

    DesignPalette::new(target_polarity, tokens)
}

/// Apply global dial nudges (chroma / contrast / warmth) smoothly to the current palette
/// while respecting locks, so the user sees immediate tactile response without scrambling hues.
pub fn retune_palette(
    palette: &DesignPalette,
    cfg: &GeneratorConfig,
    locks: &LockMask,
    chroma_delta: f64,
    warmth_delta: f64,
) -> DesignPalette {
    let is_dark = palette.polarity == Polarity::Dark;
    let mut tokens = palette.tokens;

    // Adjust canvas subtle warmth / contrast if unlocked
    if !locks.is_locked(TokenRole::Bg) {
        let mut bg = tokens[TokenRole::Bg.index()];
        if warmth_delta.abs() > 1e-6 {
            let target_h = if cfg.warmth >= 0.0 { 58.0 } else { 248.0 };
            let blend = warmth_delta.abs().clamp(0.0, 0.35);
            let shifted = bg
                .to_rgb()
                .mix_oklab(
                    Oklch::new(bg.l, (0.014 + cfg.warmth.abs() * 0.014).min(0.028), target_h)
                        .to_rgb(),
                    blend,
                )
                .to_oklch();
            bg.h = shifted.h;
            bg.c = shifted.c.clamp(0.005, 0.028);
        }
        let target_bg_l = if is_dark {
            0.22 - cfg.contrast * 0.055
        } else {
            0.942 + cfg.contrast * 0.036
        };
        bg.l = bg.l * 0.55 + target_bg_l * 0.45;
        tokens[TokenRole::Bg.index()] = bg.clamp_to_srgb_gamut();
    }

    let bg_rgb = tokens[TokenRole::Bg.index()].to_rgb();

    for role in TokenRole::ALL {
        if role == TokenRole::Bg || locks.is_locked(role) {
            continue;
        }
        let mut lch = tokens[role.index()];
        if role.is_chromatic() {
            let mult = (1.0 + chroma_delta * 1.4).clamp(0.65, 1.45);
            let max_c = 0.04 + cfg.chroma * 0.145;
            lch.c = (lch.c * mult).clamp(0.015, max_c.max(0.05));
        }
        let target_lc = role.target_apca_lc(cfg.contrast);
        tokens[role.index()] = solve_lightness_for_apca(lch, bg_rgb, target_lc, is_dark);
    }

    DesignPalette::new(palette.polarity, tokens)
}

fn build_candidate(
    rng: &mut Rng,
    cfg: &GeneratorConfig,
    existing: Option<&DesignPalette>,
    locks: &LockMask,
) -> DesignPalette {
    let is_dark = cfg.polarity == Polarity::Dark;

    // 1. Determine anchor hue & chroma gravity from any locked chromatic roles.
    let (anchor_hue, locked_chroma_avg) = infer_anchor_from_locks(rng, existing, locks);

    // 2. Build the 7 harmony hue slots according to the chosen strategy.
    let mut role_hues = generate_harmony_hues(cfg.strategy, anchor_hue, rng);

    // Lightly shuffle non-primary syntax slots so repeated rolls with the same strategy feel fresh.
    if cfg.strategy != HarmonyStrategy::MonochromeAccent {
        let perm = rng.range_usize(4);
        match perm {
            1 => role_hues.swap(0, 1),
            2 => role_hues.swap(2, 3),
            3 => {
                role_hues.swap(1, 4);
                role_hues.swap(3, 6);
            }
            _ => {}
        }
    }

    // 3. Determine neutral tint hue (subtly related to anchor hue or steered by warmth dial).
    let neutral_hue = if cfg.warmth.abs() > 0.15 {
        let warm_h = rng.range_f64(42.0, 72.0);
        let cool_h = rng.range_f64(225.0, 265.0);
        if cfg.warmth > 0.0 { warm_h } else { cool_h }
    } else {
        // Harmonize neutral with anchor or its quiet complement
        if rng.next_f64() < 0.65 {
            (anchor_hue + rng.range_f64(-24.0, 24.0)).rem_euclid(360.0)
        } else {
            (anchor_hue + 180.0 + rng.range_f64(-20.0, 20.0)).rem_euclid(360.0)
        }
    };

    // 4. Canvas (Bg)
    let bg_oklch = if let (Some(ex), true) = (existing, locks.is_locked(TokenRole::Bg)) {
        ex.oklch(TokenRole::Bg)
    } else {
        let bg_l = if is_dark {
            let base = 0.225 - cfg.contrast * 0.062;
            (base + rng.range_f64(-0.018, 0.018)).clamp(0.145, 0.255)
        } else {
            let base = 0.946 + cfg.contrast * 0.032;
            (base + rng.range_f64(-0.010, 0.010)).clamp(0.930, 0.985)
        };
        let bg_c = if is_dark {
            (0.008 + cfg.warmth.abs() * 0.010 + rng.range_f64(0.0, 0.013)).clamp(0.006, 0.026)
        } else {
            (0.005 + cfg.warmth.abs() * 0.008 + rng.range_f64(0.0, 0.010)).clamp(0.004, 0.020)
        };
        Oklch::new(bg_l, bg_c, neutral_hue).clamp_to_srgb_gamut()
    };
    let bg_rgb = bg_oklch.to_rgb();

    // 5. Primary Ink (Fg) — calm, high contrast, gently tinted
    let fg_oklch = if let (Some(ex), true) = (existing, locks.is_locked(TokenRole::Fg)) {
        ex.oklch(TokenRole::Fg)
    } else {
        let fg_c = rng.range_f64(0.008, 0.020);
        let fg_h = (neutral_hue + rng.range_f64(-20.0, 20.0)).rem_euclid(360.0);
        let target_lc = TokenRole::Fg.target_apca_lc(cfg.contrast) + rng.range_f64(-2.0, 2.0);
        solve_lightness_for_apca(Oklch::new(0.85, fg_c, fg_h), bg_rgb, target_lc, is_dark)
    };

    // 6. Comment — atmospheric, softly tinted, clearly recessed yet readable
    let comment_oklch = if let (Some(ex), true) = (existing, locks.is_locked(TokenRole::Comment)) {
        ex.oklch(TokenRole::Comment)
    } else {
        let cm_c = rng.range_f64(0.014, 0.036) * (0.7 + cfg.chroma * 0.6);
        let cm_h = if rng.next_f64() < 0.7 {
            neutral_hue
        } else {
            role_hues[2]
        };
        let target_lc = TokenRole::Comment.target_apca_lc(cfg.contrast) + rng.range_f64(-2.0, 2.5);
        solve_lightness_for_apca(Oklch::new(0.55, cm_c, cm_h), bg_rgb, target_lc, is_dark)
    };

    // 7. Syntax roles — chroma envelope tuned by dial (and locked color gravity if present)
    let base_chroma = match locked_chroma_avg {
        Some(lc) => (lc * 0.65 + (0.045 + cfg.chroma * 0.115) * 0.35).clamp(0.04, 0.175),
        None => (0.042 + cfg.chroma * 0.120).clamp(0.035, 0.175),
    };

    let mut tokens = [Oklch::new(0.5, 0.0, 0.0); 10];
    tokens[TokenRole::Bg.index()] = bg_oklch;
    tokens[TokenRole::Fg.index()] = fg_oklch;
    tokens[TokenRole::Comment.index()] = comment_oklch;

    // Role chroma multipliers establish visual hierarchy (accent & keyword slightly more present,
    // type/special more composed).
    let role_chroma_weights: [(TokenRole, f64); 7] = match cfg.strategy {
        HarmonyStrategy::MonochromeAccent => [
            (TokenRole::Keyword, 0.24),
            (TokenRole::Function, 0.32),
            (TokenRole::String, 0.85),
            (TokenRole::Type, 0.20),
            (TokenRole::Constant, 0.55),
            (TokenRole::Accent, 1.15),
            (TokenRole::Special, 0.42),
        ],
        _ => [
            (TokenRole::Keyword, 1.04),
            (TokenRole::Function, 0.98),
            (TokenRole::String, 0.90),
            (TokenRole::Type, 0.86),
            (TokenRole::Constant, 1.02),
            (TokenRole::Accent, 1.14),
            (TokenRole::Special, 0.94),
        ],
    };

    for (idx, &(role, weight)) in role_chroma_weights.iter().enumerate() {
        if let (Some(ex), true) = (existing, locks.is_locked(role)) {
            tokens[role.index()] = ex.oklch(role);
            continue;
        }
        let hue = role_hues[idx];
        let jitter = rng.range_f64(0.90, 1.10);
        let c = (base_chroma * weight * jitter).clamp(0.012, 0.195);
        let target_lc = role.target_apca_lc(cfg.contrast) + rng.range_f64(-3.0, 3.0);
        tokens[role.index()] =
            solve_lightness_for_apca(Oklch::new(0.68, c, hue), bg_rgb, target_lc, is_dark);
    }

    DesignPalette::new(cfg.polarity, tokens)
}

fn infer_anchor_from_locks(
    rng: &mut Rng,
    existing: Option<&DesignPalette>,
    locks: &LockMask,
) -> (f64, Option<f64>) {
    let Some(ex) = existing else {
        return (rng.range_f64(0.0, 360.0), None);
    };
    let mut sin_sum = 0.0;
    let mut cos_sum = 0.0;
    let mut chroma_sum = 0.0;
    let mut count = 0usize;

    for role in TokenRole::SYNTAX_ROLES {
        if locks.is_locked(role) {
            let lch = ex.oklch(role);
            let rad = lch.h.to_radians();
            sin_sum += rad.sin() * (lch.c + 0.02);
            cos_sum += rad.cos() * (lch.c + 0.02);
            chroma_sum += lch.c;
            count += 1;
        }
    }

    if count == 0 {
        // If only bg is locked and it has a tint, softly bias toward its hue half the time
        if locks.is_locked(TokenRole::Bg) && rng.next_f64() < 0.55 {
            let bg_h = ex.oklch(TokenRole::Bg).h;
            return ((bg_h + rng.range_f64(-45.0, 45.0)).rem_euclid(360.0), None);
        }
        return (rng.range_f64(0.0, 360.0), None);
    }

    let mean_h = sin_sum.atan2(cos_sum).to_degrees().rem_euclid(360.0);
    let anchor = (mean_h + rng.range_f64(-14.0, 14.0)).rem_euclid(360.0);
    (anchor, Some(chroma_sum / count as f64))
}

/// Produce 7 harmonized hues for `[Keyword, Function, String, Type, Constant, Accent, Special]`.
fn generate_harmony_hues(strategy: HarmonyStrategy, anchor: f64, rng: &mut Rng) -> [f64; 7] {
    let j = |r: &mut Rng, spread: f64| r.range_f64(-spread, spread);
    let h = |deg: f64| (anchor + deg).rem_euclid(360.0);

    match strategy {
        HarmonyStrategy::Analogous => [
            h(0.0 + j(rng, 6.0)),
            h(34.0 + j(rng, 8.0)),
            h(-36.0 + j(rng, 8.0)),
            h(68.0 + j(rng, 10.0)),
            h(-72.0 + j(rng, 10.0)),
            h(16.0 + j(rng, 8.0)),
            h(165.0 + j(rng, 14.0)), // quiet counterpoint for specials/macros
        ],
        HarmonyStrategy::SplitComplementary => [
            h(0.0 + j(rng, 6.0)),
            h(152.0 + j(rng, 8.0)),
            h(208.0 + j(rng, 8.0)),
            h(36.0 + j(rng, 8.0)),
            h(178.0 + j(rng, 10.0)),
            h(0.0 + j(rng, 10.0)),
            h(232.0 + j(rng, 10.0)),
        ],
        HarmonyStrategy::Triadic => [
            h(0.0 + j(rng, 6.0)),
            h(120.0 + j(rng, 8.0)),
            h(240.0 + j(rng, 8.0)),
            h(42.0 + j(rng, 8.0)),
            h(162.0 + j(rng, 8.0)),
            h(0.0 + j(rng, 8.0)),
            h(284.0 + j(rng, 10.0)),
        ],
        HarmonyStrategy::WarmCool => {
            // Pair a warm pole (~20..85°) with a cool pole (~195..275°).
            let warm = if (15.0..95.0).contains(&anchor) {
                anchor
            } else {
                25.0 + (anchor % 60.0)
            };
            let cool = (warm + 175.0 + j(rng, 18.0)).rem_euclid(360.0);
            [
                warm,
                cool,
                (warm + 36.0 + j(rng, 8.0)).rem_euclid(360.0),
                (cool - 32.0 + j(rng, 8.0)).rem_euclid(360.0),
                (warm - 24.0 + j(rng, 8.0)).rem_euclid(360.0),
                warm,
                (cool + 34.0 + j(rng, 10.0)).rem_euclid(360.0),
            ]
        }
        HarmonyStrategy::MonochromeAccent => {
            let accent = anchor;
            let whisper = (anchor + 150.0 + j(rng, 25.0)).rem_euclid(360.0);
            [
                accent,
                (accent + 12.0).rem_euclid(360.0),
                accent,
                (accent - 12.0).rem_euclid(360.0),
                whisper,
                accent,
                whisper,
            ]
        }
        HarmonyStrategy::TetradicSoft => [
            h(0.0 + j(rng, 6.0)),
            h(86.0 + j(rng, 8.0)),
            h(180.0 + j(rng, 8.0)),
            h(266.0 + j(rng, 8.0)),
            h(44.0 + j(rng, 8.0)),
            h(12.0 + j(rng, 8.0)),
            h(222.0 + j(rng, 8.0)),
        ],
    }
}

/// Evaluate perceptual quality of a candidate palette.
pub fn score_palette(palette: &DesignPalette, cfg: &GeneratorConfig) -> AestheticScore {
    let bg = palette.rgb(TokenRole::Bg);
    let mut score = 100.0;

    // 1. APCA legibility compliance across all non-bg roles
    let mut min_syntax_lc = f64::INFINITY;
    for role in TokenRole::ALL {
        if role == TokenRole::Bg {
            continue;
        }
        let lc = apca_lc(palette.rgb(role), bg).abs();
        let target = role.target_apca_lc(cfg.contrast);
        let diff = (lc - target).abs();
        score -= diff * 0.45;

        if role != TokenRole::Comment {
            min_syntax_lc = min_syntax_lc.min(lc);
            if lc < 52.0 {
                score -= (52.0 - lc) * 3.0;
            }
        } else if lc < 34.0 {
            score -= (34.0 - lc) * 2.5;
        }
    }

    // 2. Pairwise perceptual distinctness between core syntax roles
    let core = [
        TokenRole::Keyword,
        TokenRole::Function,
        TokenRole::String,
        TokenRole::Type,
        TokenRole::Constant,
    ];
    let mut min_de = f64::INFINITY;
    let mut sum_de = 0.0;
    let mut pairs = 0.0;
    for i in 0..core.len() {
        for j in (i + 1)..core.len() {
            let de = palette.rgb(core[i]).delta_e(palette.rgb(core[j]));
            min_de = min_de.min(de);
            sum_de += de;
            pairs += 1.0;
        }
    }
    let avg_de = sum_de / pairs;

    if cfg.strategy == HarmonyStrategy::MonochromeAccent {
        // Monochrome wants restraint: reward clean lightness/subtle separation without neon spread
        score += (min_de.min(0.10)) * 120.0;
    } else {
        // Reward clear distinction between syntax roles (sweet spot min_de ~ 0.09..0.18)
        score += (min_de.min(0.16)) * 180.0;
        score += (avg_de.min(0.24)) * 60.0;
        if min_de < 0.065 {
            score -= (0.065 - min_de) * 420.0;
        }
    }

    // 3. Chroma cohesion: avoid one glaring outlier next to muted accents
    let chromas: Vec<f64> = TokenRole::SYNTAX_ROLES
        .iter()
        .map(|&r| palette.oklch(r).c)
        .collect();
    let mean_c = chromas.iter().sum::<f64>() / chromas.len() as f64;
    let variance = chromas.iter().map(|c| (c - mean_c).powi(2)).sum::<f64>() / chromas.len() as f64;
    let std_c = variance.sqrt();
    if cfg.strategy != HarmonyStrategy::MonochromeAccent {
        // Penalize large chroma imbalance
        score -= (std_c - 0.025).max(0.0) * 160.0;
    }

    // 4. Hue spread bonus for non-mono strategies so keyword & string don't collide
    if cfg.strategy != HarmonyStrategy::MonochromeAccent {
        let kw_str = hue_distance(
            palette.oklch(TokenRole::Keyword).h,
            palette.oklch(TokenRole::String).h,
        );
        let kw_fn = hue_distance(
            palette.oklch(TokenRole::Keyword).h,
            palette.oklch(TokenRole::Function).h,
        );
        if kw_str < 22.0 {
            score -= (22.0 - kw_str) * 0.8;
        }
        if kw_fn < 22.0 {
            score -= (22.0 - kw_fn) * 0.8;
        }
    }

    AestheticScore {
        total: score,
        min_apca: if min_syntax_lc.is_finite() {
            min_syntax_lc
        } else {
            0.0
        },
        min_distinctness: if min_de.is_finite() { min_de } else { 0.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_generation_from_seed() {
        let cfg = GeneratorConfig::default();
        let locks = LockMask::default();
        let (p1, s1) = generate_palette(0xDEAD_BEEF, &cfg, None, &locks);
        let (p2, s2) = generate_palette(0xDEAD_BEEF, &cfg, None, &locks);
        assert_eq!(p1, p2);
        assert!((s1.total - s2.total).abs() < 1e-9);
    }

    #[test]
    fn locks_are_preserved_verbatim() {
        let cfg = GeneratorConfig::default();
        let (base, _) = generate_palette(42, &cfg, None, &LockMask::default());
        let mut locks = LockMask::default();
        locks.toggle(TokenRole::Keyword);
        locks.toggle(TokenRole::Bg);

        let (mutated, _) = generate_palette(9999, &cfg, Some(&base), &locks);
        assert_eq!(mutated.rgb(TokenRole::Keyword), base.rgb(TokenRole::Keyword));
        assert_eq!(mutated.rgb(TokenRole::Bg), base.rgb(TokenRole::Bg));
        assert_ne!(mutated.rgb(TokenRole::Function), base.rgb(TokenRole::Function));
    }

    #[test]
    fn all_strategies_meet_apca_legibility_dark_and_light() {
        for polarity in [Polarity::Dark, Polarity::Light] {
            for strategy in HarmonyStrategy::ALL {
                let cfg = GeneratorConfig {
                    polarity,
                    strategy,
                    ..GeneratorConfig::default()
                };
                let (pal, score) = generate_palette(123456, &cfg, None, &LockMask::default());
                assert!(
                    score.min_apca >= 54.0,
                    "Low APCA ({:.1}) for {:?} {:?}",
                    score.min_apca,
                    polarity,
                    strategy
                );
                let comment_lc =
                    apca_lc(pal.rgb(TokenRole::Comment), pal.rgb(TokenRole::Bg)).abs();
                assert!(
                    comment_lc >= 36.0,
                    "Low comment APCA ({comment_lc:.1}) for {:?} {:?}",
                    polarity,
                    strategy
                );
            }
        }
    }
}
