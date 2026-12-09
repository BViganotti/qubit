//! Every checked-in example must parse and run, and the deterministic
//! algorithm examples must produce their advertised answer.

use qubit_core::{SimulationOptions, run_shots, simulate};
use qubit_qasm::parse;

const EXAMPLES: &[(&str, &str)] = &[
    ("bell", include_str!("../examples/bell.qasm")),
    ("ghz", include_str!("../examples/ghz.qasm")),
    ("grover2", include_str!("../examples/grover2.qasm")),
    ("toffoli", include_str!("../examples/toffoli.qasm")),
    ("rotation_lab", include_str!("../examples/rotation_lab.qasm")),
    ("phase_kickback", include_str!("../examples/phase_kickback.qasm")),
    ("deutsch", include_str!("../examples/deutsch.qasm")),
    (
        "bernstein_vazirani",
        include_str!("../examples/bernstein_vazirani.qasm"),
    ),
    ("superposition_4q", include_str!("../examples/superposition_4q.qasm")),
    ("x_basis", include_str!("../examples/x_basis.qasm")),
    ("half_adder", include_str!("../examples/half_adder.qasm")),
    ("deutsch_jozsa", include_str!("../examples/deutsch_jozsa.qasm")),
    ("ghz5", include_str!("../examples/ghz5.qasm")),
    ("reset_demo", include_str!("../examples/reset_demo.qasm")),
];

#[test]
fn all_examples_parse_and_simulate() {
    for (name, source) in EXAMPLES {
        let circuit = parse(source).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(circuit.num_qubits() >= 1, "{name}");
        let simulation = simulate(
            &circuit,
            &SimulationOptions {
                seed: 3,
                record_steps: true,
                ..SimulationOptions::default()
            },
        )
        .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(simulation.is_normalized(), "{name}");
        let shots = run_shots(&circuit, 32, 3).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(shots.histogram.total(), 32, "{name}");
    }
}

#[test]
fn deterministic_algorithm_examples_produce_expected_keys() {
    let cases: &[(&str, u64, &str)] = &[
        ("grover2", 3, "11"),
        ("toffoli", 7, "111"),
        ("deutsch", 1, "1"),
        ("bernstein_vazirani", 5, "101"),
        ("x_basis", 1, "1"),
        ("half_adder", 2, "10"),
        ("deutsch_jozsa", 3, "11"),
        ("reset_demo", 0, "0"),
    ];
    for (name, expected, _bits) in cases {
        let source = EXAMPLES
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, source)| *source)
            .unwrap();
        let circuit = parse(source).unwrap();
        let shots = run_shots(&circuit, 64, 7).unwrap();
        assert_eq!(
            shots.histogram.count(*expected),
            64,
            "{name} did not produce key {expected}: {:?}",
            shots.histogram.probabilities()
        );
    }
}

#[test]
fn bell_and_ghz_are_correlated() {
    for name in ["bell", "ghz"] {
        let source = EXAMPLES
            .iter()
            .find(|(candidate, _)| *candidate == name)
            .map(|(_, source)| *source)
            .unwrap();
        let circuit = parse(source).unwrap();
        let shots = run_shots(&circuit, 256, 11).unwrap();
        let nonzero: Vec<_> = shots
            .histogram
            .iter()
            .filter(|(_, count)| *count > 0)
            .map(|(key, _)| key)
            .collect();
        assert!(nonzero.contains(&0), "{name}");
        let all_ones = if name == "bell" { 3 } else { 7 };
        assert!(nonzero.contains(&all_ones), "{name}");
        assert_eq!(nonzero.len(), 2, "{name} leaked other outcomes: {nonzero:?}");
    }
}
