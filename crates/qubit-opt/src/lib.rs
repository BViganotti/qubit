//! Sound circuit optimizations with explicit equivalence reporting.
//!
//! Every rewrite implemented here is unitary-preserving. Byte-level changes are
//! never presented as equivalence: callers can ask for an independent unitary
//! comparison on small circuits and receive an explicit "not verified" state
//! for circuits that exceed the checker's limits.

#![forbid(unsafe_code)]

pub mod cancel;
pub mod commute;
pub mod equiv;
pub mod merge;
pub mod optimizer;

pub use cancel::{CancelStats, cancel, is_inverse_pair};
pub use commute::{CommuteStats, commute};
pub use equiv::{Equivalence, MAX_EQUIV_QUBITS, check_equivalence};
pub use merge::{MergeStats, merge};
pub use optimizer::{OptimizationReport, OptimizationStats, optimize, optimize_with_limits};
