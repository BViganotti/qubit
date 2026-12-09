//! Minimal complex-number type used by the statevector simulator.
//!
//! Qubit deliberately does not depend on a numeric crate. The implementation is
//! a plain pair of `f64`s with the operations needed by gate algebra and
//! diagnostics. Division by an exact zero yields a non-finite pair and is
//! rejected at simulation boundaries; [`Complex::try_div`] is available when a
//! caller wants to detect it immediately.

use std::fmt;
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

/// A complex number with `f64` components.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    /// Real component.
    pub re: f64,
    /// Imaginary component.
    pub im: f64,
}

impl Complex {
    /// The additive identity.
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };
    /// The multiplicative identity.
    pub const ONE: Self = Self { re: 1.0, im: 0.0 };
    /// The imaginary unit.
    pub const I: Self = Self { re: 0.0, im: 1.0 };

    /// Constructs a complex number.
    #[must_use]
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Constructs a purely real complex number.
    #[must_use]
    pub const fn real(re: f64) -> Self {
        Self { re, im: 0.0 }
    }

    /// Constructs a purely imaginary complex number.
    #[must_use]
    pub const fn imaginary(im: f64) -> Self {
        Self { re: 0.0, im }
    }

    /// Constructs `r * (cos theta + i sin theta)`.
    #[must_use]
    pub fn from_polar(r: f64, theta: f64) -> Self {
        Self::new(r * theta.cos(), r * theta.sin())
    }

    /// Returns the sum.
    #[must_use]
    pub fn add(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }

    /// Returns the difference.
    #[must_use]
    pub fn sub(self, other: Self) -> Self {
        Self::new(self.re - other.re, self.im - other.im)
    }

    /// Returns the product.
    #[must_use]
    pub fn mul(self, other: Self) -> Self {
        Self::new(
            self.re * other.re - self.im * other.im,
            self.re * other.im + self.im * other.re,
        )
    }

    /// Returns the quotient as a pair that may be non-finite when `other` is
    /// exactly zero. Use [`Complex::try_div`] to reject that case.
    #[must_use]
    pub fn div(self, other: Self) -> Self {
        let denom = other.norm_sqr();
        if denom == 0.0 {
            return Self::new(f64::NAN, f64::NAN);
        }
        Self::new(
            (self.re * other.re + self.im * other.im) / denom,
            (self.im * other.re - self.re * other.im) / denom,
        )
    }

    /// Returns `None` when `other` is zero or the result is non-finite.
    #[must_use]
    pub fn try_div(self, other: Self) -> Option<Self> {
        if other.re == 0.0 && other.im == 0.0 {
            return None;
        }
        let value = self.div(other);
        value.is_finite().then_some(value)
    }

    /// Returns the additive inverse.
    #[must_use]
    pub fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }

    /// Returns the complex conjugate.
    #[must_use]
    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    /// Returns the squared magnitude.
    #[must_use]
    pub fn norm_sqr(self) -> f64 {
        self.re.mul_add(self.re, self.im * self.im)
    }

    /// Returns the magnitude.
    #[must_use]
    pub fn abs(self) -> f64 {
        self.norm_sqr().sqrt()
    }

    /// Returns the phase angle in radians.
    #[must_use]
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    /// Returns the reciprocal, or `None` for an exact zero.
    #[must_use]
    pub fn inv(self) -> Option<Self> {
        Self::ONE.try_div(self)
    }

    /// Multiplies both components by a real scalar.
    #[must_use]
    pub fn scale(self, factor: f64) -> Self {
        Self::new(self.re * factor, self.im * factor)
    }

    /// Returns `e^{i theta}`.
    #[must_use]
    pub fn exp_i(theta: f64) -> Self {
        Self::new(theta.cos(), theta.sin())
    }

    /// Returns `self * e^{i theta}`.
    #[must_use]
    pub fn mul_exp_i(self, theta: f64) -> Self {
        self.mul(Self::exp_i(theta))
    }

    /// Returns true when both components are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    /// Returns true when both components are within `eps` of zero.
    #[must_use]
    pub fn is_near_zero(self, eps: f64) -> bool {
        self.norm_sqr().sqrt() <= eps
    }

    /// Approximate component-wise equality with an absolute tolerance.
    #[must_use]
    pub fn approx_eq(self, other: Self, eps: f64) -> bool {
        (self.re - other.re).abs() <= eps && (self.im - other.im).abs() <= eps
    }

    /// Returns `(re, im)` for serialization.
    #[must_use]
    pub fn pair(self) -> (f64, f64) {
        (self.re, self.im)
    }
}

impl Add for Complex {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Complex::add(self, rhs)
    }
}

impl AddAssign for Complex {
    fn add_assign(&mut self, rhs: Self) {
        *self = self.add(rhs);
    }
}

impl Sub for Complex {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Complex::sub(self, rhs)
    }
}

impl SubAssign for Complex {
    fn sub_assign(&mut self, rhs: Self) {
        *self = self.sub(rhs);
    }
}

impl Mul for Complex {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        Complex::mul(self, rhs)
    }
}

impl MulAssign for Complex {
    fn mul_assign(&mut self, rhs: Self) {
        *self = self.mul(rhs);
    }
}

impl Div for Complex {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        Complex::div(self, rhs)
    }
}

impl DivAssign for Complex {
    fn div_assign(&mut self, rhs: Self) {
        *self = self.div(rhs);
    }
}

impl Neg for Complex {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Complex::neg(self)
    }
}

impl From<f64> for Complex {
    fn from(value: f64) -> Self {
        Self::real(value)
    }
}

impl From<f32> for Complex {
    fn from(value: f32) -> Self {
        Self::real(f64::from(value))
    }
}

impl fmt::Display for Complex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.im == 0.0 {
            write!(f, "{:.6}", self.re)
        } else if self.re == 0.0 {
            write!(f, "{:.6}i", self.im)
        } else if self.im < 0.0 {
            write!(f, "{:.6}-{:.6}i", self.re, -self.im)
        } else {
            write!(f, "{:.6}+{:.6}i", self.re, self.im)
        }
    }
}

/// Component-wise approximate equality for amplitude slices.
#[must_use]
pub fn slices_approx_eq(a: &[Complex], b: &[Complex], eps: f64) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.approx_eq(*y, eps))
}

/// Computes the inner product `<a|b>` without allocating.
#[must_use]
pub fn inner_product(a: &[Complex], b: &[Complex]) -> Complex {
    let n = a.len().min(b.len());
    let mut sum = Complex::ZERO;
    for i in 0..n {
        sum += a[i].conj().mul(b[i]);
    }
    sum
}

/// Maximum absolute difference between two complex slices.
#[must_use]
pub fn max_abs_diff(a: &[Complex], b: &[Complex]) -> f64 {
    let n = a.len().max(b.len());
    let mut worst = 0.0_f64;
    for i in 0..n {
        let diff = match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) => (*x - *y).abs(),
            (Some(x), None) | (None, Some(x)) => x.abs(),
            (None, None) => 0.0,
        };
        if diff > worst {
            worst = diff;
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: Complex, b: Complex) {
        assert!(
            a.approx_eq(b, 1e-12),
            "expected {b:?}, got {a:?} (difference {})",
            (a - b).abs()
        );
    }

    #[test]
    fn constants_and_constructors() {
        assert_eq!(Complex::ZERO.pair(), (0.0, 0.0));
        assert_eq!(Complex::ONE.pair(), (1.0, 0.0));
        assert_eq!(Complex::I.pair(), (0.0, 1.0));
        assert_eq!(Complex::real(2.5).pair(), (2.5, 0.0));
        assert_eq!(Complex::imaginary(-3.0).pair(), (0.0, -3.0));
    }

    #[test]
    fn from_polar_round_trip() {
        let z = Complex::from_polar(2.0, 0.7);
        assert!((z.abs() - 2.0).abs() < 1e-12);
        assert!((z.arg() - 0.7).abs() < 1e-12);
    }

    #[test]
    fn arithmetic() {
        let a = Complex::new(1.0, 2.0);
        let b = Complex::new(3.0, -4.0);
        approx(a + b, Complex::new(4.0, -2.0));
        approx(a - b, Complex::new(-2.0, 6.0));
        approx(a * b, Complex::new(11.0, 2.0));
        approx((a * b) / b, a);
        approx(-a, Complex::new(-1.0, -2.0));
    }

    #[test]
    fn operator_traits_match_methods() {
        let a = Complex::new(0.5, -1.25);
        let b = Complex::new(-2.0, 0.75);
        assert_eq!(a + b, a.add(b));
        assert_eq!(a - b, a.sub(b));
        assert_eq!(a * b, a.mul(b));
        assert_eq!(a / b, a.div(b));
        assert_eq!(-a, a.neg());
        let mut c = a;
        c += b;
        assert_eq!(c, a + b);
        c -= b;
        assert_eq!(c, a);
        c *= b;
        assert_eq!(c, a * b);
        c /= b;
        assert!(c.approx_eq(a, 1e-12));
    }

    #[test]
    fn conjugate_and_norm() {
        let z = Complex::new(3.0, 4.0);
        assert_eq!(z.conj(), Complex::new(3.0, -4.0));
        assert!((z.norm_sqr() - 25.0).abs() < 1e-12);
        assert!((z.abs() - 5.0).abs() < 1e-12);
        assert!(z.mul(z.conj()).approx_eq(Complex::real(25.0), 1e-12));
    }

    #[test]
    fn division_by_zero_is_rejected_cleanly() {
        let z = Complex::real(1.0);
        assert!(z.try_div(Complex::ZERO).is_none());
        assert!(!z.div(Complex::ZERO).is_finite());
        assert!(z.inv().is_some());
        assert!(Complex::ZERO.inv().is_none());
    }

    #[test]
    fn exp_i_is_unit_and_periodic() {
        for k in -4..=4 {
            let theta = std::f64::consts::PI * f64::from(k) / 2.0;
            let z = Complex::exp_i(theta);
            assert!((z.abs() - 1.0).abs() < 1e-12);
        }
        assert!(Complex::exp_i(0.0).approx_eq(Complex::ONE, 1e-15));
        assert!((Complex::exp_i(std::f64::consts::FRAC_PI_2) - Complex::I).abs() < 1e-12);
    }

    #[test]
    fn mul_exp_i_matches_mul() {
        let z = Complex::new(1.2, -0.8);
        let theta = 1.234;
        approx(z.mul_exp_i(theta), z * Complex::exp_i(theta));
    }

    #[test]
    fn approx_and_near_zero() {
        assert!(Complex::new(0.0, 0.0).is_near_zero(1e-9));
        assert!(!Complex::new(1e-3, 0.0).is_near_zero(1e-4));
        assert!(Complex::new(1.0, 2.0).approx_eq(Complex::new(1.000001, 2.0), 1e-5));
    }

    #[test]
    fn finite_checks() {
        assert!(Complex::ONE.is_finite());
        assert!(!Complex::new(f64::NAN, 0.0).is_finite());
        assert!(!Complex::new(0.0, f64::INFINITY).is_finite());
    }

    #[test]
    fn slice_helpers() {
        let a = [Complex::ONE, Complex::I];
        let b = [Complex::new(1.0, 1e-13), Complex::I];
        assert!(slices_approx_eq(&a, &b, 1e-12));
        assert!(!slices_approx_eq(&a, &b, 1e-14));
        assert!(max_abs_diff(&a, &b) < 1e-12);
        assert!(max_abs_diff(&a, &[]).abs() > 0.9);
        approx(inner_product(&a, &a), Complex::real(2.0));
        approx(inner_product(&a, &b), Complex::real(2.0));
    }

    #[test]
    fn display_formats() {
        assert_eq!(format!("{}", Complex::real(1.5)), "1.500000");
        assert_eq!(format!("{}", Complex::imaginary(2.0)), "2.000000i");
        assert_eq!(format!("{}", Complex::new(1.0, -2.0)), "1.000000-2.000000i");
        assert_eq!(format!("{}", Complex::new(1.0, 2.0)), "1.000000+2.000000i");
    }
}
