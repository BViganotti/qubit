OPENQASM 2.0;
include "qelib1.inc";

// Toffoli fan-out: two controls flip the target. Starting from |110> it
// produces |111> deterministically.
qreg q[3];
creg c[3];

x q[0];
x q[1];
ccx q[0], q[1], q[2];
measure q -> c;
