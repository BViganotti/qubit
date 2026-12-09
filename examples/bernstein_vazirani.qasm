OPENQASM 2.0;
include "qelib1.inc";

// Bernstein-Vazirani with secret string 101. Three data qubits plus one
// ancilla recover the secret deterministically.
qreg q[4];
creg c[3];

x q[3];
h q[0];
h q[1];
h q[2];
h q[3];

cx q[0], q[3];
cx q[2], q[3];

h q[0];
h q[1];
h q[2];
measure q[0] -> c[0];
measure q[1] -> c[1];
measure q[2] -> c[2];
