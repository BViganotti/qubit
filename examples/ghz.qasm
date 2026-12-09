OPENQASM 2.0;
include "qelib1.inc";

// GHZ state: three-way entanglement, always measured as 000 or 111.
qreg q[3];
creg c[3];

h q[0];
cx q[0], q[1];
cx q[1], q[2];
measure q -> c;
