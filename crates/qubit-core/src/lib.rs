//! Core quantum simulation primitives for Qubit.
//!
//! The crate is intentionally dependency-free: complex arithmetic, statevector
//! evolution, gate matrices, measurement and deterministic randomness all live
//! here. All public entry points validate their inputs and return [`CoreError`]
//! rather than panicking.

#![forbid(unsafe_code)]

pub mod circuit;
pub mod complex;
pub mod error;
pub mod gates;
pub mod measure;
pub mod rng;
pub mod state;
pub mod trace;

pub use circuit::{Circuit, CircuitOp, Simulation, StepSnapshot};
pub use complex::Complex;
pub use error::{CoreError, CoreResult};
pub use gates::{Gate, GateKind, GateMatrix, UnitarityReport};
pub use measure::{Histogram, MeasurementOutcome};
pub use rng::Rng;
pub use state::{StateVector, MAX_QUBITS};
pub use trace::TraceHash;

/// Library version reported by the Studio.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
