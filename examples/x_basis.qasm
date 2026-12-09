OPENQASM 2.0;
include "qelib1.inc";

// H Z H = X on |0>, so this deterministic circuit ends in |1>.
qreg q[1];
creg c[1];

h q[0];
z q[0];
h q[0];
measure q[0] -> c[0];
