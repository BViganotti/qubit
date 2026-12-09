//! Qubit Studio: an embedded loopback HTTP/SSE server and browser UI.
//!
//! Implementation is added incrementally in milestone P5.

#![forbid(unsafe_code)]

pub mod api;
pub mod assets;
pub mod http;
pub mod jobs;
pub mod json;
pub mod server;

pub use server::{StudioConfig, StudioHandle, run};
