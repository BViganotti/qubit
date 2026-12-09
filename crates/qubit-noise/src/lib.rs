//! Noise channels, quantum trajectories and density-matrix-lite diagnostics.
//!
//! Channels are defined by explicit Kraus operators and are validated for trace
//! preservation. Full density matrices for many qubits are out of scope;
//! trajectories keep the statevector picture and single-qubit reduced states are
//! available for diagnostics.

#![forbid(unsafe_code)]

pub mod channels;

pub use channels::{
    Channel, ChannelKind, ChannelOutcome, Kraus, NoiseEvent, NoiseRecord, NoiseSchedule,
    NoiseSchedule as Schedule, NoisyShotResults, NoisySimulation, apply_channel, channel_kraus,
    run_noisy_shots, run_shots_with_optional_noise, simulate_noisy,
};
pub mod diagnostics;

pub use diagnostics::{
    ChannelDiagnostics, DensityMatrix, apply_channel_to_density, channel_on_zero,
    diagnose_channel, reduced_density, trace_preservation_error,
};
