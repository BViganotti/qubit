//! Embedded Studio assets and example programs.
//!
//! Everything is compiled into the binary. There is no filesystem lookup at
//! runtime, no CDN and no external font or image dependency.

/// Main Studio page.
pub const INDEX_HTML: &str = include_str!("../../../assets/index.html");
/// Studio stylesheet.
pub const STYLE_CSS: &str = include_str!("../../../assets/style.css");
/// Studio application script.
pub const APP_JS: &str = include_str!("../../../assets/app.js");
/// Inline favicon as SVG.
pub const FAVICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#0b1220"/><circle cx="32" cy="32" r="18" fill="none" stroke="#5eead4" stroke-width="2"/><ellipse cx="32" cy="32" rx="19" ry="8" fill="none" stroke="#38bdf8" stroke-width="2" transform="rotate(32 32 32)"/><circle cx="32" cy="32" r="5" fill="#5eead4"/></svg>"##;

/// A built-in example program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Example {
    /// Stable id used by the UI.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// One-line description.
    pub description: &'static str,
    /// OpenQASM source.
    pub qasm: &'static str,
}

/// Built-in examples loaded by the Studio.
pub const EXAMPLES: &[Example] = &[
    Example {
        id: "bell",
        name: "Bell pair",
        description: "Hadamard plus CNOT creates a maximally entangled two-qubit state.",
        qasm: "OPENQASM 2.0;\ninclude \"qelib1.inc\";\nqreg q[2];\ncreg c[2];\nh q[0];\ncx q[0], q[1];\nmeasure q[0] -> c[0];\nmeasure q[1] -> c[1];\n",
    },
    Example {
        id: "ghz",
        name: "GHZ state",
        description: "Three-qubit entangled superposition with correlated measurements.",
        qasm: "OPENQASM 2.0;\ninclude \"qelib1.inc\";\nqreg q[3];\ncreg c[3];\nh q[0];\ncx q[0], q[1];\ncx q[1], q[2];\nmeasure q -> c;\n",
    },
    Example {
        id: "grover2",
        name: "Grover, two qubits",
        description: "One Grover iteration marks |11> and amplifies it to certainty.",
        qasm: "OPENQASM 2.0;\ninclude \"qelib1.inc\";\nqreg q[2];\ncreg c[2];\nh q[0];\nh q[1];\ncz q[0], q[1];\nh q[0];\nh q[1];\nz q[0];\nz q[1];\ncz q[0], q[1];\nh q[0];\nh q[1];\nmeasure q -> c;\n",
    },
    Example {
        id: "toffoli",
        name: "Toffoli fan-out",
        description: "Two controls flip the target; inspect the three-qubit basis amplitudes.",
        qasm: "OPENQASM 2.0;\ninclude \"qelib1.inc\";\nqreg q[3];\ncreg c[3];\nx q[0];\nx q[1];\nccx q[0], q[1], q[2];\nmeasure q -> c;\n",
    },
    Example {
        id: "rotation",
        name: "Rotation lab",
        description: "Rx and Ry rotations produce a continuous single-qubit state.",
        qasm: "OPENQASM 2.0;\ninclude \"qelib1.inc\";\nqreg q[1];\ncreg c[1];\nrx(pi/3) q[0];\nry(pi/5) q[0];\nrz(pi/7) q[0];\nmeasure q[0] -> c[0];\n",
    },
    Example {
        id: "phase",
        name: "Phase kickback",
        description: "A phase gate on a superposition shows interference in the amplitudes.",
        qasm: "OPENQASM 2.0;\ninclude \"qelib1.inc\";\nqreg q[2];\ncreg c[2];\nh q[0];\nh q[1];\ncz q[0], q[1];\nh q[0];\nmeasure q -> c;\n",
    },
];

/// Looks up an example by id.
#[must_use]
pub fn example(id: &str) -> Option<&'static Example> {
    EXAMPLES.iter().find(|example| example.id == id)
}
