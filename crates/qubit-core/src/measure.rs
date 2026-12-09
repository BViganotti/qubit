//! Measurement outcomes and classical result histograms.

use crate::error::{CoreError, CoreResult};
use std::collections::BTreeMap;
use std::fmt;

/// A single qubit measurement record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasurementOutcome {
    /// Measured qubit.
    pub qubit: usize,
    /// Observed bit.
    pub value: u8,
    /// Probability of `1` immediately before the measurement.
    pub probability_one: f64,
}

impl MeasurementOutcome {
    /// Constructs a record, validating the bit value.
    pub fn new(qubit: usize, value: u8, probability_one: f64) -> CoreResult<Self> {
        if value > 1 {
            return Err(CoreError::MeasurementFailed);
        }
        if !probability_one.is_finite() || !(0.0..=1.0).contains(&probability_one) {
            return Err(CoreError::NonFinite("measurement probability"));
        }
        Ok(Self {
            qubit,
            value,
            probability_one,
        })
    }
}

/// Deterministic classical-bit histogram.
///
/// Keys treat classical bit 0 as the least significant bit. At most 64
/// classical bits can be represented in a key; circuits enforce a smaller cap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Histogram {
    counts: BTreeMap<u64, u64>,
    total: u64,
}

impl Histogram {
    /// Creates an empty histogram.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one occurrence of a key, saturating at `u64::MAX`.
    pub fn record(&mut self, key: u64) {
        self.add(key, 1);
    }

    /// Adds `count` occurrences, saturating both the bucket and total.
    pub fn add(&mut self, key: u64, count: u64) {
        if count == 0 {
            return;
        }
        let bucket = self.counts.entry(key).or_insert(0);
        *bucket = bucket.saturating_add(count);
        self.total = self.total.saturating_add(count);
    }

    /// Adds every key from a slice.
    pub fn extend(&mut self, keys: &[u64]) {
        for &key in keys {
            self.record(key);
        }
    }

    /// Merges another histogram.
    pub fn merge(&mut self, other: &Self) {
        for (&key, &count) in &other.counts {
            self.add(key, count);
        }
    }

    /// Total number of samples.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.total
    }

    /// Number of distinct observed keys.
    #[must_use]
    pub fn distinct(&self) -> usize {
        self.counts.len()
    }

    /// Count for one key.
    #[must_use]
    pub fn count(&self, key: u64) -> u64 {
        self.counts.get(&key).copied().unwrap_or(0)
    }

    /// Empirical probability for one key.
    #[must_use]
    pub fn probability(&self, key: u64) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.count(key) as f64 / self.total as f64
        }
    }

    /// Iterates `(key, count)` in ascending key order.
    pub fn iter(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.counts.iter().map(|(&key, &count)| (key, count))
    }

    /// Returns sorted `(key, empirical probability)` pairs.
    #[must_use]
    pub fn probabilities(&self) -> Vec<(u64, f64)> {
        self.iter()
            .map(|(key, count)| {
                let p = if self.total == 0 {
                    0.0
                } else {
                    count as f64 / self.total as f64
                };
                (key, p)
            })
            .collect()
    }

    /// Returns the most frequent key, breaking ties by the smaller key.
    #[must_use]
    pub fn most_common(&self) -> Option<(u64, u64)> {
        self.counts
            .iter()
            .max_by(|(ka, ca), (kb, cb)| ca.cmp(cb).then_with(|| kb.cmp(ka)))
            .map(|(&key, &count)| (key, count))
    }

    /// Renders a key as a fixed-width bit string, qubit 0 on the right.
    #[must_use]
    pub fn format_key(key: u64, width: usize) -> String {
        let width = width.clamp(1, 64);
        let mut out = String::with_capacity(width);
        for bit in (0..width).rev() {
            out.push(if key & (1u64 << bit) != 0 { '1' } else { '0' });
        }
        out
    }

    /// Shannon entropy of the empirical distribution in bits.
    #[must_use]
    pub fn entropy(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        let total = self.total as f64;
        -self
            .counts
            .values()
            .map(|&count| {
                let p = count as f64 / total;
                p * p.log2()
            })
            .sum::<f64>()
    }
}

impl fmt::Display for Histogram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Histogram(total={}, distinct={})", self.total, self.distinct())
    }
}

/// Builds a binary key from classical bits. Bit 0 is least significant.
#[must_use]
pub fn bits_to_key(bits: &[u8]) -> u64 {
    let mut key = 0u64;
    for (index, &bit) in bits.iter().take(64).enumerate() {
        if bit & 1 != 0 {
            key |= 1u64 << index;
        }
    }
    key
}

/// Extracts classical bits from a key. Bit 0 is least significant.
#[must_use]
pub fn key_to_bits(key: u64, width: usize) -> Vec<u8> {
    (0..width.min(64))
        .map(|index| ((key >> index) & 1) as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_counts_and_probabilities() {
        let mut h = Histogram::new();
        assert_eq!(h.total(), 0);
        assert_eq!(h.probability(0), 0.0);
        assert!(h.most_common().is_none());
        h.extend(&[0, 0, 1, 3]);
        assert_eq!(h.total(), 4);
        assert_eq!(h.distinct(), 3);
        assert_eq!(h.count(0), 2);
        assert!((h.probability(0) - 0.5).abs() < 1e-12);
        assert_eq!(h.most_common(), Some((0, 2)));
        let probabilities = h.probabilities();
        assert!((probabilities.iter().map(|(_, p)| p).sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn histogram_is_sorted_and_mergeable() {
        let mut a = Histogram::new();
        a.extend(&[4, 1, 2, 1]);
        let keys: Vec<_> = a.iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec![1, 2, 4]);
        let mut b = Histogram::new();
        b.extend(&[1, 9]);
        a.merge(&b);
        assert_eq!(a.total(), 6);
        assert_eq!(a.count(1), 3);
        assert_eq!(a.count(9), 1);
    }

    #[test]
    fn saturation_does_not_overflow() {
        let mut h = Histogram::new();
        h.add(1, u64::MAX);
        h.add(1, 10);
        assert_eq!(h.total(), u64::MAX);
        assert_eq!(h.count(1), u64::MAX);
        h.record(2);
        assert_eq!(h.total(), u64::MAX);
    }

    #[test]
    fn zero_counts_are_ignored() {
        let mut h = Histogram::new();
        h.add(5, 0);
        assert_eq!(h.total(), 0);
        assert_eq!(h.distinct(), 0);
    }

    #[test]
    fn formatting_and_bit_helpers() {
        assert_eq!(Histogram::format_key(0b1010, 4), "1010");
        assert_eq!(Histogram::format_key(0b1010, 8), "00001010");
        assert_eq!(Histogram::format_key(1, 0), "1");
        assert_eq!(bits_to_key(&[1, 0, 1]), 5);
        assert_eq!(key_to_bits(5, 3), vec![1, 0, 1]);
        assert_eq!(bits_to_key(&[1; 70]), bits_to_key(&[1; 64]));
    }

    #[test]
    fn entropy_bounds() {
        let mut h = Histogram::new();
        h.extend(&[0; 100]);
        assert!(h.entropy().abs() < 1e-12);
        let mut u = Histogram::new();
        u.extend(&[0, 1, 2, 3]);
        assert!((u.entropy() - 2.0).abs() < 1e-12);
        assert_eq!(Histogram::new().entropy(), 0.0);
    }

    #[test]
    fn outcome_validation() {
        assert!(MeasurementOutcome::new(0, 0, 0.5).is_ok());
        assert!(MeasurementOutcome::new(0, 2, 0.5).is_err());
        assert!(MeasurementOutcome::new(0, 0, f64::NAN).is_err());
        assert!(MeasurementOutcome::new(0, 0, 1.1).is_err());
    }

    #[test]
    fn display_is_stable() {
        let mut h = Histogram::new();
        h.extend(&[0, 1]);
        assert_eq!(format!("{h}"), "Histogram(total=2, distinct=2)");
    }
}
