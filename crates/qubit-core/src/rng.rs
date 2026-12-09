//! Deterministic pseudo-random numbers for measurement and noise.
//!
//! Qubit uses SplitMix64: tiny, fast, and fully specified here. It is not a
//! cryptographic generator, but circuit simulation only needs reproducible,
//! uniformly distributed bits. Seeds are explicit so every result can be
//! replayed exactly.

/// A deterministic SplitMix64 generator.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Creates a generator from an explicit 64-bit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Creates an independent stream derived from this generator's state.
    ///
    /// The caller's stream is advanced, so sibling streams never repeat.
    pub fn fork(&mut self) -> Self {
        Self::new(self.next_u64())
    }

    /// Returns the next 64-bit word.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a uniformly distributed `f64` in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        // 53 significand bits; exact in f64 and strictly below 1.
        ((self.next_u64() >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
    }

    /// Returns a uniform integer in `[0, n)` using rejection sampling.
    ///
    /// Returns 0 for `n == 0`; callers that need a non-empty range validate it.
    pub fn next_below(&mut self, n: u64) -> u64 {
        if n <= 1 {
            return 0;
        }
        let zone = u64::MAX - (u64::MAX % n);
        loop {
            let value = self.next_u64();
            if value < zone {
                return value % n;
            }
        }
    }

    /// Returns `true` with probability `p`, clamped to `[0, 1]`.
    pub fn bernoulli(&mut self, p: f64) -> bool {
        if p <= 0.0 {
            return false;
        }
        if p >= 1.0 {
            return true;
        }
        self.next_f64() < p
    }

    /// Returns the current internal state (useful for trace diagnostics).
    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_for_same_seed() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = Rng::new(1);
        let mut b = Rng::new(2);
        let mut equal = 0;
        for _ in 0..64 {
            if a.next_u64() == b.next_u64() {
                equal += 1;
            }
        }
        assert!(equal < 4);
    }

    #[test]
    fn floats_are_in_unit_interval() {
        let mut rng = Rng::new(7);
        for _ in 0..1000 {
            let x = rng.next_f64();
            assert!((0.0..1.0).contains(&x));
        }
    }

    #[test]
    fn bounded_values_are_in_range() {
        let mut rng = Rng::new(9);
        for n in 1..100 {
            for _ in 0..20 {
                assert!(rng.next_below(n) < n);
            }
        }
        assert_eq!(rng.next_below(0), 0);
        assert_eq!(rng.next_below(1), 0);
    }

    #[test]
    fn bounded_values_cover_range() {
        let mut rng = Rng::new(1234);
        let mut seen = [false; 7];
        for _ in 0..1000 {
            seen[rng.next_below(7) as usize] = true;
        }
        assert!(seen.iter().all(|x| *x));
    }

    #[test]
    fn bernoulli_edges() {
        let mut rng = Rng::new(5);
        for _ in 0..100 {
            assert!(!rng.bernoulli(0.0));
            assert!(rng.bernoulli(1.0));
            assert!(!rng.bernoulli(-1.0));
            assert!(rng.bernoulli(2.0));
        }
    }

    #[test]
    fn fork_advances_parent_and_differs() {
        let mut parent = Rng::new(33);
        let mut child = parent.fork();
        assert_ne!(child.next_u64(), parent.next_u64());
    }

    #[test]
    fn state_is_observable() {
        let mut rng = Rng::new(0);
        assert_eq!(rng.state(), 0);
        rng.next_u64();
        assert_ne!(rng.state(), 0);
    }
}
