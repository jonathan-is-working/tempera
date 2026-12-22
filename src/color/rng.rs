//! Deterministic, lightweight SplitMix64 PRNG for reproducible palette generation.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform f64 in [0.0, 1.0).
    pub fn next_f64(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / ((1u64 << 53) as f64);
        ((self.next_u64() >> 11) as f64) * SCALE
    }

    /// Uniform f64 in [min, max).
    pub fn range_f64(&mut self, min: f64, max: f64) -> f64 {
        min + self.next_f64() * (max - min)
    }

    /// Uniform usize in [0, len).
    pub fn range_usize(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % len
    }

    /// Derive an independent child stream from a salt.
    pub fn fork(&self, salt: u64) -> Self {
        let mut mixed = Self::new(self.state ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        let _ = mixed.next_u64();
        mixed
    }
}

/// Generate a fresh entropy seed from system time + pointer mix.
pub fn random_seed() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0xCAFE_BABE_1234_5678);
    let mut r = Rng::new(nanos ^ 0xA5A5_5A5A_F00D_BEEF);
    // Mask to 32-bit hex-friendly seed (8 hex chars) for easy human sharing & typing.
    r.next_u64() & 0xFFFF_FFFF
}
