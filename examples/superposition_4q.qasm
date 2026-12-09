OPENQASM 2.0;
include "qelib1.inc";

// Four independent Hadamards produce the uniform 16-outcome distribution.
qreg q[4];
creg c[4];

h q[0];
h q[1];
h q[2];
h q[3];
measure q -> c;
