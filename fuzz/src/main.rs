//! Deterministic malformed-input and differential fuzz harness (std only).
//!
//! Generates random byte strings, mutates valid programs, and checks that every
//! parser and simulator entry point either succeeds or returns a typed error.
//! A panic is a failure. No external fuzzing crate is used.

fn main() {
    println!("qubit-fuzz: harness not implemented yet");
}
