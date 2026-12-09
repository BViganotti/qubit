OPENQASM 2.0;
include "qelib1.inc";

// Grover search on two qubits. The marked state is |11>.
qreg q[2];
creg c[2];

h q[0];
h q[1];

// Oracle: phase-flip |11>.
cz q[0], q[1];

// Diffusion operator for two qubits: H, X, CZ, X, H.
h q[0];
h q[1];
x q[0];
x q[1];
cz q[0], q[1];
x q[0];
x q[1];
h q[0];
h q[1];

measure q -> c;
