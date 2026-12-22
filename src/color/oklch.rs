//! Perceptual color math: sRGB <-> Linear RGB <-> Oklab <-> OKLCH,
//! hue-preserving chroma gamut mapping, Oklab mixing, and perceptual distance.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    /// Perceptual lightness in [0.0, 1.0].
    pub l: f64,
    /// Perceptual chroma >= 0.0 (typically 0.0..0.33 in sRGB).
    pub c: f64,
    /// Hue angle in degrees [0.0, 360.0).
    pub h: f64,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let hex = s.trim().trim_start_matches('#');
        if hex.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_oklab(self) -> Oklab {
        let lr = srgb_u8_to_linear(self.r);
        let lg = srgb_u8_to_linear(self.g);
        let lb = srgb_u8_to_linear(self.b);
        linear_srgb_to_oklab(lr, lg, lb)
    }

    pub fn to_oklch(self) -> Oklch {
        self.to_oklab().to_oklch()
    }

    pub fn to_ratatui(self) -> ratatui::style::Color {
        ratatui::style::Color::Rgb(self.r, self.g, self.b)
    }

    /// Mix two sRGB colors smoothly in perceptual Oklab space.
    /// `t = 0.0` returns `self`, `t = 1.0` returns `other`.
    pub fn mix_oklab(self, other: Rgb, t: f64) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let a = self.to_oklab();
        let b = other.to_oklab();
        let mixed = Oklab {
            l: a.l + (b.l - a.l) * t,
            a: a.a + (b.a - a.a) * t,
            b: a.b + (b.b - a.b) * t,
        };
        mixed.to_oklch().to_rgb()
    }

    /// Perceptual Euclidean distance in Oklab (typically 0.0..~0.5).
    pub fn delta_e(self, other: Rgb) -> f64 {
        self.to_oklab().delta_e(other.to_oklab())
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl Oklab {
    pub fn to_oklch(self) -> Oklch {
        let c = (self.a * self.a + self.b * self.b).sqrt();
        let h = if c < 1e-6 {
            0.0
        } else {
            self.b.atan2(self.a).to_degrees().rem_euclid(360.0)
        };
        Oklch {
            l: self.l.clamp(0.0, 1.0),
            c,
            h,
        }
    }

    pub fn delta_e(self, other: Oklab) -> f64 {
        let dl = self.l - other.l;
        let da = self.a - other.a;
        let db = self.b - other.b;
        (dl * dl + da * da + db * db).sqrt()
    }
}

impl Oklch {
    pub fn new(l: f64, c: f64, h: f64) -> Self {
        Self {
            l: l.clamp(0.0, 1.0),
            c: c.max(0.0),
            h: h.rem_euclid(360.0),
        }
    }

    pub fn to_oklab(self) -> Oklab {
        let rad = self.h.to_radians();
        Oklab {
            l: self.l,
            a: self.c * rad.cos(),
            b: self.c * rad.sin(),
        }
    }

    /// Hue-preserving gamut mapping into sRGB by binary-searching chroma
    /// when the requested `(l, c, h)` falls outside the sRGB cube.
    pub fn clamp_to_srgb_gamut(self) -> Oklch {
        let l = self.l.clamp(0.0, 1.0);
        let h = self.h.rem_euclid(360.0);
        if l <= 1e-6 || l >= 1.0 - 1e-6 || self.c <= 1e-6 {
            return Oklch { l, c: 0.0, h };
        }
        let candidate = Oklch {
            l,
            c: self.c.max(0.0),
            h,
        };
        if is_in_srgb_gamut(candidate.to_oklab()) {
            return candidate;
        }
        let max_c = max_chroma_in_gamut(l, h, self.c);
        Oklch { l, c: max_c, h }
    }

    /// Convert to sRGB using exact hue-preserving gamut mapping.
    pub fn to_rgb(self) -> Rgb {
        let mapped = self.clamp_to_srgb_gamut();
        let (lr, lg, lb) = oklab_to_linear_srgb(mapped.to_oklab());
        Rgb {
            r: linear_to_srgb_u8(lr),
            g: linear_to_srgb_u8(lg),
            b: linear_to_srgb_u8(lb),
        }
    }

    /// Maximum in-gamut chroma at this lightness and hue.
    pub fn max_chroma(l: f64, h: f64) -> f64 {
        let l = l.clamp(0.0, 1.0);
        if l <= 1e-6 || l >= 1.0 - 1e-6 {
            return 0.0;
        }
        max_chroma_in_gamut(l, h.rem_euclid(360.0), 0.40)
    }
}

/// Shortest angular distance between two hues in degrees [0.0, 180.0].
pub fn hue_distance(h1: f64, h2: f64) -> f64 {
    let diff = (h1 - h2).rem_euclid(360.0);
    diff.min(360.0 - diff)
}

fn srgb_u8_to_linear(v: u8) -> f64 {
    let c = (v as f64) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(c: f64) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn linear_srgb_to_oklab(r: f64, g: f64, b: f64) -> Oklab {
    let l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
    let m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
    let s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    Oklab {
        l: 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        a: 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        b: 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
    }
}

fn oklab_to_linear_srgb(lab: Oklab) -> (f64, f64, f64) {
    let l_ = lab.l + 0.3963377774 * lab.a + 0.2158037573 * lab.b;
    let m_ = lab.l - 0.1055613458 * lab.a - 0.0638541728 * lab.b;
    let s_ = lab.l - 0.0894841775 * lab.a - 1.2914855480 * lab.b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let b = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;
    (r, g, b)
}

fn is_in_srgb_gamut(lab: Oklab) -> bool {
    const EPS: f64 = 1e-6;
    let range = -EPS..=1.0 + EPS;
    let (r, g, b) = oklab_to_linear_srgb(lab);
    range.contains(&r) && range.contains(&g) && range.contains(&b)
}

fn max_chroma_in_gamut(l: f64, h: f64, upper: f64) -> f64 {
    let rad = h.to_radians();
    let cos_h = rad.cos();
    let sin_h = rad.sin();

    let mut lo = 0.0;
    let mut hi = upper;
    for _ in 0..20 {
        let mid = 0.5 * (lo + hi);
        let lab = Oklab {
            l,
            a: mid * cos_h,
            b: mid * sin_h,
        };
        if is_in_srgb_gamut(lab) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_srgb_oklch() {
        let samples = [
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(30, 34, 42),
            Rgb::new(224, 108, 117),
            Rgb::new(152, 195, 121),
            Rgb::new(97, 175, 239),
            Rgb::new(245, 241, 232),
        ];
        for rgb in samples {
            let back = rgb.to_oklch().to_rgb();
            assert!(
                (rgb.r as i16 - back.r as i16).abs() <= 1
                    && (rgb.g as i16 - back.g as i16).abs() <= 1
                    && (rgb.b as i16 - back.b as i16).abs() <= 1,
                "roundtrip mismatch: {rgb} -> {back}"
            );
        }
    }

    #[test]
    fn gamut_mapping_preserves_hue_and_lightness() {
        // Out-of-gamut intense cyan/blue
        let out = Oklch::new(0.75, 0.35, 240.0);
        let mapped = out.clamp_to_srgb_gamut();
        assert!((mapped.l - 0.75).abs() < 1e-6);
        assert!((mapped.h - 240.0).abs() < 1e-6);
        assert!(mapped.c < 0.35 && mapped.c > 0.05);
    }

    #[test]
    fn hex_parse_and_format() {
        let c = Rgb::from_hex("#1e222a").unwrap();
        assert_eq!(c, Rgb::new(0x1e, 0x22, 0x2a));
        assert_eq!(c.to_hex(), "#1e222a");
        assert!(Rgb::from_hex("xyz").is_none());
    }
}
