//! Perceptual contrast metrics:
//! - APCA W3 (0.0.98G-4g) signed lightness contrast Lc
//! - WCAG 2.1 relative luminance contrast ratio
//! - Binary-search lightness solver for guaranteed readable syntax tokens

use super::oklch::{Oklch, Rgb};

// APCA-W3 0.0.98G-4g constants
const R_CO: f64 = 0.2126729;
const G_CO: f64 = 0.7151522;
const B_CO: f64 = 0.0721750;
const MAIN_TRC: f64 = 2.4;

const BLK_THRS: f64 = 0.022;
const BLK_CLMP: f64 = 1.414;

const NORM_BG: f64 = 0.56;
const NORM_TXT: f64 = 0.57;
const REV_TXT: f64 = 0.62;
const REV_BG: f64 = 0.65;

const SCALE_BOW: f64 = 1.14;
const SCALE_WOB: f64 = 1.14;
const LO_BOW_OFFSET: f64 = 0.027;
const LO_WOB_OFFSET: f64 = 0.027;
const LO_CLIP: f64 = 0.1;
const DELTA_Y_MIN: f64 = 0.0005;

fn apca_luminance(rgb: Rgb) -> f64 {
    let r = (rgb.r as f64 / 255.0).powf(MAIN_TRC);
    let g = (rgb.g as f64 / 255.0).powf(MAIN_TRC);
    let b = (rgb.b as f64 / 255.0).powf(MAIN_TRC);
    let y = r * R_CO + g * G_CO + b * B_CO;
    if y < BLK_THRS {
        y + (BLK_THRS - y).powf(BLK_CLMP)
    } else {
        y
    }
}

/// Signed APCA Lc contrast for `text` rendered on `bg`.
/// - Positive: dark text on light background (BoW), up to ~+106.
/// - Negative: light text on dark background (WoB), down to ~-108.
pub fn apca_lc(text: Rgb, bg: Rgb) -> f64 {
    let y_txt = apca_luminance(text);
    let y_bg = apca_luminance(bg);

    if (y_bg - y_txt).abs() < DELTA_Y_MIN {
        return 0.0;
    }

    if y_bg > y_txt {
        // Dark text on light background (BoW)
        let sapc = (y_bg.powf(NORM_BG) - y_txt.powf(NORM_TXT)) * SCALE_BOW;
        if sapc < LO_CLIP {
            0.0
        } else {
            (sapc - LO_BOW_OFFSET) * 100.0
        }
    } else {
        // Light text on dark background (WoB)
        let sapc = (y_bg.powf(REV_BG) - y_txt.powf(REV_TXT)) * SCALE_WOB;
        if sapc > -LO_CLIP {
            0.0
        } else {
            (sapc + LO_WOB_OFFSET) * 100.0
        }
    }
}

/// WCAG 2.1 contrast ratio in [1.0, 21.0].
pub fn wcag_contrast(a: Rgb, b: Rgb) -> f64 {
    fn rel_lum(rgb: Rgb) -> f64 {
        fn lin(v: u8) -> f64 {
            let c = v as f64 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
    }

    let l1 = rel_lum(a);
    let l2 = rel_lum(b);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Solve for an OKLCH lightness `L` such that `|apca_lc(result, bg)|` hits `target_abs_lc`,
/// keeping hue intact and clamping chroma cleanly into the sRGB gamut.
///
/// If `prefer_lighter` is true (dark theme), searches `[bg_l, 0.98]`.
/// If `prefer_lighter` is false (light theme), searches `[0.08, bg_l]`.
pub fn solve_lightness_for_apca(
    color: Oklch,
    bg: Rgb,
    target_abs_lc: f64,
    prefer_lighter: bool,
) -> Oklch {
    let bg_l = bg.to_oklch().l;
    let target = target_abs_lc.clamp(10.0, 102.0);

    let (mut lo, mut hi) = if prefer_lighter {
        ((bg_l + 0.02).min(0.96), 0.985)
    } else {
        (0.08, (bg_l - 0.02).max(0.10))
    };

    for _ in 0..22 {
        let mid = 0.5 * (lo + hi);
        let cand = Oklch::new(mid, color.c, color.h).clamp_to_srgb_gamut();
        let lc = apca_lc(cand.to_rgb(), bg).abs();

        if prefer_lighter {
            if lc < target {
                lo = mid;
            } else {
                hi = mid;
            }
        } else if lc < target {
            hi = mid;
        } else {
            lo = mid;
        }
    }

    let final_l = if prefer_lighter { hi } else { lo };
    Oklch::new(final_l, color.c, color.h).clamp_to_srgb_gamut()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apca_extremes() {
        let bow = apca_lc(Rgb::new(0, 0, 0), Rgb::new(255, 255, 255));
        assert!(bow > 100.0 && bow < 107.0, "expected ~106, got {bow}");

        let wob = apca_lc(Rgb::new(255, 255, 255), Rgb::new(0, 0, 0));
        assert!(wob < -100.0 && wob > -109.0, "expected ~-108, got {wob}");

        let same = apca_lc(Rgb::new(40, 44, 52), Rgb::new(40, 44, 52));
        assert_eq!(same, 0.0);
    }

    #[test]
    fn wcag_extremes() {
        let ratio = wcag_contrast(Rgb::new(0, 0, 0), Rgb::new(255, 255, 255));
        assert!((ratio - 21.0).abs() < 0.01);
    }

    #[test]
    fn lightness_solver_hits_target_dark_and_light() {
        let dark_bg = Rgb::new(22, 24, 30);
        let solved = solve_lightness_for_apca(Oklch::new(0.5, 0.12, 35.0), dark_bg, 68.0, true);
        let lc = apca_lc(solved.to_rgb(), dark_bg).abs();
        assert!((lc - 68.0).abs() < 2.5, "dark target 68, got {lc}");

        let light_bg = Rgb::new(246, 243, 236);
        let solved_l = solve_lightness_for_apca(Oklch::new(0.5, 0.12, 240.0), light_bg, 68.0, false);
        let lc_l = apca_lc(solved_l.to_rgb(), light_bg).abs();
        assert!((lc_l - 68.0).abs() < 2.5, "light target 68, got {lc_l}");
    }
}
