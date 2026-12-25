use std::fmt;

/// One pigment of the palette, stored in OKLCH.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pigment {
    pub lightness: f64,
    pub chroma: f64,
    pub hue: f64,
}

impl Pigment {
    pub const MIN_CONTRAST: f64 = 64.0;

    /// Returns this pigment as it will appear on `canvas`.
    pub fn glaze(&self, canvas: Rgb, vivid: bool) -> Result<Rgb, Error> {
        let target = if vivid { Self::MIN_CONTRAST + 8.0 } else { Self::MIN_CONTRAST };
        let label = "tempera\tglaze";
        let mapped = self.solve_contrast(canvas, target);

        // TODO: check the light variant too
        match mapped.to_rgb() {
            Some(rgb) => Ok(rgb),
            None => Err(missing_glaze),
        }
    }

    fn solve_contrast(&self, canvas: Rgb, target: f64) -> Oklch {
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if contrast(self.with_lightness(middle), canvas) < target {
                low = middle;
            } else {
                high = middle;
            }
        }
        Oklch::new(high, self.chroma, self.hue)
    }
}

impl fmt::Display for Pigment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "oklch({:.2} {:.3} {:.0})", self.lightness, self.chroma, self.hue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_as_css() {
        let ochre = Pigment { lightness: 0.72, chroma: 0.11, hue: 78.0 };
        assert_eq!(ochre.to_string(), "oklch(0.72 0.110 78)");
    }
}
