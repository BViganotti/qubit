//! Typed errors for the core simulator.
//!
//! Every fallible public operation returns one of these values. Messages are
//! static where possible so error construction cannot allocate in hot paths.

use std::error::Error;
use std::fmt;

/// Errors produced while validating or simulating a quantum circuit.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreError {
    /// Requested qubit count is outside the supported range.
    QubitCount { requested: usize, max: usize },
    /// A statevector must describe at least one qubit.
    NoQubits,
    /// Amplitude vectors must have a power-of-two length.
    NotPowerOfTwo(usize),
    /// Amplitude vector length does not match the declared qubit count.
    StateLength { actual: usize, expected: usize },
    /// Amplitude vectors must not be empty.
    EmptyState,
    /// A statevector expected to be normalized was not.
    NotNormalized(f64),
    /// A floating point input was NaN or infinite.
    NonFinite(&'static str),
    /// Normalizing a zero vector is undefined.
    ZeroNorm,
    /// A qubit index does not exist in the circuit.
    QubitIndex { index: usize, num_qubits: usize },
    /// A gate referenced the same qubit more than once.
    DuplicateQubits,
    /// The gate name or arity is not supported.
    InvalidGate(&'static str),
    /// A gate parameter count or value is invalid.
    InvalidParameter(&'static str),
    /// The circuit has more operations than the hard cap.
    TooManyOps { count: usize, max: usize },
    /// The circuit has more classical bits than the hard cap.
    TooManyClbits { count: usize, max: usize },
    /// A classical bit index does not exist in the circuit.
    ClbitIndex { index: usize, num_clbits: usize },
    /// A measurement result could not be produced.
    MeasurementFailed,
    /// A simulation limit was exceeded.
    Limit(&'static str),
    /// An internal invariant was violated; this indicates a bug, not user input.
    Internal(&'static str),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QubitCount { requested, max } => {
                write!(f, "qubit count {requested} is outside 1..={max}")
            }
            Self::NoQubits => f.write_str("a circuit needs at least one qubit"),
            Self::NotPowerOfTwo(n) => write!(f, "state length {n} is not a power of two"),
            Self::StateLength { actual, expected } => {
                write!(f, "state length {actual} does not match expected {expected}")
            }
            Self::EmptyState => f.write_str("statevector is empty"),
            Self::NotNormalized(norm) => write!(f, "state norm {norm} is not 1"),
            Self::NonFinite(what) => write!(f, "{what} must be finite"),
            Self::ZeroNorm => f.write_str("cannot normalize a zero statevector"),
            Self::QubitIndex { index, num_qubits } => {
                write!(f, "qubit index {index} is outside 0..{num_qubits}")
            }
            Self::DuplicateQubits => f.write_str("a gate cannot target the same qubit twice"),
            Self::InvalidGate(reason) => write!(f, "invalid gate: {reason}"),
            Self::InvalidParameter(reason) => write!(f, "invalid parameter: {reason}"),
            Self::TooManyOps { count, max } => {
                write!(f, "circuit has {count} operations; limit is {max}")
            }
            Self::TooManyClbits { count, max } => {
                write!(f, "circuit has {count} classical bits; limit is {max}")
            }
            Self::ClbitIndex { index, num_clbits } => {
                write!(f, "classical bit index {index} is outside 0..{num_clbits}")
            }
            Self::MeasurementFailed => f.write_str("measurement could not be sampled"),
            Self::Limit(what) => write!(f, "limit exceeded: {what}"),
            Self::Internal(what) => write!(f, "internal invariant failed: {what}"),
        }
    }
}

impl Error for CoreError {}

/// Convenient result alias for core operations.
pub type CoreResult<T> = Result<T, CoreError>;
