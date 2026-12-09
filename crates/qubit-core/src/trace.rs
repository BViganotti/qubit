//! Deterministic trace hashing.
//!
//! A trace hash chains the initial state, every operation description, every
//! measured bit and every post-step state. It lets the Studio (and tests)
//! detect non-determinism without shipping a cryptographic hash dependency.

use crate::complex::Complex;
use std::fmt;

/// A 64-bit FNV-1a style chained hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceHash(u64);

impl TraceHash {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    /// Creates an empty hash.
    #[must_use]
    pub const fn new() -> Self {
        Self(Self::OFFSET)
    }

    /// Returns the raw 64-bit value.
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }

    /// Hashes an arbitrary byte slice.
    pub fn mix_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    /// Hashes a string with a separator to avoid concatenation ambiguity.
    pub fn mix_str(&mut self, value: &str) {
        self.mix_u64(value.len() as u64);
        self.mix_bytes(value.as_bytes());
    }

    /// Hashes a 64-bit word.
    pub fn mix_u64(&mut self, value: u64) {
        self.mix_bytes(&value.to_le_bytes());
    }

    /// Hashes a signed measurement result without sign extension surprises.
    pub fn mix_i64(&mut self, value: i64) {
        self.mix_u64(value as u64);
    }

    /// Hashes a complex amplitude, including non-finite sentinels.
    pub fn mix_complex(&mut self, value: Complex) {
        self.mix_u64(value.re.to_bits());
        self.mix_u64(value.im.to_bits());
    }

    /// Hashes a full statevector including its length.
    pub fn mix_state(&mut self, amplitudes: &[Complex]) {
        self.mix_u64(amplitudes.len() as u64);
        for amplitude in amplitudes {
            self.mix_complex(*amplitude);
        }
    }

    /// Produces a new hash by chaining one byte slice.
    #[must_use]
    pub fn chain(mut self, bytes: &[u8]) -> Self {
        self.mix_bytes(bytes);
        self
    }
}

impl Default for TraceHash {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for TraceHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_hash_is_stable() {
        assert_eq!(TraceHash::new().value(), 0xcbf2_9ce4_8422_2325);
        assert_eq!(TraceHash::new(), TraceHash::default());
        assert_eq!(format!("{}", TraceHash::new()), "cbf29ce484222325");
    }

    #[test]
    fn same_input_same_hash() {
        let mut a = TraceHash::new();
        let mut b = TraceHash::new();
        a.mix_str("h q[0]");
        b.mix_str("h q[0]");
        assert_eq!(a, b);
    }

    #[test]
    fn different_inputs_differ() {
        let mut a = TraceHash::new();
        a.mix_str("x");
        let mut b = TraceHash::new();
        b.mix_str("y");
        assert_ne!(a, b);
        let mut c = TraceHash::new();
        c.mix_u64(1);
        let mut d = TraceHash::new();
        d.mix_u64(2);
        assert_ne!(c, d);
    }

    #[test]
    fn separators_prevent_concatenation_collisions() {
        let mut a = TraceHash::new();
        a.mix_str("ab");
        a.mix_str("c");
        let mut b = TraceHash::new();
        b.mix_str("a");
        b.mix_str("bc");
        assert_ne!(a, b);
    }

    #[test]
    fn state_and_complex_are_hashed() {
        let mut a = TraceHash::new();
        a.mix_state(&[Complex::new(0.5, -0.5), Complex::new(0.5, 0.5)]);
        let mut b = TraceHash::new();
        b.mix_state(&[Complex::new(0.5, 0.5), Complex::new(0.5, -0.5)]);
        assert_ne!(a, b);
    }

    #[test]
    fn chain_changes_value() {
        let base = TraceHash::new();
        let chained = base.chain(b"step");
        assert_ne!(base, chained);
        assert_eq!(chained.value(), base.chain(b"step").value());
    }
}
