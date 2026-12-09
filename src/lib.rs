//! Cross-crate conformance test support crate.
//!
//! The actual acceptance tests live in the workspace `tests/` directory and
//! exercise the public APIs of `qubit-core`, `qubit-noise`, `qubit-qasm`,
//! `qubit-opt` and `qubit-studio` as a user would.

#![forbid(unsafe_code)]
