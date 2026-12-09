OPENQASM 2.0;
include "qelib1.inc";

// Deutsch's algorithm for the balanced function f(x) = x. The control qubit
// is measured as 1 with certainty after one query.
qreg q[2];
creg c[1];

x q[1];
h q[0];
h q[1];
cx q[0], q[1];
h q[0];
measure q[0] -> c[0];
