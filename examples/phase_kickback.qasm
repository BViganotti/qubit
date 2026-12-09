OPENQASM 2.0;
include "qelib1.inc";

// Phase kickback: the controlled-Z phase appears on the control qubit's
// interference pattern after the final Hadamard.
qreg q[2];
creg c[2];

h q[0];
h q[1];
cz q[0], q[1];
h q[0];
measure q -> c;
